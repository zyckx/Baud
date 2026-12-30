mod content;
use super::*;
use crate::{
    preferences::Preferences,
    ui::{
        controls::{button, spacer, tool},
        icons::*,
        motion::indicator,
        theme::*,
    },
};
use firmware::STM_MODELS;
use gpui::{Div, ExternalPaths, FontWeight, ObjectFit, StyledImage, div, img, px, relative, rgb};
use gpui_kit::component::{
    Disableable, Sizable, checkbox::Checkbox, h_flex, input::Input, switch::Switch,
    tooltip::Tooltip, v_flex,
};

#[derive(Clone, Copy)]
struct Metrics {
    pad: f32,
    side: f32,
    body: f32,
    height: f32,
    narrow: bool,
    stacked: bool,
    short: bool,
}

impl Render for FlashView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = Metrics::new(window);
        let p = palette(cx);
        let head = self.tabs(m, cx);
        let content = v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(self.list(m, cx))
            .child(self.logs(m, cx))
            .child(self.footer(m, cx));
        let side = self.board(m, cx);
        let body = if m.stacked {
            v_flex().child(head).child(side).child(content)
        } else {
            h_flex()
                .items_stretch()
                .child(
                    v_flex()
                        .min_w_0()
                        .h_full()
                        .flex_1()
                        .child(head)
                        .child(content),
                )
                .child(side)
        };
        body.size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(p.surface))
            .text_color(rgb(p.fg))
            .text_size(px(13.))
    }
}

impl Metrics {
    fn new(window: &Window) -> Self {
        let viewport = window.viewport_size();
        let width = viewport.width.as_f32();
        let height = viewport.height.as_f32();
        let narrow = width <= 1000.;
        let stacked = width <= 792. && height >= 730.;
        let pad = if narrow { 17. } else { 24. };
        let side = if stacked {
            0.
        } else if narrow {
            262.
        } else {
            (width * 0.255).clamp(312., 390.)
        };
        Self {
            pad,
            side,
            body: width - side - 2. * pad,
            height,
            narrow,
            stacked,
            short: height <= 750.,
        }
    }
    fn head(self) -> Div {
        h_flex()
            .w_full()
            .flex_shrink_0()
            .px(px(self.pad))
            .h(px(if self.short { 46. } else { 56. }))
            .gap(px(8.))
    }
    fn cell(self, n: usize) -> Div {
        let widths = if self.narrow {
            [16., 0., 104., 76., 61., 25.]
        } else {
            [
                17.,
                0.,
                self.body * 0.21,
                self.body * 0.15,
                self.body * 0.14,
                30.,
            ]
        };
        if n == 1 {
            div().flex_1().min_w_0()
        } else {
            div().w(px(widths[n])).flex_shrink_0()
        }
    }
    fn row(self, p: Palette) -> Div {
        h_flex()
            .w_full()
            .flex_shrink_0()
            .px(px(self.pad))
            .gap(px(if self.narrow { 8. } else { 12. }))
            .border_b_1()
            .border_color(rgb(p.line))
            .text_size(px(if self.narrow { 12. } else { 13. }))
    }
}

