use super::{CommandLibrary, LibraryEvent, Tab, default_commands};
use crate::{
    composer::Composer,
    ui::{
        controls::*,
        icons::*,
        motion::indicator,
        shortcuts::{CloseCommandFilter, PickCommand},
        theme::*,
    },
};
use gpui::{App, Context, Div, Entity, FontWeight, Render, Window, div, prelude::*, px, rgb};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    input::Input,
    tooltip::Tooltip,
    v_flex,
};
use serial_core::{Command, Ending, Format};

impl CommandLibrary {
    pub(crate) fn bind_composer(&mut self, composer: &Entity<Composer>, cx: &mut Context<Self>) {
        if composer.read(cx).is_demo(cx) {
            let initial = default_commands();
            for index in [1, 2, 0] {
                self.catalog.remember(&initial[index]);
            }
        }
        cx.observe(composer, |_, _, cx| cx.notify()).detach();
        self.composer = Some(composer.clone());
    }

    pub(super) fn batch_running(&self, cx: &App) -> bool {
        self.composer
            .as_ref()
            .is_some_and(|c| c.read(cx).batch_running())
    }

    fn header(&self, space: f32, compact: bool, short: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let history = matches!(self.catalog.tab, Tab::History);
        let batch = matches!(self.catalog.tab, Tab::Sequence(_));
        let font = if compact { 13. } else { 14. };
        let gap = if compact { 14. } else { 20. };
        h_flex()
            .h(px(if short { 46. } else { 52. }))
            .pl(px(space))
            .pr(px(space - 6.))
            .gap(px(3.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(p.line))
            .child(
                h_flex()
                    .relative()
                    .h_full()
                    .gap(px(gap))
                    .children(
                        ["快捷指令", "历史"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| {
                                let selected = (i == 1) == history;
                                button(("library-tab", i), label)
                                    .h_full()
                                    .w(px(if i == 0 { 4. * font } else { 2. * font }))
                                    .text_size(px(font))
                                    .text_color(rgb(if selected { p.fg } else { p.sub }))
                                    .aria_selected(selected)
                                    .when(selected, |b| b.font_weight(FontWeight::SEMIBOLD))
                                    .when(!selected, |b| b.hover(|s| s.text_color(rgb(p.active))))
                                    .child(label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_tab(
                                            if i == 0 { Tab::Saved } else { Tab::History },
                                            cx,
                                        )
                                    }))
                            }),
                    )
                    .child(indicator(
                        "library-selection",
                        if history { 4. * font + gap } else { 0. },
                        if history { font * 2. } else { font * 4. },
                        p.fg,
                        cx,
                    )),
            )
            .child(spacer())
            .child(
                tool(
                    "filter-commands",
                    SEARCH,
                    "筛选指令",
                    if self.filter.is_some() {
                        p.active
                    } else {
                        p.sub
                    },
                )
                .when(self.filter.is_some(), |s| s.bg(rgb(p.wash)))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_filter(window, cx))),
            )
            .when(!batch && !history, |s| {
                s.child(
                    tool("add-command", PLUS, "新增指令", p.sub).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.add(
                                Command {
                                    ending: Ending::CrLf,
                                    ..Default::default()
                                },
                                window,
                                cx,
                            )
                        },
                    )),
                )
            })
            .when(history && !self.catalog.history.is_empty(), |s| {
                s.child(
                    tool("clear-history", TRASH, "清空本次历史", p.sub).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.catalog.history = Default::default();
                            cx.notify();
                        },
                    )),
                )
            })
    }

    fn row(
        &self,
        index: usize,
        height: f32,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let p = palette(cx);
        let selection = matches!(self.catalog.tab, Tab::Sequence(_));
        let history = matches!(self.catalog.tab, Tab::History);
        let checked = matches!(&self.catalog.tab,Tab::Sequence(s) if s.contains(&index));
        let disabled = self.batch_running(cx);
        let hovered = self.hovered == Some(index);
        let items = self.catalog.items().clone();
        let for_recall = items.clone();
        let cmd = &items[index];
        let title = cmd.title();
        let code = cmd.text.replace(['\r', '\n'], " ");
        let tooltip = cmd.text.clone();
        let named = !history && !cmd.name.is_empty();
        let color = if checked { p.active } else { p.fg };
        h_flex()
            .id(("preset-row", index))
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                if *inside {
                    this.hovered = Some(index);
                } else if this.hovered == Some(index) {
                    this.hovered = None;
                }
                cx.notify();
            }))
            .h(px(height))
            .flex_shrink_0()
            .pl(px(10.))
            .pr(px(3.))
            .gap(px(6.))
            .rounded(px(CONTROL_RADIUS))
            .when(checked, |s| s.bg(rgb(p.wash)))
            .when(!checked, |s| s.hover(|s| s.bg(rgb(p.soft))))
            .child(
                button(
                    ("recall", index),
                    format!("{} {title}", if selection { "选择" } else { "填入" }),
                )
                .min_w_0()
                .flex_1()
                .h_full()
                .justify_start()
                .gap(px(if compact { 7. } else { 13. }))
                .text_color(rgb(color))
                .text_size(px(if compact { 13. } else { 14. }))
                .when(selection, |s| {
                    s.child(
                        Checkbox::new(("check", index))
                            .checked(checked)
                            .tab_stop(false),
                    )
                })
                .when(history, |s| {
                    s.child(
                        div()
                            .font_family(MONO)
                            .text_color(rgb(p.sub))
                            .text_size(px(11.))
                            .child(if cmd.format == Format::Hex {
                                "HEX"
                            } else {
                                "TXT"
                            }),
                    )
                })
                .when(named, |s| {
                    s.child(div().truncate().max_w(gpui::relative(0.48)).child(title))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(MONO)
                        .text_size(px(if history { 13. } else { 12. }))
                        .when(named, |s| s.text_right().text_color(rgb(p.sub)))
                        .child(code),
                )
                .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
                .when(!disabled, |s| {
                    s.on_click(cx.listener(move |this, _, _, cx| this.pick(index, &for_recall, cx)))
                }),
            )
            .when(hovered && !history && !selection, |s| {
                s.child(
                    Button::new(("edit", index))
                        .ghost()
                        .size(px(26.))
                        .icon(icon(EDIT, 14., p.sub))
                        .accessibility_label("编辑指令")
                        .tooltip("编辑指令")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.edit(Some(index), this.catalog.saved[index].clone(), window, cx)
                        })),
                )
            })
            .when(!selection, |s| {
                s.child(
                    button(("send", index), "单次发送")
                        .size(px(26.))
                        .when(hovered, |s| s.bg(rgb(BRAND)))
                        .child(icon(PLAY, 14., if hovered { 0xffffff } else { p.sub }))
                        .tooltip(|w, cx| Tooltip::new("单次发送").build(w, cx))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(LibraryEvent::Send(items[index].clone()))
                        })),
                )
            })
    }

    fn footer(&self, rows: Vec<usize>, space: f32, short: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let footer = h_flex()
            .px(px(space))
            .gap(px(3.))
            .h(px(if short { 42. } else { 54. }))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(p.line));
        let Tab::Sequence(picked) = &self.catalog.tab else {
            return footer.child(
                button("batch", "顺序发送")
                    .flex_1()
                    .h_full()
                    .gap(px(9.))
                    .text_size(px(13.))
                    .text_color(rgb(p.sub))
                    .justify_start()
                    .hover(|s| s.text_color(rgb(p.active)))
                    .child(icon(LIST, 16., p.sub))
                    .child("顺序发送")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.select_tab(Tab::Sequence(Default::default()), cx)
                    })),
            );
        };
        let all = self.catalog.all_selected(&rows);
        let running = self.batch_running(cx);
        let enabled = self
            .composer
            .as_ref()
            .is_some_and(|composer| composer.read(cx).connected(cx));
        let label = if running {
            "停止发送".into()
        } else if picked.is_empty() {
            "发送".into()
        } else {
            format!("发送 ({})", picked.len())
        };
        footer
            .child(
                Button::new("cancel-batch")
                    .small()
                    .ghost()
                    .disabled(running)
                    .label("取消")
                    .on_click(cx.listener(|this, _, _, cx| this.select_tab(Tab::Saved, cx))),
            )
            .child(
                Button::new("all")
                    .small()
                    .ghost()
                    .label(if all { "取消全选" } else { "全选" })
                    .disabled(running || rows.is_empty())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.catalog.toggle_all(&rows);
                        this.publish_selection(cx);
                    })),
            )
            .child(spacer())
            .child(
                Button::new("send-batch")
                    .small()
                    .h(px(31.))
                    .when(!running, |b| b.primary())
                    .when(running, |b| b.danger().outline())
                    .disabled(!running && (!enabled || picked.is_empty()))
                    .label(label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(composer) = &this.composer {
                            composer.update(cx, |c, cx| {
                                if c.batch_running() {
                                    c.stop_all(cx);
                                } else if let Some(queue) = this.catalog.selection() {
                                    c.send_batch(queue.to_vec(), cx);
                                }
                            });
                        }
                    })),
            )
    }
}

