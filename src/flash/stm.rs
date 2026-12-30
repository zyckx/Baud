use super::{
    MODELS,
    firmware::{STM_BASE, STM_MODELS},
    program::{Job, Reporter, Segment, Stage},
    readback,
};
use std::{
    env, fs,
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

const INSTALL: &str = "未找到 STM32CubeProgrammer，请安装 ST 官方工具或设置 STM32_PROGRAMMER_CLI";
const UART_RUN: [&str; 2] = ["-g", "0x08000000"];

fn programmer() -> Result<Command, String> {
    let exe = format!("STM32_Programmer_CLI{}", env::consts::EXE_SUFFIX);
    let path = if let Some(custom) = env::var_os("STM32_PROGRAMMER_CLI") {
        PathBuf::from(custom)
    } else {
        let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
        let bin = "STMicroelectronics/STM32Cube/STM32CubeProgrammer/bin";
        if let Some(root) = env::var_os("ProgramFiles") {
            dirs.push(Path::new(&root).join(bin));
        }
        if let Some(home) = env::var_os("HOME") {
            dirs.push(Path::new(&home).join(bin));
        }
        dirs.push("/opt/st/stm32cubeprogrammer/bin".into());
        for app in [
            "/Applications/STMicroelectronics/STM32Cube/STM32CubeProgrammer/STM32CubeProgrammer.app",
            "/Applications/STM32CubeProgrammer.app",
        ] {
            dirs.push(Path::new(app).join("Contents/MacOS/bin"));
            dirs.push(Path::new(app).join("Contents/Resources/bin"));
        }
        dirs.into_iter()
            .map(|dir| dir.join(&exe))
            .find(|p| p.is_file())
            .ok_or(INSTALL)?
    };
    if !path.is_file() {
        return Err(INSTALL.into());
    }
    let mut cmd = Command::new(path);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    Ok(cmd)
}

fn cli_error(err: io::Error) -> String {
    format!("无法运行 STM32CubeProgrammer，{err}")
}

pub(super) fn probes() -> Result<Vec<String>, String> {
    let output = programmer()?
        .args(["-l", "stlink-only"])
        .output()
        .map_err(cli_error)?;
    if !output.status.success() {
        return Err("无法枚举 ST-LINK，请检查驱动".into());
    }
    Ok(probe_serials(&String::from_utf8_lossy(&output.stdout)))
}

fn probe_serials(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(label, _)| label.trim().eq_ignore_ascii_case("ST-LINK SN"))
        .map(|(_, serial)| serial.trim().to_owned())
        .filter(|serial| !serial.is_empty())
        .collect()
}

fn connect(cmd: &mut Command, job: &Job, resume: bool) {
    cmd.arg("-c");
    if job.probe.is_empty() {
        cmd.arg(format!("port={}", job.port))
            .arg(format!("br={}", job.baud))
            .args(["P=EVEN", "db=8", "sb=1", "fc=OFF"]);
        // The UART bootloader already consumed its synchronization byte during identification.
        if resume {
            cmd.arg("noinit=1");
        }
    } else {
        cmd.arg("port=SWD")
            .arg(format!("sn={}", job.probe))
            .arg(format!("freq={}", job.frequency));
    }
}

fn download(cmd: &mut Command, job: &Job, path: &Path) {
    connect(cmd, job, true);
    if job.erase_all {
        cmd.args(["-e", "all", "--skipErase"]);
    }
    cmd.arg("-w").arg(path);
    if job.verify {
        cmd.arg("-v");
    }
    if job.reset {
        if job.probe.is_empty() {
            cmd.args(UART_RUN);
        } else {
            cmd.arg("-rst");
        }
    }
}

fn connect_read(cmd: &mut Command, job: &Job, resume: bool) {
    connect(cmd, job, resume);
    if !job.probe.is_empty() {
        // Leave the running application alone, including on repeated verification reads.
        cmd.arg("mode=HOTPLUG");
    }
}

fn upload(cmd: &mut Command, job: &Job, address: u32, length: u32, path: &Path) {
    connect_read(cmd, job, true);
    cmd.arg("-u")
        .arg(format!("0x{address:08X}"))
        .arg(format!("0x{length:X}"))
        .arg(path);
}

fn read_bin(path: &Path, length: u32) -> Result<Vec<u8>, String> {
    let data = fs::read(path).map_err(|e| format!("无法读取 STM32 临时 BIN 文件，{e}"))?;
    if data.len() != length as usize {
        return Err(format!(
            "STM32 读回长度不符，预期 {length} 字节，实际 {} 字节",
            data.len()
        ));
    }
    Ok(data)
}

