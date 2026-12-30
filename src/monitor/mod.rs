use crate::{
    platform,
    preferences::Preferences,
    session::{Feed, Session, State},
    ui::{Notice, controls::field_input, feedback},
};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, FollowMode, ListAlignment, ListState, Window, px,
};
use gpui_kit::component::input::{InputEvent, InputState};
use serial_core::{Direction, Format, Monitor};
#[cfg(target_family = "wasm")]
use {gpui::Task, std::time::Duration};

mod ansi;
#[cfg(not(target_family = "wasm"))]
mod desktop;
#[cfg(not(target_family = "wasm"))]
pub(crate) use desktop::{MonitorEvent, demo_values};
#[cfg(target_family = "wasm")]
mod plot;
mod selection;
#[cfg(target_family = "wasm")]
mod status;
mod toolbar;
#[cfg(target_family = "wasm")]
mod view;

pub struct MonitorView {
    #[cfg(not(target_family = "wasm"))]
    desktop: desktop::Desktop,
    plotting: bool,
    #[cfg(target_family = "wasm")]
    channel: Option<String>,
    plot_data: Option<(usize, serial_core::Series)>,
    #[cfg(target_family = "wasm")]
    sparkline: bool,
    state: State,
    monitor: Monitor,
    #[cfg(not(target_family = "wasm"))]
    other_stream: Monitor,
    #[cfg(not(target_family = "wasm"))]
    demo_stream: bool,
    list: ListState,
    show_time: bool,
    search: Entity<InputState>,
    log_focus: FocusHandle,
    search_origin: Option<selection::SearchOrigin>,
    #[cfg(target_family = "wasm")]
    rates: [u64; 2],
    #[cfg(target_family = "wasm")]
    meter: Option<Task<()>>,
}
impl EventEmitter<Notice> for MonitorView {}

impl MonitorView {
    pub fn new(session: &Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = field_input("筛选数据", "", window, cx);
        cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if this.searching() && matches!(event, InputEvent::Change) {
                this.refilter(this.monitor.format(), this.monitor.direction(), cx);
            }
        })
        .detach();
        cx.observe(session, |this, session, cx| {
            #[cfg(not(target_family = "wasm"))]
            this.sync_device(&session, cx);
            let state = session.read(cx).state;
            if this.state != state {
                this.state = state;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(session, |this, _source, event: &Feed, cx| {
            match event {
                Feed::Started => {
                    #[cfg(not(target_family = "wasm"))]
                    {
                        let demo = _source.read(cx).state == State::Demo;
                        if demo != this.demo_stream {
                            // Do not export simulated records together with device traffic.
                            std::mem::swap(&mut this.monitor, &mut this.other_stream);
                            this.demo_stream = demo;
                            this.refilter(cx.global::<Preferences>().monitor, None, cx);
                        }
                        this.sync_device(&_source, cx);
                    }
                    this.monitor.start_session();
                    #[cfg(target_family = "wasm")]
                    this.start_meter(cx);
                }
                #[cfg(not(target_family = "wasm"))]
                Feed::Examples(chunks) => this.record_demo(chunks),
                Feed::Data(chunks) => this.record(chunks),
                Feed::Stopped => {
                    #[cfg(target_family = "wasm")]
                    {
                        this.meter = None;
                        this.rates = [0; 2];
                    }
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
        #[cfg(not(target_family = "wasm"))]
        let desktop = desktop::Desktop::new(session.read(cx));
        let prefs = cx.global::<Preferences>();
        let monitor = Monitor::new(prefs.monitor);
        let view = Self {
            #[cfg(not(target_family = "wasm"))]
            desktop,
            plotting: false,
            #[cfg(target_family = "wasm")]
            channel: None,
            plot_data: None,
            #[cfg(target_family = "wasm")]
            sparkline: false,
            state: session.read(cx).state,
            monitor,
            #[cfg(not(target_family = "wasm"))]
            other_stream: Monitor::new(prefs.monitor),
            #[cfg(not(target_family = "wasm"))]
            demo_stream: false,
            list,
            show_time: prefs.show_time,
            search,
            #[cfg(target_family = "wasm")]
            rates: [0; 2],
            log_focus: cx.focus_handle().tab_stop(true),
            search_origin: None,
            #[cfg(target_family = "wasm")]
            meter: None,
        };
        #[cfg(not(target_family = "wasm"))]
        let view = {
            let mut view = view;
            view.sync_device(session, cx);
            view
        };
        view
    }

    fn set_format(&mut self, format: Format, _: &mut Window, cx: &mut Context<Self>) {
        if self.monitor.format() != format {
            self.refilter(format, self.monitor.direction(), cx);
            self.save_preferences(cx);
        }
    }

    fn save_preferences(&self, cx: &mut Context<Self>) {
        if let Err(e) = Preferences::update(cx, |p| {
            p.monitor = self.monitor.format();
            p.show_time = self.show_time;
        }) {
            feedback(e, true, cx);
        }
    }

    #[cfg(target_family = "wasm")]
    fn restart_meter(&mut self, cx: &mut Context<Self>) {
        self.rates = [0; 2];
        if self.meter.is_some() {
            self.start_meter(cx);
        }
    }
    #[cfg(target_family = "wasm")]
    fn start_meter(&mut self, cx: &mut Context<Self>) {
        let mut last = self.monitor.counters();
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
                        let current = this.monitor.counters();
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

    fn record(&mut self, chunks: &[(Direction, Vec<u8>)]) {
        let input = chunks.iter().map(|(dir, bytes)| (*dir, bytes.as_slice()));
        if let Some(delta) = self.monitor.push_batch(input, &platform::clock()) {
            if delta.dropped != 0 {
                self.plot_data = None;
                self.list.splice(0..delta.dropped, 0);
            }
            let kept = delta.retained;
            if kept != self.list.item_count() || kept != self.monitor.len() {
                self.plot_data = None;
                self.list
                    .splice(kept..self.list.item_count(), self.monitor.len() - kept);
            }
        }
        #[cfg(not(target_family = "wasm"))]
        self.desktop.ingest(&self.monitor);
    }

    fn refilter(&mut self, format: Format, direction: Option<Direction>, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        self.desktop.clear_selection();
        let query = self.search.read(cx).value();
        self.monitor.filter(
            format,
            direction,
            if self.searching() { &query } else { "" },
        );
        self.reset_rows();
        #[cfg(not(target_family = "wasm"))]
        {
            self.desktop.hit =
                (self.searching() && !query.trim().is_empty() && !self.monitor.is_empty())
                    .then_some(0);
            if self.desktop.hit.is_some() {
                self.list.pause_following_tail();
                self.list.scroll_to_reveal_item(0);
            }
        }
        cx.notify();
    }

    fn reset_rows(&mut self) {
        self.plot_data = None;
        let following = self.list.is_following_tail();
        self.list.reset(self.monitor.len());
        if following {
            self.list.scroll_to_end();
        }
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.monitor.toggle_pause();
        if !self.monitor.paused() {
            self.reset_rows();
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
