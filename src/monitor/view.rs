use super::MonitorView;
use crate::ui::{controls::*, feedback, icons::*, theme::*};
use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, Render, Window, div, list, prelude::*, px, rgb,
};
use gpui::{HighlightStyle, StyledText};
use gpui_kit::component::{h_flex, input::Input, v_flex};
use serial_core::Direction;

fn rate(value: u64) -> String {
    if value >= 1024 * 1024 {
        format!("{:.1} MiB/s", value as f64 / 1048576.)
    } else if value >= 1024 {
        format!("{:.1} KiB/s", value as f64 / 1024.)
    } else {
        format!("{value} B/s")
    }
}

impl MonitorView {
    fn row(&self, index: usize, width: f32, cx: &Context<Self>) -> AnyElement {
        let slim = width < 540.;
        let row = self.monitor.row(index);
        let (color, wash) = if row.direction == Direction::Rx {
            (RX, 0x173b3f)
        } else {
            (TX, 0x3a302b)
        };
        let display = row.display(self.monitor.format);
        let highlights = self.monitor.highlights(&display);
        let mark = HighlightStyle {
            color: Some(rgb(0x1b2633).into()),
            background_color: Some(rgb(0xfcd07f).into()),
            ..Default::default()
        };
        let msg = StyledText::new(display.clone())
            .with_highlights(highlights.into_iter().map(|range| (range, mark)));
        h_flex()
            .id(("row", index))
            .group("line")
            .w_full()
            .items_start()
            .px(px(if slim { 10. } else { 18. }))
            .py(px(4.))
            .gap(px(if slim { 8. } else { 13. }))
            .font_family(MONO)
            .text_size(px(13.))
            .line_height(px(21.))
            .hover(|s| s.bg(rgb(0x1b2a3c)))
            .when(self.show_time, |s| {
                s.child(
                    div()
                        .text_color(rgb(DIM))
                        .text_size(px(12.))
                        .flex_shrink_0()
                        .child(if slim {
                            row.time[..8].to_string()
                        } else {
                            row.time.clone()
                        }),
                )
            })
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(18.))
                    .mt(px(1.))
                    .px(px(6.))
                    .rounded(px(4.))
                    .flex_shrink_0()
                    .bg(rgb(wash))
                    .text_color(rgb(color))
                    .child(row.direction.label()),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .text_color(rgb(INK))
                    .child(msg),
            )
            .child(
                button(("copy-row", index), "复制此行")
                    .size(px(21.))
                    .invisible()
                    .group_hover("line", |s| s.visible())
                    .child(icon(COPY, 14., DIM))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(display.clone()));
                        feedback("已复制", false, cx);
                    })),
            )
            .into_any_element()
    }
}

