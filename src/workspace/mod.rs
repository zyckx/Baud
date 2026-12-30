#[cfg(target_family = "wasm")]
use crate::ui::{controls::panel, layout::*, shortcuts::*, theme::*};
use crate::{
    commands::{CommandLibrary, LibraryEvent},
    composer::{Composer, ComposerEvent},
    connection::ConnectionPanel,
    monitor::MonitorView,
    preferences::Preferences,
    session::Session,
    ui::watch_notices,
};
use gpui::{Context, Entity, FocusHandle, Window, prelude::*};
#[cfg(target_family = "wasm")]
use gpui::{Render, px, rgb};
use gpui_kit::component::WindowExt;
#[cfg(target_family = "wasm")]
use gpui_kit::component::{Placement, h_flex, v_flex};

#[cfg(not(target_family = "wasm"))]
mod bar;
#[cfg(not(target_family = "wasm"))]
mod desktop;
#[cfg(target_family = "wasm")]
mod header;
#[cfg(not(target_family = "wasm"))]
mod status;
#[cfg(not(target_family = "wasm"))]
mod updates;

pub struct Workspace {
    #[cfg(not(target_family = "wasm"))]
    desktop: desktop::Desktop,
    focus: FocusHandle,
    session: Entity<Session>,
    connection: Entity<ConnectionPanel>,
    monitor: Entity<MonitorView>,
    library: Entity<CommandLibrary>,
    composer: Entity<Composer>,
}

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
        #[cfg(not(target_family = "wasm"))]
        let desktop = {
            library.update(cx, |lib, cx| lib.bind_composer(&composer, cx));
            let desktop = desktop::Desktop::new(&session, &monitor, &connection, window, cx);
            session.update(cx, |s, cx| s.connect_demo(cx));
            desktop
        };

        watch_notices(&session, window, cx);
        watch_notices(&connection, window, cx);
        watch_notices(&monitor, window, cx);
        watch_notices(&composer, window, cx);
        watch_notices(&library, window, cx);
        #[cfg(target_family = "wasm")]
        cx.observe_in(&session, window, |_, session, window, cx| {
            if session.read(cx).state.connected() && window.has_active_sheet(cx) {
                window.close_sheet(cx);
            }
            cx.notify();
        })
        .detach();
        #[cfg(target_family = "wasm")]
        cx.observe_window_bounds(window, |_, window, cx| {
            if !layout(window).compact && window.has_active_sheet(cx) {
                window.close_sheet(cx);
            }
        })
        .detach();
        cx.subscribe_in(&library, window, Self::on_library).detach();
        cx.subscribe_in(&composer, window, Self::on_composer)
            .detach();
        Self {
            #[cfg(not(target_family = "wasm"))]
            desktop,
            focus,
            session,
            connection,
            monitor,
            library,
            composer,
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
            #[cfg(target_family = "wasm")]
            LibraryEvent::Add => {
                let draft = self.composer.read(cx).command(cx);
                self.library
                    .update(cx, |lib, cx| lib.add(draft, window, cx));
            }
            LibraryEvent::Recall(command) => {
                #[cfg(not(target_family = "wasm"))]
                {
                    self.desktop.wide = false;
                    cx.notify();
                }
                if window.has_active_sheet(cx) {
                    window.close_sheet(cx);
                }
                self.composer
                    .update(cx, |s, cx| s.recall(command, window, cx));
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
            #[cfg(target_family = "wasm")]
            ComposerEvent::SelectCommands => {
                self.connection.update(cx, |s, cx| s.collapse(cx));
                self.open_sidebar(window, cx);
            }
        }
    }

    #[cfg(target_family = "wasm")]
    fn open_sidebar(&self, window: &mut Window, cx: &mut Context<Self>) {
        let connection = self.connection.clone();
        let library = self.library.clone();
        window.open_sheet_at(Placement::Left, cx, move |sheet, _, cx| {
            sheet
                .size(px(SIDEBAR + 10.))
                .p_0()
                .resizable(false)
                .title(
                    h_flex()
                        .gap(px(6.))
                        .child(Self::theme_button(cx).w(px(110.)).label("切换主题"))
                        .child(Self::repo_button(cx)),
                )
                .child(connection.clone())
                .child(library.clone())
        });
    }

    #[cfg(target_family = "wasm")]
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

#[cfg(target_family = "wasm")]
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
            .key_context("SerialWorkspace")
            .on_action(cx.listener(|this, _: &FindLog, window, cx| {
                this.monitor.update(cx, |m, cx| m.search(true, window, cx));
            }))
            .on_action(cx.listener(|this, _: &CopyVisible, _, cx| {
                this.monitor.update(cx, |m, cx| m.copy_log(cx));
            }))
            .on_action(cx.listener(|this, _: &ToggleComposer, window, cx| {
                this.composer
                    .update(cx, |s, cx| s.toggle_collapsed(window, cx));
            }))
            .on_action(cx.listener(|this, _: &SendOrStop, window, cx| {
                this.composer.update(cx, |s, cx| s.send(window, cx));
            }))
            .on_action(cx.listener(|this, _: &CloseLogFilter, window, cx| {
                if this.monitor.read(cx).searching() {
                    this.monitor.update(cx, |m, cx| m.search(false, window, cx));
                } else {
                    cx.propagate();
                }
            }))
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
    }
}
