use super::*;
use crate::{icons::*, transport::Parity};
use gpui::{
    Anchor, AnyElement, ClipboardItem, Div, ElementId, Focusable, FontWeight, KeyDownEvent, Role,
    Stateful, div, list, rgb, rgba,
};
use gpui_base::{Input, Popover, Textarea, Theme, ThemeAppearance, h_flex, v_flex};

const MONO: &str = "IBM Plex Mono";
const SANS: &str = "Serial UI";
const TEAL: u32 = 0x087e72;
const TEAL_HOVER: u32 = 0x056b61;
const TERM: u32 = 0x111c29;
const RULE: u32 = 0x2a3948;
const DIM: u32 = 0x96aabf;
const RX: u32 = 0x5cdbc5;
const TX: u32 = 0xffb779;
const INK: u32 = 0xe5edf6;

#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    surface: u32,
    line: u32,
    input: u32,
    fg: u32,
    sub: u32,
    soft: u32,
    active: u32,
    wash: u32,
}

const LIGHT: Palette = Palette {
    bg: 0xf2f5f8,
    surface: 0xffffff,
    line: 0xdde4ea,
    input: 0xcfd9e1,
    fg: 0x1b2a3a,
    sub: 0x586c7f,
    soft: 0xf0f4f7,
    active: TEAL,
    wash: 0xe1f5f0,
};

const DARK: Palette = Palette {
    bg: 0x0c131d,
    surface: 0x192534,
    line: 0x304052,
    input: 0x425568,
    fg: 0xe2ebf4,
    sub: 0xa9bbce,
    soft: 0x26364a,
    active: RX,
    wash: 0x173f40,
};

struct Tip(&'static str);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded(px(6.))
            .bg(rgb(0x263646))
            .text_color(rgb(0xffffff))
            .text_size(px(12.))
            .px(px(10.))
            .py(px(6.))
            .shadow_md()
            .child(self.0)
    }
}

fn button(id: impl Into<ElementId>, label: impl Into<gpui::SharedString>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_stop(true)
        .justify_center()
        .flex_shrink_0()
        .gap(px(7.))
        .rounded(px(7.))
        .cursor_pointer()
        .whitespace_nowrap()
        .focus_visible(|s| s.border_1().border_color(rgb(0x35bfae)))
}

fn tool(id: &'static str, path: &'static str, label: &'static str, color: u32) -> Stateful<Div> {
    button(id, label)
        .size(px(30.))
        .child(icon(path, 17., color))
        .hover(|s| s.bg(rgba(0x93a7be26)))
        .tooltip(move |_, cx| cx.new(|_| Tip(label)).into())
}

fn spacer() -> Div {
    div().flex_1()
}

fn heading(path: &'static str, title: &'static str, p: Palette) -> Div {
    h_flex()
        .gap(px(9.))
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon(path, 18., p.active))
        .child(title)
}

fn panel(p: Palette) -> Div {
    v_flex()
        .bg(rgb(p.surface))
        .border_1()
        .border_color(rgb(p.line))
        .rounded(px(12.))
}

fn field(label: &'static str, control: impl IntoElement, p: Palette) -> Div {
    v_flex()
        .gap(px(6.))
        .flex_1()
        .min_w_0()
        .child(div().text_size(px(13.)).text_color(rgb(p.sub)).child(label))
        .child(control)
}

