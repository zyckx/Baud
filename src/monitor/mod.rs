use crate::{
    platform,
    preferences::Preferences,
    session::{Feed, Session, State},
    ui::{Notice, controls::field_input, feedback},
};
use gpui::{Context, Entity, EventEmitter, FollowMode, ListAlignment, ListState, Task, Window, px};
use gpui_kit::component::input::{InputEvent, InputState};
use serial_core::{Direction, Format, Monitor};
use std::time::Duration;

mod plot;
mod toolbar;
mod view;

pub struct MonitorView {
    plotting: bool,
    channel: Option<String>,
    state: State,
    monitor: Monitor,
    list: ListState,
    show_time: bool,
    search: Entity<InputState>,
    pub searching: bool,
    rates: [u64; 2],
    zero: [u64; 2],
    meter: Option<Task<()>>,
}
impl EventEmitter<Notice> for MonitorView {}

impl MonitorView {
    pub fn new(session: &Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = field_input("筛选数据", "", window, cx);
        cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.refilter(cx);
            }
        })
        .detach();
        cx.observe(session, |this, session, cx| {
            let state = session.read(cx).state;
            if this.state != state {
                this.state = state;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(session, |this, _, event: &Feed, cx| {
            match event {
                Feed::Started => this.start_meter(cx),
                Feed::Data(chunks) => {
                    for (dir, data) in chunks {
                        this.record(*dir, data);
                    }
                }
                Feed::Stopped => {
                    this.meter = None;
                    this.rates = [0; 2];
                }
            }
            cx.notify();
        })
        .detach();
        let list = ListState::new(0, ListAlignment::Top, px(300.));
        list.set_follow_mode(FollowMode::Tail);
        let handle = cx.weak_entity();
        list.set_scroll_handler(move |_, _, cx| {
            let _ = handle.update(cx, |_, cx| cx.notify());
        });
        let prefs = cx.global::<Preferences>();
        let mut monitor = Monitor::default();
        monitor.format = prefs.monitor;
        Self {
            plotting: false,
            channel: None,
            state: session.read(cx).state,
            monitor,
            list,
            show_time: prefs.show_time,
            search,
            searching: false,
            rates: [0; 2],
            zero: [0; 2],
            meter: None,
        }
    }

    fn set_format(&mut self, format: Format, _: &mut Window, cx: &mut Context<Self>) {
        self.monitor.format = format;
        self.refilter(cx);
        self.save_preferences(cx);
    }

    fn save_preferences(&self, cx: &mut Context<Self>) {
        if let Err(e) = Preferences::update(cx, |p| {
            p.monitor = self.monitor.format;
            p.show_time = self.show_time;
        }) {
            feedback(e, true, cx);
        }
    }

    fn start_meter(&mut self, cx: &mut Context<Self>) {
        self.monitor.live.start_session();
        let mut last = self.counters();
        self.meter = Some(cx.spawn(async move |this, cx| {
            let clock = cx.background_executor().clone();
            let mut start = clock.now();
            loop {
                clock.timer(Duration::from_secs(1)).await;
                let now = clock.now();
                let elapsed = (now - start).as_secs_f64();
                start = now;
                if this
                    .update(cx, |this, cx| {
                        let current = this.counters();
                        let rates = std::array::from_fn(|i| {
                            (current[i].saturating_sub(last[i]) as f64 / elapsed).round() as u64
                        });
                        if rates != this.rates {
                            this.rates = rates;
                            cx.notify();
                        }
                        last = current;
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn counters(&self) -> [u64; 2] {
        [
            self.monitor.live.received - self.zero[0],
            self.monitor.live.sent - self.zero[1],
        ]
    }

    fn record(&mut self, dir: Direction, bytes: &[u8]) {
        if let Some(delta) = self.monitor.push(dir, bytes, &platform::clock()) {
            let (removed, kept) = (delta.dropped, delta.retained);
            if removed != 0 {
                self.list.splice(0..removed, 0);
            }
            self.list
                .splice(kept..self.list.item_count(), self.monitor.len() - kept);
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value();
        self.monitor.filter(
            self.monitor.format,
            self.monitor.direction,
            if self.searching { &query } else { "" },
        );
        self.list.reset(self.monitor.len());
        if self.list.is_following_tail() {
            self.list.scroll_to_end();
        }
        cx.notify();
    }

    pub fn search(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = enabled;
        if enabled {
            self.search.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        } else {
            self.search
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.refilter(cx);
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.monitor.toggle_pause();
        if !self.monitor.paused() {
            self.list.reset(self.monitor.len());
            self.list.set_follow_mode(FollowMode::Tail);
        }
        cx.notify();
    }

    pub fn copy_log(&mut self, cx: &mut Context<Self>) {
        if self.monitor.is_empty() {
            return feedback("没有可复制的记录", false, cx);
        }
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            self.monitor.text(self.show_time),
        ));
        feedback(format!("已复制 {} 行", self.monitor.len()), false, cx);
    }

    fn export(&mut self, binary: bool, cx: &mut Context<Self>) {
        let (name, data) = if binary {
            ("rx.bin", self.monitor.raw_rx())
        } else {
            ("log.txt", self.monitor.text(self.show_time).into_bytes())
        };
        if data.is_empty() {
            return feedback("暂无可导出的数据", false, cx);
        }
        let name = format!(
            "serial-{}-{name}",
            platform::clock().replace([':', '.'], "-")
        );

        let save = platform::save_file(name, data, binary, cx);
        cx.spawn(async move |this, cx| {
            let result = save.await;
            let _ = this.update(cx, |_, cx| match result {
                Ok(true) => feedback("日志已导出", false, cx),
                Ok(false) => {}
                Err(e) => feedback(format!("导出失败 · {e}"), true, cx),
            });
        })
        .detach();
    }
}
