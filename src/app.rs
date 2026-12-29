use crate::{
    protocol::{Direction, Ending, Trace, encode},
    transport::{self, Connection, Event, Settings},
};
use async_channel::Sender;
use gpui::{
    App, Context, Entity, FollowMode, ListAlignment, ListState, Task, Window, prelude::*, px,
};
use gpui_base::input::{InputAccessibility, InputEvent, InputState, TextareaState};
use std::time::Duration;

#[path = "ui.rs"]
mod ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    #[cfg(target_family = "wasm")]
    Choosing,
    Opening,
    Online,
    Loopback,
    Closing,
}

impl State {
    fn connected(self) -> bool {
        matches!(self, Self::Online | Self::Loopback)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Idle => "未连接",
            #[cfg(target_family = "wasm")]
            Self::Choosing => "选择设备",
            Self::Opening => "连接中",
            Self::Online => "已连接",
            Self::Loopback => "本地回环",
            Self::Closing => "断开中",
        }
    }
}

#[derive(Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
struct Command {
    text: String,
    hex: bool,
    ending: Ending,
}

impl Command {
    fn bytes(&self) -> Result<Vec<u8>, &'static str> {
        encode(&self.text, self.hex, self.ending)
    }

    fn load() -> Result<Vec<Self>, String> {
        match transport::load_commands()? {
            Some(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
            None => Ok(vec![
                Self {
                    text: "AT".into(),
                    hex: false,
                    ending: Ending::CrLf,
                },
                Self {
                    text: "AT+GMR".into(),
                    hex: false,
                    ending: Ending::CrLf,
                },
                Self {
                    text: "AA 55 01 00 FE".into(),
                    hex: true,
                    ending: Ending::None,
                },
            ]),
        }
    }
}

pub struct Terminal {
    state: State,
    settings: Settings,
    port: Option<String>,
    #[cfg(not(target_family = "wasm"))]
    ports: Vec<String>,
    writer: Option<Sender<Vec<u8>>>,
    trace: Trace,
    list: ListState,
    show_time: bool,
    show_hex: bool,
    send_hex: bool,
    ending: Ending,
    baud: Entity<InputState>,
    interval: Entity<InputState>,
    editor: Entity<TextareaState>,
    repeating: bool,
    timer: Option<Task<()>>,
    commands: Vec<Command>,
    notice: Option<(String, bool)>,
    notice_timer: Option<Task<()>>,
    show_settings: bool,
    dark: bool,
}

