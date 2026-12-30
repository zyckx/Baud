use super::MonitorView;
use crate::ui::{controls::*, icons::*, theme::*};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use gpui_kit::component::h_flex;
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
    pub(super) fn status(&self, narrow: bool, inset: f32, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        h_flex()
            .w_full()
            .h(px(37.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(p.line))
            .px(px(inset))
            .gap(px(6.))
            .font_family(MONO)
            .text_size(px(12.))
            .text_color(rgb(p.fg))
            .children(
                self.monitor
                    .counters()
                    .into_iter()
                    .enumerate()
                    .map(|(i, count)| {
                        let (arrow, color, dir) = if i == 0 {
                            (DOWN, p.green, "RX")
                        } else {
                            (UP, p.active, "TX")
                        };
                        h_flex()
                            .gap(px(6.))
                            .when(i == 1, |s| {
                                s.child(div().w(px(1.)).h(px(13.)).bg(rgb(p.line)).mx(px(5.)))
                            })
                            .child(icon(arrow, 14., color))
                            .child(div().text_color(rgb(color)).child(dir))
                            .child(format!("{count} B"))
                            .when(!narrow, |s| {
                                s.child(
                                    div()
                                        .text_color(rgb(p.sub))
                                        .child(format!("· {}", rate(self.rates[i]))),
                                )
                            })
                    }),
            )
            .child(
                tool("reset-stats", RESET, "计数清零，保留日志", p.sub)
                    .size(px(23.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.monitor.reset_counters();
                        this.restart_meter(cx);
                        cx.notify();
                    })),
            )
            .child(spacer())
            .when(
                !self.plotting && !self.monitor.selected_rows().is_empty(),
                |s| s.child(self.selection_button(narrow, cx)),
            )
            .when(!narrow, |s| {
                s.child(div().font_family(SANS).text_color(rgb(p.sub)).child(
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
            })
    }
}