fn title(icon_name: IconName, label: &'static str, p: Palette) -> Div {
    h_flex()
        .gap(px(8.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(15.))
        .text_color(rgb(p.fg))
        .child(icon(icon_name, 17., p.sub))
        .child(label)
}

fn field_row(label: &'static str, value: impl IntoElement, p: Palette) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .gap(px(8.))
        .child(div().text_color(rgb(p.sub)).child(label))
        .child(value)
}

fn dropdown<T: Copy + PartialEq>(choice: &Choice<T>, width: f32, disabled: bool) -> Div {
    // Kit sizes the inner trigger; the outer select entity otherwise fills the entire row.
    div().w(px(width)).h(px(32.)).flex_shrink_0().child(
        choice
            .select()
            .small()
            .h(px(32.))
            .font_family(MONO)
            .font_weight(FontWeight::NORMAL)
            .text_size(px(13.))
            .disabled(disabled),
    )
}

impl FlashView {
    fn target_picker(&self, m: Metrics, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let owner = cx.entity();
        let targets = self.targets.clone();
        let label = if self.scanning {
            "查找中…"
        } else if !self.target.is_empty() {
            &self.target
        } else if self.swd(cx) {
            "选择探针"
        } else {
            "选择串口"
        };
        let trigger = button("flash-target", label.to_owned())
            .h(px(32.))
            .px(px(8.))
            .w(px(if m.body < 540. {
                92.
            } else if self.swd(cx) {
                205.
            } else {
                142.
            }))
            .justify_between()
            .border_1()
            .border_color(rgb(p.line))
            .child(div().min_w_0().truncate().child(label.to_owned()))
            .child(icon(CHEVRON, 14., p.sub));
        if self.busy() || targets.is_empty() {
            return trigger.cursor_default().tab_stop(false).into_any_element();
        }
        gpui_kit::base::Popover::new("flash-target-menu")
            .anchor(gpui::Anchor::TopRight)
            .offset(px(5.))
            .trigger_with(move |_, _, _| trigger.into_any_element())
            .content(move |_, _, cx| {
                let popup = cx.weak_entity();
                let menu = v_flex()
                    .id("flash-target-options")
                    .w(px(292.))
                    .max_h(px(245.))
                    .overflow_y_scroll()
                    .p(px(4.))
                    .bg(rgb(p.surface))
                    .border_1()
                    .border_color(rgb(p.line))
                    .rounded(px(5.))
                    .shadow_md()
                    .children(targets.into_iter().enumerate().map(|(i, port)| {
                        let owner = owner.clone();
                        let popup = popup.clone();
                        let active = owner.read(cx).target == port.name;
                        button(("flash-port", i), port.label.clone())
                            .w_full()
                            .justify_start()
                            .px(px(8.))
                            .h(px(32.))
                            .when(active, |s| s.bg(rgb(p.wash)).text_color(rgb(p.active)))
                            .hover(|s| s.bg(rgb(p.soft)))
                            .child(div().truncate().child(port.label))
                            .on_click(move |_, w, cx| {
                                let _ = popup.update(cx, |v, cx| v.dismiss(w, cx));
                                owner.update(cx, |view, cx| {
                                    if view.target != port.name {
                                        view.target = port.name.clone();
                                        view.detected = None;
                                        view.refresh(cx);
                                    }
                                });
                            })
                    }));
                crate::ui::motion::menu(menu)
            })
            .into_any_element()
    }

    fn tabs(&self, m: Metrics, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let disabled = self.busy();
        m.head()
            .child(
                h_flex()
                    .relative()
                    .h_full()
                    .gap(px(20.))
                    .children(
                        ["ESP32", "STM32"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| {
                                let active = i == self.family;
                                let model = self.families[i].model;
                                button(("flash-family", i), label)
                                    .h_full()
                                    .w(px(if i == 0 { 41. } else { 47. }))
                                    .aria_selected(active)
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(if active { p.active } else { p.sub }))
                                    .hover(|s| s.text_color(rgb(p.active)))
                                    .child(label)
                                    .when(!disabled, |s| {
                                        s.on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.choose(model, cx)
                                            }),
                                        )
                                    })
                            }),
                    )
                    .child(indicator(
                        "flash-tab",
                        if self.stm() { 61. } else { 0. },
                        if self.stm() { 47. } else { 41. },
                        p.active,
                        cx,
                    )),
            )
            .child(spacer())
            .child(self.target_picker(m, cx))
            .child(
                tool("flash-scan", IconName::RefreshCw, "刷新设备", p.sub)
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, _, cx| this.scan(cx))),
            )
            .when(!self.stm(), |s| {
                s.child(
                    button("flash-detect", "识别芯片")
                        .h(px(32.))
                        .px(px(7.))
                        .text_color(rgb(p.active))
                        .child("识别")
                        .when(disabled || self.target.is_empty(), |b| {
                            b.opacity(0.48).cursor_default().tab_stop(false)
                        })
                        .when(!disabled && !self.target.is_empty(), |b| {
                            b.hover(|s| s.bg(rgb(p.wash))).on_click(
                                cx.listener(|this, _, window, cx| this.detect(window, cx)),
                            )
                        }),
                )
            })
            .child(
                button("flash-add", "添加固件")
                    .px(px(10.))
                    .h(px(32.))
                    .bg(rgb(p.wash))
                    .text_color(rgb(p.active))
                    .child(icon(PLUS, 16., p.active))
                    .child("添加固件")
                    .tooltip({
                        let hint = self.import_hint();
                        move |w, cx| Tooltip::new(hint).build(w, cx)
                    })
                    .when(disabled, |b| {
                        b.opacity(0.48).cursor_default().tab_stop(false)
                    })
                    .when(!disabled, |b| {
                        b.hover(|s| s.bg(rgb(p.line))).on_click(
                            cx.listener(|this, _, window, cx| this.import(None, window, cx)),
                        )
                    }),
            )
    }

    fn import_hint(&self) -> &'static str {
        if self.stm() {
            "添加或拖入 .bin 或 .hex 固件"
        } else {
            "添加或拖入 .bin 固件"
        }
    }

    fn board(&self, m: Metrics, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let f = self.current();
        let model = f.model;
        let swd = self.swd(cx);
        let disabled = self.busy();
        let tight = m.height < 675.;
        let spacing = if tight {
            6.
        } else if m.short {
            12.
        } else {
            17.
        };
        let padding = if tight {
            8.
        } else if m.short {
            16.
        } else {
            22.
        };
        let select_width = if self.stm() { 145. } else { 114. };
        let mono = |s: &str| div().font_family(MONO).child(s.to_owned());
        let board_width = if m.stacked {
            205.
        } else {
            (m.side - 2. * m.pad).min(300.)
        };
        let board_height = if m.stacked {
            82.
        } else if tight {
            82. + 0.4 * (m.height - 550.)
        } else {
            (m.height * 0.21).clamp(114., 194.)
        };
        let board = h_flex()
            .h(px(board_height))
            .justify_center()
            .flex_shrink_0()
            .when(m.stacked, |s| s.w(px(240.)))
            .child(
                img(self.boards[model.min(3)].clone())
                    .object_fit(ObjectFit::Contain)
                    .w(px(board_width))
                    .h(px(board_height)),
            );
        let facts = v_flex()
            .flex_shrink_0()
            .px(px(m.pad))
            .gap(px(if m.stacked { 5. } else { spacing }))
            .py(px(if m.stacked { 0. } else { padding }))
            .when(m.stacked, |s| s.flex_1())
            .child(field_row(
                "芯片型号",
                dropdown(&f.device, select_width, disabled),
                p,
            ))
            .child(field_row(
                "Flash 容量",
                mono(&self.capacity().map(size).unwrap_or_else(|| "待识别".into())),
                p,
            ))
            .when(self.stm() && !m.stacked, |s| {
                s.child(field_row("内核", mono(STM_MODELS[model - 3].0), p))
            });
        let params = if m.stacked {
            h_flex().justify_between()
        } else {
            v_flex()
        };
        let setting = |label: &'static str, widget: Div| {
            if m.stacked {
                widget
            } else {
                field_row(label, widget, p)
            }
        };
        let config = params
            .w_full()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(p.line))
            .px(px(m.pad))
            .py(px(if m.stacked { 8. } else { padding }))
            .gap(px(if m.stacked {
                8.
            } else if tight {
                7.
            } else if self.stm() {
                14.
            } else if m.short {
                12.
            } else {
                20.
            }))
            .when(!m.stacked, |s| s.child(title(SLIDERS, "烧录参数", p)))
            .when(self.stm(), |s| {
                s.child(setting(
                    "烧录方式",
                    dropdown(&self.interface, select_width, disabled),
                ))
            })
            .when(swd, |s| {
                s.child(setting(
                    "SWD 频率",
                    dropdown(
                        &self.speed,
                        if m.stacked { 115. } else { select_width },
                        disabled,
                    ),
                ))
            })
            .when(!swd, |s| {
                s.child(setting(
                    "波特率",
                    dropdown(
                        &f.baud,
                        if m.stacked { 105. } else { select_width },
                        disabled,
                    ),
                ))
            })
            .child(setting(
                "擦除方式",
                dropdown(
                    &f.erase,
                    if m.stacked { 110. } else { select_width },
                    disabled,
                ),
            ))
            .children(
                [
                    ("写入后校验", f.verify),
                    (
                        if self.stm() && !swd {
                            "完成后运行"
                        } else {
                            "完成后复位"
                        },
                        f.reset,
                    ),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (label, checked))| {
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap(px(7.))
                        .child(label)
                        .child(
                            Switch::new(("flash-toggle", i))
                                .small()
                                .checked(checked)
                                .disabled(disabled)
                                .accessibility_label(label)
                                .on_change(cx.listener(move |this, value: &bool, _, cx| {
                                    if i == 0 {
                                        this.current_mut().verify = *value
                                    } else {
                                        this.current_mut().reset = *value
                                    }
                                    cx.notify();
                                })),
                        )
                }),
            );
        let side = v_flex()
            .id("flash-device")
            .bg(rgb(p.soft))
            .text_size(px(13.))
            .flex_shrink_0()
            .overflow_y_scroll()
            .border_color(rgb(p.line));
        if m.stacked {
            side.w_full()
                .border_b_1()
                .pt(px(9.))
                .gap(px(9.))
                .child(h_flex().child(board).child(facts))
        } else {
            side.w(px(m.side))
                .h_full()
                .border_l_1()
                .child(m.head().child(title(IconName::Cpu, "目标芯片", p)))
                .child(board)
                .child(facts)
        }
        .child(config)
    }
}