impl Render for MonitorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Layout {
            small,
            main_width: width,
            ..
        } = layout(window);
        let narrow = width < 610.;
        let paused = self.monitor.paused();
        let p = palette(cx);
        let inset = if narrow { 10. } else { 16. };
        let bar = h_flex()
            .h(px(if narrow || small { 44. } else { 52. }))
            .px(px(inset))
            .gap(px(if narrow { 4. } else { 6. }))
            .flex_shrink_0()
            .when(width >= 755., |s| {
                s.child(icon(TERMINAL, 19., RX)).child(
                    div()
                        .ml(px(2.))
                        .mr(px(8.))
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK))
                        .child("串口监视器"),
                )
            })
            .when(!narrow, |s| s.child(self.directions(cx)))
            .when(narrow && width >= 344., |s| {
                s.child(
                    div()
                        .text_color(rgb(if self.state.connected() { RX } else { DIM }))
                        .text_size(px(12.))
                        .child(self.state.label()),
                )
            })
            .child(spacer())
            .child(self.plot_button(width, cx))
            .child(format_switch(
                self.monitor.format,
                true,
                cx,
                Self::set_format,
            ))
            .when(!narrow, |s| {
                s.child(div().w(px(1.)).h(px(17.)).mx(px(3.)).bg(rgb(RULE)))
            })
            .child(
                tool(
                    "search",
                    SEARCH,
                    "筛选日志  Ctrl + F",
                    if self.searching { RX } else { DIM },
                )
                .on_click(
                    cx.listener(|this, _, window, cx| this.search(!this.searching, window, cx)),
                ),
            )
            .child(
                tool(
                    "pause",
                    if paused { PLAY } else { PAUSE },
                    if paused {
                        "继续显示"
                    } else {
                        "暂停显示，继续接收"
                    },
                    if paused { TX } else { DIM },
                )
                .when(paused, |s| s.bg(rgb(0x43382c)))
                .on_click(cx.listener(|this, _, _, cx| this.pause(cx))),
            )
            .when(!narrow, |s| s.child(self.log_tools(cx)));
        let footer = h_flex()
            .w_full()
            .h(px(37.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(RULE))
            .px(px(inset))
            .gap(px(6.))
            .font_family(MONO)
            .text_size(px(12.))
            .text_color(rgb(INK))
            .children(self.counters().into_iter().enumerate().map(|(i, count)| {
                let (arrow, color, dir) = if i == 0 {
                    (DOWN, RX, "RX")
                } else {
                    (UP, TX, "TX")
                };
                h_flex()
                    .gap(px(6.))
                    .when(i == 1, |s| {
                        s.child(div().w(px(1.)).h(px(13.)).bg(rgb(RULE)).mx(px(5.)))
                    })
                    .child(icon(arrow, 14., color))
                    .child(div().text_color(rgb(color)).child(dir))
                    .child(format!("{count} B"))
                    .when(!narrow, |s| {
                        s.child(
                            div()
                                .text_color(rgb(DIM))
                                .child(format!("· {}", rate(self.rates[i]))),
                        )
                    })
            }))
            .child(
                tool("reset-stats", RESET, "计数清零，保留日志", DIM)
                    .size(px(23.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zero = [this.monitor.live.received, this.monitor.live.sent];
                        this.rates = [0; 2];
                        cx.notify();
                    })),
            )
            .child(spacer())
            .when(!narrow, |s| {
                s.child(div().font_family(SANS).text_color(rgb(DIM)).child(
                    if self.monitor.len() != self.monitor.view().rows.len() {
                        format!(
                            "{} / {} 行",
                            self.monitor.len(),
                            self.monitor.view().rows.len()
                        )
                    } else if self.monitor.view().discarded > 0 {
                        format!("最近 {} 行", self.monitor.len())
                    } else {
                        format!("{} 行", self.monitor.len())
                    },
                ))
            });
        let empty = self.monitor.is_empty();
        let has_data = !self.monitor.view().rows.is_empty();
        v_flex()
            .flex_1()
            .w_full()
            .min_h_0()
            .bg(rgb(TERM))
            .rounded(px(12.))
            .overflow_hidden()
            .child(bar)
            .when(narrow, |s| {
                s.child(
                    h_flex()
                        .px(px(inset))
                        .h(px(37.))
                        .flex_shrink_0()
                        .child(self.directions(cx))
                        .child(spacer())
                        .child(self.log_tools(cx)),
                )
            })
            .when(self.searching, |s| {
                s.child(
                    h_flex()
                        .h(px(43.))
                        .px(px(inset))
                        .pb(px(8.))
                        .gap(px(10.))
                        .flex_shrink_0()
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&self.search)
                                    .aria_label("筛选日志")
                                    .h(px(32.))
                                    .prefix(icon(SEARCH, 15., p.sub))
                                    .cleanable(true),
                            ),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(DIM))
                                .child(format!("{} 行", self.monitor.len())),
                        )
                        .child(tool("close-search", X, "结束筛选  Esc", DIM).on_click(
                            cx.listener(|this, _, window, cx| this.search(false, window, cx)),
                        )),
                )
            })
            .when(paused, |s| {
                s.child(
                    h_flex()
                        .px(px(inset))
                        .gap(px(9.))
                        .h(px(31.))
                        .flex_shrink_0()
                        .bg(rgb(0x392f28))
                        .text_color(rgb(TX))
                        .text_size(px(12.))
                        .child(icon(PAUSE, 14., TX))
                        .child(format!(
                            "显示已暂停  ·  新增 {} B",
                            self.monitor.pending_bytes()
                        ))
                        .child(spacer())
                        .child(
                            button("resume", "继续显示")
                                .child("继续显示")
                                .on_click(cx.listener(|this, _, _, cx| this.pause(cx))),
                        ),
                )
            })
            .child(div().h(px(1.)).bg(rgb(RULE)).flex_shrink_0())
            .when(self.plotting, |s| s.child(self.plot(width, small, cx)))
            .when(empty && !self.plotting, |s| {
                s.child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .justify_center()
                        .items_center()
                        .gap(px(10.))
                        .when(!small && !has_data, |s| {
                            s.child(
                                gpui::svg()
                                    .data(include_bytes!("../../assets/wave.svg"))
                                    .w(px(198.))
                                    .h(px(52.))
                                    .flex_shrink_0()
                                    .text_color(rgb(0x3ba99e)),
                            )
                        })
                        .child(
                            div()
                                .text_color(rgb(DIM))
                                .text_size(px(14.))
                                .child(if has_data {
                                    "没有匹配的记录"
                                } else if self.state.connected() {
                                    "等待数据"
                                } else {
                                    "等待串口连接"
                                }),
                        ),
                )
            })
            .when(!empty && !self.plotting, |s| {
                s.child(
                    div().flex().flex_1().min_h_0().w_full().py(px(7.)).child(
                        list(
                            self.list.clone(),
                            cx.processor(move |this, i, _, cx| this.row(i, width, cx)),
                        )
                        .size_full(),
                    ),
                )
            })
            .child(footer)
    }
}