impl Terminal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::default();
        let editor = cx.new(|cx| {
            let mut input = TextareaState::new(window, cx)
                .rows(3)
                .placeholder("输入要发送的内容");
            input.set_accessibility(
                InputAccessibility::new(Some(gpui::Role::MultilineTextInput))
                    .with_label(Some("发送内容".into())),
            );
            input
        });
        let mut field = |label: &'static str, value: String| {
            cx.new(|cx| {
                let mut input = InputState::new(window, cx).default_value(value);
                input.set_accessibility(
                    InputAccessibility::new(Some(gpui::Role::TextInput))
                        .with_label(Some(label.into())),
                );
                input
            })
        };
        let baud = field("波特率", settings.baud.to_string());
        let interval = field("定时间隔（毫秒）", "1000".to_owned());
        cx.subscribe(&editor, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.timer = None;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&interval, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.timer = None;
                cx.notify();
            }
        })
        .detach();
        let list = ListState::new(0, ListAlignment::Top, px(300.));
        list.set_follow_mode(FollowMode::Tail);
        let view = cx.weak_entity();
        list.set_scroll_handler(move |_, _, cx| {
            let _ = view.update(cx, |_, cx| cx.notify());
        });
        let mut terminal = Self {
            state: State::Idle,
            settings,
            port: None,
            #[cfg(not(target_family = "wasm"))]
            ports: Vec::new(),
            writer: None,
            trace: Trace::default(),
            list,
            show_time: true,
            show_hex: false,
            send_hex: false,
            ending: Ending::None,
            baud,
            interval,
            editor,
            repeating: false,
            timer: None,
            commands: Vec::new(),
            notice: None,
            notice_timer: None,
            show_settings: false,
            dark: false,
        };
        match Command::load() {
            Ok(commands) => terminal.commands = commands,
            Err(e) => terminal.feedback(format!("快捷指令读取失败 · {e}"), true, cx),
        }
        #[cfg(not(target_family = "wasm"))]
        Self::refresh(false, cx);
        terminal
    }

    fn feedback(&mut self, message: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.notice = Some((message.into(), error));
        self.notice_timer = Some(cx.spawn(async |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    #[cfg(not(target_family = "wasm"))]
    fn refresh(manual: bool, cx: &mut Context<Self>) {
        let scan = cx.background_spawn(async { transport::ports() });
        cx.spawn(async move |this, cx| {
            let ports = scan.await;
            let _ = this.update(cx, |this, cx| {
                if this.state != State::Idle {
                    return;
                }
                match ports {
                    Ok(ports) => {
                        if !this.port.as_ref().is_some_and(|p| ports.contains(p)) {
                            this.port = ports.first().cloned();
                        }
                        this.ports = ports;
                        if manual {
                            this.feedback(format!("发现 {} 个串口", this.ports.len()), false, cx);
                        }
                    }
                    Err(e) => this.feedback(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(target_family = "wasm")]
    fn choose(&mut self, open: bool, cx: &mut Context<Self>) {
        self.state = State::Choosing;
        let request = transport::request_port();
        cx.spawn(async move |this, cx| {
            let choice = request.await;
            let _ = this.update(cx, |this, cx| {
                this.state = State::Idle;
                match choice {
                    Ok(Some(name)) => {
                        this.port = Some(name);
                        if open {
                            this.toggle_connection(cx);
                        }
                    }
                    Ok(None) => {}
                    Err(e) => this.feedback(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        if self.state.connected() {
            self.timer = None;
            if let Some(writer) = self.writer.take() {
                writer.close();
                self.state = State::Closing;
            } else {
                self.state = State::Idle;
            }
            cx.notify();
            return;
        }
        if self.state != State::Idle {
            return;
        }
        let Some(baud) = self
            .baud
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|v| *v != 0)
        else {
            return self.feedback("波特率需为正整数", true, cx);
        };
        self.settings.baud = baud;
        let Some(name) = self.port.clone() else {
            #[cfg(target_family = "wasm")]
            self.choose(true, cx);
            #[cfg(not(target_family = "wasm"))]
            Self::refresh(true, cx);
            return;
        };
        self.state = State::Opening;
        let Connection { writes, events } = transport::connect(name, self.settings);
        self.writer = Some(writes);
        cx.spawn(async move |this, cx| {
            while let Ok(first) = events.recv().await {
                let active = this.update(cx, |this, cx| {
                    let pending = std::iter::from_fn(|| events.try_recv().ok());
                    for event in std::iter::once(first).chain(pending).take(128) {
                        match event {
                            Event::Open => {
                                this.trace.start_session();
                                this.state = State::Online;
                                this.show_settings = false;
                            }
                            Event::Data(dir, bytes) => this.record(dir, &bytes),
                            Event::Closed(closed) => {
                                this.closed(closed, cx);
                                return false;
                            }
                        }
                    }
                    cx.notify();
                    true
                });
                if !matches!(active, Ok(true)) {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| this.closed(Err("串口已断开".into()), cx));
        })
        .detach();
        cx.notify();
    }

    fn closed(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.writer = None;
        self.timer = None;
        self.state = State::Idle;
        if let Err(error) = result {
            self.feedback(error, true, cx);
        }
        cx.notify();
    }

    fn loopback(&mut self, cx: &mut Context<Self>) {
        if self.state == State::Loopback {
            return self.toggle_connection(cx);
        }
        if self.state != State::Idle {
            return;
        }
        self.state = State::Loopback;
        self.notice = None;
        self.show_settings = false;
        let _ = self.write(b"Hello, Serial GPUI!\r\n".to_vec());
        cx.notify();
    }

    fn record(&mut self, dir: Direction, bytes: &[u8]) {
        let discarded = self.trace.discarded;
        self.trace.push(dir, bytes, &transport::clock());
        let old = self.list.item_count();
        let removed = (self.trace.discarded - discarded).min(old);
        if removed > 0 {
            self.list.splice(0..removed, 0);
        }
        let retained = old - removed;
        let unchanged = retained.saturating_sub(1);
        self.list
            .splice(unchanged..retained, self.trace.rows.len() - unchanged);
    }

    fn write(&mut self, data: Vec<u8>) -> Result<(), &'static str> {
        if self.state == State::Loopback {
            self.record(Direction::Tx, &data);
            self.record(Direction::Rx, &data);
            return Ok(());
        }
        let writer = self.writer.as_ref().ok_or("请先连接串口或启动回环")?;
        writer.try_send(data).map_err(|_| "上一条数据仍在发送")
    }

    fn command(&self, cx: &App) -> Command {
        Command {
            text: self.editor.read(cx).value().to_string(),
            hex: self.send_hex,
            ending: self.ending,
        }
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        if self.timer.take().is_some() {
            cx.notify();
            return;
        }
        if !self.state.connected() {
            return self.feedback("请先连接串口或启动回环", true, cx);
        }
        let data = match self.command(cx).bytes() {
            Ok(data) => data,
            Err(e) => return self.feedback(e, true, cx),
        };
        let interval = if self.repeating {
            match self.interval.read(cx).value().trim().parse::<u32>() {
                Ok(ms) if ms > 0 => Some(Duration::from_millis(ms.into())),
                _ => return self.feedback("发送间隔需为正整数，单位为毫秒", true, cx),
            }
        } else {
            None
        };
        if let Err(e) = self.write(data.clone()) {
            return self.feedback(e, true, cx);
        }
        self.notice = None;
        if let Some(period) = interval {
            let clock = cx.background_executor().clone();
            let mut next = clock.now() + period;
            self.timer = Some(cx.spawn(async move |this, cx| {
                loop {
                    clock
                        .timer(next.saturating_duration_since(clock.now()))
                        .await;
                    let sent = this.update(cx, |this, cx| {
                        if let Err(e) = this.write(data.clone()) {
                            this.timer = None;
                            this.feedback(e, true, cx);
                            return false;
                        }
                        cx.notify();
                        true
                    });
                    if !matches!(sent, Ok(true)) {
                        break;
                    }
                    next += period;
                    let now = clock.now();
                    if next <= now {
                        next = now + period;
                    }
                }
            }));
        }
        cx.notify();
    }

    fn mode(&mut self, hex: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.send_hex = hex;
        self.timer = None;
        self.editor.update(cx, |input, cx| {
            input.set_placeholder(
                if hex {
                    "AA 55 01 00 FE"
                } else {
                    "输入要发送的内容"
                },
                window,
                cx,
            );
        });
        cx.notify();
    }

    fn recall(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let cmd = self.commands[index].clone();
        self.mode(cmd.hex, window, cx);
        self.ending = cmd.ending;
        self.editor.update(cx, |input, cx| {
            input.set_value(cmd.text, window, cx);
            input.focus(window, cx);
        });
        self.show_settings = false;
        cx.notify();
    }

    fn save_command(&mut self, cx: &mut Context<Self>) {
        let cmd = self.command(cx);
        if let Err(e) = cmd.bytes() {
            return self.feedback(e, true, cx);
        }
        if self.commands.contains(&cmd) {
            return self.feedback("指令已在列表中", false, cx);
        }
        let mut commands = self.commands.clone();
        commands.insert(0, cmd);
        self.store_commands(commands, cx);
    }

    fn store_commands(&mut self, commands: Vec<Command>, cx: &mut Context<Self>) {
        let text = serde_json::to_string(&commands).expect("serializable commands");
        match transport::save_commands(&text) {
            Ok(()) => self.commands = commands,
            Err(e) => self.feedback(format!("快捷指令保存失败 · {e}"), true, cx),
        }
        cx.notify();
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        if self.trace.rows.is_empty() {
            return self.feedback("暂无可导出的数据", false, cx);
        }
        let text = self.trace.export(self.show_hex);
        let name = format!("serial-{}.txt", transport::clock().replace([':', '.'], "-"));
        #[cfg(target_family = "wasm")]
        transport::download(&name, &text);
        #[cfg(not(target_family = "wasm"))]
        {
            let dir = std::env::home_dir().unwrap_or_default();
            let path = cx.prompt_for_new_path(&dir, Some(&name));
            cx.spawn(async move |this, cx| {
                let result = match path.await {
                    Ok(Ok(Some(path))) => cx
                        .background_spawn(async move { std::fs::write(path, text) })
                        .await
                        .map_err(|e| e.to_string()),
                    Ok(Ok(None)) => return,
                    Ok(Err(e)) => Err(e.to_string()),
                    Err(e) => Err(e.to_string()),
                };
                let _ = this.update(cx, |this, cx| match result {
                    Ok(()) => this.feedback("日志已导出", false, cx),
                    Err(e) => this.feedback(format!("导出失败 · {e}"), true, cx),
                });
            })
            .detach();
        }
    }
}
