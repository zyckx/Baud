use crate::{
    preferences::Preferences,
    ui::{Notice, feedback},
};
use gpui::{Context, EventEmitter, Task};
use serial_core::Direction;
use serial_io::{Connection, Event, Pin, Port, Settings, Writer};
use std::time::Duration;
#[cfg(not(target_family = "wasm"))]
mod demo;
#[cfg(not(target_family = "wasm"))]
pub use demo::DEMOS;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    #[cfg(target_family = "wasm")]
    Choosing,
    Opening,
    Online,
    #[cfg(not(target_family = "wasm"))]
    Demo,
    Loopback,
    Closing,
}

impl State {
    pub fn connected(self) -> bool {
        match self {
            Self::Online | Self::Loopback => true,
            #[cfg(not(target_family = "wasm"))]
            Self::Demo => true,
            _ => false,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "未连接",
            #[cfg(target_family = "wasm")]
            Self::Choosing => "选择设备",
            Self::Opening => "连接中",
            Self::Online => "已连接",
            #[cfg(not(target_family = "wasm"))]
            Self::Demo => "模拟设备",
            Self::Loopback => "本地回环",
            Self::Closing => "断开中",
        }
    }
}

pub enum Feed {
    Started,
    #[cfg(not(target_family = "wasm"))]
    Examples(Vec<(Direction, Vec<u8>)>),
    Data(Vec<(Direction, Vec<u8>)>),
    Stopped,
}

pub struct PinsChanged;

pub enum OutputState {
    Offline,
    Managed,
    Manual(bool),
}

#[derive(Default)]
struct OutputLine {
    confirmed: bool,
    pending: std::collections::VecDeque<bool>,
}

impl OutputLine {
    fn level(&self) -> bool {
        self.pending.back().copied().unwrap_or(self.confirmed)
    }

    fn complete(&mut self, success: bool) {
        let sent = self.pending.pop_front().expect("signal request");
        if success {
            self.confirmed = sent;
        }
    }
}

pub struct Session {
    #[cfg(not(target_family = "wasm"))]
    pub demo: Option<usize>,
    #[cfg(not(target_family = "wasm"))]
    seeded: bool,
    #[cfg(not(target_family = "wasm"))]
    next_port: Option<Port>,
    pub state: State,
    pub name: String,
    pub settings: Settings,
    #[cfg(target_family = "wasm")]
    pub selected: Option<Port>,
    outputs: [OutputLine; 2],
    pub inputs: Option<[bool; 4]>,
    writer: Option<Writer>,
    poll: Option<Task<()>>,
}

impl EventEmitter<Feed> for Session {}
impl EventEmitter<PinsChanged> for Session {}
impl EventEmitter<Notice> for Session {}

impl Session {
    pub fn new(settings: Settings) -> Self {
        Self {
            #[cfg(not(target_family = "wasm"))]
            demo: Some(0),
            #[cfg(not(target_family = "wasm"))]
            seeded: false,
            #[cfg(not(target_family = "wasm"))]
            next_port: None,
            state: State::Idle,
            name: String::new(),
            settings,
            #[cfg(target_family = "wasm")]
            selected: None,
            outputs: Default::default(),
            inputs: None,
            writer: None,
            poll: None,
        }
    }

    pub fn writer(&self) -> Option<Writer> {
        self.writer.clone().filter(|_| self.state.connected())
    }

