use crate::{
    platform::InputFile,
    session::Session,
    ui::{
        Notice,
        controls::field_input,
        frame_editor::{EditEvent, FrameEditor},
        watch_notices,
    },
};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Window, prelude::*};
use gpui_kit::component::input::{InputEvent, InputState};
use serial_core::Command;
use std::rc::Rc;

#[cfg(not(target_family = "wasm"))]
mod desktop;
mod transfer;
#[cfg(target_family = "wasm")]
mod view;

pub enum ComposerEvent {
    Sent(Command),
    Add(Command),
    #[cfg(target_family = "wasm")]
    SelectCommands,
    EndSequence,
}

enum Source {
    Draft,
    Sequence(Rc<[Command]>),
    File,
}

pub struct Composer {
    focus: FocusHandle,
    session: Entity<Session>,
    draft: Entity<FrameEditor>,
    source: Source,
    file: Option<InputFile>,
    #[cfg(not(target_family = "wasm"))]
    height: Option<f32>,
    #[cfg(not(target_family = "wasm"))]
    stacked: bool,
    interval: Entity<InputState>,
    count: Entity<InputState>,
    repeating: bool,
    collapsed: bool,
    job: Option<transfer::Job>,
    progress: u64,
    total: Option<u64>,
}
impl EventEmitter<ComposerEvent> for Composer {}
impl EventEmitter<Notice> for Composer {}

impl Composer {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let command = Command::default();
        #[cfg(not(target_family = "wasm"))]
        let command = if session.read(cx).demo.is_some() {
            Command {
                text: "AT+SENSOR?".into(),
                ending: serial_core::Ending::CrLf,
                ..command
            }
        } else {
            command
        };
        let draft = cx.new(|cx| FrameEditor::new(command, false, window, cx));
        watch_notices(&draft, window, cx);
        let interval = field_input("发送间隔", "1000", window, cx);
        let count = field_input("发送次数", "0", window, cx);
        let mut port = session.read(cx).name.clone();
        cx.observe(&session, move |this, session, cx| {
            let state = session.read(cx);
            if !state.state.connected() || state.name != port {
                this.stop();
                port.clone_from(&state.name);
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
            focus: cx.focus_handle(),
            session,
            draft,
            source: Source::Draft,
            file: None,
            #[cfg(not(target_family = "wasm"))]
            height: None,
            #[cfg(not(target_family = "wasm"))]
            stacked: false,
            interval,
            count,
            repeating: false,
            collapsed: false,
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

    pub fn sequence(&mut self, commands: Option<Rc<[Command]>>, cx: &mut Context<Self>) {
        self.stop();
        self.collapsed = false;
        self.source = commands.map_or(Source::Draft, Source::Sequence);
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if matches!(self.source, Source::Sequence(_)) {
            cx.emit(ComposerEvent::EndSequence);
        }
        self.stop();
        self.collapsed = false;
        self.source = Source::Draft;
        cx.notify();
    }

    fn stop(&mut self) {
        self.job = None;
        self.total = None;
        self.progress = 0;
    }

    pub fn toggle_collapsed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        if self.focus.contains_focused(window, cx)
            || (cfg!(not(target_family = "wasm")) && !self.collapsed)
        {
            if !self.collapsed && matches!(self.source, Source::Draft) {
                self.draft.focus_handle(cx).focus(window, cx);
            } else {
                self.focus.focus(window, cx);
            }
        }
        cx.notify();
    }
}
