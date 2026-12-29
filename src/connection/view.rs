use super::*;
#[cfg(target_family = "wasm")]
use gpui::Role;
use gpui::{Anchor, Div, FontWeight, div, rgb};
use gpui_kit::{
    base::Popover,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        tooltip::Tooltip,
        v_flex,
    },
};
use serial_io::Pin;

const BAUDS: &[&str] = &[
    "1200", "2400", "4800", "9600", "19200", "38400", "57600", "115200", "230400", "460800",
    "921600", "1000000", "2000000",
];

fn suggestions(
    id: &'static str,
    input: &Entity<InputState>,
    items: Vec<(String, String)>,
    width: f32,
    cx: &App,
) -> impl IntoElement {
    let p = palette(cx);
    let current = input.read(cx).value();
    let input = input.clone();
    let trigger = tool(id, CHEVRON, "选择常用值", p.sub)
        .w(px(23.))
        .h(px(23.))
        .disabled(items.is_empty());
    Popover::new(id)
        .anchor(Anchor::TopRight)
        .offset(px(5.))
        .trigger_with(move |_, _, _| trigger.into_any_element())
        .content(move |_, _, cx| {
            let popup = cx.weak_entity();
            v_flex()
                .id("values")
                .w(px(width))
                .max_h(px(280.))
                .overflow_y_scroll()
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(p.line))
                .bg(rgb(p.surface))
                .shadow_lg()
                .p(px(4.))
                .children(items.into_iter().enumerate().map(|(i, (value, label))| {
                    let popup = popup.clone();
                    let input = input.clone();
                    let active = current.as_str() == value;
                    button((id, i), label.clone())
                        .h(px(32.))
                        .w_full()
                        .justify_between()
                        .px(px(9.))
                        .text_size(px(13.))
                        .text_color(rgb(p.fg))
                        .font_weight(FontWeight::NORMAL)
                        .when(active, |s| s.bg(rgb(p.wash)).text_color(rgb(p.active)))
                        .hover(|s| s.bg(rgb(p.soft)))
                        .child(div().truncate().child(label))
                        .when(active, |s| s.child(icon(CHECK, 15., p.active)))
                        .on_click(move |_, window, cx| {
                            let _ = popup.update(cx, |popup, cx| popup.dismiss(window, cx));
                            input.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
                        })
                }))
        })
}

impl ConnectionPanel {
    fn pins(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let session = self.session.read(cx);
        let ready = session.state == State::Online;
        h_flex()
            .gap(px(6.))
            .pt(px(2.))
            .justify_between()
            .children([Pin::Dtr, Pin::Rts].into_iter().map(|pin| {
                let managed = pin == Pin::Rts && session.settings.hardware_flow;
                let enabled = ready && !managed;
                let active = session.outputs[pin as usize] == Some(true);
                let tip = if managed {
                    "RTS 由硬件流控管理"
                } else if !ready {
                    "连接串口后可控制"
                } else if active {
                    "取消置位"
                } else {
                    "置位"
                };
                button(pin.name(), pin.name())
                    .gap(px(5.))
                    .h(px(24.))
                    .px(px(7.))
                    .rounded(px(5.))
                    .tab_stop(enabled)
                    .aria_toggled(if active {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .bg(rgb(if active { p.wash } else { p.soft }))
                    .text_color(rgb(if active { p.active } else { p.sub }))
                    .text_size(px(11.))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(if active {
                        p.active
                    } else {
                        p.input
                    })))
                    .child(pin.name())
                    .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
                    .when(enabled, |s| {
                        s.hover(|s| s.bg(rgb(p.wash))).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.session.update(cx, |s, cx| s.toggle_pin(pin, cx))
                            },
                        ))
                    })
                    .when(!enabled, |s| s.opacity(0.68).cursor_default())
            }))
            .child(spacer())
            .children(
                ["CTS", "DSR", "DCD", "RI"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, label)| {
                        let value = session.inputs.map(|s| s[i]);
                        let ink = if value == Some(true) { p.active } else { p.sub };
                        v_flex()
                            .items_center()
                            .gap(px(3.))
                            .text_size(px(10.))
                            .line_height(px(12.))
                            .text_color(rgb(ink))
                            .child(
                                div()
                                    .size(px(6.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(rgb(if value.is_some() { ink } else { p.input }))
                                    .when(value == Some(true), |s| s.bg(rgb(ink))),
                            )
                            .child(label)
                    }),
            )
    }
}

