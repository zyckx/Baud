use super::{Preferences, Workspace};
use gpui::{Context, Window, prelude::*};
use gpui_kit::component::{WindowExt, notification::Notification};
use semver::Version;
use std::time::Duration;

fn newer(tag: &str, current: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v')?).ok()?;
    (v.pre.is_empty() && v.cmp_precedence(&Version::parse(current).ok()?).is_gt()).then_some(v)
}

fn latest() -> Option<Version> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let response = reqwest::blocking::Client::builder()
        .user_agent("Baud")
        .timeout(Duration::from_secs(15))
        .build()
        .ok()?
        .get("https://api.github.com/repos/zyckx/serial-gpui/releases/latest")
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let release: Release = serde_json::from_reader(std::io::BufReader::new(response)).ok()?;
    newer(&release.tag_name, env!("CARGO_PKG_VERSION"))
}

pub(super) fn check_if_due(window: &mut Window, cx: &mut Context<Workspace>) {
    let prefs = cx.global::<Preferences>();
    let now = jiff::Timestamp::now().as_second();
    if !prefs.auto_updates || now.saturating_sub(prefs.last_update_check) < 86_400 {
        return;
    }
    let _ = Preferences::update(cx, |p| p.last_update_check = now);
    let check = cx.background_spawn(async { latest() });
    cx.spawn_in(window, async move |this, cx| {
        if let Some(version) = check.await {
            let _ = this.update_in(cx, |_, window, cx| {
                if cx.global::<Preferences>().auto_updates {
                    window.push_notification(
                        Notification::info(format!("发现新版 Baud {version}，点击查看"))
                            .autohide(false)
                            .on_click(|_, _, cx| {
                                cx.open_url(concat!(
                                    env!("CARGO_PKG_REPOSITORY"),
                                    "/releases/latest"
                                ))
                            }),
                        cx,
                    );
                }
            });
        }
    })
    .detach();
}

#[test]
fn compares_stable_versions() {
    assert!(newer("v0.10.0", "0.9.2").is_some());
    for tag in ["v0.3.0", "v0.3.1", "v0.3.1+build", "v1.0.0-rc.1", "invalid"] {
        assert!(newer(tag, "0.3.1").is_none());
    }
}
