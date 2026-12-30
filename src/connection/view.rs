use super::*;
use crate::session::OutputState;
#[cfg(target_family = "wasm")]
use crate::ui::choice::suggestions;
#[cfg(target_family = "wasm")]
use gpui::Role;
use gpui::{Div, div, rgb};
#[cfg(target_family = "wasm")]
use gpui_kit::component::{
    Disableable,
    button::{Button, ButtonVariants},
    input::Input,
};
use gpui_kit::component::{h_flex, tooltip::Tooltip, v_flex};
use serial_io::Pin;

pub(super) const BAUDS: &[&str] = &[
    "1200", "2400", "4800", "9600", "19200", "38400", "57600", "115200", "230400", "460800",
    "921600", "1000000", "2000000",
];

impl ConnectionPanel {
    pub(super) fn pins(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let session = self.session.read(cx);
        h_flex()
            .gap(px(6.))
            .pt(px(2.))
            .justify_between()
            .children([Pin::Dtr, Pin::Rts].into_iter().map(|pin| {
                let (enabled, active, tip) = match session.output_state(pin) {
                    OutputState::Offline => (false, false, "连接串口后可控制"),
                    OutputState::Managed => (false, false, "RTS 由硬件流控管理"),
                    OutputState::Manual(true) => (true, true, "取消置位"),
                    OutputState::Manual(false) => (true, false, "置位"),
                };
                button(pin.name(), pin.name())
                    .gap(px(5.))
                    .h(px(24.))
                    .px(px(7.))
                    .rounded(px(3.))
                    .tab_stop(enabled)
                    .aria_toggled(if active {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .bg(rgb(if active { p.green_bg } else { p.soft }))
                    .text_color(rgb(if active { p.green } else { p.sub }))
                    .text_size(px(11.))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(if active {
                        p.green
                    } else {
                        p.input
                    })))
                    .child(pin.name())
                    .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
                    .when(enabled, |s| {
                        s.hover(|s| s.bg(rgb(p.green_bg))).on_click(cx.listener(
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
                        let ink = if value == Some(true) { p.green } else { p.sub };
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

#[cfg(target_family = "wasm")]
impl Render for ConnectionPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let state = self.session.read(cx).state;
        let idle = state == State::Idle;
        let connected = state.connected();
        let busy = !idle && !connected;
        let port = input_box(p)
            .id("port")
            .role(Role::Button)
            .aria_label("选择串口")
            .focusable()
            .tab_stop(idle)
            .justify_between()
            .when(idle, |s| {
                s.cursor_pointer()
                    .focus_visible(|s| s.border_color(rgb(p.active)))
                    .hover(|s| s.border_color(rgb(p.active)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.session.update(cx, |s, cx| s.choose_port(None, cx))
                    }))
            })
            .when(!idle, |s| s.opacity(0.68))
            .child(icon(IconName::Usb, 16., p.active))
            .child(
                div().flex_1().truncate().child(
                    self.session
                        .read(cx)
                        .selected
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
                    BAUDS.iter().map(|s| (s.to_string(), s.to_string())),
                    144.,
                    cx,
                ))
            });
        let mut title = h_flex()
            .h(px(25.))
            .child(heading(SLIDERS, "串口设置", p))
            .child(spacer());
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
        let label = if connected {
            "断开连接"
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
                            .child(self.bits.field(idle, p))
                            .child(self.stop.field(idle, p)),
                    )
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .child(self.parity.field(idle, p))
                            .child(self.flow.field(idle, p)),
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
