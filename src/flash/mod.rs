mod firmware;
mod simulation;
mod view;

use crate::{
    platform,
    session::{DEMOS, Session},
    ui::{Notice, choice::Choice, controls::field_input, feedback},
};
use firmware::{Firmware, Layout, hex, memory, size};
use gpui::{
    App, Context, Entity, EventEmitter, Image, ImageFormat, ScrollHandle, Subscription, Task,
    Window, prelude::*,
};
use gpui_kit::component::input::{InputEvent, InputState};
use simulation::Phase;
use std::{path::PathBuf, sync::Arc};

pub struct ReturnToTerminal;

struct Entry {
    file: Firmware,
    address: Entity<InputState>,
    _changes: Subscription,
}

impl Entry {
    fn new(file: Firmware, window: &mut Window, cx: &mut Context<FlashView>) -> Self {
        let address = field_input("烧录地址", &file.address, window, cx);
        let changes = cx.subscribe_in(
            &address,
            window,
            |this, input, event: &InputEvent, window, cx| {
                let text = input.read(cx).value();
                match event {
                    InputEvent::Change => {
                        if let Some(row) = this
                            .current_mut()
                            .files
                            .iter_mut()
                            .find(|f| &f.address == input)
                        {
                            row.file.address = text.trim().into();
                            this.refresh(cx);
                        }
                    }
                    InputEvent::Blur => {
                        if let Some(digits) = text
                            .trim()
                            .strip_prefix("0x")
                            .or_else(|| text.trim().strip_prefix("0X"))
                            && let Ok(value) = u32::from_str_radix(digits, 16)
                        {
                            let normalized = hex(value as u64, this.stm());
                            if text.as_str() != normalized {
                                input.update(cx, |s, cx| s.set_value(normalized, window, cx));
                            }
                        }
                    }
                    _ => {}
                }
            },
        );
        Self {
            file,
            address,
            _changes: changes,
        }
    }
}

struct Log {
    time: String,
    level: &'static str,
    text: String,
}

struct Family {
    model: usize,
    baud: Choice<&'static str>,
    verify: bool,
    reset: bool,
    files: Vec<Entry>,
    log: Vec<Log>,
}

impl Family {
    fn new(model: usize, window: &mut Window, cx: &mut Context<FlashView>) -> Self {
        let speeds = ["115200", "230400", "460800", "921600"];
        let baud = Choice::new(
            "烧录波特率",
            speeds.map(|s| (s, s)),
            if model < 3 { "460800" } else { "115200" },
            window,
            cx,
        );
        baud.on_change(cx, |_, cx| cx.notify());
        Self {
            model,
            baud,
            verify: true,
            reset: true,
            files: Firmware::examples(model >= 3)
                .into_iter()
                .map(|f| Entry::new(f, window, cx))
                .collect(),
            log: Vec::new(),
        }
    }
}

pub struct FlashView {
    session: Entity<Session>,
    families: [Family; 2],
    family: usize,
    device: Choice<usize>,
    interface: Choice<bool>,
    speed: Choice<&'static str>,
    erase: Choice<bool>,
    boards: [Arc<Image>; 4],
    connection: Option<(usize, bool, bool)>,
    layout: Layout,
    log_scroll: ScrollHandle,
    file_scroll: ScrollHandle,
    importing: bool,
    runner: Option<Task<()>>,
    phase: Phase,
    progress: f32,
}
impl EventEmitter<Notice> for FlashView {}
impl EventEmitter<ReturnToTerminal> for FlashView {}

