use super::{Workspace, updates::Status};
use crate::{
    preferences::Preferences,
    ui::{controls::*, icons::*, motion::indicator, show_notice, theme::*},
};
use gpui::{
    Anchor, App, Context, Div, FontWeight, MouseButton, Render, Window, div, prelude::*, px, rgb,
};
use gpui_kit::{
    base::Popover,
    component::{
        Disableable, TitleBar, WindowExt,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        h_flex,
        switch::Switch,
        v_flex,
    },
};
type Toggle = (&'static str, bool, fn(&mut Preferences, bool));

fn tool_spec(id: &str) -> (&'static str, IconName) {
    match id {
        "find" => ("搜索日志", SEARCH),
        "logPause" => ("暂停显示", PAUSE),
        "exportLog" => ("导出日志", DOWNLOAD),
        "clear" => ("清空日志", TRASH),
        "drawerToggle" => ("切换右栏", IconName::PanelRightClose),
        "holdWave" => ("暂停波形", PAUSE),
        "csv" => ("导出 CSV", DOWNLOAD),
        "fvDownload" => ("导出烧录日志", DOWNLOAD),
        "fvClear" => ("清空烧录日志", TRASH),
        "helpKeys" => ("快捷键", IconName::Keyboard),
        _ => ("切换主题", MOON),
    }
}
#[derive(Clone)]
struct MoveTool(usize, &'static str);
impl Render for MoveTool {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        div()
            .bg(rgb(p.surface))
            .border_1()
            .border_color(rgb(p.active))
            .rounded(px(4.))
            .p(px(8.))
            .text_size(px(13.))
            .text_color(rgb(p.fg))
            .child(self.1)
    }
}
impl Workspace {
    fn run_tool(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        match id {
            "drawerToggle" => self.toggle_side(w, cx),
            "fvDownload" | "fvClear" => self
                .desktop
                .flash
                .update(cx, |view, cx| view.action(id, w, cx)),
            "helpKeys" => Self::keyboard(w, cx),
            "look" => self.preference(w, cx, |p| p.dark = !p.dark),
            _ => self.monitor.update(cx, |m, cx| m.action(id, w, cx)),
        }
    }
    fn visible_tools(&self, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let page = self.desktop.page;
        let prefs = cx.global::<Preferences>();
        let slots = prefs.bars[page].clone();
        let limit = prefs.pin_limit;
        let mut row = h_flex().gap(px(2.));
        for (i, slot) in slots
            .into_iter()
            .filter(|s| s.enabled)
            .take(limit)
            .enumerate()
        {
            let key = slot.id;
            if key == "exportLog" {
                row = row.child(self.monitor.update(cx, |m, cx| m.download_menu(cx)));
                continue;
            }
            let (mut label, mut path) = tool_spec(&key);
            let on = match key.as_str() {
                "logPause" => self.monitor.read(cx).paused(),
                "holdWave" => self.monitor.read(cx).wave_held(),
                "find" => self.monitor.read(cx).searching(),
                _ => false,
            };
            if on && key != "find" {
                path = PLAY;
                label = "继续显示"
            }
            if key == "look" && cx.global::<Preferences>().dark {
                path = SUN
            }
            if key == "drawerToggle" && !self.desktop.side {
                path = IconName::PanelRightOpen
            }
            row = row.child(
                button(("pin", i), label)
                    .size(px(30.))
                    .hover(|s| s.bg(rgb(p.soft)))
                    .when(on, |s| s.bg(rgb(p.wash)))
                    .child(icon(path, 16., if on { p.active } else { p.sub }))
                    .tooltip(move |w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx)
                    })
                    .on_click(cx.listener(move |this, _, w, cx| this.run_tool(&key, w, cx))),
            );
        }
        row
    }

    pub(super) fn title_bar(&self, width: f32, cx: &mut Context<Self>) -> TitleBar {
        let p = palette(cx);
        let small = width <= 950.;
        let slim = width <= 850.;
        let page = self.desktop.page;
        let tabs = [("terminal", "终端"), ("wave", "波形"), ("flash", "烧录")];
        let step = if small {
            47.
        } else if width <= 1150. {
            49.
        } else {
            57.
        };
        let index = tabs.iter().position(|v| v.0 == page).unwrap();
        let logo = h_flex()
            .id("brand")
            .items_center()
            .flex_shrink_0()
            .cursor_pointer()
            .child(
                gpui::svg()
                    .data(include_bytes!("../../web/mark.svg"))
                    .size(px(if slim { 18. } else { 22. }))
                    .text_color(rgb(p.active)),
            )
            .child(
                div()
                    .font_family("IBM Plex Sans")
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(if slim { 17. } else { 20. }))
                    .child("Baud"),
            )
            .on_click(cx.listener(|t, _, w, cx| t.navigate("terminal", w, cx)));
        let nav = h_flex()
            .relative()
            .h_full()
            .gap(px(step - 36.))
            .ml(px(if small { 10. } else { 25. }))
            .child(indicator(
                "page-underline",
                step * index as f32 + 1.,
                34.,
                p.active,
                cx,
            ))
            .children(tabs.into_iter().map(|(id, label)| {
                button(id, label)
                    .w(px(36.))
                    .h_full()
                    .text_size(px(14.))
                    .aria_selected(page == id)
                    .text_color(rgb(if page == id { p.active } else { p.sub }))
                    .when(id == page, |s| s.font_weight(FontWeight::SEMIBOLD))
                    .hover(|s| s.text_color(rgb(p.active)))
                    .child(label)
                    .on_click(cx.listener(move |t, _, w, cx| t.navigate(id, w, cx)))
            }));
        let link =
            (page != "flash").then(|| self.connection.update(cx, |c, cx| c.strip(width, cx)));
        let actions = h_flex()
            .occlude()
            .flex_shrink_0()
            .gap(px(if small { 1. } else { 3. }))
            .pr(px(if small { 5. } else { 11. }))
            .when_some(link, |s, link| {
                s.child(link).child(
                    div()
                        .mx(px(if small { 3. } else { 9. }))
                        .w(px(1.))
                        .h(px(17.))
                        .bg(rgb(p.line)),
                )
            })
            .child(self.visible_tools(cx))
            .child(
                div()
                    .relative()
                    .child(
                        tool("preferences", IconName::Settings, "偏好设置", p.sub)
                            .on_click(cx.listener(|this, _, w, cx| this.settings(w, cx))),
                    )
                    .when(
                        matches!(
                            self.desktop.update,
                            Status::Available(_) | Status::Downloading { .. } | Status::Ready(_)
                        ),
                        |s| {
                            s.child(
                                div()
                                    .absolute()
                                    .top(px(2.))
                                    .right(px(2.))
                                    .size(px(7.))
                                    .rounded_full()
                                    .bg(rgb(if matches!(self.desktop.update, Status::Ready(_)) {
                                        p.green
                                    } else {
                                        p.active
                                    })),
                            )
                        },
                    ),
            )
            .child(self.customize(cx));
        TitleBar::new()
            .h(px(48.))
            .bg(rgb(p.surface))
            .border_color(rgb(p.line))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .h_full()
                    .text_size(px(14.))
                    .text_color(rgb(p.fg))
                    .child(h_flex().occlude().h_full().child(logo).child(nav))
                    .child(div().flex_1().h_full())
                    .child(actions)
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.desktop.bar_open = true;
                            cx.notify()
                        }),
                    ),
            )
    }

    fn preference(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Preferences),
    ) {
        let was_dark = cx.global::<Preferences>().dark;
        if let Err(e) = Preferences::update(cx, change) {
            show_notice(e, true, w, cx)
        }
        let prefs = cx.global::<Preferences>();
        let (dark, motion) = (prefs.dark, prefs.motion);
        if was_dark != dark {
            apply_theme(dark, cx)
        }
        crate::ui::motion::configure(motion, cx);
        self.monitor.update(cx, |m, cx| m.sync_preferences(cx));
        w.refresh();
        cx.notify();
    }
    fn customize(&self, cx: &Context<Self>) -> Popover {
        let p = palette(cx);
        let parent = cx.entity();
        let view = parent.clone();
        let page = self.desktop.page;
        let trigger = tool("custom-trigger", CHEVRON, "自定义操作栏", p.sub).w(px(22.));
        Popover::new("customize-bar")
            .anchor(Anchor::TopRight)
            .offset(px(5.))
            .open(self.desktop.bar_open)
            .on_open_change(move |open, _, cx| {
                view.update(cx, |v, cx| {
                    v.desktop.bar_open = *open;
                    cx.notify()
                })
            })
            .trigger_with(move |_, _, _| trigger.into_any_element())
            .content(move |_, _, cx| {
                let reset = parent.clone();
                let slots = cx.global::<Preferences>().bars[page].clone();
                let len = slots.len();
                let mut menu = v_flex()
                    .w(px(271.))
                    .p(px(5.))
                    .bg(rgb(p.surface))
                    .border_1()
                    .border_color(rgb(p.line))
                    .rounded(px(5.))
                    .shadow_md()
                    .text_color(rgb(p.fg))
                    .child(
                        h_flex()
                            .px(px(10.))
                            .h(px(40.))
                            .mb(px(5.))
                            .border_b_1()
                            .border_color(rgb(p.line))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(14.))
                                    .child("自定义操作栏"),
                            )
                            .child(spacer())
                            .child(
                                button("reset-pins", "恢复默认")
                                    .text_size(px(12.))
                                    .text_color(rgb(p.active))
                                    .child("恢复默认")
                                    .on_click(move |_, w, cx| {
                                        reset.update(cx, |v, cx| {
                                            v.preference(w, cx, |p| {
                                                p.bars.insert(
                                                    page.into(),
                                                    Preferences::default_bar(page),
                                                );
                                            })
                                        })
                                    }),
                            ),
                    );
                for (i, slot) in slots.into_iter().enumerate() {
                    let (name, img) = tool_spec(&slot.id);
                    let pick = parent.clone();
                    let drop_to = parent.clone();
                    let mut row = h_flex()
                        .id(("bar-option", i))
                        .h(px(35.))
                        .w_full()
                        .rounded(px(3.))
                        .gap(px(8.))
                        .px(px(8.))
                        .hover(|s| s.bg(rgb(p.soft)))
                        .child(
                            div()
                                .id(("handle", i))
                                .cursor(gpui::CursorStyle::OpenHand)
                                .child(icon(IconName::GripVertical, 14., p.sub))
                                .on_drag(MoveTool(i, name), |d, _, _, cx| cx.new(|_| d.clone())),
                        )
                        .child(icon(img, 15., p.sub))
                        .child(
                            div()
                                .id(("label", i))
                                .flex_1()
                                .text_size(px(13.))
                                .cursor_pointer()
                                .child(name)
                                .on_click(move |_, w, cx| {
                                    pick.update(cx, |v, cx| {
                                        v.preference(w, cx, |p| {
                                            p.bars.get_mut(page).unwrap()[i].enabled = !slot.enabled
                                        })
                                    })
                                }),
                        )
                        .drag_over::<MoveTool>(move |s, _, _, _| {
                            s.bg(rgb(p.wash)).border_t_1().border_color(rgb(p.active))
                        })
                        .on_drop(move |d: &MoveTool, w, cx| {
                            drop_to.update(cx, |v, cx| {
                                v.preference(w, cx, |p| {
                                    let tools = p.bars.get_mut(page).unwrap();
                                    let item = tools.remove(d.0);
                                    tools.insert(i, item);
                                })
                            })
                        });
                    for (up, to) in [
                        (true, i.checked_sub(1)),
                        (false, (i + 1 < len).then_some(i + 1)),
                    ] {
                        let parent = parent.clone();
                        row = if let Some(j) = to {
                            row.child(
                                button(
                                    (if up { "pin-up" } else { "pin-down" }, i),
                                    if up { "上移" } else { "下移" },
                                )
                                .size(px(19.))
                                .hover(|s| s.bg(rgb(p.surface)))
                                .child(icon(if up { CHEVRON_UP } else { CHEVRON }, 13., p.sub))
                                .on_click(move |_, w, cx| {
                                    parent.update(cx, |v, cx| {
                                        v.preference(w, cx, |p| {
                                            p.bars.get_mut(page).unwrap().swap(i, j)
                                        })
                                    })
                                }),
                            )
                        } else {
                            row.child(div().w(px(19.)))
                        };
                    }
                    let owner = parent.clone();
                    menu = menu.child(row.child(
                        Checkbox::new(("pinned", i)).checked(slot.enabled).on_click(
                            move |checked, w, cx| {
                                owner.update(cx, |v, cx| {
                                    v.preference(w, cx, |p| {
                                        p.bars.get_mut(page).unwrap()[i].enabled = *checked
                                    })
                                })
                            },
                        ),
                    ));
                }
                crate::ui::motion::menu(menu)
            })
    }
    pub(super) fn settings(&self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.entity();
        w.open_dialog(cx, move |dialog, window, cx| {
            let p = palette(cx);
            let prefs = cx.global::<Preferences>();
            let row = |label: &'static str| {
                h_flex()
                    .w_full()
                    .h(px(if window.viewport_size().height < px(660.) {
                        38.
                    } else {
                        45.
                    }))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .text_size(px(14.))
                    .child(label)
                    .child(spacer())
            };
            let mut body = v_flex();
            let flags: [Toggle; 6] = [
                ("深色主题", prefs.dark, |p, v| p.dark = v),
                ("界面动效", prefs.motion, |p, v| p.motion = v),
                ("显示时间戳", prefs.show_time, |p, v| p.show_time = v),
                ("显示每条数据的字节数", prefs.sizes, |p, v| {
                    p.sizes = v
                }),
                ("自动检查更新", prefs.auto_updates, |p, v| {
                    p.auto_updates = v
                }),
                ("自动下载更新", prefs.auto_download, |p, v| {
                    p.auto_download = v
                }),
            ];
            for (i, (label, on, set)) in flags.into_iter().enumerate() {
                let target = owner.clone();
                body = body.child(
                    row(label).child(
                        Switch::new(("setting", i))
                            .checked(on)
                            .disabled(i == 5 && !prefs.auto_updates)
                            .on_click(move |on, w, cx| {
                                target.update(cx, |v, cx| v.preference(w, cx, |p| set(p, *on)))
                            }),
                    ),
                );
                if i == 1 {
                    let mut line = row("日志字号");
                    for sz in [12, 13, 14, 15, 16, 18] {
                        let target = owner.clone();
                        line = line.child(
                            button(("font", sz as usize), format!("{sz} px"))
                                .w(px(33.))
                                .h(px(27.))
                                .font_family(MONO)
                                .text_size(px(13.))
                                .when(sz == prefs.log_font, |s| {
                                    s.text_color(rgb(p.active)).bg(rgb(p.wash))
                                })
                                .hover(|s| s.bg(rgb(p.soft)))
                                .child(sz.to_string())
                                .on_click(move |_, w, cx| {
                                    target.update(cx, |v, cx| {
                                        v.preference(w, cx, |p| p.log_font = sz)
                                    })
                                }),
                        );
                    }
                    body = body.child(line);
                }
            }
            let update = &owner.read(cx).desktop.update;
            let mb = |n: u64| n as f64 / 1048576.;
            let (label, status) = match update {
                Status::Idle => ("检查更新", String::new()),
                Status::Checking(message) => ("检查中…", message.clone()),
                Status::Skipped(version) => ("检查更新", format!("已跳过 v{version}")),
                Status::Current => ("检查更新", "已是最新版本".into()),
                Status::Available(offer) => (
                    "立即更新",
                    format!("v{} · {:.1} MB", offer.version, mb(offer.size())),
                ),
                Status::Downloading {
                    received,
                    total,
                    verifying,
                    retry,
                    ..
                } => (
                    "取消",
                    if let Some(message) = retry {
                        message.clone()
                    } else if *verifying {
                        "正在校验…".into()
                    } else if *total == 0 {
                        "准备下载…".into()
                    } else {
                        format!("{:.1} / {:.1} MB", mb(*received), mb(*total))
                    },
                ),
                Status::Ready(ready) => ("重启更新", format!("v{} 已就绪", ready.version)),
                Status::Preparing => ("准备中…", "正在检查更新包".into()),
                Status::Failed(_) => ("重试", "更新失败".into()),
            };
            let target = owner.clone();
            let build = if crate::platform::portable_dir().is_some() {
                concat!("Baud v", env!("CARGO_PKG_VERSION"), " · 便携版")
            } else {
                concat!("Baud v", env!("CARGO_PKG_VERSION"), " · 安装版")
            };
            body = body.child(
                row(build)
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(if matches!(update, Status::Ready(_)) {
                                p.green
                            } else {
                                p.sub
                            }))
                            .mr(px(8.))
                            .child(status),
                    )
                    .child(
                        Button::new("check-update")
                            .when(
                                matches!(update, Status::Available(_) | Status::Ready(_)),
                                |b| b.primary(),
                            )
                            .when(
                                !matches!(update, Status::Available(_) | Status::Ready(_)),
                                |b| b.outline(),
                            )
                            .h(px(29.))
                            .label(label)
                            .disabled(matches!(update, Status::Checking(_) | Status::Preparing))
                            .on_click(move |_, w, cx| {
                                target.update(cx, |v, cx| v.update_action(w, cx))
                            }),
                    ),
            );
            match update {
                Status::Available(offer) if !offer.notes.is_empty() => {
                    body = body.child(
                        div()
                            .id("update-notes")
                            .overflow_y_scroll()
                            .max_h(px(105.))
                            .flex_shrink_0()
                            .mt(px(8.))
                            .p(px(9.))
                            .bg(rgb(p.soft))
                            .text_color(rgb(p.sub))
                            .text_size(px(13.))
                            .line_height(px(21.))
                            .child(offer.notes.clone()),
                    );
                }
                Status::Downloading {
                    received,
                    total,
                    offer,
                    ..
                } => {
                    let fraction = *received as f32 / (*total).max(1) as f32;
                    body = body
                        .child(
                            h_flex()
                                .mt(px(9.))
                                .text_color(rgb(p.sub))
                                .text_size(px(12.))
                                .justify_between()
                                .child(format!("下载 v{}", offer.version))
                                .child(format!("{:.0}%", fraction * 100.)),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.))
                                .flex_shrink_0()
                                .mt(px(6.))
                                .bg(rgb(p.line))
                                .child(
                                    div().h_full().w(gpui::relative(fraction)).bg(rgb(p.active)),
                                ),
                        );
                }
                Status::Failed(error) => {
                    body = body.child(
                        div()
                            .mt(px(8.))
                            .text_color(rgb(p.error))
                            .text_size(px(13.))
                            .child(error.clone()),
                    );
                }
                _ => {}
            }
            dialog
                .title("偏好设置")
                .width(px(442.))
                .centered()
                .entrance(crate::ui::motion::dialog(cx))
                .child(
                    body.id("preference-rows")
                        .max_h((window.viewport_size().height - px(160.)).min(px(520.)))
                        .overflow_y_scroll(),
                )
                .child(
                    h_flex()
                        .mt(px(12.))
                        .gap(px(8.))
                        .child(
                            Button::new("update-history")
                                .ghost()
                                .label("更新日志")
                                .on_click(|_, w, cx| crate::updater::history(w, cx)),
                        )
                        .when(
                            matches!(update, Status::Available(_) | Status::Ready(_)),
                            |row| {
                                let target = owner.clone();
                                row.child(
                                    Button::new("skip-update")
                                        .ghost()
                                        .label("跳过此版")
                                        .on_click(move |_, w, cx| {
                                            target.update(cx, |v, cx| v.skip_update(w, cx))
                                        }),
                                )
                            },
                        )
                        .child(spacer())
                        .child(
                            Button::new("shortcut-help")
                                .outline()
                                .label("快捷键")
                                .on_click(|_, w, cx| Self::keyboard(w, cx)),
                        )
                        .child(
                            Button::new("done")
                                .primary()
                                .label("完成")
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        ),
                )
        });
    }
    pub(super) fn keyboard(w: &mut Window, cx: &mut App) {
        w.open_dialog(cx, |dialog, _, cx| {
            let p = palette(cx);
            dialog
                .title("快捷键")
                .width(px(440.))
                .centered()
                .entrance(crate::ui::motion::dialog(cx))
                .child(
                    v_flex().children(
                        [
                            ("发送或停止", "Ctrl + Enter"),
                            ("打开串口", "Ctrl + O"),
                            ("断开串口", "Ctrl + Shift + D"),
                            ("搜索串口日志", "Ctrl + F"),
                            ("下一个 / 上一个匹配项", "Enter / Shift + Enter"),
                            ("复制选中记录", "Ctrl + C"),
                            ("复制当前日志", "Ctrl + Shift + C"),
                            ("收起或展开发送区", "Ctrl + Shift + M"),
                            ("关闭浮层或筛选", "Esc"),
                        ]
                        .into_iter()
                        .map(|(label, keys)| {
                            h_flex()
                                .h(px(43.))
                                .border_b_1()
                                .border_color(rgb(p.line))
                                .text_size(px(14.))
                                .child(label)
                                .child(spacer())
                                .child(
                                    div()
                                        .px(px(8.))
                                        .py(px(3.))
                                        .rounded(px(3.))
                                        .bg(rgb(p.soft))
                                        .font_family(MONO)
                                        .text_size(px(12.))
                                        .child(keys),
                                )
                        }),
                    ),
                )
        });
    }
}
