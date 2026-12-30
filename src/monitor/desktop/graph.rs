use super::{MonitorView, samples::Chart};
use crate::{preferences::Preferences, ui::theme::*};
use gpui::{
    App, Bounds, Context, CursorStyle, Div, PathBuilder, Pixels, TextAlign, TextRun, Window,
    canvas, div, fill, font, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba,
    size,
};
use gpui_kit::component::v_flex;

impl MonitorView {
    pub(super) fn plot_area(&self, chart: Chart, mini: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let dark = cx.global::<Preferences>().dark;
        let strip = v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .mx(px(if mini { 14. } else { 18. }))
            .overflow_hidden();
        if chart.lines.is_empty() {
            return strip
                .items_center()
                .justify_center()
                .text_color(rgb(p.sub))
                .text_size(px(13.))
                .child("等待数值行，例如 T:24.5, H:60");
        }
        let hover = self.desktop.hover;
        strip.child(
            div()
                .id(if mini { "scope-plot" } else { "wave-plot" })
                .size_full()
                .cursor(CursorStyle::Crosshair)
                .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| {
                    let x = e.position.x.as_f32();
                    if this.desktop.hover != Some(x) {
                        this.desktop.hover = Some(x);
                        cx.notify()
                    }
                }))
                .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                    if !inside {
                        this.desktop.hover = None;
                        cx.notify()
                    }
                }))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            Painter {
                                window,
                                cx,
                                bounds,
                                p,
                                dark,
                                mini,
                            }
                            .paint(&chart, hover);
                        },
                    )
                    .size_full(),
                ),
        )
    }
}

