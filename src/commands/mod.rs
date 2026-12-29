use crate::{
    preferences,
    ui::{Notice, feedback},
};
use gpui::{Context, EventEmitter, Window};
use serial_core::{Command, Ending, Format};
use std::collections::BTreeSet;

mod editor;
mod view;

pub enum LibraryEvent {
    Add,
    Recall(Command),
    Send(Command),
    Sequence(Option<Vec<Command>>),
}

enum Tab {
    Saved,
    History,
    Sequence(BTreeSet<usize>),
}

pub struct CommandLibrary {
    saved: Vec<Command>,
    history: Vec<Command>,
    tab: Tab,
}

impl EventEmitter<LibraryEvent> for CommandLibrary {}
impl EventEmitter<Notice> for CommandLibrary {}

fn default_commands() -> Vec<Command> {
    vec![
        Command {
            text: "AT".into(),
            ending: Ending::CrLf,
            ..Command::default()
        },
        Command {
            text: "AT+GMR".into(),
            ending: Ending::CrLf,
            ..Command::default()
        },
        Command {
            text: "AA 55 01 00 FE".into(),
            format: Format::Hex,
            ..Command::default()
        },
    ]
}

impl CommandLibrary {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let saved = match preferences::load("commands") {
            Ok(commands) => commands.unwrap_or_else(default_commands),
            Err(e) => {
                feedback(format!("无法读取指令库 · {e}"), true, cx);
                Vec::new()
            }
        };
        Self {
            saved,
            history: Vec::new(),
            tab: Tab::Saved,
        }
    }

    pub fn remember(&mut self, cmd: &Command, cx: &mut Context<Self>) {
        let mut command = cmd.clone();
        command.name.clear();
        self.history.retain(|old| old != &command);
        self.history.insert(0, command);
        self.history.truncate(50);
        if matches!(self.tab, Tab::History) {
            cx.notify();
        }
    }

    pub fn add(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(None, cmd, window, cx);
    }

    pub fn end_sequence(&mut self, cx: &mut Context<Self>) {
        self.tab = Tab::Saved;
        cx.notify();
    }

    fn publish_selection(&self, cx: &mut Context<Self>) {
        let selection = match &self.tab {
            Tab::Sequence(indices) => {
                Some(indices.iter().map(|&i| self.saved[i].clone()).collect())
            }
            _ => None,
        };
        cx.emit(LibraryEvent::Sequence(selection));
        cx.notify();
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        let sequence = matches!(self.tab, Tab::Sequence(_)) || matches!(tab, Tab::Sequence(_));
        self.tab = tab;
        if sequence {
            self.publish_selection(cx);
        } else {
            cx.notify();
        }
    }

    fn replace(
        &mut self,
        old: Option<usize>,
        position: usize,
        updated: Option<Command>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut commands = self.saved.clone();
        if let Some(index) = old {
            commands.remove(index);
        }
        if let Some(cmd) = updated {
            cmd.bytes()?;
            if commands.contains(&cmd) {
                return Err("指令已在列表中".into());
            }
            commands.insert(position, cmd);
        }
        preferences::save("commands", &commands)?;
        self.saved = commands;
        self.select_tab(Tab::Saved, cx);
        Ok(())
    }
}
