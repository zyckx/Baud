use super::{Workspace, status::Meter};
use crate::{
    connection::ConnectionPanel,
    flash::{FlashView, ReturnToTerminal},
    monitor::{MonitorEvent, MonitorView},
    preferences::Preferences,
    session::{Feed, PinsChanged, Session},
    ui::{shortcuts::*, theme::*, watch_notices},
};
use gpui::{Context, Entity, MouseButton, Render, Window, div, prelude::*, px, rgb};
use gpui_kit::component::{Placement, WindowExt, h_flex, v_flex};

pub(super) struct Desktop {
    pub page: &'static str,
    pub flash: Entity<FlashView>,
    pub meter: Meter,
    pub wide: bool,
    pub side: bool,
    pub bar_open: bool,
    pub update: super::updates::Status,
    split: Option<(f32, f32)>,
}
impl Desktop {
    pub fn new(
        session: &Entity<Session>,
        monitor: &Entity<MonitorView>,
        connection: &Entity<ConnectionPanel>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let flash = cx.new(|cx| FlashView::new(session.clone(), window, cx));
        watch_notices(&flash, window, cx);
        cx.observe(&flash, |this, _, cx| {
            if this.desktop.page == "flash" {
                cx.notify()
            }
        })
        .detach();
        cx.observe(monitor, |this, _, cx| {
            if this.desktop.page != "flash" {
                cx.notify()
            }
        })
        .detach();
        cx.observe(connection, |_, _, cx| cx.notify()).detach();
        cx.observe(session, |_, _, cx| cx.notify()).detach();
        cx.subscribe(session, |_, _, _: &PinsChanged, cx| cx.notify())
            .detach();
        cx.subscribe(session, |this, _, event: &Feed, cx| {
            this.desktop.meter.event(event);
            cx.notify()
        })
        .detach();
        cx.subscribe_in(&flash, window, |this, _, _: &ReturnToTerminal, w, cx| {
            this.navigate("terminal", w, cx)
        })
        .detach();
        cx.subscribe_in(
            monitor,
            window,
            |this, _, event: &MonitorEvent, w, cx| match event {
                MonitorEvent::OpenWave => this.navigate("wave", w, cx),
                MonitorEvent::ToggleSide => this.toggle_side(w, cx),
                MonitorEvent::ToggleWide => {
                    this.desktop.wide = !this.desktop.wide;
                    cx.notify()
                }
                MonitorEvent::Recall(bytes) => {
                    this.desktop.wide = false;
                    this.composer
                        .update(cx, |c, cx| c.recall_bytes(bytes, w, cx));
                    cx.notify()
                }
            },
        )
        .detach();
        cx.observe_window_bounds(window, |_, w, cx| {
            if w.viewport_size().width > px(950.) && w.has_active_sheet(cx) {
                w.close_sheet(cx);
            }
            cx.notify();
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                if this
                    .update_in(cx, |w, window, cx| {
                        w.desktop.meter.tick();
                        w.check_update(false, window, cx);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            page: "terminal",
            flash,
            meter: Meter::default(),
            wide: false,
            side: true,
            bar_open: false,
            update: super::updates::Status::Idle,
            split: None,
        }
    }
}

impl Workspace {
    pub(super) fn navigate(&mut self, page: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if w.has_active_sheet(cx) {
            w.close_sheet(cx);
        }
        if page == "flash" {
            self.composer.update(cx, |c, cx| c.stop_all(cx));
        }
        self.desktop.page = page;
        self.desktop.wide = false;
        self.desktop.bar_open = false;
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn toggle_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.desktop.wide = false;
        if window.viewport_size().width <= px(950.) {
            let monitor = self.monitor.clone();
            let library = self.library.clone();
            window.open_sheet_at(Placement::Right, cx, move |sheet, _, cx| {
                sheet
                    .size(px(346.))
                    .p_0()
                    .resizable(false)
                    .child(monitor.update(cx, |m, cx| m.mini(cx)))
                    .child(library.clone())
            });
        } else {
            self.desktop.side = !self.desktop.side;
        }
        cx.notify()
    }

    fn terminal(&self, w: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let size = w.viewport_size();
        let width = size.width.as_f32();
        let p = palette(cx);
        let side = width > 950. && self.desktop.side && !self.desktop.wide;
        self.monitor
            .update(cx, |m, cx| m.set_layout(self.desktop.wide, side, cx));
        let left = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.monitor.clone())
            .when(!self.desktop.wide, |s| {
                s.child(
                    div()
                        .id("composer-splitter")
                        .relative()
                        .h(px(5.))
                        .w_full()
                        .flex_shrink_0()
                        .cursor(gpui::CursorStyle::ResizeUpDown)
                        .child(
                            div()
                                .absolute()
                                .w_full()
                                .top(px(2.))
                                .h(px(1.))
                                .bg(rgb(p.line)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(gpui::relative(0.5))
                                .ml(-px(16.))
                                .top(px(1.))
                                .w(px(32.))
                                .h(px(3.))
                                .bg(rgb(p.input))
                                .rounded(px(2.)),
                        )
                        .hover(|s| s.bg(rgb(p.wash)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &gpui::MouseDownEvent, w, cx| {
                                if ev.click_count == 2 {
                                    this.composer.update(cx, |c, cx| c.set_height(0., cx));
                                    this.desktop.split = None;
                                } else if !this.composer.read(cx).is_collapsed() {
                                    this.desktop.split = Some((
                                        ev.position.y.as_f32(),
                                        this.composer
                                            .read(cx)
                                            .height(w.viewport_size().height.as_f32()),
                                    ));
                                }
                                w.prevent_default();
                            }),
                        ),
                )
                .child(self.composer.clone())
            });
        h_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(left)
            .when(side, |s| {
                s.child(
                    v_flex()
                        .flex_shrink_0()
                        .w(px((width * 0.255).clamp(312., 390.).round()))
                        .h_full()
                        .border_l_1()
                        .border_color(rgb(p.line))
                        .bg(rgb(p.surface))
                        .child(self.monitor.update(cx, |m, cx| m.mini(cx)))
                        .child(self.library.clone()),
                )
            })
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let width = window.viewport_size().width.as_f32();
        let page = self.desktop.page;
        let stm = page == "flash" && self.desktop.flash.read(cx).stm();
        let minimum = if width > 1150. {
            940.
        } else if width > 1030. {
            894.
        } else if width > 850. {
            759.
        } else {
            724.
        };
        cx.global_mut::<Preferences>().pin_limit =
            ((width - minimum + if stm && width > 1030. { 123. } else { 0. }) / 32.).max(0.)
                as usize;
        let header = self.title_bar(width, cx);
        let body = match page {
            "flash" => self.desktop.flash.clone().into_any_element(),
            "wave" => self
                .monitor
                .update(cx, |m, cx| {
                    m.set_layout(self.desktop.wide, false, cx);
                    m.wave(width, cx)
                })
                .into_any_element(),
            _ => self.terminal(window, cx).into_any_element(),
        };
        v_flex()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(p.surface))
            .text_color(rgb(p.fg))
            .font_family(SANS)
            .text_size(px(14.))
            .line_height(px(20.))
            .track_focus(&self.focus)
            .key_context("SerialWorkspace")
            .on_action(cx.listener(|this, _: &OpenPort, w, cx| {
                if !w.has_active_dialog(cx) {
                    this.connection.update(cx, |c, cx| c.manual(w, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &DisconnectPort, w, cx| {
                if !w.has_active_dialog(cx) && this.session.read(cx).state.connected() {
                    this.session.update(cx, |s, cx| s.disconnect(cx));
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.desktop.split = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.desktop.split = None),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                if let Some((y, h)) = this.desktop.split {
                    if ev.pressed_button == Some(MouseButton::Left) {
                        this.composer.update(cx, |c, cx| {
                            c.set_height((h + y - ev.position.y.as_f32()).max(154.), cx)
                        });
                    } else {
                        this.desktop.split = None;
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &FindLog, w, cx| {
                if this.desktop.page == "terminal" {
                    this.monitor.update(cx, |m, cx| m.search(true, w, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &CopyVisible, _, cx| {
                if this.desktop.page == "terminal" {
                    this.monitor.update(cx, |m, cx| m.copy_log(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleComposer, w, cx| {
                if this.desktop.page == "terminal" {
                    this.composer.update(cx, |s, cx| s.toggle_collapsed(w, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SendOrStop, w, cx| {
                if this.desktop.page == "terminal"
                    && !w.has_active_sheet(cx)
                    && !w.has_active_dialog(cx)
                {
                    this.composer.update(cx, |s, cx| s.send(w, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &CloseLogFilter, w, cx| {
                if this.monitor.read(cx).searching() && this.desktop.page == "terminal" {
                    this.monitor.update(cx, |m, cx| m.search(false, w, cx));
                } else if this.desktop.wide {
                    this.desktop.wide = false;
                    cx.notify()
                } else {
                    cx.propagate()
                }
            }))
            .child(header)
            .child(
                v_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(body),
            )
            .child(self.status_bar(width, cx))
    }
}
