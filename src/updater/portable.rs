//! Portable packages use the exact file list from scripts/package.mjs.
//! Only the stopped application's files are swapped. Its data stays in place.
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
};

const MARKER: &str = "Baud.portable";
#[cfg(windows)]
const EXE: &str = "baud.exe";
#[cfg(target_os = "linux")]
const EXE: &str = "baud";
#[cfg(target_os = "macos")]
const EXE: &str = "Baud.app/Contents/MacOS/baud";

#[cfg(not(target_os = "macos"))]
const FILES: &[&str] = &[
    "LICENSE",
    "THIRD_PARTY_LICENSES.txt",
    "LICENSE-LUCIDE.txt",
    "OFL.txt",
    "OFL-Noto.txt",
    EXE,
];
#[cfg(target_os = "macos")]
const FILES: &[&str] = &[
    "Baud.app/Contents/Resources/LICENSE",
    "Baud.app/Contents/Resources/THIRD_PARTY_LICENSES.txt",
    "Baud.app/Contents/Resources/LICENSE-LUCIDE.txt",
    "Baud.app/Contents/Resources/OFL.txt",
    "Baud.app/Contents/Resources/OFL-Noto.txt",
    "Baud.app/Contents/Resources/serial.icns",
    "Baud.app/Contents/Info.plist",
    "Baud.app/Contents/_CodeSignature/CodeResources",
    EXE,
];
#[cfg(target_os = "macos")]
const REPLACE: &[&str] = &["Baud.app"];
#[cfg(not(target_os = "macos"))]
const REPLACE: &[&str] = FILES;

fn tar() -> Command {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let system = std::env::var_os("SystemRoot")
            .filter(|path| Path::new(path).is_absolute())
            .unwrap_or_else(|| r"C:\Windows".into());
        let mut cmd = Command::new(Path::new(&system).join("System32/tar.exe"));
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(unix)]
    let mut cmd = {
        let mut cmd = Command::new("/usr/bin/tar");
        cmd.env("PATH", "/usr/bin:/bin");
        cmd
    };
    cmd.env_remove("TAR_OPTIONS")
        .env("LC_ALL", "C")
        .stdin(Stdio::null());
    cmd
}

fn check_path(path: &Path, directory: bool) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("便携版路径包含重解析点"));
        }
    }
    let valid = if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    };
    if !valid {
        return Err(io::Error::other("便携版文件类型不符"));
    }
    Ok(())
}

fn root(exe: &Path) -> io::Result<&Path> {
    if !exe.is_absolute() || !exe.ends_with(EXE) {
        return Err(io::Error::other("便携版程序路径不符"));
    }
    let mut dir = exe;
    check_path(exe, false)?;
    for _ in Path::new(EXE).components() {
        dir = dir
            .parent()
            .ok_or_else(|| io::Error::other("找不到便携版目录"))?;
        check_path(dir, true)?;
    }
    check_path(&dir.join(MARKER), false)?;
    Ok(dir)
}

