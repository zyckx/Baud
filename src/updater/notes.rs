use super::manifest::{self, CURRENT};
use crate::{
    preferences,
    ui::{
        controls::button,
        icons::{IconName, icon},
        theme::{MONO, Palette, palette},
    },
};
use gpui::{App, Context, Div, FontWeight, ScrollHandle, Window, div, prelude::*, px, rgb};
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    scroll::ScrollableElement,
    v_flex,
};
use std::{fs, path::Path};

const LAST_VERSION: &str = "last-version";
const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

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

fn release_text(lines: &[&str]) -> String {
    let mut body = lines
        .iter()
        .copied()
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with('|')
                && !line.starts_with('[')
                && *line != "**下载**"
        })
        .map(|line| match line.strip_prefix("- ") {
            Some(item) => format!("• {item}"),
            None => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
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
    body
}

fn releases(log: &str) -> Vec<(&str, String)> {
    let lines: Vec<_> = log.lines().map(str::trim).collect();
    let mut sections = lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| line.strip_prefix("## ").map(|v| (i, v.trim())))
        .peekable();
    let mut result = Vec::new();
    while let Some((i, version)) = sections.next() {
        let end = sections.peek().map_or(lines.len(), |(i, _)| *i);
        if manifest::stable(version).is_ok() {
            let text = release_text(&lines[i + 1..end]);
            if !text.is_empty() {
                result.push((version, text));
            }
        }
    }
    result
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
            releases(log)
                .into_iter()
                .find(|(v, _)| *v == current)
                .map(|(_, body)| body)
        }
    }
}

