use super::{Composer, ComposerEvent, Source};
use crate::{
    platform::InputFile,
    ui::{controls::*, feedback, icons::*, theme::*},
};
use gpui::{
    App, Context, Div, ExternalPaths, FontWeight, Render, Window, div, prelude::*, px, rgb,
};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState},
    switch::Switch,
    tooltip::Tooltip,
    v_flex,
};
use serial_core::{Command, Format, hex_bytes};

impl Composer {
    pub(crate) fn height(&self, viewport_height: f32) -> f32 {
        if self.collapsed {
            50.
        } else {
            self.height
                .unwrap_or_else(|| {
                    if self.stacked {
                        220.
                    } else if viewport_height <= 780. {
                        174.
                    } else {
                        (viewport_height * 0.22).clamp(182., 244.)
                    }
                })
                .clamp(
                    if self.stacked { 194. } else { 154. },
                    (viewport_height - 306.).max(194.),
                )
        }
    }

    pub(crate) fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    pub(crate) fn set_height(&mut self, height: f32, cx: &mut Context<Self>) {
        self.height = (height > 0.).then_some(height);
        cx.notify();
    }

    pub(crate) fn stop_all(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() {
            self.stop();
            cx.notify();
        }
    }

    pub(crate) fn connected(&self, cx: &App) -> bool {
        self.session.read(cx).state.connected()
    }

    pub(crate) fn is_demo(&self, cx: &App) -> bool {
        self.session.read(cx).demo.is_some()
    }

    pub(crate) fn recall_bytes(
        &mut self,
        bytes: &[u8],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.recall(
            &Command {
                text: hex_bytes(bytes),
                format: Format::Hex,
                ..Default::default()
            },
            window,
            cx,
        );
    }

    fn pick_mode(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.stop();
        if index == 2 {
            self.source = Source::File;
        } else {
            self.source = Source::Draft;
            self.draft
                .update(cx, |draft, cx| draft.switch_mode(index == 1, window, cx));
        }
        cx.notify();
    }

