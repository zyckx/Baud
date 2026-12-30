mod esp;
mod firmware;
mod program;
mod readback;
mod stm;
mod view;

use crate::{
    platform,
    session::{Session, State},
    ui::{Notice, choice::Choice, controls::field_input, feedback},
};
use firmware::{Firmware, Layout, hex, memory, size};
use gpui::{
    App, Context, Entity, EventEmitter, Image, ImageFormat, ScrollHandle, Subscription, Task,
    Window, prelude::*,
};
use gpui_kit::component::input::{InputEvent, InputState};
use program::Stage as Phase;
use std::{path::PathBuf, sync::Arc};

const MODELS: [&str; 6] = [
    "ESP32-S3",
    "ESP32-C6",
    "ESP32-P4",
    "STM32F103C8T6",
    "STM32F411CEU6",
    "STM32F407VGT6",
];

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
    device: Choice<usize>,
    baud: Choice<&'static str>,
    erase: Choice<bool>,
    verify: bool,
    reset: bool,
    files: Vec<Entry>,
    log: Vec<Log>,
}

impl Family {
    fn new(model: usize, window: &mut Window, cx: &mut Context<FlashView>) -> Self {
        let device = Choice::new(
            "芯片型号",
            [model, model + 1, model + 2].map(|i| (i, MODELS[i])),
            model,
            window,
            cx,
        );
        device.on_change(cx, |this, cx| {
            this.choose(this.current().device.value(cx), cx)
        });
        let speeds = ["115200", "230400", "460800", "921600"];
        let baud = Choice::new(
            "烧录波特率",
            speeds.map(|s| (s, s)),
            if model < 3 { "460800" } else { "115200" },
            window,
            cx,
        );
        baud.on_change(cx, |_, cx| cx.notify());
        let erase = Choice::new(
            "擦除方式",
            [(false, "按需擦除"), (true, "整片擦除")],
            false,
            window,
            cx,
        );
        Self {
            model,
            device,
            baud,
            erase,
            verify: true,
            reset: true,
            files: Vec::new(),
            log: Vec::new(),
        }
    }
}

pub struct FlashView {
    session: Entity<Session>,
    targets: Vec<serial_io::Port>,
    target: String,
    detected: Option<(usize, u64)>,
    scanning: bool,
    detecting: bool,
    families: [Family; 2],
    family: usize,
    interface: Choice<bool>,
    speed: Choice<&'static str>,
    boards: [Arc<Image>; 4],
    layout: Layout,
    log_scroll: ScrollHandle,
    file_scroll: ScrollHandle,
    importing: bool,
    runner: Option<Task<()>>,
    request: Option<readback::Request>,
    total: u64,
    stop: Arc<std::sync::atomic::AtomicBool>,
    phase: Phase,
    progress: f32,
}
impl EventEmitter<Notice> for FlashView {}

impl FlashView {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
        interface.on_change(cx, |this, cx| this.scan(cx));
        speed.on_change(cx, |_, cx| cx.notify());
        Self {
            session,
            targets: Vec::new(),
            target: String::new(),
            detected: None,
            scanning: false,
            detecting: false,
            stop: Arc::default(),
            families: [Family::new(0, window, cx), Family::new(3, window, cx)],
            family: 0,
            interface,
            speed,
            boards: [
                include_bytes!("../../assets/flash/esp32-s3.png").as_slice(),
                include_bytes!("../../assets/flash/esp32-c6.png").as_slice(),
                include_bytes!("../../assets/flash/esp32-p4.png").as_slice(),
                include_bytes!("../../assets/flash/stm32.png").as_slice(),
            ]
            .map(|data| Arc::new(Image::from_bytes(ImageFormat::Png, data.to_vec()))),
            layout: Layout::default(),
            log_scroll: ScrollHandle::new(),
            file_scroll: ScrollHandle::new(),
            importing: false,
            runner: None,
            request: None,
            total: 0,
            phase: Phase::Ready,
            progress: 0.,
        }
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
    fn swd(&self, cx: &App) -> bool {
        self.stm() && self.interface.value(cx)
    }
    pub(crate) fn link(&self, cx: &App) -> String {
        if self.swd(cx) {
            format!("ST-LINK / SWD · {}", self.speed.value(cx))
        } else if self.stm() {
            format!("串口 ISP · {} · 8E1", self.current().baud.value(cx))
        } else {
            format!("{} baud", self.current().baud.value(cx))
        }
    }

