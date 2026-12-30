use crate::{
    preferences,
    ui::{Notice, feedback},
};
use catalog::{Catalog, Tab};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Window};
use gpui_kit::component::input::{InputEvent, InputState};
use serial_core::Command;
use std::rc::Rc;
mod catalog;

#[cfg(not(target_family = "wasm"))]
mod desktop;
mod editor;
#[cfg(target_family = "wasm")]
mod view;

pub enum LibraryEvent {
    #[cfg(target_family = "wasm")]
    Add,
    Recall(Command),
    Send(Command),
    Sequence(Option<Rc<[Command]>>),
}

pub struct CommandLibrary {
    catalog: Catalog,
    focus: FocusHandle,
    filter: Option<Entity<InputState>>,
    #[cfg(not(target_family = "wasm"))]
    composer: Option<Entity<crate::composer::Composer>>,
    #[cfg(not(target_family = "wasm"))]
    hovered: Option<usize>,
}

impl EventEmitter<LibraryEvent> for CommandLibrary {}
impl EventEmitter<Notice> for CommandLibrary {}

impl CommandLibrary {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let saved = match preferences::load("commands") {
            Ok(Some(commands)) => commands,
            Ok(None) => Vec::new(),
            Err(e) => {
                feedback(format!("无法读取指令库 · {e}"), true, cx);
                Vec::new()
            }
        };
        Self {
            focus: cx.focus_handle(),
            catalog: Catalog {
                saved: Rc::new(saved),
                ..Default::default()
            },
            filter: None,
            #[cfg(not(target_family = "wasm"))]
            composer: None,
            #[cfg(not(target_family = "wasm"))]
            hovered: None,
        }
    }

    pub fn remember(&mut self, cmd: &Command, cx: &mut Context<Self>) {
        self.catalog.remember(cmd);
        if matches!(self.catalog.tab, Tab::History) {
            cx.notify();
        }
    }

    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter.take().is_none() {
            let field = crate::ui::controls::field_input("搜索名称或内容", "", window, cx);
            cx.subscribe(&field, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
            field.update(cx, |s, cx| s.focus(window, cx));
            self.filter = Some(field);
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn pick(&mut self, i: usize, items: &catalog::Rows, cx: &mut Context<Self>) {
        if let Tab::Sequence(indices) = &mut self.catalog.tab {
            if !indices.insert(i) {
                indices.remove(&i);
            }
            self.publish_selection(cx);
        } else {
            cx.emit(LibraryEvent::Recall(items[i].clone()));
        }
    }

    pub fn add(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(None, cmd, window, cx);
    }

    pub fn end_sequence(&mut self, cx: &mut Context<Self>) {
        self.catalog.tab = Tab::Saved;
        cx.notify();
    }

    fn publish_selection(&self, cx: &mut Context<Self>) {
        if cfg!(target_family = "wasm") {
            cx.emit(LibraryEvent::Sequence(self.catalog.selection()));
        }
        cx.notify();
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            self.hovered = None;
            if matches!(self.catalog.tab, Tab::History) != matches!(tab, Tab::History) {
                self.filter = None;
            }
            if let Some(composer) = &self.composer
                && composer.read(cx).batch_running()
            {
                composer.update(cx, |composer, cx| composer.stop_all(cx));
            }
        }
        let sequence =
            matches!(self.catalog.tab, Tab::Sequence(_)) || matches!(tab, Tab::Sequence(_));
        self.catalog.tab = tab;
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
        let commands = self.catalog.edited(old, position, updated)?;
        preferences::save("commands", &commands)?;
        self.catalog.saved = Rc::new(commands);
        self.filter = None;
        self.select_tab(Tab::Saved, cx);
        Ok(())
    }
}