    fn header(&self, short: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let file = matches!(self.source, Source::File);
        let draft = self.draft.read(cx);
        let mode = if file { 2 } else { usize::from(draft.is_hex()) };
        h_flex()
            .w_full()
            .flex_shrink_0()
            .h(px(if short { 37. } else { 41. }))
            .gap(px(6.))
            .child(
                h_flex().gap(px(18.)).children(
                    ["文本", "HEX", "文件"]
                        .into_iter()
                        .enumerate()
                        .map(|(index, label)| {
                            button(("send-mode", index), label)
                                .h(px(32.))
                                .text_size(px(13.))
                                .aria_selected(mode == index)
                                .text_color(rgb(if mode == index { p.active } else { p.sub }))
                                .when(mode == index, |b| b.font_weight(FontWeight::SEMIBOLD))
                                .hover(|style| style.text_color(rgb(p.active)))
                                .child(label)
                                .when(mode != index, |b| {
                                    b.on_click(cx.listener(move |this, _, window, cx| {
                                        this.pick_mode(index, window, cx)
                                    }))
                                })
                        }),
                ),
            )
            .child(spacer())
            .child(
                tool("save-command", IconName::Bookmark, "保存为快捷指令", p.sub)
                    .disabled(file || !draft.ready())
                    .on_click(
                        cx.listener(|this, _, _, cx| cx.emit(ComposerEvent::Add(this.command(cx)))),
                    ),
            )
            .child(
                tool(
                    "collapse-composer",
                    CHEVRON,
                    "收起发送区  Ctrl + Shift + M",
                    p.sub,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_collapsed(window, cx))),
            )
    }

    fn file_picker(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let label = self.file.as_ref().map_or_else(
            || "选择文件或拖放到此处".into(),
            |f| format!("{}  ·  {} B", f.name, f.size),
        );
        button("pick-file", "选择文件或拖放到此处")
            .w_full()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .px(px(16.))
            .bg(rgb(p.soft))
            .border_1()
            .border_dashed()
            .border_color(rgb(p.input))
            .text_size(px(14.))
            .text_color(rgb(p.sub))
            .hover(|s| s.bg(rgb(p.wash)).border_color(rgb(p.active)))
            .drag_over::<ExternalPaths>(move |s, _, _, _| {
                s.bg(rgb(p.wash)).border_color(rgb(p.active))
            })
            .on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first().cloned() {
                    let file = cx
                        .background_executor()
                        .spawn(async move { InputFile::from_path(path) });
                    cx.spawn(async move |this, cx| {
                        let result = file.await;
                        let _ = this.update(cx, |this, cx| match result {
                            Ok(file) => {
                                this.stop();
                                this.file = Some(file);
                                cx.notify();
                            }
                            Err(e) => feedback(e, true, cx),
                        });
                    })
                    .detach();
                }
            }))
            .child(icon(FILE, 17., p.sub))
            .child(div().truncate().child(label))
            .on_click(cx.listener(|this, _, _, cx| this.select_file(cx)))
    }

    fn send_button(&self, narrow: bool, cx: &Context<Self>) -> impl IntoElement {
        let running = self.job.is_some() && !self.batch_running();
        let file = matches!(self.source, Source::File);
        let ready = if file {
            self.file.is_some()
        } else {
            self.draft.read(cx).ready()
        };
        let label = if self.stopping() {
            "停止中"
        } else if running {
            "停止"
        } else if self.repeating && !file && !narrow {
            "开始发送"
        } else {
            "发送"
        };
        Button::new("send")
            .h(px(36.))
            .w(px(if narrow { 80. } else { 100. }))
            .rounded(px(CONTROL_RADIUS))
            .when(running, |b| b.danger().outline().icon(STOP))
            .when(!running, |b| b.primary())
            .disabled(self.stopping() || (!running && (!ready || !self.connected(cx))))
            .accessibility_label(label)
            .tooltip(if running {
                "停止发送"
            } else {
                "发送  Ctrl + Enter"
            })
            .label(label)
            .when(!running, |b| {
                b.child(icon(IconName::CornerDownLeft, 15., 0xffffff))
            })
            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)))
    }

    fn status(&self, cx: &App) -> Div {
        let text = if matches!(self.source, Source::File) {
            format!(
                "{}%",
                self.progress.saturating_mul(100) / self.total.unwrap_or(1)
            )
        } else {
            format!("{} 次", self.progress)
        };
        div()
            .text_color(rgb(palette(cx).sub))
            .text_size(px(12.))
            .child(text)
    }

    fn compact_bar(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let detail = match &self.source {
            Source::Draft => self.command(cx).title(),
            Source::Sequence(commands) => format!("已选 {} 条", commands.len()),
            Source::File => self
                .file
                .as_ref()
                .map_or_else(|| "选择文件".into(), |f| f.name.clone()),
        };
        h_flex()
            .track_focus(&self.focus)
            .h(px(50.))
            .w_full()
            .flex_shrink_0()
            .px(px(16.))
            .gap(px(12.))
            .bg(rgb(p.surface))
            .child(
                button("show-composer", "展开发送区")
                    .flex_1()
                    .min_w_0()
                    .justify_start()
                    .h_full()
                    .gap(px(11.))
                    .text_size(px(14.))
                    .text_color(rgb(p.sub))
                    .child(icon(IconName::SendHorizontal, 16., p.active))
                    .child("发送数据")
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(MONO)
                            .text_size(px(13.))
                            .text_color(rgb(p.fg))
                            .child(detail),
                    )
                    .child(icon(CHEVRON_UP, 16., p.sub))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_collapsed(window, cx))),
            )
            .when(self.job.is_some() && !self.batch_running(), |s| {
                s.child(self.status(cx)).child(self.send_button(true, cx))
            })
    }

    fn footer(&self, short: bool, narrow: bool, cx: &Context<Self>) -> Div {
        let file = matches!(self.source, Source::File);
        let running = self.job.is_some() && !self.batch_running();
        let p = palette(cx);
        let number = |input: &gpui::Entity<InputState>,
                      width: f32,
                      label: &'static str,
                      unit: &'static str| {
            div().w(px(width)).font_family(MONO).child(
                Input::new(input)
                    .small()
                    .h(px(32.))
                    .aria_label(label)
                    .disabled(running)
                    .suffix(div().text_color(rgb(p.sub)).text_size(px(12.)).child(unit)),
            )
        };
        h_flex()
            .w_full()
            .flex_shrink_0()
            .pt(px(if short { 9. } else { 12. }))
            .pb(px(if short { 11. } else { 16. }))
            .gap(px(if narrow { 7. } else { 14. }))
            .when(!file && !running && !self.stacked, |s| {
                s.child(self.draft.read(cx).packet_options(narrow, cx))
            })
            .when(!self.stacked, |s| s.child(spacer()))
            .when(!file, |s| {
                s.child(
                    h_flex()
                        .gap(px(if narrow { 5. } else { 8. }))
                        .child(
                            Switch::new("repeat")
                                .small()
                                .checked(self.repeating)
                                .accessibility_label("定时发送")
                                .text_color(rgb(p.sub))
                                .label(if narrow && self.repeating && !self.stacked {
                                    "定时"
                                } else {
                                    "定时发送"
                                })
                                .disabled(running)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.repeating = *checked;
                                    cx.notify();
                                })),
                        )
                        .when(self.repeating, |s| {
                            s.child(number(
                                &self.interval,
                                if narrow { 74. } else { 84. },
                                "间隔毫秒",
                                "ms",
                            ))
                            .child(
                                number(
                                    &self.count,
                                    if narrow { 59. } else { 68. },
                                    "0 表示持续发送",
                                    "次",
                                )
                                .id("repeat-count")
                                .tooltip(|w, cx| Tooltip::new("0 表示持续发送").build(w, cx)),
                            )
                        }),
                )
            })
            .when(self.stacked, |s| s.child(spacer()))
            .when(running, |s| s.child(self.status(cx)))
            .child(self.send_button(narrow && self.repeating, cx))
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.collapsed {
            return self.compact_bar(cx);
        }
        let size = window.viewport_size();
        let width = size.width.as_f32();
        let height = size.height.as_f32();
        self.stacked = width > 950.
            && width <= 1040.
            && self.repeating
            && !matches!(self.source, Source::File)
            && (self.job.is_none() || self.batch_running());
        let narrow = width <= 1150.;
        let short = height <= 780. || self.height(height) < 178.;
        let gutter = if width <= 1100. {
            17.
        } else if width <= 1220. {
            20.
        } else {
            (width * 0.02).clamp(18., 34.)
        };
        v_flex()
            .w_full()
            .h(px(self.height(height)))
            .flex_shrink_0()
            .min_w_0()
            .track_focus(&self.focus)
            .px(px(gutter))
            .bg(rgb(palette(cx).surface))
            .child(self.header(short, cx))
            .when(matches!(self.source, Source::File), |s| {
                s.child(self.file_picker(cx))
            })
            .when(!matches!(self.source, Source::File), |s| {
                s.child(self.draft.clone())
            })
            .when(self.stacked, |s| {
                s.child(
                    div()
                        .pt(px(9.))
                        .flex_shrink_0()
                        .child(self.draft.read(cx).packet_options(true, cx)),
                )
            })
            .child(self.footer(short, narrow, cx))
    }
}