    fn choose(&mut self, model: usize, cx: &mut Context<Self>) {
        if model == self.current().model || self.busy() {
            return;
        }
        let swd = self.swd(cx);
        self.family = usize::from(model >= 3);
        self.current_mut().model = model;
        if swd != self.swd(cx) {
            self.scan(cx);
        } else {
            self.refresh(cx);
        }
    }

    pub(crate) fn busy(&self) -> bool {
        self.runner.is_some() || self.importing || self.detecting || self.scanning
    }

    fn capacity(&self) -> Option<u64> {
        if self.stm() {
            let range = memory(self.current().model, None);
            Some(range.end - range.start)
        } else {
            self.detected
                .filter(|(m, _)| *m == self.current().model)
                .map(|(_, size)| size)
        }
    }

    pub(crate) fn scan(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let swd = self.swd(cx);
        self.scanning = true;
        self.detected = None;
        self.refresh(cx);
        let scan = cx.background_spawn(async move {
            if swd {
                stm::probes().map(|list| {
                    list.into_iter()
                        .map(|name| serial_io::Port {
                            label: format!("ST-LINK · {name}"),
                            name,
                        })
                        .collect()
                })
            } else {
                serial_io::ports()
            }
        });
        cx.spawn(async move |this, cx| {
            let result = scan.await;
            let _ = this.update(cx, |this, cx| {
                this.scanning = false;
                this.targets = match result {
                    Ok(list) => list,
                    Err(message) => {
                        this.write("ERR", &message);
                        feedback(message, true, cx);
                        Vec::new()
                    }
                };
                if !this.targets.iter().any(|p| p.name == this.target) {
                    this.target = match this.targets.as_slice() {
                        [only] => only.name.clone(),
                        _ => String::new(),
                    };
                }
                this.refresh(cx);
            });
        })
        .detach();
    }

    fn target_error(&self, cx: &App) -> Option<&'static str> {
        if self.target.is_empty() {
            return Some(if self.targets.is_empty() {
                if self.swd(cx) {
                    "未发现 ST-LINK"
                } else {
                    "未发现串口"
                }
            } else if self.swd(cx) {
                "请选择 ST-LINK"
            } else {
                "请选择串口"
            });
        }
        let session = self.session.read(cx);
        if !self.swd(cx)
            && !matches!(session.state, State::Idle | State::Loopback)
            && session.name == self.target
        {
            return Some("请先断开终端串口");
        }
        None
    }

    fn detect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(message) = self.target_error(cx) {
            return feedback(message, true, cx);
        }
        let port = self.target.clone();
        self.detecting = true;
        self.detected = None;
        self.refresh(cx);
        let probe = cx.background_spawn(async move { esp::detect(&port) });
        cx.spawn_in(window, async move |this, cx| {
            let result = probe.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.detecting = false;
                match result {
                    Ok((model, bytes)) => {
                        this.detected = Some((model, bytes));
                        this.current_mut().model = model;
                        this.current().device.set(model, window, cx);
                        this.write(
                            "OK",
                            format!(
                                "{} · {} · Flash {}",
                                this.target,
                                MODELS[model],
                                size(bytes)
                            ),
                        );
                    }
                    Err(message) => {
                        this.write("ERR", &message);
                        feedback(message, true, cx);
                    }
                }
                this.refresh(cx);
            });
        })
        .detach();
    }

    fn check_layout(&mut self) {
        self.layout = Layout::check(
            self.current().model,
            self.capacity(),
            self.current().files.iter().map(|entry| &entry.file),
        );
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.check_layout();
        self.request = None;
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

    fn import(&mut self, paths: Option<Vec<PathBuf>>, window: &mut Window, cx: &mut Context<Self>) {
        let family = self.family;
        let stm = self.stm();
        let end = self
            .current()
            .files
            .iter()
            .filter_map(|f| f.file.end())
            .fold(
                memory(self.current().model, self.capacity()).start,
                u64::max,
            );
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