    #[cfg(target_family = "wasm")]
    pub fn choose_port(&mut self, open: Option<Settings>, cx: &mut Context<Self>) {
        self.state = State::Choosing;
        let picker = serial_io::request_port();
        cx.spawn(async move |this, cx| {
            let choice = picker.await;
            let _ = this.update(cx, |this, cx| {
                this.state = State::Idle;
                match choice {
                    Ok(Some(port)) => {
                        this.selected = Some(port.clone());
                        if let Some(settings) = open {
                            this.open(port, settings, cx);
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

    pub fn open(&mut self, port: Port, settings: Settings, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        if self.state == State::Demo {
            self.next_port = Some(port);
            self.settings = settings;
            self.disconnect(cx);
            return;
        }
        if self.state != State::Idle {
            return;
        }
        self.name = port.name.clone();
        #[cfg(not(target_family = "wasm"))]
        {
            self.demo = None;
        }
        self.settings = settings;
        self.attach(serial_io::connect(port, settings), State::Online, cx);
    }

    pub fn toggle_loopback(&mut self, cx: &mut Context<Self>) {
        match self.state {
            State::Loopback => self.disconnect(cx),
            State::Idle => {
                #[cfg(not(target_family = "wasm"))]
                {
                    self.demo = None;
                    self.name = "本地回环".into();
                }
                let (connection, worker) = serial_io::loopback();
                cx.spawn(async move |_, _| worker.await).detach();
                self.attach(connection, State::Loopback, cx);
            }
            _ => {}
        }
    }

    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        if let Some(writer) = self.writer.take() {
            writer.close();
            self.poll = None;
            self.state = State::Closing;
            cx.notify();
        }
    }

    fn attach(&mut self, link: Connection, online: State, cx: &mut Context<Self>) {
        self.state = State::Opening;
        self.writer = Some(link.writer);
        cx.spawn(async move |this, cx| {
            while let Ok(first) = link.events.recv().await {
                let pending = std::iter::from_fn(|| link.events.try_recv().ok());
                let events = std::iter::once(first).chain(pending).take(128);
                let result = this.update(cx, |session, cx| session.handle(events, online, cx));
                if !matches!(result, Ok(true)) {
                    return;
                }
            }
            let _ = this.update(cx, |session, cx| {
                session.closed(Err("串口已断开".into()), cx)
            });
        })
        .detach();
        cx.notify();
    }

    fn handle(
        &mut self,
        events: impl Iterator<Item = Event>,
        online: State,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut data = Vec::new();
        let mut closed = None;
        for event in events {
            match event {
                Event::Open => self.opened(online, cx),
                Event::Data(direction, bytes) => data.push((direction, bytes)),
                Event::Pins(inputs) => {
                    if inputs != self.inputs {
                        self.inputs = inputs;
                        cx.emit(PinsChanged);
                    }
                }
                Event::Signal(pin, result) => {
                    self.outputs[pin as usize].complete(result.is_ok());
                    if let Err(e) = result {
                        feedback(format!("{} 设置失败 · {e}", pin.name()), true, cx);
                    }
                    cx.emit(PinsChanged);
                }
                Event::Closed(result) => {
                    closed = Some(result);
                    break;
                }
            }
        }
        if !data.is_empty() {
            #[cfg(not(target_family = "wasm"))]
            if self.state == State::Demo {
                self.respond(&data, cx);
            }
            cx.emit(Feed::Data(data));
        }
        if let Some(result) = closed {
            self.closed(result, cx);
            return false;
        }
        true
    }

    fn opened(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        if state == State::Online {
            if let Err(e) = Preferences::update(cx, |prefs| prefs.settings = self.settings) {
                feedback(format!("保存配置失败 · {e}"), true, cx);
            }
            let writer = self.writer.as_ref().unwrap().clone();
            writer.poll_pins();
            self.poll = Some(cx.spawn(async move |_, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    writer.poll_pins();
                }
            }));
        }
        cx.emit(Feed::Started);
        #[cfg(not(target_family = "wasm"))]
        if state == State::Demo {
            self.seed(cx);
        }
        cx.notify();
    }

    fn closed(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.poll = None;
        self.writer = None;
        self.state = State::Idle;
        self.outputs = Default::default();
        self.inputs = None;
        if let Err(e) = result {
            feedback(e, true, cx);
        }
        cx.emit(Feed::Stopped);
        #[cfg(not(target_family = "wasm"))]
        if let Some(port) = self.next_port.take() {
            self.open(port, self.settings, cx);
        }
        cx.notify();
    }

    pub fn output_state(&self, pin: Pin) -> OutputState {
        #[cfg(not(target_family = "wasm"))]
        if self.state == State::Demo {
            return OutputState::Manual(self.outputs[pin as usize].level());
        }
        if self.state != State::Online {
            OutputState::Offline
        } else if pin == Pin::Rts && self.settings.hardware_flow {
            OutputState::Managed
        } else {
            OutputState::Manual(self.outputs[pin as usize].level())
        }
    }

    pub fn toggle_pin(&mut self, pin: Pin, cx: &mut Context<Self>) {
        let OutputState::Manual(level) = self.output_state(pin) else {
            return;
        };
        let next = !level;
        #[cfg(not(target_family = "wasm"))]
        if self.state == State::Demo {
            self.outputs[pin as usize].confirmed = next;
            self.inputs = Some([true, self.outputs[1].level(), true, false]);
            cx.emit(PinsChanged);
            return;
        }
        let line = &mut self.outputs[pin as usize];
        let writer = self.writer.as_ref().expect("online session");
        match writer.signal(pin, next) {
            Ok(()) => {
                line.pending.push_back(next);
                cx.emit(PinsChanged);
            }
            Err(e) => feedback(e, true, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_toggles_follow_intent_and_rejected_changes_revert() {
        let mut pin = OutputLine::default();
        pin.pending.push_back(!pin.level());
        pin.pending.push_back(!pin.level());
        assert!(!pin.level());
        pin.complete(true);
        assert!(!pin.level());
        pin.complete(false);
        assert!(pin.level());
        pin.pending.push_back(!pin.level());
        pin.complete(true);
        assert!(!pin.level());
    }
}
