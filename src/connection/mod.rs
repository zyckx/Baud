use crate::{
    session::{PinsChanged, Session, State},
    ui::{Notice, choice::Choice, controls::*, feedback, icons::*, theme::*},
};
use gpui::{App, Context, Entity, EventEmitter, Render, Window, prelude::*, px};
use gpui_kit::component::input::InputState;
#[cfg(not(target_family = "wasm"))]
use serial_io::Port;
use serial_io::{Parity, Settings};
#[cfg(not(target_family = "wasm"))]
mod desktop;
mod view;

pub struct ConnectionPanel {
    session: Entity<Session>,
    #[cfg(not(target_family = "wasm"))]
    ports: Vec<Port>,
    #[cfg(not(target_family = "wasm"))]
    port_input: Entity<InputState>,
    #[cfg(target_family = "wasm")]
    collapsed: bool,
    baud: Entity<InputState>,
    bits: Choice<u8>,
    stop: Choice<u8>,
    parity: Choice<Parity>,
    flow: Choice<bool>,
}
impl EventEmitter<Notice> for ConnectionPanel {}

impl ConnectionPanel {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = session.read(cx).settings;
        cx.observe(&session, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&session, |_, _, _: &PinsChanged, cx| cx.notify())
            .detach();
        #[cfg(not(target_family = "wasm"))]
        Self::refresh(false, window, cx);
        Self {
            session,
            #[cfg(not(target_family = "wasm"))]
            ports: Vec::new(),
            #[cfg(not(target_family = "wasm"))]
            port_input: field_input(
                if cfg!(windows) {
                    "输入串口名，如 COM3"
                } else {
                    "输入设备路径"
                },
                "",
                window,
                cx,
            ),
            #[cfg(target_family = "wasm")]
            collapsed: false,
            baud: field_input("波特率", &initial.baud.to_string(), window, cx),
            bits: Choice::new("数据位", [(7, "7"), (8, "8")], initial.bits, window, cx),
            stop: Choice::new("停止位", [(1, "1"), (2, "2")], initial.stop, window, cx),
            parity: Choice::new(
                "校验位",
                Parity::ALL.map(|p| (p, p.label())),
                initial.parity,
                window,
                cx,
            ),
            flow: Choice::new(
                "流控",
                [(false, "无"), (true, "RTS/CTS")],
                initial.hardware_flow,
                window,
                cx,
            ),
        }
    }

    #[cfg(target_family = "wasm")]
    pub fn collapse(&mut self, cx: &mut Context<Self>) {
        self.collapsed = true;
        cx.notify();
    }

    fn config(&self, cx: &App) -> Result<Settings, &'static str> {
        let baud = self
            .baud
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&n| n != 0)
            .ok_or("波特率需为正整数")?;
        Ok(Settings {
            baud,
            bits: self.bits.value(cx),
            stop: self.stop.value(cx),
            parity: self.parity.value(cx),
            hardware_flow: self.flow.value(cx),
        })
    }
    #[cfg(not(target_family = "wasm"))]
    fn refresh(manual: bool, window: &Window, cx: &mut Context<Self>) {
        let scan = cx.background_spawn(async { serial_io::ports() });
        cx.spawn_in(window, async move |this, cx| {
            let ports = scan.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match ports {
                    Ok(ports) => {
                        let current = this.port_input.read(cx).value();
                        if current.is_empty()
                            && this.session.read(cx).demo.is_none()
                            && let Some(first) = ports.first()
                        {
                            this.port_input.update(cx, |input, cx| {
                                input.set_value(first.name.clone(), window, cx)
                            });
                        }
                        this.ports = ports;
                        if manual {
                            feedback(format!("发现 {} 个串口", this.ports.len()), false, cx);
                        }
                    }
                    Err(e) => feedback(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        if self.session.read(cx).state.connected() {
            return self.session.update(cx, |s, cx| s.disconnect(cx));
        }
        #[cfg(not(target_family = "wasm"))]
        let config = self.session.read(cx).settings;
        #[cfg(target_family = "wasm")]
        let config = match self.config(cx) {
            Ok(settings) => settings,
            Err(e) => return feedback(e, true, cx),
        };
        #[cfg(not(target_family = "wasm"))]
        if self.session.read(cx).demo.is_some() {
            return self.session.update(cx, |s, cx| {
                s.settings = config;
                s.connect_demo(cx)
            });
        }
        #[cfg(not(target_family = "wasm"))]
        let port = {
            let path = self.port_input.read(cx).value().trim().to_string();
            if path.is_empty() {
                return feedback("请选择或输入串口", true, cx);
            }
            Port::named(path)
        };
        #[cfg(target_family = "wasm")]
        let Some(port) = self.session.read(cx).selected.clone() else {
            return self
                .session
                .update(cx, |s, cx| s.choose_port(Some(config), cx));
        };
        self.session.update(cx, |s, cx| s.open(port, config, cx));
    }
}