impl Render for ConnectionPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let state = self.session.read(cx).state;
        let drawer = layout(window).compact;
        let idle = state == State::Idle && !self.choosing;
        let connected = state.connected();
        let busy = !idle && !connected;
        #[cfg(not(target_family = "wasm"))]
        let port = Input::new(&self.port_input)
            .aria_label("设备路径")
            .h(px(34.))
            .prefix(icon(IconName::Usb, 16., p.sub))
            .disabled(!idle)
            .when(idle, |s| {
                s.suffix(suggestions(
                    "port-list",
                    &self.port_input,
                    self.ports
                        .iter()
                        .map(|p| (p.name.clone(), p.label.clone()))
                        .collect(),
                    310.,
                    cx,
                ))
            })
            .into_any_element();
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
            .child(icon(IconName::Usb, 16., p.active))
            .child(
                div().flex_1().truncate().child(
                    self.selected
                        .as_ref()
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "选择串口".into()),
                ),
            )
            .child(icon(CHEVRON, 15., p.sub))
            .into_any_element();
        let port = if state == State::Loopback {
            input_box(p)
                .text_color(rgb(p.active))
                .child(icon(REPEAT, 15., p.active))
                .child("本地回环")
                .into_any_element()
        } else {
            port
        };
        let baud = Input::new(&self.baud)
            .aria_label("波特率")
            .h(px(34.))
            .disabled(!idle)
            .when(idle, |s| {
                s.suffix(suggestions(
                    "baud-list",
                    &self.baud,
                    BAUDS
                        .iter()
                        .map(|s| (s.to_string(), s.to_string()))
                        .collect(),
                    144.,
                    cx,
                ))
            });
        let line = |state: &Choice, label| field(label, select(state, label, idle), p);
        let mut title = h_flex()
            .h(px(25.))
            .child(heading(SLIDERS, "串口设置", p))
            .child(spacer());
        #[cfg(not(target_family = "wasm"))]
        if idle {
            title = title.child(
                tool("refresh", REFRESH, "刷新串口", p.sub)
                    .on_click(cx.listener(|_, _, window, cx| Self::refresh(true, window, cx))),
            );
        }
        title = title.child(
            tool(
                "fold-settings",
                if self.collapsed { CHEVRON } else { CHEVRON_UP },
                if self.collapsed {
                    "展开串口设置"
                } else {
                    "收起串口设置"
                },
                p.sub,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.collapsed = !this.collapsed;
                cx.notify();
            })),
        );
        if drawer {
            title = title.child(tool("close-settings", X, "关闭设置", p.sub).on_click(
                cx.listener(|_, _, _, cx| {
                    cx.emit(DismissSidebar);
                    cx.notify();
                }),
            ));
        }
        let label = if connected {
            "断开连接"
        } else if self.choosing {
            "选择设备"
        } else if busy {
            state.label()
        } else {
            "打开串口"
        };
        let config = v_flex()
            .gap(px(10.))
            .p(px(16.))
            .child(title)
            .when(self.collapsed, |s| {
                s.child(
                    button("expand-port", "展开串口设置")
                        .h(px(32.))
                        .bg(rgb(p.soft))
                        .text_size(px(13.))
                        .text_color(rgb(p.sub))
                        .child(
                            self.config(cx)
                                .map(|s| s.summary())
                                .unwrap_or_else(|e| e.to_string()),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.collapsed = false;
                            cx.notify();
                        })),
                )
            })
            .when(!self.collapsed, |s| {
                s.child(field("串口", port, p))
                    .child(field("波特率", baud, p))
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .child(line(&self.bits, "数据位"))
                            .child(line(&self.stop, "停止位")),
                    )
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .child(line(&self.parity, "校验位"))
                            .child(line(&self.flow, "流控")),
                    )
            })
            .child(
                Button::new("connect")
                    .w_full()
                    .h(px(39.))
                    .mt(px(3.))
                    .when(!connected, |s| s.primary())
                    .when(connected, |s| s.danger().outline())
                    .disabled(busy)
                    .loading(busy)
                    .icon(if connected { UNPLUG } else { CABLE })
                    .label(label)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_connection(cx))),
            );

        config.child(self.pins(cx)).flex_shrink_0()
    }
}
