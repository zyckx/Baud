use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone)]
pub(super) struct Segment {
    pub row: usize,
    pub address: u32,
    pub data: Arc<[u8]>,
}

#[derive(Clone)]
pub(super) struct Job {
    pub model: usize,
    pub port: String,
    pub baud: u32,
    pub probe: String,
    pub frequency: u32,
    pub erase_all: bool,
    pub verify: bool,
    pub reset: bool,
    pub segments: Vec<Segment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Ready,
    Connecting,
    Erasing,
    Writing(usize),
    WritingAll,
    Verifying,
    Resetting,
    Stopping,
    Stopped,
    Done,
    Failed,
}

pub(super) enum Event {
    Detected(usize, u64),
    Stage(Stage),
    Progress(u64),
    Log(String),
}

#[derive(Clone)]
pub(super) struct Reporter {
    tx: async_channel::Sender<Event>,
    stop: Arc<AtomicBool>,
}

pub(super) fn channel() -> (Reporter, async_channel::Receiver<Event>) {
    let (tx, rx) = async_channel::unbounded();
    (
        Reporter {
            tx,
            stop: Arc::default(),
        },
        rx,
    )
}

impl Reporter {
    pub fn detected(&self, model: usize, capacity: u64) {
        let _ = self.tx.try_send(Event::Detected(model, capacity));
    }
    pub fn log(&self, summary: impl Into<String>) {
        let _ = self.tx.try_send(Event::Log(summary.into()));
    }
    pub fn stage(&self, stage: Stage) {
        let _ = self.tx.try_send(Event::Stage(stage));
    }
    pub fn progress(&self, bytes: u64) {
        let _ = self.tx.try_send(Event::Progress(bytes));
    }
    pub fn cancelled(&self) -> bool {
        self.tx.is_closed() || self.stop.load(Ordering::Relaxed)
    }
    pub fn check(&self) -> Result<(), String> {
        if self.cancelled() {
            Err("已停止烧录".into())
        } else {
            Ok(())
        }
    }
}

use gpui::{div, px, rgb};
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};

