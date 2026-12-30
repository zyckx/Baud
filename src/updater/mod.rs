mod download;
mod manifest;
mod notes;
mod portable;
#[cfg(unix)]
mod system;

pub(crate) use download::{Progress, Ready, latest};
pub(crate) use manifest::Offer;
use manifest::{CURRENT, checked_plan, saved, stable};
pub(crate) use notes::history;
use std::{
    env,
    ffi::OsStr,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

const APPLY: &str = "--baud-apply-update";
const STARTED: &str = "--baud-confirm-update";
const RESTORED: &str = "--baud-update-failed";

fn private_folder(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|m| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        m.is_dir()
    })
}

// Resolve the session ID under the current user's temporary directory.
fn staging(id: &OsStr) -> Result<PathBuf, String> {
    let suffix = id
        .to_str()
        .and_then(|v| v.strip_prefix(download::PREFIX))
        .ok_or("更新缓存无效")?;
    if suffix.len() != 16 || !suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("更新缓存名称无效".into());
    }
    let dir = env::temp_dir().join(id);
    if !private_folder(&dir) {
        return Err("更新缓存不可用".into());
    }
    Ok(dir)
}

pub struct Pending {
    ready: Ready,
    helper: Child,
}

impl Pending {
    pub fn commit(mut self) -> Result<(), String> {
        if fs::File::create_new(self.ready.dir.path().join("commit"))
            .and_then(|mut f| write!(f, "{}", self.ready.version))
            .is_err()
        {
            self.abort();
            return Err("无法确认安装".into());
        }
        self.ready.dir.disable_cleanup(true);
        Ok(())
    }

    pub fn abort(mut self) -> Ready {
        let _ = self.helper.kill();
        let _ = self.helper.wait();
        let _ = fs::remove_file(self.ready.dir.path().join("waiting"));
        #[cfg(windows)]
        let _ = fs::remove_file(self.ready.dir.path().join("BaudUpdate.exe"));
        self.ready
    }
}

impl Ready {
    pub fn prepare(self) -> Result<Pending, String> {
        let exe = env::current_exe().map_err(|_| "无法定位应用程序")?;
        let dir = self.dir.path();
        let id = dir.file_name().ok_or("更新目录无效")?;
        if staging(id)? != dir {
            return Err("更新缓存路径已更改".into());
        }
        #[cfg(windows)]
        let helper = {
            let path = dir.join("BaudUpdate.exe");
            let mut output = fs::File::create_new(&path).map_err(|_| "无法准备更新助手")?;
            let mut input = fs::File::open(&exe).map_err(|_| "无法读取更新程序")?;
            std::io::copy(&mut input, &mut output).map_err(|_| "无法复制更新助手")?;
            path
        };
        #[cfg(unix)]
        let helper = &exe;
        let mut helper = Command::new(helper)
            .arg(APPLY)
            .arg(id)
            .arg(&exe)
            .arg(std::process::id().to_string())
            .current_dir(dir)
            .spawn()
            .map_err(|e| format!("无法启动更新助手 · {e}"))?;
        let start = Instant::now();
        loop {
            if !matches!(helper.try_wait(), Ok(None)) {
                return Err("更新助手未通过启动检查，请重新下载".into());
            }
            if dir.join("waiting").is_file() {
                return Ok(Pending {
                    ready: self,
                    helper,
                });
            }
            if start.elapsed() > Duration::from_secs(15) {
                let _ = helper.kill();
                let _ = helper.wait();
                return Err("更新助手启动超时".into());
            }
            thread::sleep(Duration::from_millis(80));
        }
    }
}