struct Reader<'a> {
    job: &'a Job,
    report: &'a Reporter,
}

impl readback::Reader for Reader<'_> {
    fn read(&mut self, address: u32, length: u32) -> Result<Vec<u8>, String> {
        self.report.check()?;
        // Give each upload a fresh, nonexistent destination, even on a second pass.
        let dir = tempfile::tempdir().map_err(|e| format!("无法创建 STM32 临时目录，{e}"))?;
        let path = dir.path().join("read.bin");
        let mut cmd = programmer()?;
        upload(&mut cmd, self.job, address, length, &path);
        let device = run(cmd, self.report, 0)?;
        if device.id.is_some() {
            device.check_model(self.job.model)?;
        }
        device.read_capacity(self.job.model)?;
        read_bin(&path, length)
    }
}

pub(super) fn inspect(
    job: &Job,
    request: &readback::Request,
    report: &Reporter,
) -> Result<(), String> {
    report.check()?;
    report.stage(Stage::Connecting);
    let mut identify = programmer()?;
    connect_read(&mut identify, job, false);
    let device = run(identify, report, 0)?;
    let id = device.check_model(job.model)?;
    let capacity = device.read_capacity(job.model)?;
    report.detected(job.model, capacity);
    report.log(format!("已识别 STM32 设备 ID 0x{id:03X}"));
    readback::transfer(
        job,
        request,
        report,
        STM_BASE..STM_BASE + capacity,
        &mut Reader { job, report },
    )?;
    if job.reset && job.probe.is_empty() {
        report.check()?;
        report.stage(Stage::Resetting);
        let mut cmd = programmer()?;
        connect(&mut cmd, job, true);
        cmd.args(UART_RUN);
        run(cmd, report, 0).map_err(|e| format!("读取已完成，启动应用失败，{e}"))?;
    }
    Ok(())
}

pub(super) fn flash(job: &Job, report: &Reporter) -> Result<(), String> {
    report.check()?;
    report.stage(Stage::Connecting);
    let mut identify = programmer()?;
    let mut program = programmer()?;
    // One sparse download lets CubeProgrammer erase each affected sector just once.
    let mut image = tempfile::Builder::new()
        .suffix(".hex")
        .tempfile()
        .map_err(image_error)?;
    write_hex(&mut image, &job.segments).map_err(image_error)?;
    let path = image.into_temp_path();
    connect(&mut identify, job, false);
    let device = run(identify, report, 0)?;
    let id = device.check_model(job.model)?;
    report.log(format!("已识别 STM32 设备 ID 0x{id:03X}"));
    download(&mut program, job, &path);
    let total = job
        .segments
        .iter()
        .map(|segment| segment.data.len() as u64)
        .sum();
    report.stage(Stage::Erasing);
    run(program, report, total)?.check_download(job.verify)
}

fn image_error(err: io::Error) -> String {
    format!("无法写入临时 HEX 固件，{err}")
}

fn write_hex(writer: impl Write, segments: &[Segment]) -> io::Result<()> {
    let mut out = BufWriter::new(writer);
    let mut upper = None;
    for segment in segments {
        let mut address = segment.address;
        let mut data = segment.data.as_ref();
        while !data.is_empty() {
            let high = (address >> 16) as u16;
            if upper != Some(high) {
                record(&mut out, 0, 4, &high.to_be_bytes())?;
                upper = Some(high);
            }
            let offset = address as u16;
            let len = data.len().min(32).min(0x10000 - offset as usize);
            record(&mut out, offset, 0, &data[..len])?;
            data = &data[len..];
            address += len as u32;
        }
    }
    record(&mut out, 0, 1, &[])?;
    out.flush()
}

fn record(out: &mut impl Write, address: u16, kind: u8, data: &[u8]) -> io::Result<()> {
    let [high, low] = address.to_be_bytes();
    let mut checksum = 0u8;
    write!(out, ":")?;
    for byte in [data.len() as u8, high, low, kind].iter().chain(data) {
        checksum = checksum.wrapping_sub(*byte);
        write!(out, "{byte:02X}")?;
    }
    writeln!(out, "{checksum:02X}")
}

#[derive(Default)]
struct Output {
    id: Option<u16>,
    capacity_kb: Option<u64>,
    writing: bool,
    downloaded: bool,
    verified: bool,
    error: Option<&'static str>,
}

