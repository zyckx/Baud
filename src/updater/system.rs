//! The administrator process only receives signed packages and a one-byte vote.
//! Restarting Baud and checking its health stay in the original user's session.
use super::manifest::CURRENT;
use std::{
    env,
    ffi::OsString,
    fs::{self, File, Permissions},
    io::{self, Read, Write},
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        io::AsRawFd,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

#[cfg(target_os = "linux")]
const INSTALLED: &str = "/usr/bin/baud";
#[cfg(target_os = "linux")]
const HELPER: &str = INSTALLED;
#[cfg(target_os = "macos")]
const INSTALLED: &str = "/Applications/Baud.app/Contents/MacOS/baud";
#[cfg(target_os = "macos")]
const HELPER: &str = "/Library/PrivilegedHelperTools/io.github.zyckx.Baud.updater";

const SEND: u8 = b'S';
const BUSY: u8 = b'B';
const STALE: u8 = b'V';
const SUPERSEDED: u8 = b'U';
const READY: u8 = b'I';
const COMMIT: u8 = b'C';
const RESTORE: u8 = b'R';
const FAILED: u8 = b'F';
const REJECT: u8 = b'X';

fn system_error(error: io::Error) -> String {
    format!("系统更新失败，{error}")
}

fn root() -> bool {
    // SAFETY: geteuid takes no arguments and has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

#[cfg(target_os = "linux")]
fn peer_uid(socket: &UnixStream) -> io::Result<u32> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the descriptor is borrowed for this call and the output buffer is a full ucred.
    let rc = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };
    if rc == 0 {
        Ok(cred.uid)
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(target_os = "macos")]
fn peer_uid(socket: &UnixStream) -> io::Result<u32> {
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: both outputs are writable and the socket is open for the duration of the call.
    if unsafe { libc::getpeereid(socket.as_raw_fd(), &mut uid, &mut gid) } == 0 {
        Ok(uid)
    } else {
        Err(io::Error::last_os_error())
    }
}

fn trusted_helper() -> Result<(), String> {
    let exe = Path::new(HELPER);
    for path in exe.ancestors() {
        let stat = fs::symlink_metadata(path).map_err(|_| "未找到系统更新助手，请重新安装 Baud")?;
        if stat.uid() != 0
            || stat.mode() & 0o022 != 0
            || if path == exe {
                !stat.is_file()
            } else {
                !stat.is_dir()
            }
        {
            return Err("系统更新助手的所有者或权限不正确，请重新安装 Baud".into());
        }
    }
    Ok(())
}

fn system_tool(path: &str) -> Command {
    let mut cmd = Command::new(path);
    cmd.env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

#[cfg(target_os = "linux")]
fn authorize(id: &str) -> Command {
    let mut cmd = system_tool("/usr/bin/pkexec");
    cmd.args([
        "--disable-internal-agent",
        HELPER,
        "--baud-system-update",
        id,
    ]);
    cmd
}

#[cfg(target_os = "macos")]
fn authorize(id: &str) -> Command {
    // Only the internally generated alphanumeric rendezvous ID crosses AppleScript.
    let script = r#"on run argv
        try
            do shell script "/Library/PrivilegedHelperTools/io.github.zyckx.Baud.updater --baud-system-update " & quoted form of (item 1 of argv) with administrator privileges
        on error number -128
            return
        end try
    end run"#;
    let mut cmd = system_tool("/usr/bin/osascript");
    cmd.args(["-e", script, id]);
    cmd
}

fn install(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    let mut cmd = system_tool("/usr/bin/dpkg");
    #[cfg(target_os = "linux")]
    cmd.arg("-i").arg(path);
    #[cfg(target_os = "macos")]
    let mut cmd = system_tool("/usr/sbin/installer");
    #[cfg(target_os = "macos")]
    cmd.arg("-pkg").arg(path).args(["-target", "/"]);
    cmd.status().is_ok_and(|s| s.success())
}

fn installed_version() -> Option<String> {
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut cmd = system_tool("/usr/bin/dpkg-query");
        cmd.args(["-W", "-f=${Version}", "baud"]);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut cmd = system_tool("/usr/bin/plutil");
        cmd.args([
            "-extract",
            "CFBundleShortVersionString",
            "raw",
            "-o",
            "-",
            "/Applications/Baud.app/Contents/Info.plist",
        ]);
        cmd
    };
    let output = cmd.stdout(Stdio::piped()).output().ok()?;
    let version = std::str::from_utf8(&output.stdout).ok()?.trim();
    (output.status.success() && !version.is_empty()).then(|| version.to_owned())
}

fn update_lock() -> io::Result<File> {
    #[cfg(target_os = "linux")]
    let path = "/run/baud-updater.lock";
    #[cfg(target_os = "macos")]
    let path = "/private/var/run/io.github.zyckx.Baud.updater.lock";
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    lock.try_lock()?;
    Ok(lock)
}

fn private_dir(parent: &str) -> io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix("baud-")
        .rand_bytes(24)
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(parent)
}

