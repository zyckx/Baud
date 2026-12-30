use super::{MonitorEvent, MonitorView, samples::Chart};
use crate::{
    platform,
    preferences::Preferences,
    ui::{controls::*, feedback, icons::*, motion, theme::*},
};
use gpui::{Context, Div, FontWeight, div, prelude::*, px, relative, rgb};
use gpui_kit::component::{h_flex, v_flex};

impl MonitorView {
    pub(super) fn export_wave(&self, cx: &mut Context<Self>) {
        let chart = self.desktop.scope.chart();
        if chart.times.is_empty() {
            return feedback("暂无波形数据", false, cx);
        }
        let save = platform::save_file(
            format!("serial-wave-{}s.csv", chart.seconds),
            chart.csv().into_bytes(),
            false,
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = save.await;
            let _ = this.update(cx, |_, cx| match result {
                Ok(true) => feedback("已导出波形数据", false, cx),
                Ok(false) => {}
                Err(e) => feedback(e, true, cx),
            });
        })
        .detach();
    }
    fn legend(&self, chart: &Chart, mini: bool, cx: &Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let dark = cx.global::<Preferences>().dark;
        let compact = mini && chart.lines.iter().skip(2).any(|line| line.active);
        h_flex()
            .id(if mini { "mini-legend" } else { "big-legend" })
            .min_w_0()
            .gap(px(if compact { 11. } else { 19. }))
            .overflow_x_scroll()
            .children(
                chart
                    .lines
                    .iter()
                    .enumerate()
                    .filter(|(i, c)| !mini || *i < 2 || c.active)
                    .map(|(i, c)| {
                        let ink = c.color(i, dark);
                        let key = c.name.clone();
                        button(("legend", i), format!("切换显示 {}", key))
                            .h(px(29.))
                            .gap(px(6.))
                            .aria_selected(c.active)
                            .text_size(px(12.))
                            .text_color(rgb(p.sub))
                            .when(!c.active, |s| s.opacity(0.45))
                            .child(div().w(px(14.)).h(px(3.)).rounded(px(1.)).bg(rgb(ink)))
                            .when(!compact, |s| s.child(key.clone()))
                            .when(mini, |s| {
                                s.child(
                                    div()
                                        .font_family(MONO)
                                        .text_size(px(if compact { 16. } else { 19. }))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(p.fg))
                                        .child(c.last()),
                                )
                                .child(div().text_size(px(12.)).child(c.unit))
                            })
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.desktop.scope.toggle(&key);
                                cx.notify()
                            }))
                    }),
            )
    }
    pub(crate) fn mini(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let chart = self.desktop.scope.chart();
        let held = self.wave_held();
        v_flex()
            .w_full()
            .flex_shrink_0()
            .h(relative(0.345))
            .min_h(px(198.))
            .max_h(px(365.))
            .overflow_hidden()
            .border_b_1()
            .border_color(rgb(p.line))
            .pb(px(15.))
            .child(
                h_flex()
                    .h(px(49.))
                    .flex_shrink_0()
                    .pl(px(19.))
                    .pr(px(12.))
                    .gap(px(3.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(14.))
                            .child("实时波形"),
                    )
                    .child(spacer())
                    .child(self.time_range(true, cx))
                    .child(
                        tool(
                            "mini-hold",
                            if held { PLAY } else { PAUSE },
                            if held { "继续波形" } else { "暂停波形" },
                            p.sub,
                        )
                        .size(px(27.))
                        .on_click(cx.listener(|m, _, w, cx| m.action("holdWave", w, cx))),
                    )
                    .child(
                        tool("go-wave", IconName::Maximize2, "打开波形分析", p.sub)
                            .size(px(27.))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(MonitorEvent::OpenWave))),
                    ),
            )
            .when(!chart.lines.is_empty(), |s| {
                s.child(
                    h_flex()
                        .w_full()
                        .px(px(18.))
                        .mb(px(10.))
                        .child(self.legend(&chart, true, cx)),
                )
            })
            .child(self.plot_area(chart, true, cx))
    }
    fn tracks(&self, chart: &Chart, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let dark = cx.global::<Preferences>().dark;
        let compact = width <= 950. || width / (chart.lines.len() as f32) < 300.;
        h_flex()
            .id("wave-tracks")
            .w_full()
            .overflow_x_scroll()
            .flex_shrink_0()
            .py(px(17.))
            .border_b_1()
            .border_color(rgb(p.line))
            .children(chart.lines.iter().enumerate().map(|(i, c)| {
                let ink = c.color(i, dark);
                let key = c.name.clone();
                v_flex()
                    .id(("track", i))
                    .flex_1()
                    .min_w(px(226.))
                    .gap(px(7.))
                    .px(px(19.))
                    .cursor_pointer()
                    .when(i > 0, |s| s.border_l_1().border_color(rgb(p.line)))
                    .when(!c.active, |s| s.opacity(0.65))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .text_color(rgb(p.sub))
                            .child(div().w(px(14.)).h(px(3.)).rounded(px(1.)).bg(rgb(ink)))
                            .child(div().truncate().child(key.clone()))
                            .child(spacer())
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(13.))
                                    .rounded(px(3.))
                                    .p(px(2.))
                                    .border_1()
                                    .border_color(rgb(if c.active { ink } else { p.input }))
                                    .when(c.active, |s| s.child(div().size_full().bg(rgb(ink)))),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .font_family(MONO)
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(26.))
                                    .text_color(rgb(ink))
                                    .child(c.last()),
                            )
                            .child(
                                div()
                                    .mt(px(7.))
                                    .text_size(px(14.))
                                    .text_color(rgb(p.sub))
                                    .child(c.unit),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .text_size(px(12.))
                            .text_color(rgb(p.sub))
                            .font_family(MONO)
                            .children(
                                [("最小", c.min), ("最大", c.max), ("均值", c.avg)]
                                    .into_iter()
                                    .take(if compact { 2 } else { 3 })
                                    .map(|(label, n)| {
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .child(format!("{label} {}", c.value(n)))
                                    }),
                            ),
                    )
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.desktop.scope.toggle(&key);
                        cx.notify()
                    }))
            }))
    }
    pub(crate) fn wave(&self, width: f32, cx: &Context<Self>) -> Div {
        let prefs = cx.global::<Preferences>();
        let p = palette(cx);
        let chart = self.desktop.scope.chart();
        let held = self.wave_held();
        let wide = self.desktop.wide;
        let step = chart.step;
        let total = chart.times.len();
        let hz = if self.desktop.demo.is_some() {
            Some(5.)
        } else if chart.elapsed() > 0 {
            Some((total - 1) as f64 * 1000. / chart.elapsed() as f64)
        } else {
            None
        };
        v_flex()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(p.surface))
            .text_color(rgb(p.fg))
            .when(!wide, |s| {
                s.child(
                    h_flex()
                        .w_full()
                        .h(px(57.))
                        .flex_shrink_0()
                        .gap(px(10.))
                        .px(px(22.))
                        .border_b_1()
                        .border_color(rgb(p.line))
                        .child(
                            h_flex()
                                .relative()
                                .h_full()
                                .gap(px(20.))
                                .child(motion::indicator(
                                    "wave-kind",
                                    if step { 48. } else { 0. },
                                    28.,
                                    p.active,
                                    cx,
                                ))
                                .children(["曲线", "阶梯"].into_iter().enumerate().map(
                                    |(i, label)| {
                                        let chosen = step == (i == 1);
                                        button(("shape", i), label)
                                            .h_full()
                                            .w(px(28.))
                                            .text_size(px(14.))
                                            .aria_selected(chosen)
                                            .text_color(rgb(if chosen { p.active } else { p.sub }))
                                            .when(chosen, |s| s.font_weight(FontWeight::SEMIBOLD))
                                            .child(label)
                                            .on_click(cx.listener(move |m, _, _, cx| {
                                                m.desktop.scope.step = i == 1;
                                                cx.notify()
                                            }))
                                    },
                                )),
                        )
                        .child(spacer())
                        .child(self.time_range(false, cx))
                        .when(!prefs.pinned("wave", "holdWave"), |s| {
                            s.child(
                                button("wave-hold", "暂停或继续波形")
                                    .h(px(34.))
                                    .px(px(13.))
                                    .border_1()
                                    .border_color(rgb(p.input))
                                    .hover(|s| s.bg(rgb(p.soft)))
                                    .child(icon(if held { PLAY } else { PAUSE }, 16., p.fg))
                                    .child(if held { "继续" } else { "暂停" })
                                    .on_click(
                                        cx.listener(|m, _, w, cx| m.action("holdWave", w, cx)),
                                    ),
                            )
                        })
                        .when(!prefs.pinned("wave", "csv"), |s| {
                            s.child(
                                button("wave-csv", "导出 CSV")
                                    .h(px(34.))
                                    .px(px(14.))
                                    .bg(rgb(BRAND))
                                    .text_color(rgb(0xffffff))
                                    .hover(|s| s.bg(rgb(0x1845c7)))
                                    .child(icon(DOWNLOAD, 16., 0xffffff))
                                    .child("导出 CSV")
                                    .on_click(cx.listener(|m, _, _, cx| m.export_wave(cx))),
                            )
                        }),
                )
            })
            .when(!wide && !chart.lines.is_empty(), |s| {
                s.child(self.tracks(&chart, width, cx))
            })
            .child(
                h_flex()
                    .h(px(53.))
                    .px(px(22.))
                    .gap(px(14.))
                    .flex_shrink_0()
                    .child(self.legend(&chart, false, cx))
                    .child(spacer())
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(p.sub))
                            .text_size(px(13.))
                            .child(if held {
                                "已暂停"
                            } else if self.state.connected() {
                                "实时采集"
                            } else {
                                "串口已断开"
                            }),
                    )
                    .child(
                        tool(
                            "wave-expand",
                            if wide {
                                IconName::Minimize2
                            } else {
                                IconName::Maximize2
                            },
                            "切换最大化波形",
                            p.sub,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MonitorEvent::ToggleWide))),
                    ),
            )
            .child(self.plot_area(chart, false, cx))
            .child(
                h_flex()
                    .w_full()
                    .h(px(42.))
                    .mt(px(9.))
                    .px(px(22.))
                    .gap(px(20.))
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .font_family(MONO)
                    .text_size(px(12.))
                    .text_color(rgb(p.sub))
                    .child(self.desktop.port.clone())
                    .when_some(hz, |s, hz| s.child(format!("采样率 {:.0} Hz", hz)))
                    .child(format!("采样点 {total}")),
            )
    }
}