impl Output {
    fn read_capacity(&self, model: usize) -> Result<u64, String> {
        let expected = STM_MODELS[model - 3].1;
        let actual = self.capacity_kb.unwrap_or(expected);
        if actual != expected {
            return Err(format!(
                "设备闪存为 {actual} KB，与 {} 的 {expected} KB 不匹配",
                MODELS[model]
            ));
        }
        Ok(actual * 1024)
    }

    fn check_model(&self, model: usize) -> Result<u16, String> {
        let id = self
            .id
            .ok_or("无法读取 STM32 设备 ID，请检查连接和启动模式")?;
        let expected = [0x410, 0x431, 0x413][model - 3];
        if expected != id {
            return Err(format!("设备 ID 0x{id:03X} 与 {} 不匹配", MODELS[model]));
        }
        if let Some(kb) = self.capacity_kb
            && kb < STM_MODELS[model - 3].1
        {
            return Err(format!("设备闪存仅 {kb} KB，与 {} 不匹配", MODELS[model]));
        }
        Ok(id)
    }

    fn check_download(&self, verify: bool) -> Result<(), String> {
        if !self.downloaded {
            return Err("STM32CubeProgrammer 未确认写入完成".into());
        }
        if verify && !self.verified {
            return Err("STM32CubeProgrammer 未确认校验通过".into());
        }
        Ok(())
    }

    fn line(&mut self, raw: &[u8], report: &Reporter, total: u64) {
        let line = String::from_utf8_lossy(raw).to_ascii_lowercase();
        if line.contains("error:")
            || line.contains("error :")
            || line.contains("failed to ")
            || line.trim_end().ends_with("failed")
            || line.contains("under read out protection")
            || line.contains("readout protection is active")
            || line.contains("readout protection is enabled")
        {
            self.error
                .get_or_insert(if line.contains("protect") || line.contains("rdp") {
                    "STM32 闪存受保护"
                } else if line.contains("upload") || line.contains("read memory") {
                    "STM32 读取失败，请检查连接和读保护状态"
                } else if line.contains("verif") {
                    "STM32 校验失败"
                } else if line.contains("erase") {
                    "STM32 擦除失败"
                } else if line.contains("reset") || line.contains("start operation") {
                    "STM32 复位或启动失败"
                } else if total == 0 {
                    "无法连接 STM32，请检查接线、端口和启动模式"
                } else {
                    "STM32 烧录失败，请检查连接和写保护状态"
                });
        }
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            if key.contains("device id") || key.contains("chip id") {
                let digits = value
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_start_matches("0x");
                self.id = u16::from_str_radix(digits, 16).ok();
            } else if key.contains("flash size") {
                let number = value
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .unwrap_or("");
                self.capacity_kb = number.parse::<u64>().ok().map(|size| {
                    if value.contains("mb") {
                        size * 1024
                    } else {
                        size
                    }
                });
            }
        }
        if line.contains("download in progress") {
            self.writing = true;
            report.stage(Stage::WritingAll);
        } else if line.contains("file download complete") {
            self.writing = false;
            self.downloaded = true;
            report.progress(total);
        } else if line.contains("verifying") {
            report.stage(Stage::Verifying);
        } else if line.contains("download verified successfully") {
            self.verified = true;
        } else if line.contains("reset is performed") || line.contains("starting operation") {
            report.stage(Stage::Resetting);
        } else if self.writing
            && let Some((before, _)) = line.rsplit_once('%')
            && let Some(digits) = before
                .trim_end()
                .rsplit(|c: char| !c.is_ascii_digit())
                .next()
            && let Ok(percent @ 0..=100) = digits.parse::<u64>()
        {
            report.progress(total * percent / 100);
        }
    }
}

