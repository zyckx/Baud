use crate::{
    platform::{self, InputFile},
    session::Session,
    ui::{
        Notice,
        controls::field_input,
        feedback,
        frame_editor::{EditEvent, FrameEditor},
        watch_notices,
    },
};
use gpui::{Context, Entity, EventEmitter, Task, Window, prelude::*};
use gpui_kit::component::input::{InputEvent, InputState};
use serial_core::{Command, SendPlan};
use serial_io::Writer;

mod view;

pub enum ComposerEvent {
    Sent(Command),
    Add(Command),
    SelectCommands,
    EndSequence,
}

enum Source {
    Draft,
    Sequence(Vec<Command>),
    File(InputFile),
}

pub struct Composer {
    session: Entity<Session>,
    draft: Entity<FrameEditor>,
    source: Source,
    interval: Entity<InputState>,
    count: Entity<InputState>,
    repeating: bool,
    job: Option<Task<()>>,
    progress: u64,
    total: Option<u64>,
}
impl EventEmitter<ComposerEvent> for Composer {}
impl EventEmitter<Notice> for Composer {}

impl Composer {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let draft = cx.new(|cx| FrameEditor::new(Command::default(), false, window, cx));
        watch_notices(&draft, window, cx);
        let interval = field_input("发送间隔", "1000", window, cx);
        let count = field_input("发送次数", "0", window, cx);
        cx.observe(&session, |this, session, cx| {
            if !session.read(cx).state.connected() {
                this.stop();
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&draft, |this, _, event: &EditEvent, cx| match event {
            EditEvent::Changed => {
                if matches!(this.source, Source::Draft) {
                    this.stop();
                    cx.notify();
                }
            }
            EditEvent::File => this.select_file(cx),
            EditEvent::Save => cx.emit(ComposerEvent::Add(this.command(cx))),
        })
        .detach();
        for state in [&interval, &count] {
            cx.subscribe(state, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.stop();
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            session,
            draft,
            source: Source::Draft,
            interval,
            count,
            repeating: false,
            job: None,
            progress: 0,
            total: None,
        }
    }

    pub fn command(&self, cx: &gpui::App) -> Command {
        self.draft.read(cx).command(cx)
    }

    pub fn recall(&mut self, cmd: &Command, window: &mut Window, cx: &mut Context<Self>) {
        self.back(cx);
        self.draft
            .update(cx, |draft, cx| draft.recall(cmd, window, cx));
    }

    pub fn sequence(&mut self, commands: Option<Vec<Command>>, cx: &mut Context<Self>) {
        self.stop();
        self.source = commands.map_or(Source::Draft, Source::Sequence);
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if matches!(self.source, Source::Sequence(_)) {
            cx.emit(ComposerEvent::EndSequence);
        }
        self.stop();
        self.source = Source::Draft;
        cx.notify();
    }

    fn stop(&mut self) {
        self.job = None;
        self.total = None;
        self.progress = 0;
    }

    pub fn send_once(&mut self, command: Command, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return feedback("请先停止当前发送", false, cx);
        }
        let Some(writer) = self.session.read(cx).writer() else {
            return feedback("请先连接串口或启动回环", true, cx);
        };
        let receipt = command.bytes().and_then(|bytes| writer.try_write(bytes));
        match receipt {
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

    pub fn send(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() {
            self.job = None;
            let message = if matches!(self.source, Source::File(_)) {
                format!("文件已停止 · 已发送 {} B", self.progress)
            } else {
                format!("已停止 · 已发送 {} 条", self.progress)
            };
            feedback(message, false, cx);
            cx.notify();
            return;
        }
        let Some(writer) = self.session.read(cx).writer() else {
            return feedback("请先连接串口或启动回环", true, cx);
        };
        let commands = match &self.source {
            Source::File(file) => return self.send_file(file.clone(), writer, cx),
            Source::Sequence(commands) => commands.clone(),
            Source::Draft => vec![self.command(cx)],
        };
        let count = self.count.read(cx).value();
        let plan = match SendPlan::new(
            commands,
            &self.interval.read(cx).value(),
            self.repeating.then_some(&count),
        ) {
            Ok(plan) => plan,
            Err(e) => return feedback(e, true, cx),
        };
        if plan.total == Some(1) {
            return self.send_once(plan.frame(0).0.clone(), cx);
        }
        self.total = plan.total;
        self.progress = 0;
        self.job = Some(cx.spawn(async move |this, cx| {
            let clock = cx.background_executor().clone();
            let mut next = clock.now();
            for index in 0.. {
                let (command, bytes) = plan.frame(index);
                if !writer.write(bytes.to_vec()).await {
                    break;
                }
                let completed = plan.total == Some(index + 1);
                if this
                    .update(cx, |this, cx| {
                        if index < plan.one_round() {
                            cx.emit(ComposerEvent::Sent(command.clone()));
                        }
                        this.progress = index + 1;
                        if completed {
                            this.job = None;
                            feedback(format!("已发送 {} 条", this.progress), false, cx);
                        }
                        cx.notify();
                    })
                    .is_err()
                    || completed
                {
                    break;
                }
                next += plan.period;
                let now = clock.now();
                if next <= now {
                    next = now + plan.period;
                }
                clock.timer(next.saturating_duration_since(now)).await;
            }
        }));
        cx.notify();
    }

    fn select_file(&mut self, cx: &mut Context<Self>) {
        let picker = platform::pick_file(cx);
        cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Some(file)) => {
                    this.stop();
                    this.source = Source::File(file);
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
        self.job = Some(cx.spawn(async move |this, cx| {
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
                if !writer.write(data).await {
                    return;
                }
                if this
                    .update(cx, |this, cx| {
                        this.progress += size;
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.job = None;
                feedback(format!("文件已发送 · {} B", this.progress), false, cx);
                cx.notify();
            });
        }));
        cx.notify();
    }
}