fn read_byte(input: &mut impl Read) -> io::Result<u8> {
    let mut byte = [0];
    input.read_exact(&mut byte)?;
    Ok(byte[0])
}

fn send_bundle(socket: &mut UnixStream, dir: &Path, package: &Path) -> io::Result<()> {
    for path in [
        dir.join("update.json"),
        dir.join("update.sig"),
        package.to_owned(),
    ] {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        socket.write_all(&size.to_be_bytes())?;
        if io::copy(&mut file.take(size), socket)? != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    Ok(())
}

fn receive_file(socket: &mut UnixStream, path: &Path, limit: u64) -> io::Result<()> {
    let mut size = [0; 8];
    socket.read_exact(&mut size)?;
    let size = u64::from_be_bytes(size);
    if size == 0 || size > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut out = File::create_new(path)?;
    if io::copy(&mut socket.take(size), &mut out)? != size {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

fn receive_bundle(socket: &mut UnixStream, dir: &Path) -> Result<String, String> {
    fs::create_dir(dir).map_err(system_error)?;
    receive_file(
        socket,
        &dir.join("update.json"),
        super::manifest::MAX_MANIFEST,
    )
    .map_err(system_error)?;
    receive_file(socket, &dir.join("update.sig"), 64).map_err(system_error)?;
    let offer = super::manifest::saved(dir, false)?;
    receive_file(socket, &dir.join(offer.asset.name), offer.asset.size).map_err(system_error)?;
    Ok(offer.version.to_string())
}

fn transaction(
    socket: &mut UnixStream,
    new: &Path,
    old: &Path,
    target: &str,
    mut run: impl FnMut(&Path) -> bool,
    mut installed: impl FnMut() -> Option<String>,
) -> u8 {
    if installed().as_deref() != Some(CURRENT) {
        return STALE;
    }
    if run(new)
        && installed().as_deref() == Some(target)
        && socket.write_all(&[READY]).is_ok()
        && matches!(read_byte(socket), Ok(COMMIT))
    {
        return COMMIT;
    }
    // A partial install can erase the version record. Only a known third version
    // proves that a separate installer has superseded this transaction.
    if installed().is_some_and(|v| v != target && v != CURRENT) {
        return SUPERSEDED;
    }
    if run(old) && installed().as_deref() == Some(CURRENT) {
        RESTORE
    } else {
        FAILED
    }
}

pub(super) fn privileged(args: &[OsString]) -> Result<(), String> {
    let [id] = args else {
        return Err("无效的系统更新请求".into());
    };
    let id = id
        .to_str()
        .filter(|s| s.len() == 24 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or("无效的系统更新会话")?;
    if !root() || env::current_exe().map_err(system_error)? != Path::new(HELPER) {
        return Err("请通过已安装的 Baud 启动系统更新".into());
    }
    trusted_helper()?;
    let mut socket =
        UnixStream::connect(format!("/tmp/baud-{id}/control")).map_err(system_error)?;
    let uid = peer_uid(&socket).map_err(system_error)?;
    if uid == 0 {
        return Err("请从普通用户会话启动更新".into());
    }
    #[cfg(target_os = "linux")]
    if env::var("PKEXEC_UID").ok().and_then(|v| v.parse().ok()) != Some(uid) {
        return Err("系统授权与更新用户不匹配".into());
    }
    socket
        .set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(system_error)?;
    let Ok(_lock) = update_lock() else {
        let _ = socket.write_all(&[BUSY]);
        return Err("无法锁定系统更新".into());
    };
    // Never open a caller-supplied path as root. Only these private copies reach the installer.
    let staging = private_dir("/var/tmp").map_err(system_error)?;
    let new = staging.path().join("new");
    let old = staging.path().join("old");
    socket.write_all(&[SEND]).map_err(system_error)?;
    let result = (|| {
        let target = receive_bundle(&mut socket, &new)?;
        receive_bundle(&mut socket, &old)?;
        let (new, old) = super::checked_plan(&new, &old)?;
        Ok((new, old, target))
    })();
    let (new, old, target) = match result {
        Ok(pair) => pair,
        Err(error) => {
            let _ = socket.write_all(&[REJECT]);
            return Err(error);
        }
    };
    let outcome = transaction(&mut socket, &new, &old, &target, install, installed_version);
    socket.write_all(&[outcome]).map_err(system_error)?;
    match outcome {
        COMMIT => Ok(()),
        RESTORE => Err("已恢复旧版".into()),
        STALE => Err("已安装版本已变更，未覆盖".into()),
        _ => Err("系统包回滚未完成".into()),
    }
}

fn accept(listener: &UnixListener, child: &mut Child) -> Result<UnixStream, String> {
    loop {
        match listener.accept() {
            Ok((socket, _)) => {
                if peer_uid(&socket).map_err(system_error)? == 0 {
                    socket.set_nonblocking(false).map_err(system_error)?;
                    return Ok(socket);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
            Err(e) => return Err(system_error(e)),
        }
        if let Some(status) = child.try_wait().map_err(system_error)? {
            return Err(if status.code() == Some(126) || status.success() {
                "已取消管理员授权，未安装更新"
            } else {
                "未获得管理员授权，请检查系统更新助手"
            }
            .into());
        }
        thread::sleep(Duration::from_millis(80));
    }
}

fn confirm(
    socket: &mut UnixStream,
    health: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let interrupted = |_| "系统更新助手中断，回滚未完成";
    let mut status = read_byte(socket).map_err(interrupted)?;
    let mut reason = "安装新版失败".to_string();
    let mut healthy = false;
    if status == READY {
        let vote = match health() {
            Ok(()) => {
                healthy = true;
                COMMIT
            }
            Err(error) => {
                reason = error;
                RESTORE
            }
        };
        let _ = socket.write_all(&[vote]);
        status = read_byte(socket).map_err(interrupted)?;
    }
    match status {
        COMMIT if healthy => Ok(()),
        RESTORE => Err(format!("{reason}，已恢复旧版")),
        FAILED => Err(format!("{reason}，回滚未完成，请重新安装 Baud")),
        STALE => Err("已安装版本已变更，未覆盖".into()),
        SUPERSEDED => Err("检测到其他安装程序变更了版本，回滚未完成".into()),
        REJECT => Err("系统更新助手未通过安装包签名或版本校验".into()),
        _ => Err("系统更新助手返回了未知状态，回滚未完成".into()),
    }
}

pub(super) fn apply(
    exe: &Path,
    new_dir: &Path,
    old_dir: &Path,
    health: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if root() || exe != Path::new(INSTALLED) {
        return Err("请用普通用户从系统安装位置启动 Baud".into());
    }
    trusted_helper()?;
    let (new, old) = super::checked_plan(new_dir, old_dir)?;
    let session = private_dir("/tmp").map_err(system_error)?;
    let listener = UnixListener::bind(session.path().join("control")).map_err(system_error)?;
    listener.set_nonblocking(true).map_err(system_error)?;
    let id = session
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("baud-"))
        .ok_or("无法创建系统更新会话")?;
    let mut child = authorize(id).spawn().map_err(|_| "无法启动系统授权工具")?;
    let result = (|| {
        let mut socket = accept(&listener, &mut child)?;
        match read_byte(&mut socket).map_err(system_error)? {
            SEND => (),
            BUSY => return Err("无法锁定系统更新，请稍后重试".into()),
            _ => return Err("系统更新助手未就绪".into()),
        }
        send_bundle(&mut socket, new_dir, &new).map_err(system_error)?;
        send_bundle(&mut socket, old_dir, &old).map_err(system_error)?;
        confirm(&mut socket, health)
    })();
    let status = child.wait().map_err(system_error)?;
    result?;
    if !status.success() {
        return Err("系统更新助手异常退出".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: &str = "42.0.0";

    #[test]
    fn only_the_fixed_helper_receives_a_random_id() {
        let session = private_dir("/tmp").unwrap();
        assert_eq!(session.path().metadata().unwrap().mode() & 0o777, 0o700);
        let id = session
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .strip_prefix("baud-")
            .unwrap();
        assert_eq!(id.len(), 24);
        assert!(id.bytes().all(|b| b.is_ascii_alphanumeric()));
        let cmd = authorize(id);
        assert_eq!(cmd.get_args().last().unwrap(), id);
        assert!(cmd.get_args().any(|s| s.to_str().unwrap().contains(HELPER)));
        assert!(privileged(&[OsString::from("../../bad")]).is_err());
    }

    #[test]
    fn socket_copies_only_complete_bounded_files() {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        // SAFETY: geteuid returns the effective uid of this test process.
        assert_eq!(peer_uid(&a).unwrap(), unsafe { libc::geteuid() });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("received");
        a.write_all(&65u64.to_be_bytes()).unwrap();
        assert!(receive_file(&mut b, &path, 64).is_err());
        assert!(!path.exists());
        a.write_all(&3u64.to_be_bytes()).unwrap();
        a.write_all(b"abc").unwrap();
        receive_file(&mut b, &path, 3).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        a.write_all(&4u64.to_be_bytes()).unwrap();
        a.write_all(b"abc").unwrap();
        drop(a);
        assert!(receive_file(&mut b, &dir.path().join("short"), 4).is_err());
    }

    #[test]
    fn rejects_invalid_metadata_before_writing_the_package() {
        let (mut source, mut dest) = UnixStream::pair().unwrap();
        let stage = tempfile::tempdir().unwrap();
        let dir = stage.path();
        let pkg = dir.join("Baud-test-setup.deb");
        fs::write(dir.join("update.json"), b"{}").unwrap();
        fs::write(dir.join("update.sig"), [0; 64]).unwrap();
        fs::write(&pkg, b"payload").unwrap();
        send_bundle(&mut source, dir, &pkg).unwrap();
        let received = dir.join("received");
        assert!(receive_bundle(&mut dest, &received).is_err());
        assert_eq!(fs::read_dir(received).unwrap().count(), 2);
    }

    #[test]
    fn health_vote_commits_or_restores_in_the_same_session() {
        for healthy in [true, false] {
            let (mut app, mut admin) = UnixStream::pair().unwrap();
            let user = thread::spawn(move || {
                confirm(&mut app, || {
                    if healthy {
                        Ok(())
                    } else {
                        Err("启动检查失败".into())
                    }
                })
            });
            let mut calls = Vec::new();
            let mut versions = [CURRENT, TARGET, TARGET, CURRENT].into_iter();
            let outcome = transaction(
                &mut admin,
                Path::new("new"),
                Path::new("old"),
                TARGET,
                |path| {
                    calls.push(path.to_owned());
                    true
                },
                || versions.next().map(str::to_owned),
            );
            admin.write_all(&[outcome]).unwrap();
            let result = user.join().unwrap();
            if healthy {
                assert!(result.is_ok());
                assert_eq!(calls, [Path::new("new")]);
            } else {
                assert!(result.unwrap_err().contains("已恢复旧版"));
                assert_eq!(calls, [Path::new("new"), Path::new("old")]);
            }
        }
    }

    #[test]
    fn restores_after_failure_or_disconnect_but_never_over_a_third_version() {
        let test = |success: bool, versions: &[Option<&str>]| {
            let (app, mut admin) = UnixStream::pair().unwrap();
            drop(app);
            let mut states = versions.iter();
            transaction(
                &mut admin,
                Path::new("new"),
                Path::new("old"),
                TARGET,
                |path| success || path == Path::new("old"),
                || states.next().copied().flatten().map(str::to_owned),
            )
        };
        let old = Some(CURRENT);
        let new = Some(TARGET);
        let other = Some("43.0.0");
        assert_eq!(test(false, &[old, None, old]), RESTORE);
        assert_eq!(test(true, &[old, new, new, old]), RESTORE);
        assert_eq!(test(false, &[other]), STALE);
        assert_eq!(test(false, &[old, other]), SUPERSEDED);
        assert_eq!(test(false, &[old, None, None]), FAILED);
    }
}