struct Painter<'a> {
    window: &'a mut Window,
    cx: &'a mut App,
    bounds: Bounds<Pixels>,
    p: Palette,
    dark: bool,
    mini: bool,
}
impl Painter<'_> {
    fn text(&mut self, label: String, x: f32, y: f32, anchor: f32, color: u32) {
        let run = TextRun {
            len: label.len(),
            color: rgb(color).into(),
            font: font(MONO),
            ..Default::default()
        };
        let line = self.window.text_system().shape_line(
            label.into(),
            px(if self.mini { 11. } else { 12. }),
            &[run],
            None,
        );
        let origin = point(
            px((x - line.width.as_f32() * anchor).round()),
            px((y - 8.).round()),
        );
        let _ = line.paint(origin, px(16.), TextAlign::Left, None, self.window, self.cx);
    }

    fn dot(&mut self, x: f32, y: f32, r: f32, color: u32, alpha: u8) {
        self.window.paint_quad(
            fill(
                Bounds::new(point(px(x - r), px(y - r)), size(px(r * 2.), px(r * 2.))),
                rgba((color << 8) | alpha as u32),
            )
            .corner_radii(px(r)),
        );
    }

    fn paint(&mut self, chart: &Chart, hover: Option<f32>) {
        let mini = self.mini;
        let w = self.bounds.size.width.as_f32();
        let h = self.bounds.size.height.as_f32();
        let l = self.bounds.origin.x.as_f32();
        let t = self.bounds.origin.y.as_f32();
        let left = l + if mini { 5. } else { 47. };
        let right = l + w - if mini { 7. } else { 47. };
        let top = t + if mini { 7. } else { 17. };
        let bottom = t + h - if mini { 23. } else { 32. };
        if left >= right || top >= bottom {
            return;
        }
        let x = |i| left + chart.x(i) * (right - left);
        let count_x = if mini { 3 } else { 6 };
        let count_y = if mini { 4 } else { 5 };
        let last = *chart.times.last().unwrap();
        let mut grid = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(4.)]);
        let active = || chart.lines.iter().enumerate().filter(|(_, c)| c.active);
        for i in 0..=count_y {
            let ratio = i as f32 / count_y as f32;
            let y = (top + (bottom - top) * ratio).round() + 0.5;
            grid.move_to(point(px(left), px(y)));
            grid.line_to(point(px(right), px(y)));
            if !mini {
                for (axis, (index, c)) in active().take(2).enumerate() {
                    let v = c.high - (c.high - c.low) * ratio as f64;
                    let label = if c.unit == "V" {
                        format!("{v:.2}")
                    } else {
                        format!("{v:.1}").trim_end_matches(".0").to_string()
                    };
                    self.text(
                        label,
                        if axis == 0 { left - 7. } else { right + 7. },
                        y,
                        if axis == 0 { 1. } else { 0. },
                        c.color(index, self.dark),
                    );
                }
            }
        }
        for i in 0..=count_x {
            let ratio = i as f32 / count_x as f32;
            let x = (left + (right - left) * ratio).round() + 0.5;
            grid.move_to(point(px(x), px(top)));
            grid.line_to(point(px(x), px(bottom)));
            let offset = (chart.seconds * 1000 * (count_x - i) / count_x) as i64;
            let label = if !mini {
                chart.label(last - offset, false)
            } else if i == count_x {
                "现在".into()
            } else {
                format!("−{}s", offset / 1000)
            };
            self.text(
                label,
                x,
                t + h - 9.,
                if i == 0 {
                    0.
                } else if i == count_x {
                    1.
                } else {
                    0.5
                },
                self.p.sub,
            );
        }
        if let Ok(path) = grid.build() {
            self.window
                .paint_path(path, rgb(if self.dark { 0x32435a } else { 0xd6deea }));
        }
        let hover = hover
            .filter(|x| *x >= left && *x <= right)
            .map(|v| chart.nearest((v - left) / (right - left)));
        let mut tip = Vec::new();
        for (index, c) in active() {
            let color = c.color(index, self.dark);
            let y = |v: f64| bottom - ((v - c.low) / (c.high - c.low)) as f32 * (bottom - top);
            let line_points = c
                .points
                .iter()
                .map(|&(i, v)| point(px(x(i)), px(y(v))))
                .collect::<Vec<_>>();
            let first = line_points[0];
            let end = *line_points.last().unwrap();
            if line_points.len() > 1 {
                let mut line = PathBuilder::stroke(px(if mini { 1.85 } else { 2. }));
                let mut area = PathBuilder::fill();
                for builder in [&mut area, &mut line] {
                    builder.move_to(first);
                    for i in 1..line_points.len() {
                        let current = line_points[i];
                        let prev = line_points[i - 1];
                        if chart.step {
                            builder.line_to(point(current.x, prev.y));
                            builder.line_to(current);
                        } else {
                            let offset = (current.x - prev.x) / 3.;
                            let before = line_points[i.saturating_sub(2)].y;
                            let after = line_points[(i + 1).min(line_points.len() - 1)].y;
                            builder.cubic_bezier_to(
                                current,
                                point(prev.x + offset, prev.y + (current.y - before) / 6.),
                                point(current.x - offset, current.y - (after - prev.y) / 6.),
                            );
                        }
                    }
                }
                area.line_to(point(end.x, px(bottom)));
                area.line_to(point(first.x, px(bottom)));
                area.close();
                if let Ok(path) = area.build() {
                    self.window.paint_path(
                        path,
                        linear_gradient(
                            180.,
                            linear_color_stop(rgba((color << 8) | 24), 0.),
                            linear_color_stop(rgba(color << 8), 1.),
                        ),
                    );
                }
                if let Ok(path) = line.build() {
                    self.window.paint_path(path, rgb(color));
                }
            }
            self.dot(end.x.as_f32(), end.y.as_f32(), 5.5, color, 42);
            self.dot(end.x.as_f32(), end.y.as_f32(), 2.9, color, 255);
            if let Some(i) = hover
                && let Ok(j) = c.points.binary_search_by_key(&i, |pt| pt.0)
            {
                let value = c.points[j].1;
                self.dot(x(i), y(value), 4., self.p.surface, 255);
                self.dot(x(i), y(value), 3., color, 255);
                tip.push((color, format!("{} {} {}", c.name, c.value(value), c.unit)));
            }
        }
        if let Some(i) = hover {
            let x = x(i);
            let mut cross = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(4.)]);
            cross.move_to(point(px(x), px(top)));
            cross.line_to(point(px(x), px(bottom)));
            if let Ok(path) = cross.build() {
                self.window.paint_path(path, rgb(0x99b8cc))
            }
            let width = 149.;
            let x = if x + width + 13. > l + w {
                (x - width - 13.).max(l)
            } else {
                x + 13.
            };
            let y = t + 3.;
            self.window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(x), px(y)),
                        size(px(width), px(32. + 20. * tip.len() as f32)),
                    ),
                    rgb(self.p.surface),
                )
                .corner_radii(px(4.))
                .border_widths(px(1.))
                .border_color(rgb(self.p.line)),
            );
            self.text(
                chart.label(chart.times[i], true),
                x + 11.,
                y + 15.,
                0.,
                self.p.sub,
            );
            for (j, (color, label)) in tip.into_iter().enumerate() {
                let ty = y + 35. + j as f32 * 20.;
                self.dot(x + 13., ty, 3., color, 255);
                self.text(label, x + 23., ty, 0., self.p.fg);
            }
        }
    }
}