fn wait_for_exit(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_OBJECT_0},
            System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        };
        // The process can already be gone when the helper starts.
        unsafe {
            let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if handle.is_null() {
                if std::io::Error::last_os_error().raw_os_error() == Some(87) {
                    return Ok(());
                }
                return Err("无法等待原进程退出".into());
            }
            // Closing GPUI's last window can precede process teardown by many seconds.
            let result = WaitForSingleObject(handle, INFINITE);
            CloseHandle(handle);
            if result != WAIT_OBJECT_0 {
                return Err("无法等待原进程退出".into());
            }
        }
    }
    #[cfg(unix)]
    while unsafe { libc::getppid() } as u32 == pid {
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn health(mut child: Child, dir: &Path, expected: &str, timeout: Duration) -> Result<(), String> {
    let start = Instant::now();
    let marker = dir.join("started");
    while start.elapsed() < timeout {
        match child.try_wait() {
            Ok(Some(_)) => return Err("新版进程提前退出".into()),
            Err(_) => break,
            Ok(None) => (),
        }
        if let Ok(v) = fs::read_to_string(&marker)
            && !v.is_empty()
        {
            if v == expected {
                thread::sleep(Duration::from_millis(900));
                if matches!(child.try_wait(), Ok(None)) {
                    return Ok(());
                }
            }
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("新版未正常启动".into())
}

#[cfg(windows)]
fn install_windows(
    exe: &Path,
    new: &Path,
    old: &Path,
    health: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let folder = exe.parent().ok_or("安装目录无效")?;
    let install = |file: &Path| -> Result<(), String> {
        let mut location = std::ffi::OsString::from("/DIR=");
        location.push(folder);
        let status = Command::new(file)
            .current_dir(file.parent().unwrap())
            .arg(location)
            .args([
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/NOCLOSEAPPLICATIONS",
                "/NORESTARTAPPLICATIONS",
                "/SP-",
            ])
            .status()
            .map_err(|e| format!("安装程序启动失败 · {e}"))?;
        if !status.success() {
            return Err(format!("安装程序退出 · {status}"));
        }
        Ok(())
    };
    if let Err(e) = install(new).and_then(|_| health()) {
        let dir = old.parent().unwrap();
        let rollback = || {
            let offer = saved(dir, false)?;
            if offer.version != stable(CURRENT)? {
                return Err("回滚版本不符".into());
            }
            install(&offer.check_file(dir)?)
        };
        rollback().map_err(|_| format!("{e} · 回滚未完成，旧版安装包位于 {}", old.display()))?;
        return Err(format!("{e}，已恢复 v{CURRENT}"));
    }
    Ok(())
}

fn launch(exe: &Path, mode: &str, id: &OsStr) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(exe.parent().unwrap()).arg(mode).arg(id);
    cmd
}

fn apply(exe: &Path, dir: &Path, id: &OsStr, portable: bool) -> Result<(), String> {
    let new = dir.join("new");
    let offer = saved(&new, portable)?;
    if offer.version <= stable(CURRENT)? {
        return Err("更新版本已过期".into());
    }
    let expected = offer.version.to_string();
    if fs::read_to_string(dir.join("commit")).as_deref().ok() != Some(expected.as_str()) {
        return Err("已确认的更新版本发生变化".into());
    }
    let start = || {
        let child = launch(exe, STARTED, id)
            .spawn()
            .map_err(|e| format!("新版启动失败 · {e}"))?;
        health(child, dir, &expected, Duration::from_secs(40))
    };
    if portable {
        let archive = offer.check_file(&new)?;
        portable::apply(exe, &archive, start)
    } else {
        let old = dir.join("old");
        #[cfg(windows)]
        {
            let (next, rollback) = checked_plan(&new, &old)?;
            install_windows(exe, &next, &rollback, start)
        }
        #[cfg(unix)]
        {
            system::apply(exe, &new, &old, start)
        }
    }
}

fn fingerprint(exe: &Path) -> Result<[u8; 32], String> {
    use sha2::{Digest, Sha256};
    fs::read(exe)
        .map(|data| Sha256::digest(data).into())
        .map_err(|_| "无法验证应用程序".into())
}

fn run_helper(id: &OsStr, exe: &Path, pid: u32) -> Result<(), String> {
    let dir = staging(id)?;
    let running = env::current_exe().map_err(|e| e.to_string())?;
    let original = fingerprint(&running)?;
    #[cfg(windows)]
    {
        if running != dir.join("BaudUpdate.exe")
            || !exe.is_absolute()
            || original != fingerprint(exe)?
        {
            return Err("更新助手与当前程序不一致".into());
        }
    }
    #[cfg(unix)]
    if running != exe || unsafe { libc::geteuid() } == 0 {
        return Err("更新助手路径或权限异常".into());
    }
    let portable = crate::platform::portable_root(exe).is_some();
    let new = dir.join("new");
    let old = dir.join("old");
    if !private_folder(&new) || (!portable && !private_folder(&old)) {
        return Err("更新缓存不完整".into());
    }
    let offer = saved(&new, portable)?;
    if offer.version <= stable(CURRENT)? {
        return Err("更新版本已过期".into());
    }
    let mut files = vec![offer.check_file(&new)?];
    if !portable {
        files.push(checked_plan(&new, &old)?.1)
    }
    fs::File::create_new(dir.join("waiting")).map_err(|_| "更新助手已启动")?;
    wait_for_exit(pid)?;
    if !dir.join("commit").is_file() {
        return Err("未确认安装".into());
    }
    let result = apply(exe, &dir, id, portable);
    if let Err(ref error) = result {
        if error.contains("回滚未完成") || fingerprint(exe).ok() != Some(original) {
            let message = format!("{error} · 已保留恢复文件 {}", dir.display());
            recovery_notice(&message);
            return Err(message);
        }
        launch(exe, RESTORED, id).arg(error).spawn().map_err(|e| {
            let message = format!(
                "{error} · 原版启动失败 · {e} · 恢复文件位于 {}",
                dir.display()
            );
            recovery_notice(&message);
            message
        })?;
    }
    for file in files {
        let folder = file.parent().unwrap();
        if !private_folder(folder) {
            continue;
        }
        let _ = fs::remove_file(&file);
        let _ = fs::remove_file(folder.join("update.json"));
        let _ = fs::remove_file(folder.join("update.sig"));
        let _ = fs::remove_dir(folder);
    }
    for marker in ["started", "waiting", "commit"] {
        let _ = fs::remove_file(dir.join(marker));
    }
    result
}

pub fn helper() -> Option<Result<(), String>> {
    let mut args = env::args_os().skip(1);
    match args.next()?.to_str()? {
        APPLY => Some((|| {
            let id = args.next().ok_or("更新缓存缺失")?;
            let exe = PathBuf::from(args.next().ok_or("找不到当前程序")?);
            let pid = args
                .next()
                .and_then(|v| v.to_str()?.parse().ok())
                .ok_or("更新进程无效")?;
            run_helper(&id, &exe, pid)
        })()),
        #[cfg(unix)]
        "--baud-system-update" => Some(system::privileged(&args.collect::<Vec<_>>())),
        _ => None,
    }
}

pub fn started(window: &mut gpui::Window, cx: &mut gpui::App) {
    let mut args = env::args_os().skip(1);
    let mode = args.next();
    let updated = mode.as_deref() == Some(OsStr::new(STARTED));
    if !updated && mode.as_deref() != Some(OsStr::new(RESTORED)) {
        notes::present(notes::Launch::Normal, window, cx);
        return;
    }
    let Some(id) = args.next() else { return };
    let Ok(dir) = staging(&id) else { return };
    if updated {
        // The helper may delete the signed manifest as soon as it sees this receipt.
        let text = notes::verified(&dir);
        let Ok(mut marker) = fs::File::create_new(dir.join("started")) else {
            return;
        };
        if marker.write_all(CURRENT.as_bytes()).is_err() {
            return;
        }
        notes::present(notes::Launch::Updated(text), window, cx);
    } else {
        notes::present(notes::Launch::Restored, window, cx);
        let error = args.next().unwrap_or_default();
        crate::ui::show_notice(
            format!("更新失败，已返回 v{CURRENT} · {}", error.to_string_lossy()),
            true,
            window,
            cx,
        );
    }
    thread::spawn(move || {
        for _ in 0..60 {
            thread::sleep(Duration::from_secs(1));
            #[cfg(windows)]
            let _ = fs::remove_file(dir.join("BaudUpdate.exe"));
            if fs::remove_dir(&dir).is_ok() {
                break;
            }
        }
    });
}

// Neither the new window nor the original window is available for a toast.
fn recovery_notice(message: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let text = message.encode_utf16().chain([0]).collect::<Vec<_>>();
        let title = "Baud".encode_utf16().chain([0]).collect::<Vec<_>>();
        // Both strings are NUL-terminated and live through the modal call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR | MB_OK,
            );
        }
    }
    #[cfg(target_os = "linux")]
    let _ = Command::new("/usr/bin/notify-send")
        .args(["-u", "critical", "Baud", message])
        .status();
    #[cfg(target_os = "macos")]
    let _ = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv\n display alert \"Baud\" message (item 1 of argv) as critical\nend run",
            message,
        ])
        .status();
}
