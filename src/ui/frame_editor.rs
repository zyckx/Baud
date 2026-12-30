use super::{Notice, choice::Choice, controls::*, feedback, icons::*, layout::layout, theme::*};
use gpui::{
    App, ClipboardItem, Context, Div, Entity, EventEmitter, Focusable, FontWeight, Render, Window,
    div, prelude::*, px, rgb,
};
use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, Textarea, TextareaState},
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
    #[cfg(not(target_family = "wasm"))]
    encoding: Choice<Format>,
    #[cfg(not(target_family = "wasm"))]
    mode: Option<Choice<bool>>,
    checksum: Choice<Checksum>,
    ending: Choice<Ending>,
    preview: Result<Vec<u8>, &'static str>,
    embedded: bool,
}

impl EventEmitter<EditEvent> for FrameEditor {}
impl EventEmitter<Notice> for FrameEditor {}

impl Focusable for FrameEditor {
    fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl FrameEditor {
    pub fn new(
        command: Command,
        embedded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = text_input("输入要发送的内容", &command.text, window, cx);
        #[cfg(not(target_family = "wasm"))]
        let encoding = Choice::new(
            "发送编码",
            [(Format::Utf8, "UTF-8"), (Format::Gbk, "GBK")],
            if command.format == Format::Gbk {
                Format::Gbk
            } else {
                Format::Utf8
            },
            window,
            cx,
        );
        #[cfg(not(target_family = "wasm"))]
        let mode = embedded.then(|| {
            Choice::new(
                "数据格式",
                [(false, "文本"), (true, "HEX")],
                command.format == Format::Hex,
                window,
                cx,
            )
        });
        #[cfg(not(target_family = "wasm"))]
        {
            encoding.on_change(cx, Self::format_changed);
            if let Some(mode) = &mode {
                mode.on_change(cx, Self::format_changed);
            }
        }
        let ending = Choice::new(
            "结束符",
            Ending::ALL.map(|e| (e, e.label())),
            command.ending,
            window,
            cx,
        );
        let checksum = Choice::new(
            "校验",
            Checksum::ALL.map(|c| (c, c.label())),
            command.checksum,
            window,
            cx,
        );
        cx.subscribe(&editor, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.changed(cx);
            }
        })
        .detach();
        ending.on_change(cx, Self::changed);
        checksum.on_change(cx, Self::changed);
        Self {
            editor,
            format: command.format,
            #[cfg(not(target_family = "wasm"))]
            encoding,
            #[cfg(not(target_family = "wasm"))]
            mode,
            ending,
            checksum,
            preview: Self::preview(&command),
            embedded,
        }
    }

    pub fn command(&self, cx: &App) -> Command {
        Command {
            text: self.editor.read(cx).value().to_string(),
            format: self.format,
            ending: self.ending.value(cx),
            checksum: self.checksum.value(cx),
            name: String::new(),
        }
    }

    pub fn recall(&mut self, command: &Command, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |s, cx| {
            s.set_value(command.text.clone(), window, cx);
            s.focus(window, cx);
        });
        self.ending.set(command.ending, window, cx);
        self.checksum.set(command.checksum, window, cx);
        #[cfg(not(target_family = "wasm"))]
        if command.format != Format::Hex {
            self.encoding.set(command.format, window, cx);
        }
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

    fn preview(command: &Command) -> Result<Vec<u8>, &'static str> {
        if cfg!(not(target_family = "wasm")) && command.text.is_empty() {
            return Ok(Vec::new());
        }
        command.bytes()
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let preview = Self::preview(&self.command(cx));
        if preview != self.preview || cfg!(not(target_family = "wasm")) {
            self.preview = preview;
            cx.emit(EditEvent::Changed);
        }
        cx.notify();
    }

    fn options(&self, cx: &App) -> Div {
        let crc = self.checksum.value(cx) == Checksum::Modbus;
        h_flex()
            .gap(px(8.))
            .flex_shrink_0()
            .child(
                div()
                    .w(px(if crc { 149. } else { 101. }))
                    .child(self.checksum.select().menu_width(px(176.)).small()),
            )
            .child(
                div()
                    .w(px(108.))
                    .child(self.ending.select().menu_width(px(128.)).small()),
            )
    }

    fn draft_view(&self, small: bool, window: &Window, cx: &Context<Self>) -> Div {
        let desktop = cfg!(not(target_family = "wasm")) && !self.embedded;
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
            .rounded(px(CONTROL_RADIUS))
            .border_1()
            .when(desktop, |s| {
                s.flex_1()
                    .min_h_0()
                    .bg(rgb(if focused { p.surface } else { p.soft }))
            })
            .border_color(rgb(if !valid {
                p.error
            } else if focused {
                p.active
            } else if desktop {
                p.line
            } else {
                p.input
            }))
            .child(
                div()
                    .w_full()
                    .when(!desktop, |s| {
                        s.h(px(if small { 58. } else { 78. })).px(px(3.)).py(px(2.))
                    })
                    .when(desktop, |s| {
                        s.flex()
                            .flex_row()
                            .flex_1()
                            .min_h_0()
                            .items_start()
                            .px(px(9.))
                            .pt(px(6.))
                            .gap(px(4.))
                            .child(div().pt(px(4.)).child(icon(
                                IconName::ChevronRight,
                                17.,
                                p.active,
                            )))
                    })
                    .overflow_hidden()
                    .font_family(MONO)
                    .line_height(px(19.))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        focus_input(self.editor.focus_handle(cx)),
                    )
                    .child(
                        Textarea::new(&self.editor)
                            .when(desktop, |s| {
                                s.flex_1()
                                    .min_w_0()
                                    .h(gpui::relative(1.))
                                    .text_size(px(15.))
                                    .line_height(px(22.))
                                    .p_0()
                            })
                            .appearance(false)
                            .bordered(false)
                            .aria_label("发送内容"),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .h(px(if desktop { 31. } else { 27. }))
                    .px(px(10.))
                    .gap(px(9.))
                    .when(!desktop, |s| s.bg(rgb(p.soft)))
                    .when(desktop, |s| s.pb(px(4.)).pl(px(13.)).font_family(MONO))
                    .text_size(px(12.))
                    .text_color(rgb(p.sub))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(desktop, |s| s.text_size(px(11.)))
                            .child("HEX"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(valid, |s| s.font_family(MONO))
                            .when(!valid, |s| s.text_color(rgb(p.error)))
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

#[cfg(not(target_family = "wasm"))]
impl FrameEditor {
    pub(crate) fn is_hex(&self) -> bool {
        self.format == Format::Hex
    }

    pub(crate) fn ready(&self) -> bool {
        self.preview.as_ref().is_ok_and(|data| !data.is_empty())
    }

    fn format_changed(&mut self, cx: &mut Context<Self>) {
        let hex = self
            .mode
            .as_ref()
            .map_or(self.is_hex(), |mode| mode.value(cx));
        self.format = if hex {
            Format::Hex
        } else {
            self.encoding.value(cx)
        };
        self.changed(cx);
    }

    pub(crate) fn switch_mode(&mut self, hex: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_hex() == hex {
            self.editor.focus_handle(cx).focus(window, cx);
            return;
        }
        let mut cmd = self.command(cx);
        let target = if hex {
            Format::Hex
        } else {
            self.encoding.value(cx)
        };
        match cmd.converted_text(target) {
            Ok(text) => {
                cmd.text = text;
                cmd.format = target;
                self.recall(&cmd, window, cx);
            }
            Err(message) => feedback(message, true, cx),
        }
    }

    pub(crate) fn packet_options(&self, compact: bool, cx: &App) -> Div {
        let crc = self.checksum.value(cx) == Checksum::Modbus;
        let no_ending = self.ending.value(cx) == Ending::None;
        let width = |normal: f32| px(if compact { normal - 6. } else { normal });
        h_flex()
            .gap(px(if compact { 5. } else { 8. }))
            .flex_shrink_0()
            .when(!self.is_hex(), |s| {
                s.child(
                    div().w(width(80.)).child(
                        self.encoding
                            .select()
                            .menu_width(px(110.))
                            .small()
                            .px(px(8.))
                            .font_weight(FontWeight::NORMAL)
                            .text_size(px(13.))
                            .h(px(32.)),
                    ),
                )
            })
            .child(
                div().w(width(if crc { 140. } else { 84. })).child(
                    self.checksum
                        .select()
                        .menu_width(px(170.))
                        .small()
                        .px(px(8.))
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(13.))
                        .h(px(32.)),
                ),
            )
            .child(
                div().w(width(if no_ending { 98. } else { 75. })).child(
                    self.ending
                        .select()
                        .menu_width(px(122.))
                        .small()
                        .px(px(8.))
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(13.))
                        .h(px(32.)),
                ),
            )
    }
}

impl Render for FrameEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(not(target_family = "wasm"))]
        if let Some(mode) = &self.mode {
            let p = palette(cx);
            return v_flex()
                .gap(px(12.))
                .w_full()
                .child(
                    v_flex()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .text_color(rgb(p.sub))
                        .child("指令内容")
                        .child(
                            Textarea::new(&self.editor)
                                .h(px(86.))
                                .aria_label("指令内容"),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(14.))
                        .child(mode.field(true, p))
                        .child(self.encoding.field(self.format != Format::Hex, p)),
                )
                .child(
                    h_flex()
                        .gap(px(14.))
                        .child(self.checksum.field(true, p))
                        .child(self.ending.field(true, p)),
                );
        } else if !self.embedded {
            return self.draft_view(false, window, cx);
        }
        let layout = layout(window);
        let width = layout.main_width;
        let p = palette(cx);
        let slim = if self.embedded {
            layout.slim
        } else {
            layout.stacked
        };
        v_flex()
            .gap(px(if layout.small { 8. } else { 10. }))
            .w_full()
            .child(
                h_flex()
                    .h(px(32.))
                    .gap(px(10.))
                    .flex_shrink_0()
                    .when(!self.embedded && width >= 735., |s| {
                        s.child(heading(SEND, "发送数据", p))
                    })
                    .child(format_switch(self.format, false, cx, Self::set_format))
                    .child(spacer())
                    .when(!self.embedded, |s| {
                        s.child(
                            tool("save-command", IconName::Bookmark, "保存到指令库", p.sub)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(EditEvent::Save))),
                        )
                        .child(
                            Button::new("file")
                                .ghost()
                                .small()
                                .icon(FILE)
                                .accessibility_label("文件")
                                .when(slim || width >= 610., |s| s.label("文件"))
                                .tooltip("发送原始文件")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(EditEvent::File))),
                        )
                    })
                    .when(!slim, |s| s.child(self.options(cx))),
            )
            .when(slim, |s| s.child(self.options(cx)))
            .child(self.draft_view(layout.small, window, cx))
    }
}
