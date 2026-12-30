use super::{Composer, ComposerEvent, Source};
use crate::{
    platform::{self, InputFile},
    ui::feedback,
};
use gpui::{Context, Task, Window};
use serial_core::{Command, SendPlan};
use serial_io::Writer;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Waiting,
    Writing,
    Stopping,
}

pub(super) struct Job {
    _runner: Task<()>,
    phase: Rc<Cell<Phase>>,
    batch: bool,
}

impl Job {
    fn start(batch: bool, run: impl FnOnce(Rc<Cell<Phase>>) -> Task<()>) -> Self {
        let phase = Rc::new(Cell::new(Phase::Waiting));
        Self {
            _runner: run(phase.clone()),
            phase,
            batch,
        }
    }
}

impl Composer {
    pub(crate) fn batch_running(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.batch)
    }

    pub(super) fn stopping(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.phase.get() == Phase::Stopping)
    }

    fn written(&mut self, phase: &Cell<Phase>, amount: u64, cx: &mut Context<Self>) -> bool {
        self.progress += amount;
        if phase.replace(Phase::Waiting) == Phase::Stopping || self.total == Some(self.progress) {
            self.finish(cx);
            return false;
        }
        cx.notify();
        true
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        let file = matches!(self.source, Source::File) && !self.batch_running();
        self.job = None;
        let unit = if file { "B" } else { "条" };
        let status = if self.total == Some(self.progress) {
            "已发送"
        } else {
            "已停止 · 已发送"
        };
        feedback(format!("{status} {} {unit}", self.progress), false, cx);
        cx.notify();
    }

    pub fn send_once(&mut self, command: Command, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return feedback("请先停止当前发送", false, cx);
        }
        let Some(writer) = self.session.read(cx).writer() else {
            return feedback("请先连接串口或启动回环", true, cx);
        };
        let bytes = match command.bytes() {
            Ok(bytes) => bytes,
            Err(e) => return feedback(e, true, cx),
        };
        Self::queue(&writer, command, bytes, cx);
    }

    fn queue(writer: &Writer, command: Command, bytes: Vec<u8>, cx: &mut Context<Self>) {
        match writer.try_write(bytes) {
            Ok(ack) => cx
                .spawn(async move |this, cx| {
                    if ack.recv().await.is_ok() {
                        let _ = this.update(cx, |_, cx| cx.emit(ComposerEvent::Sent(command)));
                    }
                })
                .detach(),
            Err(e) => feedback(e, true, cx),
        }
    }

    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        if self.batch_running() {
            self.stop();
            cx.notify();
        }
        if let Some(job) = &self.job {
            // A device can still accept a submitted block after the user requests stop.
            if job.phase.get() == Phase::Waiting {
                self.finish(cx);
            } else {
                job.phase.set(Phase::Stopping);
                cx.notify();
            }
            return;
        }
        if self.collapsed {
            return self.toggle_collapsed(window, cx);
        }
        #[cfg(not(target_family = "wasm"))]
        if matches!(self.source, Source::Draft) && !self.draft.read(cx).ready() {
            use gpui::Focusable;
            self.draft.focus_handle(cx).focus(window, cx);
            return;
        }
        if matches!(self.source, Source::Draft) && !self.repeating {
            return self.send_once(self.command(cx), cx);
        }
        let Some(writer) = self.session.read(cx).writer() else {
            return feedback("请先连接串口或启动回环", true, cx);
        };
        let commands = match &self.source {
            Source::File => {
                return match self.file.clone() {
                    Some(file) => self.send_file(file, writer, cx),
                    None => self.select_file(cx),
                };
            }
            Source::Sequence(commands) => commands.to_vec(),
            Source::Draft => vec![self.command(cx)],
        };
        self.start_plan(commands, writer, false, cx);
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn send_batch(&mut self, commands: Vec<Command>, cx: &mut Context<Self>) {
        let Some(writer) = self.session.read(cx).writer() else {
            return feedback("请先连接串口或启动回环", true, cx);
        };
        self.stop();
        self.start_plan(commands, writer, true, cx);
    }

    fn start_plan(
        &mut self,
        commands: Vec<Command>,
        writer: Writer,
        batch: bool,
        cx: &mut Context<Self>,
    ) {
        let count = self.count.read(cx).value();
        let plan = match SendPlan::new(
            commands,
            &self.interval.read(cx).value(),
            (self.repeating && !batch).then_some(&count),
        ) {
            Ok(plan) => plan,
            Err(e) => return feedback(e, true, cx),
        };
        if plan.total == Some(1) {
            let (command, bytes) = plan.frame(0);
            return Self::queue(&writer, command.clone(), bytes.to_vec(), cx);
        }
        self.total = plan.total;
        self.progress = 0;
        self.job = Some(Job::start(batch, |phase| {
            cx.spawn(async move |this, cx| {
                let clock = cx.background_executor().clone();
                let mut next = clock.now();
                for index in 0.. {
                    let (command, bytes) = plan.frame(index);
                    phase.set(Phase::Writing);
                    if !writer.write(bytes.to_vec()).await {
                        break;
                    }
                    let proceed = this.update(cx, |this, cx| {
                        if index < plan.one_round() {
                            cx.emit(ComposerEvent::Sent(command.clone()));
                        }
                        this.written(&phase, 1, cx)
                    });
                    if !matches!(proceed, Ok(true)) {
                        break;
                    }
                    next += plan.period;
                    let now = clock.now();
                    if next <= now {
                        next = now + plan.period;
                    }
                    clock.timer(next.saturating_duration_since(now)).await;
                }
            })
        }));
        cx.notify();
    }

    pub(super) fn select_file(&mut self, cx: &mut Context<Self>) {
        let picker = platform::pick_file(cx);
        cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Some(file)) => {
                    this.stop();
                    this.file = Some(file);
                    this.source = Source::File;
                    this.collapsed = false;
                    cx.notify();
                }
                Ok(None) => {}
                Err(e) => feedback(format!("无法读取文件 · {e}"), true, cx),
            });
        })
        .detach();
    }

    fn send_file(&mut self, file: InputFile, writer: Writer, cx: &mut Context<Self>) {
        if file.size == 0 {
            return feedback("文件为空", true, cx);
        }
        self.progress = 0;
        self.total = Some(file.size);
        self.job = Some(Job::start(false, |phase| {
            cx.spawn(async move |this, cx| {
                let chunks = file.chunks();
                while let Ok(part) = chunks.recv().await {
                    let data = match part {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            let _ = this.update(cx, |this, cx| {
                                this.job = None;
                                feedback(error, true, cx);
                                cx.notify();
                            });
                            return;
                        }
                    };
                    let size = data.len() as u64;
                    phase.set(Phase::Writing);
                    if !writer.write(data).await {
                        return;
                    }
                    if !matches!(
                        this.update(cx, |this, cx| this.written(&phase, size, cx)),
                        Ok(true)
                    ) {
                        return;
                    }
                }
            })
        }));
        cx.notify();
    }
}
