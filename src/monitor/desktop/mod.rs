use super::MonitorView;
use crate::{
    preferences::Preferences,
    session::Session,
    ui::{controls::*, feedback, icons::*, theme::*},
};
use gpui::{Anchor, Context, Entity, EventEmitter, FollowMode, Task, Window, prelude::*, px, rgb};
use gpui_kit::{base::Popover, component::v_flex};
use serial_core::{Format, Monitor};
use std::{collections::BTreeSet, time::Duration};

mod chart;
mod drag;
mod graph;
mod log;
mod samples;
pub(crate) use samples::demo_values;

pub(crate) enum MonitorEvent {
    ToggleSide,
    ToggleWide,
    OpenWave,
    Recall(Vec<u8>),
}

impl EventEmitter<MonitorEvent> for MonitorView {}

pub(super) struct Desktop {
    scope: samples::Scope,
    timer: Option<Task<()>>,
    port: String,
    demo: Option<usize>,
    side: bool,
    wide: bool,
    pub(super) extra: BTreeSet<usize>,
    pub(super) pointer: drag::Selection,
    pub(super) hit: Option<usize>,
    hover: Option<f32>,
    row_height: f32,
    row_remainder: f32,
}

impl Desktop {
    pub(super) fn new(session: &Session) -> Self {
        Self {
            scope: samples::Scope::default(),
            timer: None,
            port: session.name.clone(),
            demo: None,
            side: true,
            wide: false,
            extra: BTreeSet::new(),
            pointer: drag::Selection::default(),
            hit: None,
            hover: None,
            row_height: 31.,
            row_remainder: 0.,
        }
    }
    pub(super) fn ingest(&mut self, m: &Monitor) {
        if self.demo.is_none() {
            self.scope.ingest(m)
        }
        self.extra.retain(|id| *id >= m.view().discarded);
    }
    pub(super) fn clear_selection(&mut self) {
        self.extra.clear();
        self.pointer.clear();
    }
}