fn paragraphs(text: &str, p: Palette) -> Div {
    v_flex()
        .gap(px(9.))
        .font_weight(FontWeight::NORMAL)
        .text_size(px(14.))
        .line_height(px(21.))
        .children(
            text.lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|line| {
                    let item = line.strip_prefix("• ").or_else(|| line.strip_prefix("- "));
                    h_flex()
                        .w_full()
                        .flex_shrink_0()
                        .items_start()
                        .gap(px(9.))
                        .when(item.is_some(), |s| {
                            s.child(
                                div()
                                    .size(px(5.))
                                    .mt(px(9.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(rgb(p.active)),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(rgb(if item.is_some() { p.sub } else { p.fg }))
                                .child(item.unwrap_or(line).to_owned()),
                        )
                }),
        )
}

pub(super) fn present(launch: Launch, window: &mut Window, cx: &mut App) {
    let previous = preferences::load::<String>(LAST_VERSION).ok().flatten();
    if previous.as_deref() != Some(CURRENT) {
        let _ = preferences::save(LAST_VERSION, &CURRENT);
    }
    let Some(text) = changes(launch, previous.as_deref(), CURRENT, CHANGELOG) else {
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
                paragraphs(&text, p)
                    .id("installed-release-notes")
                    .mt(px(6.))
                    .max_h(px(264.))
                    .pr(px(12.))
                    .overflow_y_scrollbar(),
            )
            .child(
                h_flex()
                    .mt(px(12.))
                    .justify_between()
                    .child(
                        Button::new("show-all-versions")
                            .ghost()
                            .label("全部版本")
                            .on_click(|_, w, cx| history(w, cx)),
                    )
                    .child(
                        Button::new("close-release-notes")
                            .primary()
                            .label("关闭")
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    ),
            )
    });
}

struct History {
    entries: Vec<(&'static str, String)>,
    selected: usize,
    scroll: ScrollHandle,
}

pub(crate) fn history(window: &mut Window, cx: &mut App) {
    let entries = releases(CHANGELOG);
    let selected = entries
        .iter()
        .position(|(v, _)| *v == CURRENT)
        .unwrap_or_default();
    let history = cx.new(|_| History {
        entries,
        selected,
        scroll: ScrollHandle::new(),
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .title("更新日志")
            .width(px(676.))
            .centered()
            .entrance(crate::ui::motion::dialog(cx))
            .child(history.clone())
    });
}

impl Render for History {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let height = (window.viewport_size().height - px(182.)).min(px(430.));
        let list = v_flex()
            .id("release-list")
            .w(px(137.))
            .h_full()
            .flex_shrink_0()
            .pr(px(12.))
            .gap(px(4.))
            .border_r_1()
            .border_color(rgb(p.line))
            .children(self.entries.iter().enumerate().map(|(i, (v, _))| {
                let active = i == self.selected;
                let label = format!("v{v}");
                button(("release", i), label.clone())
                    .w_full()
                    .h(px(35.))
                    .px(px(10.))
                    .justify_between()
                    .aria_selected(active)
                    .text_color(rgb(if active { p.active } else { p.fg }))
                    .when(active, |s| s.bg(rgb(p.wash)))
                    .when(!active, |s| s.hover(|s| s.bg(rgb(p.soft))))
                    .child(div().font_family(MONO).text_size(px(13.)).child(label))
                    .when(*v == CURRENT, |s| {
                        s.child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(p.green))
                                .child("当前"),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = i;
                        this.scroll.set_offset(Default::default());
                        cx.notify();
                    }))
            }))
            .overflow_y_scrollbar();
        let (_, text) = &self.entries[self.selected];
        let body = paragraphs(text, p)
            .id("release-content")
            .flex_1()
            .min_w_0()
            .h_full()
            .pl(px(18.))
            .pr(px(12.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .vertical_scrollbar(&self.scroll);
        v_flex()
            .w_full()
            .font_weight(FontWeight::NORMAL)
            .gap(px(14.))
            .child(
                h_flex()
                    .mt(px(8.))
                    .h(height)
                    .items_stretch()
                    .child(list)
                    .child(body),
            )
            .child(
                h_flex()
                    .pt(px(10.))
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .justify_between()
                    .child(
                        Button::new("release-page")
                            .ghost()
                            .icon(icon(IconName::Github, 15., p.sub))
                            .label("全部发布")
                            .on_click(|_, _, cx| {
                                cx.open_url(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"))
                            }),
                    )
                    .child(
                        Button::new("close-history")
                            .primary()
                            .label("关闭")
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "## 1.10.0\n\n改进**串口**。\n- 支持 [设备](https://example.org)\n\n| 下载 |\n\n## 1.0.0\n旧版";

    #[test]
    fn history_keeps_all_releases_separate_and_preserves_file_order() {
        let entries = releases(
            "## 未发布\n草稿\n## 1.10.0\n新功能\n\n**下载**\n| 文件 |\n\n[下载](https://example.org)\n## 1.9.0\n修复问题",
        );
        assert_eq!(
            entries,
            [("1.10.0", "新功能".into()), ("1.9.0", "修复问题".into())]
        );
    }

    #[test]
    fn bundled_history_covers_every_published_heading() {
        let versions: Vec<_> = CHANGELOG
            .lines()
            .filter_map(|line| line.strip_prefix("## "))
            .filter(|v| manifest::stable(v).is_ok())
            .collect();
        let entries = releases(CHANGELOG);
        assert!(!entries.is_empty());
        assert_eq!(
            versions,
            entries.iter().map(|(v, _)| *v).collect::<Vec<_>>()
        );
        assert!(
            entries
                .iter()
                .all(|(_, text)| !text.contains("](") && !text.contains("| ---"))
        );
    }

    #[test]
    fn manual_upgrade_shows_only_the_current_release_once() {
        for last in [None, Some("1.10.0"), Some("2.0.0"), Some("unknown")] {
            assert_eq!(changes(Launch::Normal, last, "1.10.0", LOG), None);
        }
        assert_eq!(
            changes(Launch::Normal, Some("1.9.0"), "1.10.0", LOG).as_deref(),
            Some("改进串口。\n• 支持 设备")
        );
        assert_eq!(changes(Launch::Normal, Some("1.0.0"), "1.1.0", LOG), None);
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
