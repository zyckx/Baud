use crate::{
    session::{PinsChanged, Session, State},
    ui::{Notice, controls::*, feedback, icons::*, theme::*},
};
use gpui::{App, Context, Entity, EventEmitter, Render, Window, prelude::*, px};
use gpui_kit::component::input::InputState;
use serial_io::{Parity, Port, Settings};
mod view;

pub struct DismissSidebar;

pub struct ConnectionPanel {
    session: Entity<Session>,
    #[cfg(target_family = "wasm")]
    selected: Option<Port>,
    #[cfg(not(target_family = "wasm"))]
    ports: Vec<Port>,
    #[cfg(not(target_family = "wasm"))]
    port_input: Entity<InputState>,
    choosing: bool,
    collapsed: bool,
    baud: Entity<InputState>,
    bits: Choice,
    stop: Choice,
    parity: Choice,
    flow: Choice,
}
impl EventEmitter<DismissSidebar> for ConnectionPanel {}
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
            #[cfg(target_family = "wasm")]
            selected: None,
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
            choosing: false,
            collapsed: false,
            baud: field_input("波特率", &initial.baud.to_string(), window, cx),
            bits: choice(vec!["7", "8"], usize::from(initial.bits == 8), window, cx),
            stop: choice(vec!["1", "2"], usize::from(initial.stop == 2), window, cx),
            parity: choice(
                Parity::ALL.map(Parity::label).to_vec(),
                initial.parity as usize,
                window,
                cx,
            ),
            flow: choice(
                vec!["无", "RTS/CTS"],
                usize::from(initial.hardware_flow),
                window,
                cx,
            ),
        }
    }

    pub fn collapse(&mut self, cx: &mut Context<Self>) {
        self.collapsed = true;
        cx.notify();
    }

    fn config(&self, cx: &App) -> Result<Settings, &'static str> {
        let index = |choice: &Choice| {
            choice
                .read(cx)
                .selected_index(cx)
                .expect("line option selected")
                .row
        };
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
            bits: [7, 8][index(&self.bits)],
            stop: [1, 2][index(&self.stop)],
            parity: Parity::ALL[index(&self.parity)],
            hardware_flow: index(&self.flow) == 1,
        })
    }
    #[cfg(not(target_family = "wasm"))]
    fn refresh(manual: bool, window: &Window, cx: &mut Context<Self>) {
        let scan = cx.background_spawn(async { serial_io::ports() });
        cx.spawn_in(window, async move |this, cx| {
            let ports = scan.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.session.read(cx).state != State::Idle {
                    return;
                }
                match ports {
                    Ok(ports) => {
                        let current = this.port_input.read(cx).value();
                        if current.is_empty()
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

    #[cfg(target_family = "wasm")]
    fn choose(&mut self, open: bool, cx: &mut Context<Self>) {
        self.choosing = true;
        let request = serial_io::request_port();
        cx.spawn(async move |this, cx| {
            let choice = request.await;
            let _ = this.update(cx, |this, cx| {
                this.choosing = false;
                match choice {
                    Ok(Some(name)) => {
                        this.selected = Some(name);
                        if open {
                            this.toggle_connection(cx);
                        }
                    }
                    Ok(None) => {}
                    Err(e) => feedback(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        if self.session.read(cx).state.connected() {
            return self.session.update(cx, |s, cx| s.disconnect(cx));
        }
        let config = match self.config(cx) {
            Ok(settings) => settings,
            Err(e) => return feedback(e, true, cx),
        };
        #[cfg(not(target_family = "wasm"))]
        let port = {
            let path = self.port_input.read(cx).value().trim().to_string();
            if path.is_empty() {
                return feedback("请选择或输入串口", true, cx);
            }
            Port::named(path)
        };
        #[cfg(target_family = "wasm")]
        let Some(port) = self.selected.clone() else {
            return self.choose(true, cx);
        };
        self.session.update(cx, |s, cx| s.open(port, config, cx));
    }
}