fn check_binary(path: &Path) -> io::Result<()> {
    let mut exe = File::open(path)?;
    let mut head = [0; 64];
    exe.read_exact(&mut head)?;
    #[cfg(windows)]
    let valid = {
        use std::io::{Seek, SeekFrom};
        let offset = u32::from_le_bytes(head[60..].try_into().unwrap());
        exe.seek(SeekFrom::Start(offset.into()))?;
        let mut pe = [0; 6];
        exe.read_exact(&mut pe)?;
        head.starts_with(b"MZ") && pe == *b"PE\0\0\x64\x86"
    };
    #[cfg(target_os = "linux")]
    let valid = head.starts_with(b"\x7fELF\x02\x01") && head[18..20] == [62, 0];
    #[cfg(target_os = "macos")]
    let valid = {
        let cpu = if cfg!(target_arch = "aarch64") { 12 } else { 7 };
        head.starts_with(&[0xcf, 0xfa, 0xed, 0xfe, cpu, 0, 0, 1])
    };
    if !valid {
        return Err(io::Error::other("更新包与当前平台不匹配"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn listing(archive: &Path, flags: &str) -> io::Result<String> {
    let output = tar().arg(flags).arg(archive).output()?;
    if !output.status.success() {
        return Err(io::Error::other("无法读取更新包目录"));
    }
    String::from_utf8(output.stdout).map_err(io::Error::other)
}

fn members(names: &str, types: &str) -> io::Result<Vec<&'static str>> {
    let mut actual: Vec<_> = names.lines().collect();
    let mut expected: Vec<_> = FILES.iter().copied().chain([MARKER]).collect();
    actual.sort_unstable();
    expected.sort_unstable();
    if actual != expected
        || types.lines().count() != expected.len()
        || !types.lines().zip(names.lines()).all(|(line, name)| {
            line.starts_with('-')
                && (cfg!(windows) || name != EXE || line.as_bytes().get(3) == Some(&b'x'))
        })
    {
        return Err(io::Error::other("更新包文件清单或类型不符"));
    }
    Ok(expected)
}

fn extract(archive: &Path, stage: &Path) -> io::Result<()> {
    if !archive.is_absolute() {
        return Err(io::Error::other("更新包路径无效"));
    }
    check_path(archive, false)?;
    let mut magic = [0; 4];
    File::open(archive)?.read_exact(&mut magic)?;
    let valid = if cfg!(windows) {
        magic == *b"PK\x03\x04"
    } else {
        magic.starts_with(b"\x1f\x8b\x08")
    };
    if !valid {
        return Err(io::Error::other("便携版更新包格式不符"));
    }
    let expected = members(&listing(archive, "-tf")?, &listing(archive, "-tvf")?)?;
    // tar never chooses a destination. Stream each regular member into a
    // newly created file named by the local manifest, ignoring archive metadata.
    for name in expected {
        let path = stage.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        let status = tar()
            .arg("-xOf")
            .arg(archive)
            .arg(name)
            .stdout(File::create_new(&path)?)
            .stderr(Stdio::null())
            .status()?;
        if !status.success() || path.metadata()?.len() == 0 {
            return Err(io::Error::other(format!("解压失败 · {name}")));
        }
    }
    if fs::read(stage.join(MARKER))? != b"1\n" {
        return Err(io::Error::other("便携版标记不符"));
    }
    check_binary(&stage.join(EXE))?;
    #[cfg(target_os = "macos")]
    if !Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(stage.join("Baud.app"))
        .output()?
        .status
        .success()
    {
        return Err(io::Error::other("macOS 应用签名校验失败"));
    }
    Ok(())
}

fn swap(
    dir: &Path,
    work: tempfile::TempDir,
    health: impl FnOnce() -> Result<(), String>,
) -> io::Result<()> {
    let stage = work.path().join("new");
    let backup = work.path().join("old");
    fs::create_dir(&backup)?;
    let mut saved = Vec::new();
    let mut installed = Vec::new();
    let outcome = (|| {
        for &name in REPLACE {
            let live = dir.join(name);
            match check_path(&live, cfg!(target_os = "macos")) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            }
            fs::rename(live, backup.join(name))?;
            saved.push(name);
        }
        for &name in REPLACE {
            fs::rename(stage.join(name), dir.join(name))?;
            installed.push(name);
        }
        health().map_err(io::Error::other)
    })();
    let Err(error) = outcome else { return Ok(()) };

    // Always attempt every restoration, including the executable, even when a
    // different file is locked. Keep recoverable originals on rollback failure.
    let mut failed = false;
    for name in installed.into_iter().rev() {
        if let Err(e) = fs::rename(dir.join(name), stage.join(name)) {
            failed |= e.kind() != io::ErrorKind::NotFound;
        }
    }
    for name in saved.into_iter().rev() {
        failed |= fs::rename(backup.join(name), dir.join(name)).is_err();
    }
    if failed {
        let retained = work.keep();
        return Err(io::Error::other(format!(
            "{error} · 回滚未完成，备份保留在 {}",
            retained.display()
        )));
    }
    Err(error)
}

pub(super) fn apply(
    exe: &Path,
    archive: &Path,
    health: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let dir = root(exe).map_err(|e| format!("检查便携版失败 · {e}"))?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".baud-update-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let work = builder
        .tempdir_in(dir)
        .map_err(|e| format!("创建更新目录失败 · {e}"))?;
    extract(archive, &work.path().join("new")).map_err(|e| format!("检查更新包失败 · {e}"))?;
    swap(dir, work, health).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(dir: &Path, content: &[u8]) {
        for &name in FILES {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        fs::write(dir.join(MARKER), b"1\n").unwrap();
    }

    fn original() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        seed(dir.path(), b"old");
        fs::write(dir.path().join(MARKER), b"custom").unwrap();
        fs::create_dir(dir.path().join("data")).unwrap();
        fs::write(dir.path().join("data/prefs"), b"prefs").unwrap();
        fs::write(dir.path().join("notes.txt"), b"notes").unwrap();
        dir
    }

    fn unchanged(dir: &Path) {
        for (name, content) in [
            (MARKER, "custom"),
            ("data/prefs", "prefs"),
            ("notes.txt", "notes"),
        ] {
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), content);
        }
    }

    #[test]
    fn rejects_links_duplicates_and_parent_paths() {
        let names = format!("{}\n{MARKER}\n", FILES.join("\n"));
        let modes = "-rwxr-xr-x\n".repeat(FILES.len() + 1);
        assert!(members(&names, &modes).is_ok());
        assert!(members(&names, &modes.replacen('-', "l", 1)).is_err());
        assert!(members(&names, &modes.replacen('-', "h", 1)).is_err());
        assert!(members(&names.replace(MARKER, EXE), &modes).is_err());
        assert!(members(&names.replace(MARKER, "../Baud.portable"), &modes).is_err());
    }

    #[test]
    fn restores_after_partial_swap_or_failed_health_check() {
        for broken_stage in [true, false] {
            let dir = original();
            let root = dir.path();
            let work = tempfile::tempdir_in(root).unwrap();
            let stage = work.path().join("new");
            seed(&stage, b"new");
            if broken_stage {
                fs::rename(
                    stage.join(REPLACE.last().unwrap()),
                    work.path().join("held"),
                )
                .unwrap();
            }
            let mut checked = false;
            let result = swap(root, work, || {
                checked = true;
                for &name in FILES {
                    assert_eq!(fs::read(root.join(name)).unwrap(), b"new");
                }
                Err("新版未启动".into())
            });
            assert!(result.is_err());
            assert_eq!(checked, !broken_stage);
            for &name in FILES {
                assert_eq!(fs::read(root.join(name)).unwrap(), b"old");
            }
            unchanged(root);
        }
    }

    #[cfg(windows)]
    #[test]
    fn locked_replacement_keeps_original_for_recovery() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = original();
        let work = tempfile::tempdir_in(dir.path()).unwrap();
        seed(&work.path().join("new"), b"new");
        let backup = work.path().join("old").join(EXE);
        let mut lock = None;
        let result = swap(dir.path(), work, || {
            lock = Some(
                File::options()
                    .read(true)
                    .share_mode(0)
                    .open(dir.path().join(EXE))
                    .unwrap(),
            );
            Err("启动超时".into())
        });
        drop(lock);
        assert!(result.unwrap_err().to_string().contains("备份保留"));
        assert_eq!(fs::read(backup).unwrap(), b"old");
        unchanged(dir.path());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn accepts_only_the_packaged_files_and_preserves_user_data() {
        let dir = original();
        let root = dir.path();
        let package = tempfile::tempdir().unwrap();
        let source = package.path().join("src");
        seed(&source, b"new");
        let mut image = [0; 70];
        #[cfg(windows)]
        {
            image[..2].copy_from_slice(b"MZ");
            image[60] = 64;
            image[64..].copy_from_slice(b"PE\0\0\x64\x86");
        }
        #[cfg(unix)]
        {
            image[..6].copy_from_slice(b"\x7fELF\x02\x01");
            image[18] = 62;
        }
        fs::write(source.join(EXE), image).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(source.join(EXE), fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(source.join("unexpected"), b"unexpected").unwrap();
        for extra in [true, false] {
            let archive = package.path().join(if extra { "bad" } else { "good" });
            let mut cmd = tar();
            #[cfg(windows)]
            cmd.args(["--format", "zip", "-cf"]);
            #[cfg(unix)]
            cmd.args(["--format", "ustar", "-czf"]);
            cmd.current_dir(&source)
                .arg(&archive)
                .args(FILES)
                .arg(MARKER);
            if extra {
                cmd.arg("unexpected");
            }
            assert!(cmd.status().unwrap().success());
            let result = apply(&root.join(EXE), &archive, || {
                assert_eq!(fs::read(root.join(EXE)).unwrap(), image);
                Ok(())
            });
            if extra {
                assert!(result.is_err());
                assert_eq!(fs::read(root.join(EXE)).unwrap(), b"old");
            } else {
                result.unwrap();
                assert_eq!(fs::read(root.join(EXE)).unwrap(), image);
            }
            unchanged(root);
        }
    }
}
