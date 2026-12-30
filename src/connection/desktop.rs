use super::{view::BAUDS, *};
use crate::{
    preferences::Preferences,
    session::DEMOS,
    ui::{choice::suggestions, show_notice},
};
use gpui::{Anchor, Div, div, rgb};
use gpui_kit::{
    base::Popover,
    component::{
        Disableable, WindowExt,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        v_flex,
    },
};

#[derive(Clone)]
enum OptionAction {
    Demo(usize),
    Hardware(String),
    Manual,
    Refresh,
    Loopback,
    Baud(String),
    Custom,
}

impl ConnectionPanel {
    fn apply(&self, settings: Settings, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.settings = settings;
            cx.notify()
        });
        if let Err(e) = Preferences::update(cx, |p| p.settings = settings) {
            feedback(e, true, cx)
        }
        cx.notify()
    }

    fn pick(&mut self, action: OptionAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            OptionAction::Demo(i) => self.session.update(cx, |s, cx| s.select_demo(i, cx)),
            OptionAction::Hardware(name) => {
                self.port_input
                    .update(cx, |v, cx| v.set_value(name.clone(), window, cx));
                self.session.update(cx, |s, cx| {
                    if s.state == State::Demo {
                        s.disconnect(cx)
                    }
                    s.demo = None;
                    s.name = name;
                    cx.notify();
                });
            }
            OptionAction::Manual => self.dialog(true, window, cx),
            OptionAction::Refresh => Self::refresh(true, window, cx),
            OptionAction::Loopback => self.session.update(cx, |s, cx| s.toggle_loopback(cx)),
            OptionAction::Baud(rate) => {
                let mut settings = self.session.read(cx).settings;
                settings.baud = rate.parse().expect("preset rate");
                self.apply(settings, cx)
            }
            OptionAction::Custom => self.dialog(false, window, cx),
        }
        cx.notify()
    }

    fn picker(&self, rate: bool, small: bool, cx: &Context<Self>) -> Popover {
        let s = self.session.read(cx);
        let current = s.demo;
        let baud = s.settings.baud.to_string();
        let mut items = Vec::new();
        let title;
        if rate {
            title = format!("{baud} bps");
            for &value in BAUDS {
                items.push((
                    value.to_owned(),
                    value == baud,
                    OptionAction::Baud(value.to_owned()),
                ));
            }
            items.push(("自定义…".into(), false, OptionAction::Custom));
        } else {
            let path = self.port_input.read(cx).value();
            title = match current {
                Some(i) => format!("{} · {}", DEMOS[i].0, DEMOS[i].1),
                None if s.state == State::Loopback => "本地回环".into(),
                None if path.is_empty() => "选择串口".into(),
                None => path.to_string(),
            };
            for port in &self.ports {
                items.push((
                    port.label.clone(),
                    current.is_none() && *path == port.name,
                    OptionAction::Hardware(port.name.clone()),
                ));
            }
            items.push(("手动输入串口…".into(), false, OptionAction::Manual));
            items.push(("刷新串口".into(), false, OptionAction::Refresh));
            if s.state == State::Idle {
                items.push(("本地回环测试".into(), false, OptionAction::Loopback))
            }
            for (i, (name, chip)) in DEMOS.iter().enumerate() {
                items.push((
                    format!("{name} · {chip}"),
                    current == Some(i),
                    OptionAction::Demo(i),
                ));
            }
        }
        let p = palette(cx);
        let id = if rate { "baud-menu" } else { "port-menu" };
        let owner = cx.entity();
        let enabled = matches!(s.state, State::Demo | State::Idle);
        let trigger = button(id, title.clone())
            .px(px(5.))
            .gap(px(6.))
            .h(px(30.))
            .font_family(MONO)
            .text_size(px(if small { 12. } else { 13. }))
            .text_color(rgb(p.fg))
            .hover(|s| s.bg(rgb(p.soft)))
            .child(
                div()
                    .max_w(px(if small { 155. } else { 190. }))
                    .truncate()
                    .child(title),
            )
            .child(icon(CHEVRON, 13., p.sub));
        Popover::new(id)
            .anchor(Anchor::TopRight)
            .offset(px(5.))
            .trigger_with(move |_, _, _| trigger.into_any_element())
            .content(move |_, _, cx| {
                let popup = cx.weak_entity();
                let mut menu = v_flex()
                    .id("connection-options")
                    .w(px(if rate { 156. } else { 259. }))
                    .max_h(px(383.))
                    .overflow_y_scroll()
                    .p(px(4.))
                    .bg(rgb(p.surface))
                    .border_1()
                    .border_color(rgb(p.line))
                    .rounded(px(5.))
                    .shadow_md()
                    .text_size(px(13.));
                if !enabled {
                    return crate::ui::motion::menu(
                        menu.child(
                            div()
                                .p(px(9.))
                                .text_color(rgb(p.sub))
                                .child("断开后可更换串口和参数"),
                        ),
                    );
                }
                for (i, (label, checked, action)) in items.into_iter().enumerate() {
                    let owner = owner.clone();
                    let popup = popup.clone();
                    if matches!(action, OptionAction::Demo(0)) {
                        menu = menu.child(
                            div()
                                .px(px(9.))
                                .pt(px(8.))
                                .pb(px(5.))
                                .border_t_1()
                                .border_color(rgb(p.line))
                                .text_size(px(12.))
                                .text_color(rgb(p.sub))
                                .child("模拟设备"),
                        );
                    }
                    menu = menu.child(
                        button((id, i), label.clone())
                            .h(px(31.))
                            .w_full()
                            .px(px(9.))
                            .justify_between()
                            .when(checked, |s| s.bg(rgb(p.wash)).text_color(rgb(p.active)))
                            .hover(|s| s.bg(rgb(p.soft)))
                            .child(div().truncate().child(label))
                            .when(checked, |s| s.child(icon(CHECK, 15., p.active)))
                            .on_click(move |_, w, cx| {
                                let _ = popup.update(cx, |v, cx| v.dismiss(w, cx));
                                owner.update(cx, |t, cx| t.pick(action.clone(), w, cx));
                            }),
                    );
                }
                crate::ui::motion::menu(menu)
            })
    }

    pub(crate) fn strip(&self, width: f32, stm: bool, swd: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let state = self.session.read(cx).state;
        let connected = state.connected();
        let row = h_flex().flex_shrink_0().gap(px(4.)).child(
            div()
                .size(px(7.))
                .rounded_full()
                .bg(rgb(if connected || swd { p.green } else { p.sub })),
        );
        if swd {
            return row.child(
                div()
                    .ml(px(5.))
                    .font_family(MONO)
                    .text_size(px(13.))
                    .child("ST-LINK/V2 · SWD"),
            );
        }
        row.child(self.picker(false, width <= 950., cx))
            .when(!stm && width > 1030., |r| {
                r.child(div().mx(px(6.)).w(px(1.)).h(px(16.)).bg(rgb(p.line)))
                    .child(self.picker(true, false, cx))
            })
            .when(!stm, |r| {
                r.child(
                    tool("advanced", SLIDERS, "串口设置", p.sub)
                        .on_click(cx.listener(|t, _, w, cx| t.dialog(false, w, cx))),
                )
            })
            .child(
                Button::new("connect")
                    .h(px(30.))
                    .ml(px(4.))
                    .px(px(11.))
                    .when(connected, |s| s.outline())
                    .when(!connected, |s| s.primary())
                    .label(if connected { "断开" } else { "连接" })
                    .disabled(!connected && state != State::Idle)
                    .on_click(cx.listener(|t, _, _, cx| t.toggle_connection(cx))),
            )
    }

    pub(crate) fn manual(&self, window: &mut Window, cx: &mut Context<Self>) {
        let manual = matches!(self.session.read(cx).state, State::Demo | State::Idle);
        self.dialog(manual, window, cx)
    }

    fn commit(
        &mut self,
        value: &Entity<InputState>,
        manual: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cfg = match self.config(cx) {
            Ok(s) => s,
            Err(e) => return show_notice(e.into(), true, w, cx),
        };
        let path = value.read(cx).value().trim().to_string();
        if manual {
            if path.is_empty() {
                return show_notice("请输入串口名称".into(), true, w, cx);
            }
            self.port_input
                .update(cx, |v, cx| v.set_value(path.clone(), w, cx));
            self.session
                .update(cx, |s, cx| s.open(Port::named(path), cfg, cx));
        } else {
            if self.session.read(cx).state == State::Idle
                && !path.is_empty()
                && *self.port_input.read(cx).value() != path
            {
                self.pick(OptionAction::Hardware(path), w, cx);
            }
            self.apply(cfg, cx);
        }
        w.close_dialog(cx);
    }

    fn dialog(&self, manual: bool, window: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.entity();
        let settings = self.session.read(cx).settings;
        self.baud.update(cx, |v, cx| {
            v.set_value(settings.baud.to_string(), window, cx)
        });
        self.parity.set(settings.parity, window, cx);
        self.bits.set(settings.bits, window, cx);
        self.stop.set(settings.stop, window, cx);
        self.flow.set(settings.hardware_flow, window, cx);
        let draft = field_input(
            "如 COM3 或 /dev/ttyUSB0",
            &self.port_input.read(cx).value(),
            window,
            cx,
        );
        if manual {
            cx.subscribe_in(
                &draft,
                window,
                |this, input, event: &gpui_kit::component::input::InputEvent, w, cx| {
                    if matches!(
                        event,
                        gpui_kit::component::input::InputEvent::PressEnter { .. }
                    ) {
                        this.commit(input, true, w, cx)
                    }
                },
            )
            .detach();
        }
        let initial = std::cell::Cell::new(manual);
        window.open_dialog(cx, move |dialog, window, cx| {
            if initial.replace(false) {
                gpui::Focusable::focus_handle(&draft, cx).focus(window, cx);
            }
            let pins = owner.update(cx, |panel, cx| panel.pins(cx));
            let panel = owner.read(cx);
            let state = panel.session.read(cx).state;
            let editable = matches!(state, State::Idle | State::Demo);
            let p = palette(cx);
            let save = owner.clone();
            let value = draft.clone();
            let body = v_flex()
                .gap(px(13.))
                .when(manual || state == State::Idle, |s| {
                    s.child(field(
                        "设备路径",
                        Input::new(&draft)
                            .h(px(34.))
                            .aria_label("设备路径")
                            .suffix(suggestions(
                                "device-suggest",
                                &draft,
                                panel.ports.clone().into_iter().map(|p| (p.name, p.label)),
                                320.,
                                cx,
                            )),
                        p,
                    ))
                })
                .child(field(
                    "波特率",
                    Input::new(&panel.baud)
                        .h(px(34.))
                        .aria_label("波特率")
                        .disabled(!editable)
                        .when(editable, |s| {
                            s.suffix(suggestions(
                                "baud-suggest",
                                &panel.baud,
                                BAUDS.iter().map(|s| (s.to_string(), s.to_string())),
                                145.,
                                cx,
                            ))
                        }),
                    p,
                ))
                .child(
                    h_flex()
                        .gap(px(12.))
                        .child(panel.bits.field(editable, p))
                        .child(panel.stop.field(editable, p)),
                )
                .child(
                    h_flex()
                        .gap(px(12.))
                        .child(panel.parity.field(editable, p))
                        .child(panel.flow.field(editable, p)),
                )
                .child(pins)
                .child(
                    h_flex()
                        .gap(px(9.))
                        .mt(px(8.))
                        .child(spacer())
                        .child(
                            Button::new("cancel-link")
                                .outline()
                                .label("取消")
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("apply-link")
                                .primary()
                                .label(if manual { "连接" } else { "完成" })
                                .on_click(move |_, w, cx| {
                                    save.update(cx, |this, cx| this.commit(&value, manual, w, cx))
                                }),
                        ),
                );
            dialog
                .title("串口设置")
                .centered()
                .width(px(430.))
                .entrance(crate::ui::motion::dialog(cx))
                .child(body)
        });
    }
}

impl Render for ConnectionPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.strip(window.viewport_size().width.as_f32(), false, false, cx)
    }
}
