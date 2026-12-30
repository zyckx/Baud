use super::{Composer, ComposerEvent, Source};
use crate::ui::{controls::*, icons::*, layout::*, theme::*};
use gpui::{Context, Div, Entity, Render, Window, div, prelude::*, px, rgb};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use serial_core::Command;
fn number_input(input: &Entity<InputState>, unit: &'static str, p: Palette) -> Div {
    div().w(px(88.)).child(
        Input::new(input)
            .h(px(30.))
            .aria_label(if unit == "ms" {
                "发送间隔"
            } else {
                "次数，0 为连续"
            })
            .suffix(div().text_color(rgb(p.sub)).text_size(px(12.)).child(unit)),
    )
}

impl Composer {
    fn compact_bar(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let running = self.job.is_some();
        let (label, detail) = match &self.source {
            Source::Draft => {
                let command = self.command(cx);
                let detail = if running {
                    format!("已发 {} 条", self.progress)
                } else if command.text.is_empty() {
                    command.format.label().to_string()
                } else {
                    command.title()
                };
                (
                    if running {
                        "定时发送"
                    } else {
                        "发送数据"
                    },
                    detail,
                )
            }
            Source::Sequence(commands) => ("顺序发送", format!("已选 {} 条", commands.len())),
            Source::File => ("发送文件", self.file.as_ref().unwrap().name.clone()),
        };
        panel(p)
            .track_focus(&self.focus)
            .w_full()
            .flex_shrink_0()
            .child(
                h_flex()
                    .h(px(42.))
                    .gap(px(8.))
                    .px(px(10.))
                    .child(
                        button("show-composer", "展开发送区")
                            .flex_1()
                            .min_w_0()
                            .justify_start()
                            .h(px(30.))
                            .px(px(5.))
                            .hover(|s| s.bg(rgb(p.soft)))
                            .child(icon(SEND, 16., p.active))
                            .child(label)
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(p.sub))
                                    .child(detail),
                            )
                            .child(icon(CHEVRON_UP, 16., p.sub))
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.toggle_collapsed(window, cx)
                                }),
                            ),
                    )
                    .when(running, |s| {
                        s.child(
                            Button::new("stop-compact")
                                .danger()
                                .small()
                                .icon(STOP)
                                .label(if self.stopping() {
                                    "停止中"
                                } else {
                                    "停止"
                                })
                                .disabled(self.stopping())
                                .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                        )
                    }),
            )
    }

    fn transfer_view(&self, small: bool, drawer: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let (detail, progress) = match &self.source {
            Source::Draft => return div(),
            Source::File => {
                let file = self.file.as_ref().unwrap();
                (
                    file.name.clone(),
                    format!("{} / {} B", self.progress, file.size),
                )
            }
            Source::Sequence(batch) => {
                let title = if batch.is_empty() {
                    "请在指令库中勾选指令".into()
                } else {
                    batch
                        .iter()
                        .map(Command::title)
                        .collect::<Vec<_>>()
                        .join("  →  ")
                };
                (title, format!("已选 {} 条", batch.len()))
            }
        };
        v_flex()
            .gap(px(10.))
            .justify_center()
            .bg(rgb(p.soft))
            .px(px(14.))
            .h(px(if small { 69. } else { 92. }))
            .rounded(px(CONTROL_RADIUS))
            .child(
                h_flex()
                    .gap(px(9.))
                    .child(icon(
                        if matches!(self.source, Source::File) {
                            FILE
                        } else {
                            LIST
                        },
                        19.,
                        p.active,
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(detail)),
            )
            .child(
                h_flex()
                    .gap(px(12.))
                    .text_size(px(12.))
                    .text_color(rgb(p.sub))
                    .child(progress)
                    .when_some(self.total, |s, total| {
                        s.child(
                            div()
                                .flex_1()
                                .h(px(4.))
                                .rounded_full()
                                .bg(rgb(p.input))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .bg(rgb(p.active))
                                        .w(gpui::relative(self.progress as f32 / total as f32)),
                                ),
                        )
                    })
                    .when(
                        drawer && self.job.is_none() && matches!(self.source, Source::Sequence(_)),
                        |s| {
                            s.child(spacer()).child(
                                button("choose-batch", "选择指令")
                                    .text_color(rgb(p.active))
                                    .child("选择指令")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(ComposerEvent::SelectCommands);
                                    })),
                            )
                        },
                    ),
            )
    }
}
impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.collapsed {
            return self.compact_bar(cx);
        }
        let Layout {
            small,
            compact,
            main_width: width,
            stacked: slim,
            ..
        } = layout(window);
        let p = palette(cx);
        let tiny = width < 490.;
        let running = self.job.is_some();
        let file = matches!(self.source, Source::File);
        let batch = matches!(self.source, Source::Sequence(_));
        let title = if file { "发送文件" } else { "顺序发送" };
        let action = if self.stopping() {
            "停止中"
        } else if running {
            "停止"
        } else if file || batch {
            title
        } else if self.repeating {
            "开始发送"
        } else {
            "发送"
        };
        let repeat = h_flex()
            .gap(px(8.))
            .child(
                Checkbox::new("repeat")
                    .checked(self.repeating)
                    .label(if batch {
                        "循环"
                    } else if slim {
                        "定时"
                    } else {
                        "定时发送"
                    })
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.stop();
                        this.repeating = *checked;
                        cx.notify();
                    })),
            )
            .child(number_input(&self.interval, "ms", p))
            .when(self.repeating, |s| {
                s.child(number_input(
                    &self.count,
                    if batch { "轮" } else { "次" },
                    p,
                ))
                .when(width > 620. && !running, |s| {
                    s.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(p.sub))
                            .child("0 为连续"),
                    )
                })
            });
        let mut repeat = (!file).then_some(repeat);
        let repeat_row = if (tiny && self.repeating) || (width < 340. && running) {
            repeat.take()
        } else {
            None
        };
        let bottom =
            h_flex()
                .gap(px(if width < 340. { 4. } else { 8. }))
                .h(px(36.))
                .flex_shrink_0()
                .children(repeat)
                .when(file, |s| {
                    s.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(p.sub))
                            .child("原始字节"),
                    )
                })
                .child(spacer())
                .child(
                    tool(
                        "collapse-composer",
                        CHEVRON,
                        "收起发送区  Ctrl + Shift + M",
                        p.sub,
                    )
                    .size(px(if width < 340. { 21. } else { 26. }))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_collapsed(window, cx))),
                )
                .when(running && !file, |s| {
                    s.child(div().text_size(px(12.)).text_color(rgb(p.sub)).child(
                        match self.total {
                            Some(n) => format!("{} / {n}", self.progress),
                            None => format!("已发 {} 条", self.progress),
                        },
                    ))
                })
                .when(
                    !running && (width > 635. || (!self.repeating && width > 480.)),
                    |s| {
                        s.child(div().text_color(rgb(p.sub)).text_size(px(12.)).child(
                            if cfg!(target_os = "macos") {
                                "⌘ Enter"
                            } else {
                                "Ctrl + Enter"
                            },
                        ))
                    },
                )
                .child(
                    Button::new("send")
                        .min_w(px(if tiny { 86. } else { 112. }))
                        .h(px(36.))
                        .when(running, |s| s.danger())
                        .when(!running, |s| s.primary())
                        .disabled(!self.session.read(cx).state.connected() || self.stopping())
                        .icon(if running { STOP } else { SEND })
                        .label(action)
                        .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                );

        panel(p)
            .track_focus(&self.focus)
            .w_full()
            .flex_shrink_0()
            .gap(px(if small { 8. } else { 10. }))
            .px(px(if slim { 11. } else { 16. }))
            .py(px(if small { 10. } else { 14. }))
            .when(!file && !batch, |el| el.child(self.draft.clone()))
            .when(file || batch, |el| {
                el.child(
                    h_flex()
                        .justify_between()
                        .child(heading(if file { FILE } else { LIST }, title, p))
                        .child(
                            Button::new("close-source")
                                .small()
                                .ghost()
                                .icon(X)
                                .label("返回编辑")
                                .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                        ),
                )
                .child(self.transfer_view(small, compact, cx))
            })
            .children(repeat_row)
            .child(bottom)
    }
}