impl FlashView {
    pub(super) fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.runner.is_some() {
            self.stop.store(true, Ordering::Relaxed);
            self.phase = Stage::Stopping;
            cx.notify();
            return;
        }
        if let Some(error) = self.target_error(cx) {
            return feedback(error, true, cx);
        }
        let f = self.current();
        let swd = self.swd(cx);
        let job = Job {
            model: f.model,
            port: if swd {
                String::new()
            } else {
                self.target.clone()
            },
            baud: f.baud.value(cx).parse().expect("preset baud"),
            probe: if swd {
                self.target.clone()
            } else {
                String::new()
            },
            frequency: self
                .speed
                .value(cx)
                .trim_end_matches(" kHz")
                .parse()
                .expect("preset frequency"),
            erase_all: f.erase.value(cx),
            verify: f.verify,
            reset: f.reset,
            segments: self.layout.segments(f.files.iter().map(|e| &e.file)),
        };
        let title = format!("{} · {}", MODELS[f.model], self.target);
        let summary = format!(
            "{} · {} 个固件 · {}",
            self.link(cx),
            self.layout.picks.len(),
            size(self.layout.bytes)
        );
        let files = job
            .segments
            .iter()
            .map(|part| {
                let file = &f.files[part.row].file;
                format!(
                    "{}    {}    {}",
                    hex(part.address.into(), self.stm()),
                    size(part.data.len() as u64),
                    file.name
                )
            })
            .collect::<Vec<_>>();
        let owner = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let owner = owner.clone();
            let job = job.clone();
            let p = crate::ui::theme::palette(cx);
            dialog
                .title("确认烧录")
                .width(px(465.))
                .centered()
                .entrance(crate::ui::motion::dialog(cx))
                .text_size(px(14.))
                .font_weight(gpui::FontWeight::NORMAL)
                .child(div().child(title.clone()))
                .child(div().text_color(rgb(p.sub)).child(summary.clone()))
                .child(
                    v_flex()
                        .id("firmware-summary")
                        .font_family(crate::ui::theme::MONO)
                        .text_size(px(13.))
                        .my(px(8.))
                        .py(px(6.))
                        .px(px(9.))
                        .bg(rgb(p.soft))
                        .max_h(px(154.))
                        .overflow_y_scroll()
                        .gap(px(6.))
                        .children(
                            files
                                .iter()
                                .map(|line| div().truncate().child(line.clone())),
                        ),
                )
                .child(
                    div()
                        .text_color(rgb(if job.erase_all { p.error } else { p.sub }))
                        .child(if job.erase_all {
                            "整片擦除将清空芯片内的全部固件和数据。"
                        } else if job.model >= 3 {
                            "将擦除并写入固件所在的页或扇区。"
                        } else {
                            "将覆盖以上地址范围内的数据。"
                        }),
                )
                .child(
                    h_flex()
                        .justify_end()
                        .mt(px(12.))
                        .gap(px(8.))
                        .child(
                            Button::new("flash-cancel")
                                .outline()
                                .label("取消")
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("flash-confirm")
                                .primary()
                                .label("确认烧录")
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    owner.update(cx, |this, cx| this.start(job.clone(), cx));
                                }),
                        ),
                )
        });
    }

    fn start(&mut self, job: Job, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        if let Some(error) = self.target_error(cx) {
            return feedback(error, true, cx);
        }
        let (report, rx) = channel();
        self.stop = report.stop.clone();
        self.phase = Stage::Connecting;
        self.progress = 0.;
        self.write(
            "INFO",
            format!(
                "连接 {} · {} · {}",
                MODELS[job.model],
                self.link(cx),
                if job.erase_all {
                    "整片擦除"
                } else {
                    "按需擦除"
                }
            ),
        );
        for i in self.layout.picks.clone() {
            let file = &self.current().files[i].file;
            self.write(
                "INFO",
                format!("{} → {} · {}", file.name, file.address, size(file.bytes)),
            );
        }
        let worker = cx.background_spawn(async move {
            if job.model < 3 {
                esp::flash(&job, &report)
            } else {
                stm::flash(&job, &report)
            }
        });
        self.runner = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if this
                    .update(cx, |view, cx| {
                        match event {
                            Event::Detected(model, capacity) => {
                                view.detected = Some((model, capacity));
                                view.check_layout();
                                view.write(
                                    "INFO",
                                    format!("已连接 {} · Flash {}", MODELS[model], size(capacity)),
                                );
                            }
                            Event::Log(line) => view.write("INFO", line),
                            Event::Stage(stage) if view.phase != Stage::Stopping => {
                                if let Stage::Writing(i) = stage {
                                    view.file_scroll.scroll_to_item(i);
                                }
                                view.phase = stage;
                            }
                            Event::Stage(_) => {}
                            Event::Progress(bytes) => {
                                view.progress = (bytes as f32 / view.layout.bytes as f32)
                                    .clamp(view.progress, 0.99)
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = worker.await;
            let _ = this.update(cx, |view, cx| {
                view.runner = None;
                match result {
                    Ok(()) => {
                        view.phase = Stage::Done;
                        view.progress = 1.;
                        let verified = if view.current().verify {
                            " · 校验通过"
                        } else {
                            ""
                        };
                        view.write(
                            "OK",
                            format!("烧录完成 · {}{verified}", size(view.layout.bytes)),
                        );
                    }
                    Err(e) if view.phase == Stage::Stopping => {
                        view.phase = Stage::Stopped;
                        view.write("WARN", e);
                    }
                    Err(e) => {
                        view.phase = Stage::Failed;
                        view.write("ERR", &e);
                        feedback(e, true, cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn status(&self, cx: &App) -> String {
        if self.scanning {
            return "正在查找设备…".into();
        }
        if self.detecting {
            return format!("正在识别 {}…", self.target);
        }
        let total = size(self.layout.bytes);
        match self.phase {
            Stage::Ready => {
                if let Some(e) = self.layout.error().or_else(|| self.target_error(cx)) {
                    return e.into();
                }
                if self.layout.picks.is_empty() {
                    "未选择固件".into()
                } else {
                    format!("已选 {} 个固件 · {total}", self.layout.picks.len())
                }
            }
            Stage::Connecting => "正在连接设备…".into(),
            Stage::Erasing => "正在擦除…".into(),
            Stage::Writing(i) => format!("正在写入 {}", self.current().files[i].file.name),
            Stage::WritingAll => "正在写入固件…".into(),
            Stage::Verifying => "正在校验…".into(),
            Stage::Resetting => "正在启动芯片…".into(),
            Stage::Stopping => "正在停止…".into(),
            Stage::Stopped => "烧录已停止".into(),
            Stage::Failed => "烧录失败".into(),
            Stage::Done => format!("烧录完成 · {total}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capacity_reaches_the_view_before_writing() {
        let (report, rx) = channel();
        report.detected(0, 16 << 20);
        report.stage(Stage::Writing(0));
        assert!(matches!(rx.try_recv(), Ok(Event::Detected(0, 16_777_216))));
        assert!(matches!(rx.try_recv(), Ok(Event::Stage(Stage::Writing(0)))));
    }

    #[test]
    fn closing_view_or_stopping_cancels_the_worker() {
        let (report, rx) = channel();
        assert!(report.check().is_ok());
        drop(rx);
        assert!(report.check().is_err());
        let (report, _rx) = channel();
        report.stop.store(true, Ordering::Relaxed);
        assert!(report.check().is_err());
    }
}