impl Render for CommandLibrary {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let width = window.viewport_size().width.as_f32();
        let height = window.viewport_size().height.as_f32();
        let space = (width * 0.0165).clamp(18., 26.);
        let short = height <= 780.;
        let query = self
            .filter
            .as_ref()
            .map(|field| field.read(cx).value())
            .unwrap_or_default();
        let rows = self.catalog.matching(&query);
        let first = rows.first().copied();
        let history = matches!(self.catalog.tab, Tab::History);
        let running = self.batch_running(cx);
        v_flex()
            .track_focus(&self.focus)
            .min_h_0()
            .w_full()
            .flex_1()
            .border_t_1()
            .border_color(rgb(p.line))
            .child(self.header(space, width <= 1100., short, cx))
            .when_some(self.filter.as_ref(), |s, input| {
                s.child(
                    div()
                        .key_context("CommandFilter")
                        .mx(px(space))
                        .pt(px(10.))
                        .pb(px(3.))
                        .flex_shrink_0()
                        .on_action(cx.listener(move |this, _: &PickCommand, _, cx| {
                            if !running && let Some(i) = first {
                                let items = this.catalog.items().clone();
                                this.pick(i, &items, cx);
                            }
                        }))
                        .on_action(cx.listener(|this, _: &CloseCommandFilter, window, cx| {
                            this.toggle_filter(window, cx)
                        }))
                        .child(
                            Input::new(input)
                                .aria_label("搜索指令")
                                .h(px(32.))
                                .prefix(icon(SEARCH, 15., p.sub))
                                .cleanable(true),
                        ),
                )
            })
            .child(
                v_flex()
                    .id("preset-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(space - 9.))
                    .py(px(6.))
                    .when(rows.is_empty(), |s| {
                        s.child(
                            div()
                                .py(px(28.))
                                .text_center()
                                .text_size(px(13.))
                                .text_color(rgb(p.sub))
                                .child(if !query.is_empty() {
                                    "没有匹配的指令"
                                } else if history {
                                    "暂无发送历史"
                                } else {
                                    "暂无快捷指令"
                                }),
                        )
                    })
                    .children(rows.iter().map(|i| {
                        self.row(*i, (height * 0.056).clamp(40., 58.), width <= 1220., cx)
                    })),
            )
            .when(!history, |s| s.child(self.footer(rows, space, short, cx)))
    }
}
