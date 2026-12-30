use super::MonitorView;
use crate::ui::{controls::*, icons::*, theme::*};
use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};
use gpui_kit::component::{chart::LineChart, h_flex, v_flex};
use serial_core::Direction;

impl MonitorView {
    pub(super) fn plot_button(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let label = if self.plotting { "日志" } else { "波形" };
        let p = palette(cx);
        let ink = if self.plotting { p.active } else { p.sub };
        button("plot", label)
            .h(px(28.))
            .px(px(if width > 775. { 9. } else { 6. }))
            .text_color(rgb(ink))
            .text_size(px(12.))
            .gap(px(5.))
            .when(self.plotting, |s| s.bg(rgb(p.wash)))
            .hover(|s| s.bg(rgb(p.soft)))
            .child(icon(
                if self.plotting {
                    IconName::ScrollText
                } else {
                    IconName::ChartSpline
                },
                16.,
                ink,
            ))
            .when(width > 775., |s| s.child(label))
            .on_click(cx.listener(|this, _, _, cx| {
                this.plotting = !this.plotting;
                cx.notify();
            }))
    }

    pub(super) fn plot(&mut self, width: f32, small: bool, cx: &Context<Self>) -> Div {
        let view = cx.weak_entity();
        let sparkline = self.sparkline;
        v_flex()
            .flex_1()
            .min_h_0()
            .child(self.chart(width, small, cx))
            .on_children_prepainted(move |bounds, _, cx| {
                let compact = bounds[0].size.height < px(138.);
                if compact != sparkline {
                    let _ = view.update(cx, |this, cx| {
                        this.sparkline = compact;
                        cx.notify();
                    });
                }
            })
    }

    fn chart(&mut self, width: f32, small: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let compact = width < 540.;
        let chart = v_flex()
            .size_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .gap(px(if self.sparkline { 2. } else { 10. }))
            .px(px(if compact { 11. } else { 20. }))
            .py(px(if self.sparkline {
                3.
            } else if small {
                10.
            } else {
                16.
            }))
            .bg(rgb(p.surface));
        let window = (width / 3.).round() as usize;
        if self
            .plot_data
            .as_ref()
            .is_some_and(|(old, _)| *old != window)
        {
            self.plot_data = None;
        }
        let (_, series) = self
            .plot_data
            .get_or_insert_with(|| (window, self.monitor.series(window)));
        if series.is_empty() {
            return chart
                .justify_center()
                .items_center()
                .child(icon(IconName::ChartSpline, 38., p.active))
                .child(
                    div()
                        .text_color(rgb(p.sub))
                        .text_size(px(13.))
                        .child("等待数值行，例如 T:24.5, H:60"),
                );
        }
        let (name, values) = self
            .channel
            .as_ref()
            .and_then(|name| series.get_key_value(name))
            .unwrap_or_else(|| series.first_key_value().unwrap());
        let (lo, hi) = values
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), pt| {
                (lo.min(pt.value), hi.max(pt.value))
            });
        let last = values.last().unwrap().value;
        let padding = if lo == hi {
            lo.abs().max(1.) * 0.1
        } else {
            (hi - lo) * 0.12
        };
        let ticks = if compact { 3 } else { 6 };
        let dir = self.monitor.direction().unwrap_or(Direction::Rx);
        let (color, wash) = p.direction(dir);
        let line = LineChart::new(
            values
                .iter()
                .enumerate()
                .map(|(i, pt)| (i + 1, pt.value, pt.time.clone())),
        )
        .id("samples")
        .name(name.clone())
        .accessibility_label(format!("{name} 数值曲线"))
        .x(|(i, _, _)| i.to_string())
        .y(|(_, value, _)| *value)
        .tooltip_title(|(_, _, time)| time.clone().into())
        .stroke(rgb(color))
        .linear()
        .y_domain(lo - padding, hi + padding)
        .x_axis(!self.sparkline)
        .y_axis(!self.sparkline)
        .grid(!self.sparkline)
        .y_tick_count(if small { 3 } else { 5 })
        .x_tick_count(ticks)
        .grid_columns(ticks)
        .grid_dashed(true)
        .appear(false)
        .when(values.len() < 24, |chart| chart.dot());
        chart
            .child(
                h_flex()
                    .h(px(30.))
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(12.))
                            .text_color(rgb(color))
                            .child(dir.label()),
                    )
                    .child(
                        h_flex()
                            .id("channels")
                            .flex_1()
                            .min_w_0()
                            .overflow_x_scroll()
                            .gap(px(5.))
                            .children(series.keys().enumerate().map(|(i, channel)| {
                                let active = channel == name;
                                let key = channel.clone();
                                button(("channel", i), key.clone())
                                    .h(px(27.))
                                    .rounded(px(3.))
                                    .px(px(10.))
                                    .text_size(px(12.))
                                    .text_color(rgb(if active { color } else { p.sub }))
                                    .bg(rgb(if active { wash } else { p.soft }))
                                    .aria_selected(active)
                                    .child(key.clone())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.channel = Some(key.clone());
                                        cx.notify();
                                    }))
                            })),
                    )
                    .when(!compact && !self.sparkline, |s| {
                        s.child(
                            div()
                                .font_family(MONO)
                                .text_color(rgb(p.sub))
                                .text_size(px(12.))
                                .child(format!("MIN {lo}    MAX {hi}    NOW")),
                        )
                    })
                    .child(
                        div()
                            .font_family(MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(color))
                            .child(last.to_string()),
                    ),
            )
            .child(div().flex_1().min_h_0().w_full().child(line))
    }
}