fn run(mut cmd: Command, report: &Reporter, total: u64) -> Result<Output, String> {
    report.check()?;
    let (reader, writer) = io::pipe().map_err(cli_error)?;
    let mut child = cmd
        .stdout(writer.try_clone().map_err(cli_error)?)
        .stderr(writer)
        .spawn()
        .map_err(cli_error)?;
    drop(cmd);
    // Drain both streams during the operation, even if the CLI waits for a board.
    let (status, output) = thread::scope(|scope| {
        let stream = scope.spawn(move || {
            let mut output = Output::default();
            let mut line = Vec::new();
            for byte in BufReader::new(reader).bytes() {
                let byte = byte.map_err(cli_error)?;
                line.push(byte);
                if matches!(byte, b'\r' | b'\n' | b'%') {
                    output.line(&line, report, total);
                    line.clear();
                }
            }
            output.line(&line, report, total);
            Ok::<_, String>(output)
        });
        loop {
            if let Err(cancelled) = report.check() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(cancelled);
            }
            if let Some(status) = child.try_wait().map_err(cli_error)? {
                let output = stream
                    .join()
                    .map_err(|_| "无法读取 STM32CubeProgrammer 输出")??;
                return Ok((status, output));
            }
            thread::sleep(Duration::from_millis(40));
        }
    })?;
    report.check()?;
    if let Some(message) = output.error {
        return Err(message.into());
    }
    if !status.success() {
        return Err(format!("STM32CubeProgrammer 运行失败，{status}"));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::super::program::{Event, channel};
    use super::*;

    fn args(cmd: &Command) -> Vec<&str> {
        cmd.get_args().map(|arg| arg.to_str().unwrap()).collect()
    }

    fn uart_job() -> Job {
        Job {
            model: 4,
            port: "COM12".into(),
            baud: 57600,
            probe: String::new(),
            frequency: 2400,
            erase_all: false,
            verify: false,
            reset: false,
            segments: vec![],
        }
    }

    #[test]
    fn readback_resumes_uart_and_keeps_swd_in_hotplug_mode() {
        let mut job = uart_job();
        job.erase_all = true;
        job.verify = true;
        job.reset = true;
        let uart = [
            "-c",
            "port=COM12",
            "br=57600",
            "P=EVEN",
            "db=8",
            "sb=1",
            "fc=OFF",
        ];
        let mut initial = Command::new("fixture");
        connect_read(&mut initial, &job, false);
        assert_eq!(args(&initial), uart);
        let path = Path::new("my read.bin");
        let read = ["-u", "0x0801FE00", "0x200", "my read.bin"];
        for _ in 0..2 {
            let mut cmd = Command::new("fixture");
            upload(&mut cmd, &job, 0x0801_fe00, 512, path);
            assert_eq!(args(&cmd), [&uart[..], &["noinit=1"], &read[..]].concat());
        }

        job.probe = "00001234".into();
        let swd = ["-c", "port=SWD", "sn=00001234", "freq=2400", "mode=HOTPLUG"];
        let mut initial = Command::new("fixture");
        connect_read(&mut initial, &job, false);
        assert_eq!(args(&initial), swd);
        let mut cmd = Command::new("fixture");
        upload(&mut cmd, &job, 0x0801_fe00, 512, path);
        assert_eq!(args(&cmd), [&swd[..], &read[..]].concat());
    }

    #[test]
    fn whole_chip_read_uses_known_capacity_and_rejects_conflicts() {
        let (report, _rx) = channel();
        let mut device = Output::default();
        assert_eq!(device.read_capacity(3), Ok(64 * 1024));
        device.line(b"Flash size : 128 KBytes", &report, 0);
        let mismatch = device.read_capacity(3).unwrap_err();
        assert!(mismatch.contains("128 KB") && mismatch.contains("64 KB"));
        assert!(device.read_capacity(4).is_err());
        device.line(b"Flash size : 1 MBytes", &report, 0);
        assert_eq!(device.read_capacity(5), Ok(1024 * 1024));
    }

    #[test]
    fn requires_a_complete_bin_for_every_upload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("read.bin");
        assert!(read_bin(&path, 3).is_err());
        fs::write(&path, [0x00, 0x40, 0xff]).unwrap();
        assert!(read_bin(&path, 2).is_err());
        assert!(read_bin(&path, 4).is_err());
        assert_eq!(read_bin(&path, 3).unwrap(), [0x00, 0x40, 0xff]);
    }

    #[test]
    fn uses_selected_transport_and_only_requested_actions() {
        let mut job = uart_job();
        let mut identify = Command::new("fixture");
        connect(&mut identify, &job, false);
        let uart = [
            "-c",
            "port=COM12",
            "br=57600",
            "P=EVEN",
            "db=8",
            "sb=1",
            "fc=OFF",
        ];
        assert_eq!(args(&identify), uart);

        let mut write = Command::new("fixture");
        download(&mut write, &job, Path::new("my app.hex"));
        assert_eq!(
            args(&write),
            [&uart[..], &["noinit=1", "-w", "my app.hex"]].concat()
        );

        job.reset = true;
        let mut go = Command::new("fixture");
        download(&mut go, &job, Path::new("app.hex"));
        assert!(args(&go).ends_with(&["-g", "0x08000000"]));

        job.probe = "00001234".into();
        job.erase_all = true;
        job.verify = true;
        let mut swd = Command::new("fixture");
        download(&mut swd, &job, Path::new("app.hex"));
        assert_eq!(
            args(&swd),
            [
                "-c",
                "port=SWD",
                "sn=00001234",
                "freq=2400",
                "-e",
                "all",
                "--skipErase",
                "-w",
                "app.hex",
                "-v",
                "-rst"
            ]
        );
    }

    #[test]
    fn streams_cli_progress_and_stops_on_failure_or_cancellation() {
        const CASE: &str = "BAUD_TEST_STM_CLI";
        if let Ok(case) = env::var(CASE) {
            if case == "protected" {
                eprintln!("Warning: The device is under Read Out Protection");
                return;
            }
            println!("Device ID : 0x431\nFlash size : 512 KBytes\nDownload in Progress:");
            if case == "wait" {
                thread::sleep(Duration::from_secs(5));
            }
            println!("=== 50%\r====== 100%\rFile download complete\nVerifying ...");
            if case == "error" {
                eprintln!("Error: verification failed");
            } else {
                println!("Download verified successfully");
            }
            return;
        }
        // Run only this test in a child process, never the real programmer.
        let fixture = |case: &str| {
            let mut cmd = Command::new(env::current_exe().unwrap());
            let module = module_path!().split_once("::").unwrap().1;
            let name =
                format!("{module}::streams_cli_progress_and_stops_on_failure_or_cancellation");
            cmd.args(["--exact", &name, "--nocapture"]).env(CASE, case);
            cmd
        };
        let (report, rx) = channel();
        let result = run(fixture("ok"), &report, 128).unwrap();
        assert_eq!(result.check_model(4), Ok(0x431));
        assert_eq!(result.capacity_kb, Some(512));
        result.check_download(true).unwrap();
        assert!(matches!(rx.try_recv(), Ok(Event::Stage(Stage::WritingAll))));
        assert!(matches!(rx.try_recv(), Ok(Event::Progress(64))));
        assert!(matches!(rx.try_recv(), Ok(Event::Progress(128))));
        assert!(run(fixture("error"), &report, 128).is_err());
        assert_eq!(
            run(fixture("protected"), &report, 0).err().as_deref(),
            Some("STM32 闪存受保护")
        );
        let (report, rx) = channel();
        let cmd = fixture("wait");
        let task = thread::spawn(move || run(cmd, &report, 128));
        assert!(matches!(
            rx.recv_blocking(),
            Ok(Event::Stage(Stage::WritingAll))
        ));
        drop(rx);
        assert!(task.join().unwrap().is_err());
    }

    #[test]
    fn selects_only_probe_serial_numbers() {
        let list = "ST-LINK SN  : 00001111\r\nST-LINK FW  : V2J44\r\nST-LINK SN  : 00002222\r\n";
        assert_eq!(probe_serials(list), ["00001111", "00002222"]);
        assert!(probe_serials("No ST-Link detected!").is_empty());
    }

    #[test]
    fn sparse_hex_keeps_gaps_and_switches_address_at_64k() {
        let segments = [
            Segment {
                row: 0,
                address: 0x0800_fffe,
                data: [1, 2, 3, 4].into(),
            },
            Segment {
                row: 1,
                address: 0x0801_0010,
                data: [5].into(),
            },
        ];
        let mut bytes = Vec::new();
        write_hex(&mut bytes, &segments).unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            concat!(
                ":020000040800F2\n",
                ":02FFFE000102FE\n",
                ":020000040801F1\n",
                ":020000000304F7\n",
                ":0100100005EA\n",
                ":00000001FF\n"
            )
        );
    }

    #[test]
    fn checks_device_family_and_density_before_erasing() {
        let mut device = Output::default();
        assert!(device.check_model(3).is_err());
        for (model, id) in [(3, 0x410), (4, 0x431), (5, 0x413)] {
            device.id = Some(id);
            assert_eq!(device.check_model(model), Ok(id));
        }
        assert!(device.check_model(4).is_err());
        device.capacity_kb = Some(512);
        assert!(device.check_model(5).is_err());
    }

    #[test]
    fn requires_confirmation_for_each_requested_operation() {
        let mut result = Output::default();
        assert!(result.check_download(false).is_err());
        result.downloaded = true;
        assert!(result.check_download(false).is_ok());
        assert!(result.check_download(true).is_err());
        result.verified = true;
        assert!(result.check_download(true).is_ok());
    }
}
