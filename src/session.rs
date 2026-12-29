use crate::{
    preferences::Preferences,
    ui::{Notice, feedback},
};
use gpui::{Context, EventEmitter, Task};
use serial_core::Direction;
use serial_io::{Connection, Event, Pin, Port, Settings, Writer};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Opening,
    Online,
    Loopback,
    Closing,
}

impl State {
    pub fn connected(self) -> bool {
        matches!(self, Self::Online | Self::Loopback)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "未连接",
            Self::Opening => "连接中",
            Self::Online => "已连接",
            Self::Loopback => "本地回环",
            Self::Closing => "断开中",
        }
    }
}

pub enum Feed {
    Started,
    Data(Vec<(Direction, Vec<u8>)>),
    Stopped,
}

pub struct PinsChanged;

pub struct Session {
    pub state: State,
    pub name: String,
    pub settings: Settings,
    pub outputs: [Option<bool>; 2],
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
            state: State::Idle,
            name: String::new(),
            settings,
            outputs: [None; 2],
            inputs: None,
            writer: None,
            poll: None,
        }
    }

    pub fn writer(&self) -> Option<Writer> {
        self.writer.clone().filter(|_| self.state.connected())
    }

    pub fn open(&mut self, port: Port, settings: Settings, cx: &mut Context<Self>) {
        if self.state != State::Idle {
            return;
        }
        self.name = port.name.clone();
        self.settings = settings;
        self.attach(serial_io::connect(port, settings), State::Online, cx);
    }

    pub fn toggle_loopback(&mut self, cx: &mut Context<Self>) {
        match self.state {
            State::Loopback => self.disconnect(cx),
            State::Idle => {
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
                let result = this.update(cx, |session, cx| {
                    let mut batch = Vec::new();
                    let pending = std::iter::from_fn(|| link.events.try_recv().ok());
                    for event in std::iter::once(first).chain(pending).take(128) {
                        match event {
                            Event::Open => session.opened(online, cx),
                            Event::Data(dir, bytes) => batch.push((dir, bytes)),
                            Event::Pins(inputs) => {
                                if inputs != session.inputs {
                                    session.inputs = inputs;
                                    cx.emit(PinsChanged);
                                }
                            }
                            Event::Signal(pin, level, result) => match result {
                                Ok(()) => {
                                    session.outputs[pin as usize] = Some(level);
                                    cx.emit(PinsChanged);
                                }
                                Err(e) => {
                                    feedback(format!("{} 设置失败 · {e}", pin.name()), true, cx)
                                }
                            },
                            Event::Closed(result) => {
                                if !batch.is_empty() {
                                    cx.emit(Feed::Data(batch));
                                }
                                session.closed(result, cx);
                                return false;
                            }
                        }
                    }
                    if !batch.is_empty() {
                        cx.emit(Feed::Data(batch));
                    }
                    true
                });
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
        cx.notify();
    }

    fn closed(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.poll = None;
        self.writer = None;
        self.state = State::Idle;
        self.outputs = [None; 2];
        self.inputs = None;
        if let Err(e) = result {
            feedback(e, true, cx);
        }
        cx.emit(Feed::Stopped);
        cx.notify();
    }

    pub fn toggle_pin(&self, pin: Pin, cx: &mut Context<Self>) {
        if self.state != State::Online || (pin == Pin::Rts && self.settings.hardware_flow) {
            return;
        }
        let level = !self.outputs[pin as usize].unwrap_or(false);
        if let Some(writer) = &self.writer
            && let Err(e) = writer.signal(pin, level)
        {
            feedback(e, true, cx);
        }
    }
}
