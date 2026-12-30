use super::manifest::{self, CURRENT};
use crate::{preferences, ui::theme::palette};
use gpui::{App, Window, div, prelude::*, px, rgb};
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
};
use std::{fs, path::Path};

const LAST_VERSION: &str = "last-version";

pub(super) enum Launch {
    Normal,
    Updated(Option<String>),
    Restored,
}

pub(super) fn verified(dir: &Path) -> Option<String> {
    if fs::read_to_string(dir.join("commit")).ok()? != CURRENT {
        return None;
    }
    let offer =
        manifest::saved(&dir.join("new"), crate::platform::portable_dir().is_some()).ok()?;
    (offer.version == manifest::stable(CURRENT).ok()? && !offer.notes.trim().is_empty())
        .then_some(offer.notes)
}

// Keep the release text, excluding download tables and Markdown link targets.
fn bundled(changelog: &str, version: &str) -> Option<String> {
    let heading = format!("## {version}");
    let mut lines = changelog.lines().map(str::trim);
    lines.find(|line| *line == heading)?;
    let mut body = lines
        .take_while(|line| !line.starts_with('#') && !line.starts_with('|'))
        .map(|line| match line.strip_prefix("- ") {
            Some(item) => format!("• {item}"),
            None => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .replace("**", "")
        .replace('`', "");
    while let Some(end) = body.find("](") {
        let Some(start) = body[..end].rfind('[') else {
            break;
        };
        let Some(url_end) = body[end..].find(')') else {
            break;
        };
        body.replace_range(end..=end + url_end, "");
        body.remove(start);
    }
    (!body.is_empty()).then_some(body)
}

fn changes(launch: Launch, previous: Option<&str>, current: &str, log: &str) -> Option<String> {
    if previous == Some(current) {
        return None;
    }
    match launch {
        Launch::Updated(text) => text,
        Launch::Restored => None,
        Launch::Normal => {
            let last = manifest::stable(previous?).ok()?;
            if last >= manifest::stable(current).ok()? {
                return None;
            }
            bundled(log, current)
        }
    }
}

pub(super) fn present(launch: Launch, window: &mut Window, cx: &mut App) {
    let previous = preferences::load::<String>(LAST_VERSION).ok().flatten();
    if previous.as_deref() != Some(CURRENT) {
        let _ = preferences::save(LAST_VERSION, &CURRENT);
    }
    let Some(text) = changes(
        launch,
        previous.as_deref(),
        CURRENT,
        include_str!("../../CHANGELOG.md"),
    ) else {
        return;
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let p = palette(cx);
        dialog
            .title(format!("Baud v{CURRENT} 更新内容"))
            .width(px(456.))
            .centered()
            .entrance(crate::ui::motion::dialog(cx))
            .child(
                div()
                    .id("installed-release-notes")
                    .overflow_y_scroll()
                    .max_h(px(264.))
                    .pr(px(8.))
                    .text_color(rgb(p.fg))
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .child(text.clone()),
            )
            .child(
                h_flex().justify_end().child(
                    Button::new("close-release-notes")
                        .primary()
                        .label("关闭")
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                ),
            )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "## 1.10.0\n\n改进**串口**。\n- 支持 [设备](https://example.org)\n\n| 下载 |\n\n## 1.0.0\n旧版";

    #[test]
    fn manual_upgrade_shows_only_the_current_release_once() {
        for last in [None, Some("1.10.0"), Some("2.0.0"), Some("unknown")] {
            assert_eq!(changes(Launch::Normal, last, "1.10.0", LOG), None);
        }
        assert_eq!(
            changes(Launch::Normal, Some("1.9.0"), "1.10.0", LOG).as_deref(),
            Some("改进串口。\n• 支持 设备")
        );
        assert_eq!(bundled(LOG, "1.1.0"), None);
    }

    #[test]
    fn updater_does_not_fall_back_to_manual_notes_after_a_failure() {
        let present = |launch| changes(launch, Some("1.0.0"), "1.10.0", LOG);
        assert_eq!(present(Launch::Restored), None);
        assert_eq!(present(Launch::Updated(None)), None);
        assert_eq!(
            present(Launch::Updated(Some("已验证".into()))).as_deref(),
            Some("已验证")
        );
    }

    #[test]
    fn unsigned_cache_cannot_supply_release_text() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("commit"), CURRENT).unwrap();
        fs::create_dir(dir.path().join("new")).unwrap();
        fs::write(
            dir.path().join("new/update.json"),
            r#"{"notes":"unexpected"}"#,
        )
        .unwrap();
        assert!(verified(dir.path()).is_none());
    }
}