fn input_box(p: Palette) -> Div {
    h_flex()
        .h(px(36.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(p.input))
        .bg(rgb(p.surface))
        .px(px(10.))
        .text_size(px(14.))
        .gap(px(6.))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    #[cfg(not(target_family = "wasm"))]
    Port,
    Baud,
    Bits,
    Stop,
    Parity,
    Flow,
    Ending,
}

impl Terminal {
    fn palette(&self) -> Palette {
        if self.dark { DARK } else { LIGHT }
    }

    fn select(&self, menu: Menu, cx: &Context<Self>) -> AnyElement {
        let p = self.palette();
        let labels = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (id, label, choices, current, width) = match menu {
            #[cfg(not(target_family = "wasm"))]
            Menu::Port => (
                "port",
                "串口",
                self.ports.clone(),
                self.port.clone().unwrap_or_else(|| "未发现串口".into()),
                220.,
            ),
            Menu::Baud => (
                "baud",
                "常用波特率",
                labels(&[
                    "1200", "2400", "4800", "9600", "19200", "38400", "57600", "115200", "230400",
                    "460800", "921600", "1000000", "2000000",
                ]),
                self.baud.read(cx).value().to_string(),
                145.,
            ),
            Menu::Bits => (
                "bits",
                "数据位",
                labels(&["7", "8"]),
                self.settings.bits.to_string(),
                106.,
            ),
            Menu::Stop => (
                "stop",
                "停止位",
                labels(&["1", "2"]),
                self.settings.stop.to_string(),
                106.,
            ),
            Menu::Parity => (
                "parity",
                "校验位",
                Parity::ALL.iter().map(|v| v.label().to_owned()).collect(),
                self.settings.parity.label().into(),
                114.,
            ),
            Menu::Flow => (
                "flow",
                "流控",
                labels(&["无", "RTS/CTS"]),
                if self.settings.hardware_flow {
                    "RTS/CTS"
                } else {
                    "无"
                }
                .into(),
                116.,
            ),
            Menu::Ending => (
                "ending",
                "结束符",
                Ending::ALL.iter().map(|v| v.label().to_owned()).collect(),
                self.ending.label().into(),
                113.,
            ),
        };
        let enabled = menu == Menu::Ending || self.state == State::Idle;
        let trigger = if menu == Menu::Baud {
            button(id, label)
                .size(px(26.))
                .child(icon(CHEVRON, 15., p.sub))
                .hover(|s| s.bg(rgb(p.soft)))
        } else {
            input_box(p)
                .id(id)
                .role(Role::Button)
                .aria_label(format!("{label} {current}"))
                .tab_stop(enabled)
                .w_full()
                .cursor_pointer()
                .justify_between()
                .focus_visible(|s| s.border_color(rgb(p.active)))
                .when(menu == Menu::Ending, |s| s.h(px(30.)).text_size(px(13.)))
                .when(enabled, |s| s.hover(|s| s.border_color(rgb(p.active))))
                .child(
                    div()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(current.clone()),
                )
                .child(icon(CHEVRON, 15., p.sub))
        };
        if !enabled || choices.is_empty() {
            return trigger.cursor_default().opacity(0.68).into_any_element();
        }
        let view = cx.weak_entity();
        Popover::new(("menu", menu as usize))
            .when(menu != Menu::Baud, |s| s.w_full())
            .anchor(if menu == Menu::Baud {
                Anchor::TopRight
            } else if menu == Menu::Ending {
                Anchor::BottomLeft
            } else {
                Anchor::TopLeft
            })
            .offset(px(4.))
            .trigger_with(move |_, _, _| trigger.into_any_element())
            .content(move |_, _, cx| {
                let state = cx.weak_entity();
                v_flex()
                    .id(("choices", menu as usize))
                    .w(px(width))
                    .max_h(px(272.))
                    .overflow_y_scroll()
                    .rounded(px(9.))
                    .bg(rgb(p.surface))
                    .border_1()
                    .border_color(rgb(p.line))
                    .shadow_lg()
                    .p(px(4.))
                    .text_size(px(13.))
                    .text_color(rgb(p.fg))
                    .font_family(SANS)
                    .children(choices.into_iter().enumerate().map(|(i, value)| {
                        let selected = value == current;
                        let popup = state.clone();
                        let view = view.clone();
                        button((id, i), value.clone())
                            .h(px(31.))
                            .w_full()
                            .justify_between()
                            .px(px(9.))
                            .when(selected, |el| el.bg(rgb(p.wash)).text_color(rgb(p.active)))
                            .hover(|s| s.bg(rgb(p.soft)))
                            .child(div().overflow_hidden().text_ellipsis().child(value.clone()))
                            .when(selected, |el| el.child(icon(CHECK, 15., p.active)))
                            .on_click(move |_, window, cx| {
                                let _ = popup.update(cx, |popup, cx| popup.dismiss(window, cx));
                                let _ = view.update(cx, |this, cx| {
                                    match menu {
                                        #[cfg(not(target_family = "wasm"))]
                                        Menu::Port => this.port = Some(value.clone()),
                                        Menu::Baud => this.baud.update(cx, |input, cx| {
                                            input.set_value(value.clone(), window, cx)
                                        }),
                                        Menu::Bits => this.settings.bits = [7, 8][i],
                                        Menu::Stop => this.settings.stop = [1, 2][i],
                                        Menu::Parity => this.settings.parity = Parity::ALL[i],
                                        Menu::Flow => this.settings.hardware_flow = i != 0,
                                        Menu::Ending => {
                                            this.ending = Ending::ALL[i];
                                            this.timer = None;
                                        }
                                    }
                                    cx.notify();
                                });
                            })
                    }))
            })
            .into_any_element()
    }

    fn header(&self, compact: bool, slim: bool, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let looped = self.state == State::Loopback;
        let available = self.state == State::Idle || looped;
        let connected = self.state.connected();
        let dot = if connected { p.active } else { p.sub };
        h_flex()
            .w_full()
            .h(px(if slim { 50. } else { 62. }))
            .flex_shrink_0()
            .gap(px(10.))
            .px(px(if slim { 12. } else { 22. }))
            .bg(rgb(p.surface))
            .border_b_1()
            .border_color(rgb(p.line))
            .child(
                h_flex()
                    .size(px(33.))
                    .rounded(px(9.))
                    .justify_center()
                    .bg(rgb(TEAL))
                    .child(icon(SIGNAL, 24., 0xffffff)),
            )
            .child(
                div()
                    .font_family("IBM Plex Sans")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(19.))
                    .child("Serial GPUI"),
            )
            .when(!slim, |s| {
                s.child(div().mx(px(5.)).w(px(1.)).h(px(20.)).bg(rgb(p.line)))
                    .child(
                        h_flex()
                            .gap(px(7.))
                            .text_color(rgb(dot))
                            .text_size(px(13.))
                            .child(div().size(px(7.)).bg(rgb(dot)).rounded_full())
                            .child(self.state.label())
                            .when(self.state == State::Online, |s| {
                                s.child(
                                    div()
                                        .font_family(MONO)
                                        .child(self.port.clone().unwrap_or_default()),
                                )
                            }),
                    )
            })
            .child(spacer())
            .when(compact, |el| {
                el.child(
                    tool("settings", SLIDERS, "串口设置", p.sub).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.show_settings = !this.show_settings;
                            cx.notify();
                        },
                    )),
                )
            })
            .child(
                button(
                    "loop",
                    if looped {
                        "退出回环"
                    } else {
                        "回环测试"
                    },
                )
                .h(px(32.))
                .px(px(11.))
                .border_1()
                .border_color(rgb(if looped { p.active } else { p.input }))
                .text_size(px(13.))
                .text_color(rgb(if looped { p.active } else { p.fg }))
                .child(icon(REPEAT, 16., if looped { p.active } else { p.sub }))
                .child(if looped {
                    "退出回环"
                } else {
                    "回环测试"
                })
                .when(available, |s| {
                    s.hover(|s| s.bg(rgb(p.wash)))
                        .on_click(cx.listener(|this, _, _, cx| this.loopback(cx)))
                })
                .when(!available, |s| s.cursor_default().opacity(0.45)),
            )
            .when(!slim, |s| {
                s.child(
                    tool(
                        "theme",
                        if self.dark { SUN } else { MOON },
                        "切换明暗主题",
                        p.sub,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dark = !this.dark;
                        let p = this.palette();
                        let theme = Theme::global_mut(cx);
                        theme.appearance = if this.dark {
                            ThemeAppearance::Dark
                        } else {
                            ThemeAppearance::Light
                        };
                        theme.tokens.colors.foreground = rgb(p.fg).into();
                        theme.tokens.colors.muted_foreground = rgb(p.sub).into();
                        theme.tokens.colors.surface = rgb(p.surface).into();
                        theme.tokens.colors.selection = rgba(0x1bab9955).into();
                        cx.refresh_windows();
                    })),
                )
            })
            .when(!compact, |s| {
                s.child(
                    tool("repo", CODE, "在 GitHub 查看源码", p.sub)
                        .on_click(|_, _, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY"))),
                )
            })
    }

    fn settings(&self, drawer: bool, cx: &Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let idle = self.state == State::Idle;
        let connected = self.state.connected();
        let busy = !idle && !connected;
        #[cfg(not(target_family = "wasm"))]
        let port = self.select(Menu::Port, cx);
        #[cfg(target_family = "wasm")]
        let port = input_box(p)
            .id("port")
            .role(Role::Button)
            .aria_label("选择串口")
            .tab_stop(idle)
            .justify_between()
            .when(idle, |s| {
                s.cursor_pointer()
                    .focus_visible(|s| s.border_color(rgb(p.active)))
                    .hover(|s| s.border_color(rgb(p.active)))
                    .on_click(cx.listener(|this, _, _, cx| this.choose(false, cx)))
            })
            .when(!idle, |s| s.opacity(0.68))
            .child(self.port.clone().unwrap_or_else(|| "选择串口".into()))
            .child(icon(CHEVRON, 15., p.sub))
            .into_any_element();
        let baud = input_box(p)
            .pr(px(4.))
            .justify_between()
            .when(idle, |s| {
                s.child(div().flex_1().min_w_0().child(Input::new(&self.baud)))
                    .child(self.select(Menu::Baud, cx))
            })
            .when(!idle, |s| s.opacity(0.68).child(self.baud.read(cx).value()));
        let mut title = h_flex()
            .h(px(25.))
            .child(heading(SLIDERS, "串口设置", p))
            .child(spacer());
        #[cfg(not(target_family = "wasm"))]
        if idle {
            title = title.child(
                tool("refresh", REFRESH, "刷新串口", p.sub)
                    .on_click(cx.listener(|_, _, _, cx| Self::refresh(true, cx))),
            );
        }
        if drawer {
            title = title.child(tool("close-settings", X, "关闭设置", p.sub).on_click(
                cx.listener(|this, _, _, cx| {
                    this.show_settings = false;
                    cx.notify();
                }),
            ));
        }
        let label = if connected {
            "断开连接"
        } else if busy {
            self.state.label()
        } else {
            "打开串口"
        };
        let config = v_flex()
            .gap(px(14.))
            .p(px(18.))
            .child(title)
            .child(field("串口", port, p))
            .child(field("波特率", baud, p))
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(field("数据位", self.select(Menu::Bits, cx), p))
                    .child(field("停止位", self.select(Menu::Stop, cx), p)),
            )
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(field("校验位", self.select(Menu::Parity, cx), p))
                    .child(field("流控", self.select(Menu::Flow, cx), p)),
            )
            .child(
                button("connect", label)
                    .h(px(39.))
                    .w_full()
                    .mt(px(3.))
                    .text_color(rgb(0xffffff))
                    .font_weight(FontWeight::SEMIBOLD)
                    .bg(rgb(if connected { 0xba4a4a } else { TEAL }))
                    .when(!busy, |s| {
                        s.hover(|s| s.bg(rgb(if connected { 0xa53b3b } else { TEAL_HOVER })))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_connection(cx)))
                    })
                    .when(busy, |s| s.opacity(0.55).cursor_default())
                    .child(icon(if connected { UNPLUG } else { CABLE }, 17., 0xffffff))
                    .child(label),
            );
        let quick = v_flex()
            .px(px(18.))
            .py(px(16.))
            .gap(px(9.))
            .border_t_1()
            .border_color(rgb(p.line))
            .child(
                h_flex()
                    .child(heading(BOLT, "快捷指令", p))
                    .child(spacer())
                    .child(
                        tool("save-cmd", PLUS, "添加编辑框中的指令", p.sub)
                            .on_click(cx.listener(|this, _, _, cx| this.save_command(cx))),
                    ),
            )
            .when(self.commands.is_empty(), |s| {
                s.child(div().text_color(rgb(p.sub)).child("暂无指令"))
            })
            .children(self.commands.iter().enumerate().map(|(i, cmd)| {
                let title = cmd.text.replace(['\n', '\r'], " ");
                let description = format!("填入 {} · {}", title, cmd.ending.label());
                h_flex()
                    .w_full()
                    .gap(px(2.))
                    .rounded(px(7.))
                    .bg(rgb(p.soft))
                    .pr(px(3.))
                    .child(
                        button(("recall", i), description)
                            .h(px(36.))
                            .flex_1()
                            .min_w_0()
                            .justify_start()
                            .pl(px(10.))
                            .gap(px(8.))
                            .hover(|s| s.bg(rgb(p.wash)))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.active))
                                    .child(if cmd.hex { "HEX" } else { "TXT" }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_ellipsis()
                                    .overflow_hidden()
                                    .font_family(MONO)
                                    .text_size(px(12.))
                                    .child(title),
                            )
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.recall(i, window, cx)),
                            ),
                    )
                    .child(
                        button(("remove", i), "移除指令")
                            .size(px(26.))
                            .child(icon(X, 13., p.sub))
                            .hover(|s| s.bg(rgba(0xef707027)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut commands = this.commands.clone();
                                commands.remove(i);
                                this.store_commands(commands, cx);
                            })),
                    )
            }));
        panel(p)
            .w(px(268.))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                v_flex()
                    .id("sidebar")
                    .size_full()
                    .overflow_y_scroll()
                    .child(config.flex_shrink_0())
                    .child(quick.flex_shrink_0()),
            )
    }

    fn format_switch(&self, monitor: bool, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let hex = if monitor {
            self.show_hex
        } else {
            self.send_hex
        };
        h_flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(8.))
            .bg(rgb(if monitor { 0x202f40 } else { p.soft }))
            .children(
                ["文本", "HEX"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        let active = (index == 1) == hex;
                        let (fg, bg) = match (monitor, active) {
                            (true, true) => (INK, 0x3a4d62),
                            (true, false) => (DIM, 0x202f40),
                            (false, true) => (p.active, p.surface),
                            (false, false) => (p.sub, p.soft),
                        };
                        button(
                            (if monitor { "monitor" } else { "encoding" }, index),
                            format!("{} {label}", if monitor { "显示" } else { "发送" }),
                        )
                        .aria_selected(active)
                        .w(px(47.))
                        .h(px(24.))
                        .rounded(px(5.))
                        .text_size(px(12.))
                        .text_color(rgb(fg))
                        .bg(rgb(bg))
                        .font_weight(FontWeight::SEMIBOLD)
                        .when(!active, |s| s.hover(|s| s.bg(rgba(0x93a7be22))))
                        .child(label)
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if monitor {
                                    this.show_hex = index == 1;
                                    this.list.reset(this.trace.rows.len());
                                    if this.list.is_following_tail() {
                                        this.list.scroll_to_end();
                                    }
                                    cx.notify();
                                } else {
                                    this.mode(index == 1, window, cx);
                                }
                            },
                        ))
                    }),
            )
    }

    fn row(&self, index: usize, slim: bool, cx: &Context<Self>) -> AnyElement {
        let record = &self.trace.rows[index];
        let color = if record.direction == Direction::Rx {
            RX
        } else {
            TX
        };
        let display = record.display(self.show_hex);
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
                            record.time[..8].to_string()
                        } else {
                            record.time.clone()
                        }),
                )
            })
            .child(
                div()
                    .text_size(px(12.))
                    .flex_shrink_0()
                    .text_color(rgb(color))
                    .child(record.direction.label()),
            )
            .child(div().min_w_0().flex_1().text_color(rgb(INK)).child(display))
            .child(
                button(("copy-row", index), "复制这一行")
                    .size(px(21.))
                    .invisible()
                    .group_hover("line", |s| s.visible())
                    .child(icon(COPY, 14., DIM))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let value = this.trace.rows[index].display(this.show_hex);
                        cx.write_to_clipboard(ClipboardItem::new_string(value));
                        this.feedback("已复制", false, cx);
                    })),
            )
            .into_any_element()
    }

    fn monitor(&self, slim: bool, cx: &Context<Self>) -> Div {
        let following = self.list.is_following_tail();
        let bar = h_flex()
            .w_full()
            .flex_shrink_0()
            .h(px(53.))
            .px(px(if slim { 10. } else { 17. }))
            .gap(px(if slim { 3. } else { 6. }))
            .border_b_1()
            .border_color(rgb(RULE))
            .when(!slim, |s| {
                s.child(icon(TERMINAL, 19., RX)).child(
                    div()
                        .ml(px(2.))
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK))
                        .child("串口监视器"),
                )
            })
            .when(slim, |s| {
                s.child(
                    div()
                        .text_color(rgb(if self.state.connected() { RX } else { DIM }))
                        .text_size(px(12.))
                        .child(self.state.label()),
                )
            })
            .child(spacer())
            .child(self.format_switch(true, cx))
            .child(div().w(px(1.)).h(px(18.)).mx(px(5.)).bg(rgb(RULE)))
            .child(
                tool(
                    "time",
                    CLOCK,
                    if self.show_time {
                        "隐藏时间戳"
                    } else {
                        "显示时间戳"
                    },
                    if self.show_time { RX } else { DIM },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_time = !this.show_time;
                    cx.notify();
                })),
            )
            .child(
                tool(
                    "follow",
                    FOLLOW,
                    if following {
                        "关闭自动滚动"
                    } else {
                        "跟随最新数据"
                    },
                    if following { RX } else { DIM },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.list.set_follow_mode(if this.list.is_following_tail() {
                        FollowMode::Normal
                    } else {
                        FollowMode::Tail
                    });
                    cx.notify();
                })),
            )
            .child(
                tool("export", DOWNLOAD, "导出日志", DIM)
                    .on_click(cx.listener(|this, _, _, cx| this.export(cx))),
            )
            .child(
                tool("clear", TRASH, "清空日志和计数", DIM).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.trace = Trace::default();
                        this.list.reset(0);
                        cx.notify();
                    },
                )),
            );
        let counters = h_flex()
            .h(px(37.))
            .w_full()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(RULE))
            .px(px(if slim { 10. } else { 18. }))
            .gap(px(7.))
            .font_family(MONO)
            .text_size(px(12.))
            .text_color(rgb(INK))
            .child(icon(DOWN, 14., RX))
            .child(div().text_color(rgb(RX)).child("RX"))
            .child(format!("{} B", self.trace.received))
            .child(div().w(px(1.)).h(px(12.)).bg(rgb(RULE)).mx(px(7.)))
            .child(icon(UP, 14., TX))
            .child(div().text_color(rgb(TX)).child("TX"))
            .child(format!("{} B", self.trace.sent))
            .child(spacer())
            .when(!slim, |s| {
                s.child(div().text_color(rgb(DIM)).font_family(SANS).child(
                    if self.trace.discarded > 0 {
                        format!("最近 {} 行", self.trace.rows.len())
                    } else {
                        format!("{} 行", self.trace.rows.len())
                    },
                ))
            });
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(rgb(TERM))
            .rounded(px(12.))
            .overflow_hidden()
            .child(bar)
            .when(self.trace.rows.is_empty(), |s| {
                s.child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .justify_center()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            gpui::svg()
                                .data(include_bytes!("../assets/wave.svg"))
                                .w(px(198.))
                                .h(px(52.))
                                .flex_shrink_0()
                                .text_color(rgb(0x3ba99e)),
                        )
                        .child(div().text_color(rgb(DIM)).text_size(px(14.)).child(
                            if self.state.connected() {
                                "等待数据"
                            } else {
                                "等待串口连接"
                            },
                        )),
                )
            })
            .when(!self.trace.rows.is_empty(), |s| {
                s.child(
                    div().flex().flex_1().min_h_0().w_full().py(px(8.)).child(
                        list(
                            self.list.clone(),
                            cx.processor(move |this, i, _, cx| this.row(i, slim, cx)),
                        )
                        .size_full(),
                    ),
                )
            })
            .child(counters)
    }

    fn composer(&self, slim: bool, small: bool, window: &Window, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let running = self.timer.is_some();
        let active = self.state.connected();
        let label = if running {
            "停止"
        } else if self.repeating {
            "开始发送"
        } else {
            "发送"
        };
        let focus = self.editor.focus_handle(cx).is_focused(window);
        let text = self.editor.read(cx).value();
        let byte_count = if self.send_hex {
            self.command(cx).bytes().ok().map(|b| b.len())
        } else {
            Some(
                text.len()
                    + match self.ending {
                        Ending::None => 0,
                        Ending::CrLf => 2,
                        _ => 1,
                    },
            )
        };
        let bar = h_flex()
            .gap(px(10.))
            .h(px(30.))
            .flex_shrink_0()
            .when(!slim, |s| s.child(heading(SEND, "发送数据", p)))
            .child(self.format_switch(false, cx))
            .child(spacer())
            .when(!slim, |s| {
                s.child(
                    div()
                        .text_color(rgb(p.sub))
                        .text_size(px(12.))
                        .child("结束符"),
                )
            })
            .child(div().w(px(109.)).child(self.select(Menu::Ending, cx)));
        let editor = div()
            .relative()
            .w_full()
            .h(px(if small { 66. } else { 79. }))
            .overflow_hidden()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(if focus { p.active } else { p.input }))
            .py(px(8.))
            .pl(px(11.))
            .pr(px(62.))
            .font_family(MONO)
            .line_height(px(20.))
            .child(Textarea::new(&self.editor))
            .child(
                div()
                    .absolute()
                    .right(px(10.))
                    .bottom(px(7.))
                    .text_size(px(11.))
                    .text_color(rgb(p.sub))
                    .child(
                        byte_count
                            .map(|n| format!("{n} B"))
                            .unwrap_or_else(|| "–".into()),
                    ),
            );
        let actions = h_flex()
            .h(px(36.))
            .gap(px(9.))
            .flex_shrink_0()
            .child(
                button("repeat", "定时发送")
                    .role(Role::CheckBox)
                    .aria_toggled(if self.repeating {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .text_color(rgb(p.sub))
                    .text_size(px(13.))
                    .child(
                        h_flex()
                            .size(px(15.))
                            .rounded(px(4.))
                            .border_1()
                            .justify_center()
                            .border_color(rgb(if self.repeating { TEAL } else { p.input }))
                            .when(self.repeating, |s| {
                                s.bg(rgb(TEAL)).child(icon(CHECK, 13., 0xffffff))
                            }),
                    )
                    .child(if slim { "定时" } else { "定时发送" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.timer = None;
                        this.repeating = !this.repeating;
                        cx.notify();
                    })),
            )
            .child(
                input_box(p)
                    .w(px(87.))
                    .h(px(29.))
                    .text_size(px(13.))
                    .px(px(8.))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.interval)))
                    .child(div().text_size(px(12.)).text_color(rgb(p.sub)).child("ms")),
            )
            .child(spacer())
            .when(!slim && !running, |s| {
                s.child(div().text_color(rgb(p.sub)).text_size(px(12.)).child(
                    if cfg!(target_os = "macos") {
                        "⌘ Enter"
                    } else {
                        "Ctrl + Enter"
                    },
                ))
            })
            .child(
                button("send", label)
                    .min_w(px(if slim { 90. } else { 108. }))
                    .px(px(13.))
                    .h(px(36.))
                    .bg(rgb(if running { 0xba4a4a } else { TEAL }))
                    .text_color(rgb(0xffffff))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!active, |s| s.opacity(0.55))
                    .hover(|s| s.bg(rgb(if running { 0xa53b3b } else { TEAL_HOVER })))
                    .child(icon(if running { STOP } else { SEND }, 16., 0xffffff))
                    .child(label)
                    .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
            );
        panel(p)
            .w_full()
            .flex_shrink_0()
            .gap(px(if small { 8. } else { 12. }))
            .px(px(if slim { 12. } else { 17. }))
            .py(px(if small { 11. } else { 15. }))
            .child(bar)
            .child(editor)
            .child(actions)
    }
}

