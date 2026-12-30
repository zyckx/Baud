use super::CommandLibrary;
use crate::ui::shortcuts::SavePreset;
use crate::ui::{controls::*, frame_editor::FrameEditor, icons::*, theme::*, watch_notices};
use gpui::{
    Context, Entity, Focusable, FontWeight, Render, WeakEntity, Window, div, prelude::*, px, rgb,
};
use gpui_kit::component::{
    Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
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
        let name = field_input(
            if cfg!(target_family = "wasm") {
                "留空时显示指令内容"
            } else {
                "例如，读取温度"
            },
            &cmd.name,
            window,
            cx,
        );
        let focus = name.focus_handle(cx);
        let frame = cx.new(|cx| FrameEditor::new(cmd, true, window, cx));
        watch_notices(&frame, window, cx);
        let library = cx.weak_entity();
        let count = self.catalog.saved.len() + usize::from(index.is_none());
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
            #[cfg(not(target_family = "wasm"))]
            let entrance = crate::ui::motion::dialog(cx);
            #[cfg(target_family = "wasm")]
            let entrance = gpui_kit::component::dialog::DialogEntrance::Fade;
            dialog
                .title(match (cfg!(target_family = "wasm"), index.is_some()) {
                    (false, true) => "编辑快捷指令",
                    (false, false) => "新建快捷指令",
                    (true, true) => "编辑指令",
                    (true, false) => "添加指令",
                })
                .centered()
                .width(px(if cfg!(target_family = "wasm") {
                    516.
                } else {
                    445.
                }))
                .overlay_closable(cfg!(not(target_family = "wasm")))
                .entrance(entrance)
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
        if cfg!(not(target_family = "wasm")) && command.as_ref().is_some_and(|c| c.text.is_empty())
        {
            self.error = Some("输入指令内容".into());
            cx.notify();
            return;
        }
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
            .key_context("PresetEditor")
            .on_action(
                cx.listener(|this, _: &SavePreset, window, cx| this.submit(false, window, cx)),
            )
            .when(cfg!(not(target_family = "wasm")), |s| {
                s.child(
                    div()
                        .text_color(rgb(p.sub))
                        .text_size(px(13.))
                        .child("指令名称"),
                )
            })
            .child(
                h_flex()
                    .gap(px(9.))
                    .child(
                        div().min_w_0().flex_1().child(
                            Input::new(&self.name)
                                .aria_label("指令名称")
                                .when(cfg!(target_family = "wasm"), |s| {
                                    s.prefix(icon(IconName::Bookmark, 15., p.sub))
                                }),
                        ),
                    )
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
                        .text_color(rgb(p.error))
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
                                .label(if cfg!(target_family = "wasm") {
                                    "移除"
                                } else {
                                    "删除"
                                })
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
                            .when(cfg!(target_family = "wasm"), |s| s.icon(IconName::Save))
                            .label("保存")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.submit(false, window, cx)),
                            ),
                    ),
            )
    }
}
