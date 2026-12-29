use super::CommandLibrary;
use crate::ui::{controls::*, frame_editor::FrameEditor, icons::*, theme::*, watch_notices};
use gpui::{
    Context, Entity, Focusable, FontWeight, KeyDownEvent, Render, WeakEntity, Window, div,
    prelude::*, px, rgb,
};
use gpui_kit::component::{
    Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    dialog::DialogEntrance,
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use serial_core::Command;
use std::cell::Cell;

struct Editor {
    library: WeakEntity<CommandLibrary>,
    name: Entity<InputState>,
    frame: Entity<FrameEditor>,
    original: Option<usize>,
    position: usize,
    count: usize,
    error: Option<String>,
}

impl CommandLibrary {
    pub(super) fn edit(
        &self,
        index: Option<usize>,
        cmd: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = field_input("留空时显示指令内容", &cmd.name, window, cx);
        let focus = name.focus_handle(cx);
        let frame = cx.new(|cx| FrameEditor::new(cmd, true, window, cx));
        watch_notices(&frame, window, cx);
        let library = cx.weak_entity();
        let count = self.saved.len() + usize::from(index.is_none());
        let editor = cx.new(|_| Editor {
            library,
            name,
            frame,
            original: index,
            position: index.unwrap_or(0),
            count,
            error: None,
        });
        let initial = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if initial.replace(false) {
                focus.focus(window, cx);
            }
            dialog
                .title(if index.is_some() {
                    "编辑指令"
                } else {
                    "添加指令"
                })
                .centered()
                .width(px(516.))
                .overlay_closable(false)
                .entrance(DialogEntrance::Fade)
                .child(editor.clone())
        });
    }
}

impl Editor {
    fn submit(&mut self, remove: bool, window: &mut Window, cx: &mut Context<Self>) {
        let command = (!remove).then(|| {
            let mut cmd = self.frame.read(cx).command(cx);
            cmd.name = self.name.read(cx).value().trim().to_string();
            cmd
        });
        match self.library.update(cx, |lib, cx| {
            lib.replace(self.original, self.position, command, cx)
        }) {
            Ok(Err(e)) => {
                self.error = Some(e);
                cx.notify();
            }
            _ => window.close_dialog(cx),
        }
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        v_flex()
            .w_full()
            .gap(px(14.))
            .font_family(SANS)
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "enter"
                    && (e.keystroke.modifiers.control || e.keystroke.modifiers.platform)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.submit(false, window, cx);
                }
            }))
            .child(
                h_flex()
                    .gap(px(9.))
                    .child(div().min_w_0().flex_1().child(
                        Input::new(&self.name).aria_label("指令名称").prefix(icon(
                            IconName::Bookmark,
                            15.,
                            p.sub,
                        )),
                    ))
                    .child(
                        tool("up", IconName::ArrowUp, "上移", p.sub)
                            .disabled(self.position == 0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.position -= 1;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.sub))
                            .child(format!("{}/{}", self.position + 1, self.count)),
                    )
                    .child(
                        tool("down", IconName::ArrowDown, "下移", p.sub)
                            .disabled(self.position + 1 == self.count)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.position += 1;
                                cx.notify();
                            })),
                    ),
            )
            .child(self.frame.clone())
            .when_some(self.error.clone(), |s, error| {
                s.child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(0xdf5757))
                        .child(error),
                )
            })
            .child(
                h_flex()
                    .gap(px(9.))
                    .when(self.original.is_some(), |s| {
                        s.child(
                            Button::new("remove")
                                .small()
                                .danger()
                                .outline()
                                .label("移除")
                                .on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.submit(true, window, cx)
                                    }),
                                ),
                        )
                    })
                    .child(spacer())
                    .child(
                        Button::new("cancel")
                            .ghost()
                            .label("取消")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("save")
                            .primary()
                            .icon(IconName::Save)
                            .label("保存")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.submit(false, window, cx)),
                            ),
                    ),
            )
    }
}