impl MonitorView {
    pub(super) fn record_demo(&mut self, chunks: &[(serial_core::Direction, Vec<u8>)]) {
        // The demo exchanges are a snapshot of the preceding 19 seconds.
        let now = jiff::Timestamp::now().as_millisecond();
        let offsets = [
            18580, 18563, 17890, 17880, 17878, 9500, 9487, 9481, 6358, 6319, 6313, 4054, 4042,
            4040, 291, 271, 268, 252, 249,
        ];
        for ((dir, bytes), delay) in chunks.iter().zip(offsets) {
            let stamp = jiff::Timestamp::from_millisecond(now - delay)
                .unwrap()
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%H:%M:%S%.3f")
                .to_string();
            self.monitor.push(*dir, bytes, &stamp);
        }
        self.reset_rows();
    }
    pub(crate) fn set_layout(&mut self, wide: bool, side: bool, cx: &mut Context<Self>) {
        if (self.desktop.wide, self.desktop.side) != (wide, side) {
            self.desktop.side = side;
            self.desktop.wide = wide;
            self.desktop.hover = None;
            cx.notify();
        }
    }
    pub(crate) fn sync_preferences(&mut self, cx: &mut Context<Self>) {
        self.show_time = cx.global::<Preferences>().show_time;
        self.list.remeasure();
        cx.notify();
    }
    pub(crate) fn paused(&self) -> bool {
        self.monitor.paused()
    }
    pub(crate) fn wave_held(&self) -> bool {
        self.desktop.scope.held()
    }
    pub(super) fn sync_device(&mut self, session: &Entity<Session>, cx: &mut Context<Self>) {
        let session = session.read(cx);
        if !session.state.connected() {
            self.desktop.timer = None;
            return;
        }
        let d = &mut self.desktop;
        if d.port == session.name
            && d.demo == session.demo
            && self.state.connected()
            && (session.demo.is_none() || d.timer.is_some())
        {
            return;
        }
        d.port = session.name.clone();
        d.demo = session.demo;
        let live = self.monitor.live();
        d.scope
            .reset(live.discarded + live.rows.len(), d.demo.is_some());
        d.timer = d.demo.map(|_| {
            cx.spawn(async |this, cx| {
                let executor = cx.background_executor().clone();
                loop {
                    executor.timer(Duration::from_millis(200)).await;
                    if this
                        .update(cx, |this, cx| {
                            this.desktop.scope.tick();
                            if !this.wave_held() {
                                cx.notify()
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
        });
        cx.notify();
    }
    fn toggle_follow(&mut self, cx: &mut Context<Self>) {
        self.list.set_follow_mode(if self.list.is_following_tail() {
            FollowMode::Normal
        } else {
            FollowMode::Tail
        });
        if let Some(origin) = self.search_origin.as_mut() {
            origin.following = self.list.is_following_tail();
        }
        cx.notify();
    }
    pub(crate) fn action(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "find" => self.search(!self.searching(), window, cx),
            "logPause" => {
                self.pause(cx);
                if !self.paused() {
                    self.list.set_follow_mode(FollowMode::Tail);
                }
            }
            "clear" => {
                self.monitor.clear();
                self.desktop.scope.cursor = 0;
                self.desktop.clear_selection();
                self.desktop.hit = None;
                if let Some(origin) = self.search_origin.as_mut() {
                    origin.top = None
                }
                self.reset_rows();
                cx.notify();
            }
            "exportLog" => self.export(false, cx),
            "holdWave" => {
                self.desktop.scope.hold();
                cx.notify()
            }
            "csv" => self.export_wave(cx),
            "follow" => self.toggle_follow(cx),
            "wide" => cx.emit(MonitorEvent::ToggleWide),
            "time" | "wrap" | "sizes" => {
                if let Err(e) = Preferences::update(cx, |p| match id {
                    "time" => p.show_time = !p.show_time,
                    "wrap" => p.wrap = !p.wrap,
                    _ => p.sizes = !p.sizes,
                }) {
                    feedback(e, true, cx)
                }
                self.sync_preferences(cx);
            }
            "15" | "30" | "60" => {
                self.desktop.scope.seconds = match id {
                    "15" => 15,
                    "60" => 60,
                    _ => 30,
                };
                cx.notify();
            }
            _ => {
                if let Some(mode) = Format::ALL.into_iter().find(|f| f.label() == id) {
                    self.set_format(mode, window, cx);
                }
            }
        }
    }

    fn menu(
        &self,
        id: &'static str,
        trigger: impl IntoElement + 'static,
        items: Vec<(&'static str, &'static str, bool)>,
        width: f32,
        cx: &Context<Self>,
    ) -> Popover {
        let p = palette(cx);
        let view = cx.weak_entity();
        Popover::new(id)
            .anchor(Anchor::TopRight)
            .offset(px(5.))
            .trigger_with(move |_, _, _| trigger.into_any_element())
            .content(move |_, _, cx| {
                let menu = cx.weak_entity();
                crate::ui::motion::menu(
                    v_flex()
                        .p(px(4.))
                        .rounded(px(4.))
                        .w(px(width))
                        .border_1()
                        .border_color(rgb(p.line))
                        .shadow_sm()
                        .bg(rgb(p.surface))
                        .children(items.into_iter().enumerate().map(
                            |(i, (key, label, active))| {
                                let menu = menu.clone();
                                let view = view.clone();
                                button((id, i), label)
                                    .justify_between()
                                    .h(px(33.))
                                    .w_full()
                                    .px(px(9.))
                                    .text_size(px(13.))
                                    .text_color(rgb(if active { p.active } else { p.fg }))
                                    .hover(|d| d.bg(rgb(p.soft)))
                                    .child(label)
                                    .when(active, |d| d.child(icon(CHECK, 14., p.active)))
                                    .on_click(move |_, window, cx| {
                                        let _ = menu.update(cx, |m, cx| m.dismiss(window, cx));
                                        let _ = view.update(cx, |m, cx| m.action(key, window, cx));
                                    })
                            },
                        )),
                )
            })
    }

    fn time_range(&self, mini: bool, cx: &Context<Self>) -> Popover {
        let p = palette(cx);
        let seconds = self.desktop.scope.seconds;
        let trigger = button("time-window", "波形时间范围")
            .h(px(30.))
            .px(px(6.))
            .gap(px(7.))
            .text_size(px(if mini { 12. } else { 13. }))
            .text_color(rgb(p.sub))
            .when(!mini, |d| {
                d.border_1()
                    .border_color(rgb(p.input))
                    .h(px(34.))
                    .px(px(10.))
            })
            .hover(|d| d.bg(rgb(p.soft)))
            .child(format!("{seconds} 秒"))
            .child(icon(CHEVRON, 14., p.sub));
        self.menu(
            "range",
            trigger,
            vec![
                ("15", "15 秒", seconds == 15),
                ("30", "30 秒", seconds == 30),
                ("60", "60 秒", seconds == 60),
            ],
            102.,
            cx,
        )
    }
}