impl FlashView {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let device = Choice::new(
            "芯片型号",
            [3, 4, 5].map(|i| (i, DEMOS[i].1)),
            3,
            window,
            cx,
        );
        let interface = Choice::new(
            "烧录方式",
            [(false, "串口 ISP"), (true, "ST-LINK / SWD")],
            false,
            window,
            cx,
        );
        let speed = Choice::new(
            "SWD 频率",
            ["400 kHz", "1000 kHz", "1800 kHz", "4000 kHz"].map(|s| (s, s)),
            "4000 kHz",
            window,
            cx,
        );
        let erase = Choice::new(
            "擦除方式",
            [(false, "按需擦除"), (true, "整片擦除")],
            false,
            window,
            cx,
        );
        interface.on_change(cx, |this, cx| this.sync_link(cx));
        speed.on_change(cx, |_, cx| cx.notify());
        device.on_change(cx, |this, cx| this.choose(this.device.value(cx), cx));
        cx.observe_in(&session, window, |this, session, window, cx| {
            if let Some(model) = session.read(cx).demo {
                this.set_model(model);
                if model >= 3 && this.device.value(cx) != model {
                    this.device.set(model, window, cx);
                }
            }
            this.sync_link(cx);
        })
        .detach();
        let model = session.read(cx).demo.unwrap_or(0);
        let mut view = Self {
            session,
            families: [Family::new(0, window, cx), Family::new(3, window, cx)],
            family: 0,
            device,
            interface,
            speed,
            erase,
            boards: [
                include_bytes!("../../assets/flash/esp32-s3.png").as_slice(),
                include_bytes!("../../assets/flash/esp32-c6.png").as_slice(),
                include_bytes!("../../assets/flash/esp32-p4.png").as_slice(),
                include_bytes!("../../assets/flash/stm32.png").as_slice(),
            ]
            .map(|data| Arc::new(Image::from_bytes(ImageFormat::Png, data.to_vec()))),
            connection: None,
            layout: Layout::default(),
            log_scroll: ScrollHandle::new(),
            file_scroll: ScrollHandle::new(),
            importing: false,
            runner: None,
            phase: Phase::Ready,
            progress: 0.,
        };
        view.set_model(model);
        if model >= 3 {
            view.device.set(model, window, cx);
        }
        view.sync_link(cx);
        view
    }
    fn current(&self) -> &Family {
        &self.families[self.family]
    }
    fn current_mut(&mut self) -> &mut Family {
        &mut self.families[self.family]
    }
    pub(crate) fn stm(&self) -> bool {
        self.family == 1
    }
    fn connected(&self) -> bool {
        self.connection.is_some_and(|(_, _, connected)| connected)
    }
    pub(crate) fn swd(&self, cx: &App) -> bool {
        self.stm() && self.interface.value(cx)
    }
    pub(crate) fn link(&self, cx: &App) -> String {
        if self.swd(cx) {
            format!("ST-LINK / SWD · {}", self.speed.value(cx))
        } else if self.stm() {
            format!(
                "串口 ISP · {} · {} · 8E1",
                DEMOS[self.current().model].0,
                self.current().baud.value(cx)
            )
        } else {
            format!("{} baud", self.current().baud.value(cx))
        }
    }

    fn set_model(&mut self, model: usize) {
        if self.current().model != model {
            self.stop();
            self.family = usize::from(model >= 3);
            self.current_mut().model = model;
        }
    }

    fn choose(&mut self, model: usize, cx: &mut Context<Self>) {
        if model == self.current().model {
            return;
        }
        self.set_model(model);
        // A real serial link remains untouched when choosing a simulated target.
        if self.session.read(cx).demo.is_some() {
            self.session.update(cx, |s, cx| s.select_demo(model, cx));
        }
        self.sync_link(cx);
    }

    fn sync_link(&mut self, cx: &mut Context<Self>) {
        let model = self.current().model;
        let probe = self.swd(cx);
        let session = self.session.read(cx);
        let online = probe || session.demo.is_none() || session.state.connected();
        // At startup the simulated port opens after all workspace views are constructed.
        if !online && self.connection.is_none() {
            self.refresh(cx);
            return;
        }
        let key = (model, probe, online);
        if self.connection == Some(key) {
            return;
        }
        self.stop();
        self.connection = Some(key);
        let first = self.current().log.is_empty()
            && !self.current().files.is_empty()
            && self.current().files.iter().all(|f| f.file.example);
        if online {
            let (port, chip) = DEMOS[model];
            let target = if probe { "ST-LINK/V2" } else { port };
            self.write("OK", format!("已连接模拟设备  {target}  ·  {chip}"));
            let mem = memory(model);
            let detail = if self.stm() {
                format!("{} – {}", hex(mem.start, true), hex(mem.end - 1, true))
            } else {
                "SPI  80 MHz".into()
            };
            self.write(
                "INFO",
                format!("Flash  {}  ·  {detail}", size(mem.end - mem.start)),
            );
        } else {
            self.write("WARN", "设备未连接，请先在终端连接串口");
        }
        if first {
            self.write(
                "INFO",
                format!("载入示例固件  ·  {} 个文件", self.current().files.len()),
            );
        }
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.layout = Layout::check(
            self.current().model,
            self.current().files.iter().map(|entry| &entry.file),
        );
        self.phase = Phase::Ready;
        self.progress = 0.;
        cx.notify();
    }

    fn write(&mut self, level: &'static str, text: impl Into<String>) {
        self.write_in(self.family, level, text);
    }

    fn write_in(&mut self, family: usize, level: &'static str, text: impl Into<String>) {
        self.families[family].log.push(Log {
            time: platform::clock()[..8].into(),
            level,
            text: text.into(),
        });
        if family == self.family {
            self.log_scroll.scroll_to_bottom();
        }
    }

    fn reset_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.current_mut().files = Firmware::examples(self.stm())
            .into_iter()
            .map(|f| Entry::new(f, window, cx))
            .collect();
        self.write("INFO", "已恢复示例固件");
        self.refresh(cx);
    }

    fn import(&mut self, paths: Option<Vec<PathBuf>>, window: &mut Window, cx: &mut Context<Self>) {
        let family = self.family;
        let stm = self.stm();
        let end = self
            .current()
            .files
            .iter()
            .filter(|f| !(stm && f.file.example))
            .filter_map(|f| f.file.end())
            .fold(memory(self.current().model).start, u64::max);
        let prompt = paths.is_none().then(|| {
            cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: Some("添加固件".into()),
            })
        });
        let executor = cx.background_executor().clone();
        self.importing = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = async {
                let files = match prompt {
                    Some(dialog) => dialog
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e| e.to_string())?
                        .unwrap_or_default(),
                    None => paths.unwrap_or_default(),
                };
                executor
                    .spawn(async move { Firmware::load(files, stm, end) })
                    .await
            }
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.importing = false;
                match result {
                    Ok(files) if !files.is_empty() => {
                        let n = files.len();
                        let rows = &mut this.families[family].files;
                        if stm {
                            rows.retain(|f| !f.file.example)
                        }
                        rows.extend(files.into_iter().map(|f| Entry::new(f, window, cx)));
                        this.write_in(family, "INFO", format!("添加 {n} 个固件"));
                        if family == this.family {
                            this.file_scroll.scroll_to_bottom();
                            this.refresh(cx);
                        }
                    }
                    Ok(_) => {}
                    Err(message) => {
                        this.write_in(family, "WARN", &message);
                        feedback(message, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn action(&mut self, id: &str, _: &mut Window, cx: &mut Context<Self>) {
        match id {
            "fvClear" => {
                self.current_mut().log.clear();
                cx.notify();
            }
            "fvDownload" => {
                if self.current().log.is_empty() {
                    return feedback("暂无烧录日志", false, cx);
                }
                let data = self
                    .current()
                    .log
                    .iter()
                    .map(|l| format!("{}  {}  {}\n", l.time, l.level, l.text))
                    .collect::<String>();
                let file = if self.stm() {
                    "stm32-flash.log"
                } else {
                    "esp-flash.log"
                };
                let save = platform::save_file(file.into(), data.into_bytes(), false, cx);
                cx.spawn(async move |this, cx| {
                    let result = save.await;
                    let _ = this.update(cx, |_, cx| match result {
                        Ok(true) => feedback("烧录日志已导出", false, cx),
                        Ok(false) => {}
                        Err(e) => feedback(format!("导出失败 · {e}"), true, cx),
                    });
                })
                .detach();
            }
            _ => {}
        }
    }
}