impl Render for Terminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let compact = size.width < px(822.);
        let slim = size.width < px(540.);
        let small = size.height < px(656.);
        let gap = if slim {
            9.
        } else if small {
            12.
        } else {
            16.
        };
        let p = self.palette();
        v_flex()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(p.bg))
            .text_color(rgb(p.fg))
            .font_family(SANS)
            .text_size(px(14.))
            .line_height(px(20.))
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let key = &e.keystroke;
                if key.key == "enter" && (key.modifiers.control || key.modifiers.platform) {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.send(cx);
                } else if key.key == "escape" && this.show_settings {
                    this.show_settings = false;
                    cx.notify();
                }
            }))
            .child(self.header(compact, slim, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .w_full()
                    .gap(px(gap))
                    .p(px(gap))
                    .when(!compact, |s| s.child(self.settings(false, cx)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap(px(gap))
                            .child(self.monitor(slim, cx))
                            .child(self.composer(slim, small, window, cx)),
                    ),
            )
            .when(compact && self.show_settings, |s| {
                s.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(rgba(0x07102066))
                        .p(px(10.))
                        .child(
                            div()
                                .h_full()
                                .w(px(268.))
                                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                    this.show_settings = false;
                                    cx.notify();
                                }))
                                .child(self.settings(true, cx)),
                        ),
                )
            })
            .when_some(self.notice.as_ref(), |s, (notice, error)| {
                s.child(
                    h_flex()
                        .absolute()
                        .top(px(55.))
                        .w_full()
                        .justify_center()
                        .child(
                            div()
                                .id("feedback")
                                .role(Role::Status)
                                .text_size(px(13.))
                                .max_w(px(size.width.as_f32() - 30.))
                                .px(px(15.))
                                .py(px(9.))
                                .rounded(px(8.))
                                .shadow_md()
                                .bg(rgb(if *error { 0xad3b43 } else { TEAL }))
                                .text_color(rgb(0xffffff))
                                .child(notice.clone()),
                        ),
                )
            })
    }
}
