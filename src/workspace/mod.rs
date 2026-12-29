use crate::{
    commands::{CommandLibrary, LibraryEvent},
    composer::{Composer, ComposerEvent},
    connection::{ConnectionPanel, DismissSidebar},
    monitor::MonitorView,
    preferences::Preferences,
    session::Session,
    ui::{Notice, controls::panel, theme::*, watch_notices},
};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, Render, Window, div, prelude::*, px,
    rgb, rgba,
};
use gpui_kit::component::{h_flex, v_flex};

mod header;

pub struct Workspace {
    focus: FocusHandle,
    session: Entity<Session>,
    connection: Entity<ConnectionPanel>,
    monitor: Entity<MonitorView>,
    library: Entity<CommandLibrary>,
    composer: Entity<Composer>,
    show_settings: bool,
}

impl EventEmitter<Notice> for Workspace {}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let settings = cx.global::<Preferences>().settings;
        let session = cx.new(|_| Session::new(settings));
        let connection = cx.new(|cx| ConnectionPanel::new(session.clone(), window, cx));
        let monitor = cx.new(|cx| MonitorView::new(&session, window, cx));
        let composer = cx.new(|cx| Composer::new(session.clone(), window, cx));
        let library = cx.new(CommandLibrary::new);

        watch_notices(&session, window, cx);
        watch_notices(&connection, window, cx);
        watch_notices(&monitor, window, cx);
        watch_notices(&composer, window, cx);
        watch_notices(&library, window, cx);
        watch_notices(&cx.entity(), window, cx);
        cx.observe(&session, |this, session, cx| {
            if session.read(cx).state.connected() {
                this.show_settings = false;
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&connection, |this, _, _: &DismissSidebar, cx| {
            this.show_settings = false;
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&library, window, Self::on_library).detach();
        cx.subscribe_in(&composer, window, Self::on_composer)
            .detach();
        Self {
            focus,
            session,
            connection,
            monitor,
            library,
            composer,
            show_settings: false,
        }
    }

    fn on_library(
        &mut self,
        _: &Entity<CommandLibrary>,
        event: &LibraryEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            LibraryEvent::Add => {
                let draft = self.composer.read(cx).command(cx);
                self.library
                    .update(cx, |lib, cx| lib.add(draft, window, cx));
            }
            LibraryEvent::Recall(command) => {
                self.composer
                    .update(cx, |s, cx| s.recall(command, window, cx));
                self.show_settings = false;
                cx.notify();
            }
            LibraryEvent::Send(cmd) => self
                .composer
                .update(cx, |s, cx| s.send_once(cmd.clone(), cx)),
            LibraryEvent::Sequence(commands) => self
                .composer
                .update(cx, |s, cx| s.sequence(commands.clone(), cx)),
        }
    }

    fn on_composer(
        &mut self,
        _: &Entity<Composer>,
        event: &ComposerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ComposerEvent::Sent(cmd) => self.library.update(cx, |lib, cx| lib.remember(cmd, cx)),
            ComposerEvent::Add(cmd) => self
                .library
                .update(cx, |lib, cx| lib.add(cmd.clone(), window, cx)),
            ComposerEvent::EndSequence => self.library.update(cx, |lib, cx| lib.end_sequence(cx)),
            ComposerEvent::SelectCommands => {
                self.show_settings = true;
                self.connection.update(cx, |s, cx| s.collapse(cx));
                cx.notify();
            }
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let hot = key.modifiers.control || key.modifiers.platform;
        match key.key.as_str() {
            "f" if hot => self.monitor.update(cx, |m, cx| m.search(true, window, cx)),
            "c" if hot && key.modifiers.shift => self.monitor.update(cx, |m, cx| m.copy_log(cx)),
            "enter" if hot => self.composer.update(cx, |s, cx| s.send(cx)),
            "escape" if self.show_settings => {
                self.show_settings = false;
                cx.notify();
            }
            "escape" if self.monitor.read(cx).searching => {
                self.monitor.update(cx, |m, cx| m.search(false, window, cx));
                self.focus.focus(window, cx);
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        panel(palette(cx))
            .w(px(SIDEBAR))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                v_flex()
                    .id("sidebar")
                    .size_full()
                    .overflow_y_scroll()
                    .child(self.connection.clone())
                    .child(self.library.clone()),
            )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Layout {
            slim, compact, gap, ..
        } = layout(window);
        let p = palette(cx);
        v_flex()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(p.bg))
            .text_color(rgb(p.fg))
            .font_family(SANS)
            .text_size(px(14.))
            .line_height(px(20.))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .child(self.header(compact, slim, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .w_full()
                    .gap(px(gap))
                    .p(px(gap))
                    .when(!compact, |s| s.child(self.sidebar(cx)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap(px(gap))
                            .child(self.monitor.clone())
                            .child(self.composer.clone()),
                    ),
            )
            .when(compact && self.show_settings, |s| {
                s.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(rgba(0x07102066))
                        .p(px(10.))
                        .child(
                            div()
                                .h_full()
                                .w(px(SIDEBAR))
                                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                    this.show_settings = false;
                                    cx.notify();
                                }))
                                .child(self.sidebar(cx)),
                        ),
                )
            })
    }
}
