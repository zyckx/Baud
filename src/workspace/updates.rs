use super::{Preferences, Workspace};
use gpui::{Context, Window, prelude::*};
use gpui_kit::component::{WindowExt, notification::Notification};
use semver::Version;
use std::{
    env::consts::{ARCH, OS},
    time::Duration,
};

pub(super) enum Status {
    Idle,
    Checking,
    Current,
    Available(Version, String),
    Failed,
}

fn newer(tag: &str, current: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v')?).ok()?;
    (v.pre.is_empty() && v.cmp_precedence(&Version::parse(current).ok()?).is_gt()).then_some(v)
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
}

fn download_link(release: &Release, portable: bool) -> String {
    let repo = env!("CARGO_PKG_REPOSITORY");
    let tag = &release.tag_name;
    let arch = match ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    let suffix = match (OS, portable) {
        ("windows", true) => "portable.zip",
        ("windows", false) => "setup.exe",
        ("macos", false) => "setup.pkg",
        ("linux", false) => "setup.deb",
        _ => "portable.tar.gz",
    };
    let name = format!("Baud-{}-{OS}-{arch}-{suffix}", tag.trim_start_matches('v'));
    if release.assets.iter().any(|asset| asset.name == name) {
        format!("{repo}/releases/download/{tag}/{name}")
    } else {
        format!("{repo}/releases/tag/{tag}")
    }
}

fn latest() -> Option<Status> {
    let response = reqwest::blocking::Client::builder()
        .user_agent("Baud")
        .timeout(Duration::from_secs(15))
        .build()
        .ok()?
        .get("https://api.github.com/repos/zyckx/Baud/releases/latest")
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let release: Release = serde_json::from_reader(std::io::BufReader::new(response)).ok()?;
    Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
    Some(match newer(&release.tag_name, env!("CARGO_PKG_VERSION")) {
        Some(v) => Status::Available(
            v,
            download_link(&release, crate::platform::portable_dir().is_some()),
        ),
        None => Status::Current,
    })
}

impl Workspace {
    pub(super) fn check_update(
        &mut self,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let prefs = cx.global::<Preferences>();
        let now = jiff::Timestamp::now().as_second();
        if matches!(self.desktop.update, Status::Checking)
            || (!manual
                && (!prefs.auto_updates || now.saturating_sub(prefs.last_update_check) < 86_400))
        {
            return;
        }
        let _ = Preferences::update(cx, |p| p.last_update_check = now);
        self.desktop.update = Status::Checking;
        cx.notify();
        window.refresh();
        let check = cx.background_spawn(async { latest().unwrap_or(Status::Failed) });
        cx.spawn_in(window, async move |this, cx| {
            let status = check.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !manual
                    && cx.global::<Preferences>().auto_updates
                    && let Status::Available(version, url) = &status
                {
                    let url = url.clone();
                    window.push_notification(
                        Notification::info(format!("发现新版 Baud {version}，点击下载"))
                            .autohide(false)
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                        cx,
                    );
                }
                this.desktop.update = status;
                cx.notify();
                window.refresh();
            });
        })
        .detach();
    }
}

#[test]
fn compares_stable_versions() {
    assert!(newer("v0.10.0", "0.9.2").is_some());
    for tag in ["v0.3.0", "v0.3.1", "v0.3.1+build", "v1.0.0-rc.1", "invalid"] {
        assert!(newer(tag, "0.3.1").is_none());
    }
}

#[test]
fn matches_the_running_platform_and_distribution() {
    let (platform, portable, installer) = match (OS, ARCH) {
        ("windows", "x86_64") => ("windows-x64", "portable.zip", "setup.exe"),
        ("linux", "x86_64") => ("linux-x64", "portable.tar.gz", "setup.deb"),
        ("macos", "x86_64") => ("macos-x64", "portable.tar.gz", "setup.pkg"),
        ("macos", "aarch64") => ("macos-arm64", "portable.tar.gz", "setup.pkg"),
        _ => return,
    };
    let mut release = Release {
        tag_name: "v1.2.3".into(),
        assets: vec![],
    };
    assert!(download_link(&release, false).ends_with("/releases/tag/v1.2.3"));
    for suffix in [portable, installer] {
        release.assets.push(Asset {
            name: format!("Baud-1.2.3-{platform}-{suffix}"),
        });
    }
    for (is_portable, suffix) in [(true, portable), (false, installer)] {
        assert!(download_link(&release, is_portable).ends_with(&format!(
            "/releases/download/v1.2.3/Baud-1.2.3-{platform}-{suffix}"
        )));
    }
}
