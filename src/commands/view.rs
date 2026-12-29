use super::{BTreeSet, CommandLibrary, LibraryEvent, Tab};
use crate::ui::{controls::*, icons::*, theme::*};
use gpui::{Context, Div, FontWeight, Render, Window, div, prelude::*, px, rgb};
use gpui_kit::component::{
    Theme,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    tooltip::Tooltip,
    v_flex,
};
use serial_core::{Command, Format};

impl CommandLibrary {
    fn tabs(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let history = matches!(self.tab, Tab::History);
        let batch = matches!(self.tab, Tab::Sequence(_));
        h_flex()
            .gap(px(4.))
            .children(
                [(BOLT, "指令库"), (HISTORY, "历史")]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (path, label))| {
                        let active = history == (i == 1);
                        let ink = if active { p.active } else { p.sub };
                        button(("library-tab", i), label)
                            .px(px(7.))
                            .h(px(31.))
                            .gap(px(5.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13.))
                            .text_color(rgb(ink))
                            .aria_selected(active)
                            .when(active, |s| s.bg(rgb(p.wash)))
                            .when(!active, |s| s.hover(|s| s.bg(rgb(p.soft))))
                            .child(icon(path, 15., ink))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_tab(if i == 0 { Tab::Saved } else { Tab::History }, cx)
                            }))
                    }),
            )
            .child(spacer())
            .when(!history, |s| {
                s.child(
                    tool(
                        "batch",
                        LIST,
                        "顺序发送",
                        if batch { p.active } else { p.sub },
                    )
                    .when(batch, |s| s.bg(rgb(p.wash)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_tab(
                            if batch {
                                Tab::Saved
                            } else {
                                Tab::Sequence(BTreeSet::new())
                            },
                            cx,
                        );
                    })),
                )
            })
            .when(!history && !batch, |s| {
                s.child(
                    tool("add-command", PLUS, "添加快捷指令", p.sub)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(LibraryEvent::Add))),
                )
            })
            .when(history && !self.history.is_empty(), |s| {
                s.child(
                    tool("clear-history", TRASH, "清空本次历史", p.sub).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.history.clear();
                            cx.notify();
                        },
                    )),
                )
            })
    }

    fn row(&self, i: usize, cmd: &Command, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let sequence = matches!(self.tab, Tab::Sequence(_));
        let selected = matches!(&self.tab,Tab::Sequence(set) if set.contains(&i));
        let hex = cmd.format == Format::Hex;
        let color = if hex {
            if Theme::global(cx).is_dark() {
                TX
            } else {
                0xa45613
            }
        } else {
            p.active
        };
        let label = if cmd.format == Format::Utf8 {
            "TXT"
        } else {
            cmd.format.label()
        };
        let title = cmd.title();
        let fill = cmd.clone();
        let quick = cmd.clone();
        h_flex()
            .h(px(40.))
            .gap(px(2.))
            .rounded(px(8.))
            .px(px(4.))
            .bg(rgb(if selected { p.wash } else { p.soft }))
            .child(
                button(
                    ("recall", i),
                    format!("{} {title}", if sequence { "选择" } else { "填入" }),
                )
                .h(px(34.))
                .flex_1()
                .min_w_0()
                .justify_start()
                .px(px(5.))
                .gap(px(8.))
                .hover(|s| s.bg(rgb(p.wash)))
                .when(sequence, |s| {
                    s.child(
                        Checkbox::new(("check", i))
                            .checked(selected)
                            .tab_stop(false),
                    )
                })
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_family("IBM Plex Sans")
                        .text_color(rgb(color))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .when(cmd.name.is_empty(), |s| s.font_family(MONO))
                        .child(title),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Tab::Sequence(set) = &mut this.tab {
                        if !set.insert(i) {
                            set.remove(&i);
                        }
                        this.publish_selection(cx);
                    } else {
                        cx.emit(LibraryEvent::Recall(fill.clone()));
                    }
                })),
            )
            .when(matches!(self.tab, Tab::Saved), |s| {
                s.child(
                    Button::new(("edit", i))
                        .ghost()
                        .size(px(27.))
                        .icon(EDIT)
                        .accessibility_label("编辑指令")
                        .tooltip("编辑指令")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.edit(Some(i), this.saved[i].clone(), window, cx)
                        })),
                )
            })
            .when(!sequence, |s| {
                s.child(
                    button(("send", i), "单次发送")
                        .size(px(28.))
                        .child(icon(PLAY, 16., p.active))
                        .hover(|s| s.bg(rgb(p.wash)))
                        .tooltip(|w, cx| Tooltip::new("单次发送").build(w, cx))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(LibraryEvent::Send(quick.clone()))
                        })),
                )
            })
    }
}

impl Render for CommandLibrary {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let history = matches!(self.tab, Tab::History);
        let items = if history { &self.history } else { &self.saved };
        v_flex()
            .px(px(15.))
            .py(px(14.))
            .gap(px(8.))
            .border_t_1()
            .border_color(rgb(p.line))
            .flex_shrink_0()
            .child(self.tabs(cx))
            .when(matches!(self.tab, Tab::Sequence(_)), |s| {
                let all = matches!(&self.tab,Tab::Sequence(set) if set.len()==items.len());
                s.child(
                    h_flex()
                        .justify_between()
                        .px(px(5.))
                        .h(px(24.))
                        .text_size(px(12.))
                        .text_color(rgb(p.sub))
                        .child("按列表顺序发送")
                        .child(
                            button("all", "全选或取消全选")
                                .text_color(rgb(p.active))
                                .child(if all { "取消全选" } else { "全选" })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Tab::Sequence(set) = &mut this.tab {
                                        if all {
                                            set.clear();
                                        } else {
                                            set.extend(0..this.saved.len());
                                        }
                                        this.publish_selection(cx);
                                    }
                                })),
                        ),
                )
            })
            .when(items.is_empty(), |s| {
                s.child(
                    div()
                        .py(px(12.))
                        .text_center()
                        .text_size(px(13.))
                        .text_color(rgb(p.sub))
                        .child(if history {
                            "暂无发送记录"
                        } else {
                            "暂无指令"
                        }),
                )
            })
            .children(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, cmd)| self.row(i, cmd, cx)),
            )
    }
}
