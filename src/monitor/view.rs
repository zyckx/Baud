use super::MonitorView;
use crate::ui::{controls::*, feedback, icons::*, layout::layout, theme::*};
use gpui::StyledText;
use gpui::{AnyElement, ClipboardItem, Context, Render, Window, div, list, prelude::*, px, rgb};
use gpui_kit::component::{h_flex, v_flex};

impl MonitorView {
    fn row(&self, index: usize, width: f32, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let slim = width < 540.;
        let row = self.monitor.row(index);
        let row_id = self.monitor.row_id(index);
        let selected = self.monitor.selected_rows().contains(&index);
        let (color, wash) = p.direction(row.direction);
        let (display, spans) = row.styled(self.monitor.format());
        let marks = super::ansi::highlights(spans, self.monitor.highlights(&display), None, p);
        let msg = StyledText::new(display.clone()).with_highlights(marks);
        h_flex()
            .id(("row", row_id))
            .group("line")
            .w_full()
            .items_start()
            .px(px(if slim { 10. } else { 18. }))
            .py(px(4.))
            .gap(px(if slim { 8. } else { 13. }))
            .font_family(MONO)
            .text_size(px(13.))
            .line_height(px(21.))
            .when(selected, |s| s.bg(rgb(p.wash)))
            .when(!selected, |s| s.hover(|s| s.bg(rgb(p.soft))))
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.select_row(row_id, event.modifiers().shift, window, cx);
                }),
            )
            .when(self.show_time, |s| {
                s.child(
                    div()
                        .text_color(rgb(p.sub))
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
                    .rounded(px(3.))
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
                    .text_color(rgb(p.fg))
                    .child(msg),
            )
            .child(
                button(("copy-row", row_id), "复制此行")
                    .tab_stop(false)
                    .size(px(21.))
                    .invisible()
                    .group_hover("line", |s| s.visible())
                    .child(icon(COPY, 14., p.sub))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.write_to_clipboard(ClipboardItem::new_string(display.clone()));
                        feedback("已复制", false, cx);
                    })),
            )
            .into_any_element()
    }
}

impl Render for MonitorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let layout = layout(window);
        let width = layout.main_width;
        let small = layout.small;
        let narrow = layout.stacked;
        let paused = self.monitor.paused();
        let inset = if width < 630. { 10. } else { 16. };
        let empty = self.monitor.is_empty();
        let has_data = !self.monitor.view().rows.is_empty();
        v_flex()
            .flex_1()
            .w_full()
            .min_h_0()
            .bg(rgb(p.terminal))
            .rounded(px(PANEL_RADIUS))
            .relative()
            .overflow_hidden()
            .track_focus(&self.log_focus)
            .capture_key_down(cx.listener(Self::log_key))
            .child(self.toolbar(&layout, narrow, inset, cx))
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
            .when(self.searching(), |s| s.child(self.search_bar(inset, cx)))
            .when(paused, |s| {
                s.child(
                    h_flex()
                        .px(px(inset))
                        .gap(px(9.))
                        .h(px(31.))
                        .flex_shrink_0()
                        .bg(rgb(p.warning_bg))
                        .text_color(rgb(p.warning))
                        .text_size(px(12.))
                        .child(icon(PAUSE, 14., p.warning))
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
            .child(div().h(px(1.)).bg(rgb(p.line)).flex_shrink_0())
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
                                    .text_color(rgb(p.active)),
                            )
                        })
                        .child(div().text_color(rgb(p.sub)).text_size(px(14.)).child(
                            if has_data {
                                "没有匹配的记录"
                            } else if self.state.connected() {
                                "等待数据"
                            } else {
                                "等待串口连接"
                            },
                        )),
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
            .child(self.status(narrow, inset, cx))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(PANEL_RADIUS))
                    .border_1()
                    .border_color(rgb(p.line)),
            )
    }
}
