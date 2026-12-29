use super::{Notice, controls::*, feedback, icons::*, theme::*};
use gpui::{
    App, ClipboardItem, Context, Div, Entity, EventEmitter, Focusable, FontWeight, Render, Window,
    div, prelude::*, px, rgb,
};
use gpui_kit::component::{
    Sizable, Theme,
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, Textarea, TextareaState},
    select::SelectEvent,
    v_flex,
};
use serial_core::{Checksum, Command, Ending, Format, hex_bytes};

pub enum EditEvent {
    Changed,
    File,
    Save,
}

pub struct FrameEditor {
    editor: Entity<TextareaState>,
    format: Format,
    checksum: Choice,
    ending: Choice,
    preview: Result<Vec<u8>, &'static str>,
    embedded: bool,
}

impl EventEmitter<EditEvent> for FrameEditor {}
impl EventEmitter<Notice> for FrameEditor {}

impl FrameEditor {
    pub fn new(
        command: Command,
        embedded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = text_input("输入要发送的内容", &command.text, window, cx);
        let ending = choice(
            Ending::ALL.map(Ending::label).to_vec(),
            command.ending as usize,
            window,
            cx,
        );
        let checksum = choice(
            Checksum::ALL.map(Checksum::label).to_vec(),
            command.checksum as usize,
            window,
            cx,
        );
        cx.subscribe(&editor, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.changed(cx);
            }
        })
        .detach();
        for state in [&ending, &checksum] {
            cx.subscribe(state, |this, _, _: &SelectEvent<Vec<&'static str>>, cx| {
                this.changed(cx)
            })
            .detach();
        }
        Self {
            editor,
            format: command.format,
            ending,
            checksum,
            preview: command.bytes(),
            embedded,
        }
    }

    pub fn command(&self, cx: &App) -> Command {
        let row = |state: &Choice| {
            state
                .read(cx)
                .selected_index(cx)
                .expect("frame option selected")
                .row
        };
        Command {
            text: self.editor.read(cx).value().to_string(),
            format: self.format,
            ending: Ending::ALL[row(&self.ending)],
            checksum: Checksum::ALL[row(&self.checksum)],
            name: String::new(),
        }
    }

    pub fn recall(&mut self, command: &Command, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |s, cx| {
            s.set_value(command.text.clone(), window, cx);
            s.focus(window, cx);
        });
        self.ending.update(cx, |s, cx| {
            s.set_selected_value(&command.ending.label(), window, cx)
        });
        self.checksum.update(cx, |s, cx| {
            s.set_selected_value(&command.checksum.label(), window, cx)
        });
        self.set_format(command.format, window, cx);
    }

    fn set_format(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        self.format = format;
        self.editor.update(cx, |input, cx| {
            input.set_placeholder(
                if format == Format::Hex {
                    "AA 55 01 00 FE"
                } else {
                    "输入要发送的内容"
                },
                window,
                cx,
            )
        });
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.preview = self.command(cx).bytes();
        cx.emit(EditEvent::Changed);
        cx.notify();
    }

    fn options(&self, cx: &App) -> Div {
        let crc =
            self.checksum.read(cx).selected_value().copied() == Some(Checksum::Modbus.label());
        h_flex()
            .gap(px(8.))
            .flex_shrink_0()
            .child(
                div().w(px(if crc { 149. } else { 101. })).child(
                    select(&self.checksum, "校验", true)
                        .menu_width(px(176.))
                        .small(),
                ),
            )
            .child(
                div().w(px(108.)).child(
                    select(&self.ending, "结束符", true)
                        .menu_width(px(128.))
                        .small(),
                ),
            )
    }

    fn draft_view(&self, small: bool, window: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let focused = self.editor.focus_handle(cx).is_focused(window);
        let empty = self.editor.read(cx).value().is_empty();
        let (preview, len, valid) = match &self.preview {
            Ok(bytes) => {
                let mut value = hex_bytes(&bytes[..bytes.len().min(80)]);
                if bytes.len() > 80 {
                    value.push_str(" …");
                }
                (value, bytes.len(), true)
            }
            Err(_) if empty => ("".to_string(), 0, true),
            Err(e) => (e.to_string(), 0, false),
        };
        v_flex()
            .w_full()
            .overflow_hidden()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(if !valid {
                0xcd6565
            } else if focused {
                p.active
            } else {
                p.input
            }))
            .child(
                div()
                    .w_full()
                    .h(px(if small { 58. } else { 78. }))
                    .px(px(3.))
                    .py(px(2.))
                    .overflow_hidden()
                    .font_family(MONO)
                    .line_height(px(19.))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        focus_input(self.editor.focus_handle(cx)),
                    )
                    .child(
                        Textarea::new(&self.editor)
                            .appearance(false)
                            .bordered(false)
                            .aria_label("发送内容"),
                    ),
            )
            .child(
                h_flex()
                    .h(px(27.))
                    .px(px(10.))
                    .gap(px(9.))
                    .bg(rgb(p.soft))
                    .text_size(px(12.))
                    .text_color(rgb(p.sub))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("HEX"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(valid, |s| s.font_family(MONO))
                            .when(!valid, |s| {
                                s.text_color(rgb(if Theme::global(cx).is_dark() {
                                    0xff9696
                                } else {
                                    0xab3232
                                }))
                            })
                            .child(preview),
                    )
                    .when(valid, |s| {
                        s.child(div().font_family(MONO).child(format!("{len} B")))
                    })
                    .when(len > 0, |s| {
                        s.child(
                            tool("copy-frame", COPY, "复制完整发送字节", p.sub)
                                .size(px(23.))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Ok(data) = &this.preview {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            hex_bytes(data),
                                        ));
                                        feedback("已复制发送字节", false, cx);
                                    }
                                })),
                        )
                    }),
            )
    }
}

impl Render for FrameEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = layout(window);
        let width = if self.embedded {
            layout.main_width.min(450.)
        } else {
            layout.main_width
        };
        let p = palette(cx);
        let slim = width < 540. && !self.embedded
            || (self.embedded && window.viewport_size().width < px(540.));
        v_flex()
            .gap(px(if layout.small { 8. } else { 10. }))
            .w_full()
            .child(
                h_flex()
                    .h(px(32.))
                    .gap(px(10.))
                    .flex_shrink_0()
                    .when(!self.embedded && width >= 680., |s| {
                        s.child(heading(SEND, "发送数据", p))
                    })
                    .child(format_switch(self.format, false, cx, Self::set_format))
                    .child(spacer())
                    .when(!self.embedded, |s| {
                        s.child(
                            Button::new("file")
                                .ghost()
                                .small()
                                .icon(FILE)
                                .label("文件")
                                .tooltip("发送原始文件")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(EditEvent::File))),
                        )
                    })
                    .when(!slim, |s| s.child(self.options(cx))),
            )
            .when(slim, |s| {
                s.child(h_flex().justify_between().child(self.options(cx)).when(
                    !self.embedded,
                    |s| {
                        s.child(
                            tool("save-compact", PLUS, "添加到指令库", p.sub)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(EditEvent::Save))),
                        )
                    },
                ))
            })
            .child(self.draft_view(layout.small, window, cx))
    }
}
