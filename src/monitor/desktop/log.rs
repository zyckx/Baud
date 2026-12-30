use super::{MonitorEvent, MonitorView};
use crate::{
    preferences::Preferences,
    ui::{controls::*, feedback, icons::*, motion, theme::*},
};
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FollowMode, FontWeight, HighlightStyle, Render,
    StyledText, Window, div, list, prelude::*, px, rgb,
};
use gpui_kit::component::{h_flex, v_flex};
use serial_core::{Direction, Format, hex_bytes};

// Size the list to a whole number of device-pixel rows, without moving its scroll anchor.
fn row_layout(height: f32, scale: f32, font: f32) -> (f32, f32) {
    let space = ((height - 14.) * scale).max(1.).round();
    let rows = (space / ((font * 1.45).round() + 8.) / scale)
        .floor()
        .max(1.);
    let stride = (space / rows).floor();
    (stride / scale, (space - rows * stride) / scale)
}
impl MonitorView {
    fn filters(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let [rx, tx] = self.monitor.direction_counts();
        let current = self.monitor.direction();
        let (fg, bg) = current.map_or((p.active, p.wash), |d| p.direction(d));
        let left = match current {
            None => 0.,
            Some(Direction::Rx) => 74.,
            Some(Direction::Tx) => 170.,
        };
        let width = if current.is_none() { 74. } else { 96. };
        h_flex()
            .relative()
            .flex_shrink_0()
            .h(px(31.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(p.input))
            .child(motion::segment(
                "monitor-slide",
                left,
                width,
                29.,
                fg,
                bg,
                cx,
            ))
            .children(
                [
                    (None, "全部", rx + tx),
                    (Some(Direction::Rx), "接收", rx),
                    (Some(Direction::Tx), "发送", tx),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (dir, name, count))| {
                    let active = current == dir;
                    let color = dir.map_or(p.active, |dir| p.direction(dir).0);
                    let normal = if active { color } else { p.sub };
                    button(("filter", i), format!("{name} {count}"))
                        .w(px(if i == 0 { 74. } else { 96. }))
                        .h(px(29.))
                        .aria_selected(active)
                        .text_size(px(13.))
                        .text_color(rgb(normal))
                        .gap(px(5.))
                        .rounded(px(3.))
                        .when(!active, |s| s.hover(|s| s.bg(rgb(p.soft))))
                        .when(i > 0, |s| {
                            s.border_l_1().border_color(rgb(p.line)).child(icon(
                                if i == 1 { DOWN } else { UP },
                                15.,
                                color,
                            ))
                        })
                        .child(
                            div()
                                .when(active, |s| s.font_weight(FontWeight::SEMIBOLD))
                                .child(name),
                        )
                        .child(
                            div()
                                .font_family(MONO)
                                .text_size(px(12.))
                                .ml(px(2.))
                                .child(count.to_string()),
                        )
                        .on_key_down(cx.listener(move |this, e: &gpui::KeyDownEvent, _, cx| {
                            let current = match this.monitor.direction() {
                                None => 0,
                                Some(Direction::Rx) => 1,
                                Some(Direction::Tx) => 2,
                            };
                            let next = match e.keystroke.key.as_str() {
                                "left" => (current + 2) % 3,
                                "right" => (current + 1) % 3,
                                _ => return,
                            };
                            this.refilter(
                                this.monitor.format(),
                                [None, Some(Direction::Rx), Some(Direction::Tx)][next],
                                cx,
                            );
                            cx.stop_propagation();
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.monitor.direction() != dir {
                                this.refilter(this.monitor.format(), dir, cx)
                            }
                        }))
                }),
            )
    }
    fn log_bar(&self, short: bool, inset: f32, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let prefs = cx.global::<Preferences>();
        let format = self.monitor.format();
        let format_trigger = button("log-format", "显示格式")
            .gap(px(7.))
            .px(px(6.))
            .h(px(30.))
            .text_size(px(13.))
            .text_color(rgb(p.sub))
            .hover(|s| s.bg(rgb(p.soft)))
            .child(format.label())
            .child(icon(CHEVRON, 14., p.sub));
        let options = Format::ALL
            .iter()
            .map(|m| (m.label(), m.label(), format == *m))
            .collect();
        let more = vec![
            (
                "time",
                if self.show_time {
                    "隐藏时间戳"
                } else {
                    "显示时间戳"
                },
                false,
            ),
            (
                "wrap",
                if prefs.wrap {
                    "关闭自动换行"
                } else {
                    "开启自动换行"
                },
                false,
            ),
            (
                "sizes",
                if prefs.sizes {
                    "隐藏字节数"
                } else {
                    "显示字节数"
                },
                false,
            ),
            (
                "follow",
                if self.list.is_following_tail() {
                    "关闭自动跟随"
                } else {
                    "跟随最新记录"
                },
                false,
            ),
            (
                "wide",
                if self.desktop.wide {
                    "还原窗口"
                } else {
                    "最大化日志"
                },
                false,
            ),
        ];
        let free = |id| !prefs.pinned("terminal", id);
        h_flex()
            .h(px(if short { 46. } else { 52. }))
            .w_full()
            .flex_shrink_0()
            .gap(px(4.))
            .border_b_1()
            .border_color(rgb(p.line))
            .pl(px(inset))
            .pr(px(inset - 6.))
            .child(self.filters(cx))
            .child(spacer())
            .child(self.menu("display-format", format_trigger, options, 106., cx))
            .child(div().mx(px(5.)).w(px(1.)).h(px(14.)).bg(rgb(p.line)))
            .when(free("find"), |s| {
                s.child(
                    tool(
                        "find",
                        SEARCH,
                        "搜索日志  Ctrl+F",
                        if self.searching() { p.active } else { p.sub },
                    )
                    .on_click(cx.listener(|m, _, window, cx| m.action("find", window, cx))),
                )
            })
            .when(free("logPause"), |s| {
                s.child(
                    tool(
                        "logPause",
                        if self.paused() { PLAY } else { PAUSE },
                        if self.paused() {
                            "继续显示"
                        } else {
                            "暂停显示"
                        },
                        if self.paused() { p.active } else { p.sub },
                    )
                    .when(self.paused(), |s| s.bg(rgb(p.wash)))
                    .on_click(cx.listener(|m, _, w, cx| m.action("logPause", w, cx))),
                )
            })
            .when(free("exportLog"), |s| s.child(self.download_menu(cx)))
            .when(free("clear"), |s| {
                s.child(
                    tool("clear", TRASH, "清空日志", p.sub)
                        .on_click(cx.listener(|m, _, w, cx| m.action("clear", w, cx))),
                )
            })
            .child(self.menu(
                "log-options",
                tool("moreLog", IconName::Ellipsis, "日志选项", p.sub),
                more,
                172.,
                cx,
            ))
            .when(free("drawerToggle"), |s| {
                s.child(
                    tool(
                        "drawerToggle",
                        if self.desktop.side {
                            IconName::PanelRightClose
                        } else {
                            IconName::PanelRightOpen
                        },
                        if self.desktop.side {
                            "收起右栏"
                        } else {
                            "展开波形与指令"
                        },
                        p.sub,
                    )
                    .ml(px(7.))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MonitorEvent::ToggleSide))),
                )
            })
    }

    fn log_row(&self, index: usize, inset: f32, cx: &Context<Self>) -> AnyElement {
        let prefs = cx.global::<Preferences>();
        let p = palette(cx);
        let row = self.monitor.row(index);
        let id = self.monitor.row_id(index);
        let picked = self.desktop.hit == Some(index)
            || (self.desktop.pointer.text.is_none()
                && self.monitor.selected_rows().contains(&index))
            || self.desktop.extra.contains(&id);
        let color = p.direction(row.direction).0;
        let (text, spans) = row.styled(self.monitor.format());
        let selection = self
            .desktop
            .pointer
            .text
            .and_then(|span| span.range(id, &text));
        let copy_selected = selection.is_some();
        let matches = self.monitor.highlights(&text);
        let mut marks = Vec::new();
        if spans.is_empty()
            && !self.searching()
            && row.direction == Direction::Rx
            && self.monitor.format() != Format::Hex
            && text.starts_with('+')
            && let Some(pos) = text.find(':')
        {
            marks.push((
                0..pos + 1,
                HighlightStyle {
                    color: Some(rgb(p.sub).into()),
                    ..Default::default()
                },
            ));
            let mut first = None;
            for (i, c) in text
                .char_indices()
                .skip_while(|&(i, _)| i <= pos)
                .chain([(text.len(), ' ')])
            {
                if c.is_ascii_digit() || c == '.' || c == '-' {
                    first.get_or_insert(i);
                } else if let Some(start) = first.take()
                    && text[start..i].parse::<f64>().is_ok()
                {
                    marks.push((
                        start..i,
                        HighlightStyle {
                            color: Some(rgb(p.active).into()),
                            ..Default::default()
                        },
                    ));
                }
            }
        }
        let marks = if spans.is_empty() {
            crate::monitor::ansi::overlay(marks, matches, selection, p)
        } else {
            crate::monitor::ansi::highlights(spans, matches, selection, p)
        };
        let msg = StyledText::new(text.clone()).with_highlights(marks);
        let hit = msg.layout().clone();
        let layout = hit.clone();
        let geometry = self.desktop.pointer.lines.clone();
        let font = prefs.log_font as f32;
        let ink = if row.direction == Direction::Rx && matches!(text.as_str(), "OK" | "ready") {
            p.green
        } else {
            p.fg
        };
        h_flex()
            .id(("log-line", id))
            .relative()
            .group("line")
            .w_full()
            .items_start()
            .px(px(inset))
            .gap(px(14.))
            .min_h(px(self.desktop.row_height))
            .font_family(MONO)
            .text_size(px(13.))
            .line_height(px(self.desktop.row_height))
            .when(picked, |s| {
                s.bg(rgb(p.wash)).child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(px(2.))
                        .bg(rgb(p.active)),
                )
            })
            .when(!picked, |s| s.hover(|s| s.bg(rgb(p.soft))))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |m, e, w, cx| {
                    m.press_log(id, &hit, e, w, cx);
                }),
            )
            .when(self.show_time, |s| {
                s.child(
                    div()
                        .w(px(109.))
                        .flex_shrink_0()
                        .text_color(rgb(p.sub))
                        .child(row.time.clone()),
                )
            })
            .child(
                h_flex()
                    .flex_shrink_0()
                    .w(px(58.))
                    .gap(px(6.))
                    .text_color(rgb(color))
                    .child(icon(
                        if row.direction == Direction::Rx {
                            DOWN
                        } else {
                            UP
                        },
                        15.,
                        color,
                    ))
                    .child(row.direction.label()),
            )
            .child(
                div()
                    .on_children_prepainted(move |_, _, _| {
                        geometry.borrow_mut().push((id, layout.clone()))
                    })
                    .id(("payload", id))
                    .cursor_text()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .when(!prefs.wrap, |s| {
                        s.flex()
                            .whitespace_nowrap()
                            .overflow_x_scroll()
                            .restrict_scroll_to_axis()
                    })
                    .text_size(px(font))
                    .text_color(rgb(ink))
                    .when(row.direction == Direction::Tx, |s| {
                        s.font_weight(FontWeight::MEDIUM)
                    })
                    .child(
                        div()
                            .when(!prefs.wrap, |s| s.flex_shrink_0().pr(px(24.)))
                            .child(msg),
                    ),
            )
            .when(prefs.sizes, |s| {
                s.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(p.sub))
                        .group_hover("line", |d| d.invisible())
                        .child(format!("{} B", row.data.len())),
                )
            })
            .child(
                button(
                    ("copy-row", id),
                    if copy_selected {
                        "复制选中文字"
                    } else {
                        "复制此行"
                    },
                )
                .absolute()
                .right(px(inset - 5.))
                .top(px(3.))
                .size(px(25.))
                .bg(rgb(p.soft))
                .tab_stop(false)
                .invisible()
                .group_hover("line", |s| s.visible())
                .child(icon(COPY, 15., p.active))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |m, _, _, cx| {
                    cx.stop_propagation();
                    if copy_selected {
                        return m.copy_selection(cx);
                    }
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    feedback("已复制", false, cx);
                })),
            )
            .into_any_element()
    }

    pub(super) fn pick_row(
        &mut self,
        id: usize,
        extend: bool,
        extra: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if extra && !extend {
            self.log_focus.focus(window, cx);
            self.list.pause_following_tail();
            self.desktop
                .extra
                .extend(self.monitor.selected_rows().map(|i| self.monitor.row_id(i)));
            self.monitor.clear_selection();
            if !self.desktop.extra.insert(id) {
                self.desktop.extra.remove(&id);
            }
            cx.notify();
        } else {
            self.desktop.extra.clear();
            self.select_row(id, extend, window, cx);
        }
    }

    fn log_footer(&self, inset: f32, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let following = self.list.is_following_tail();
        let selected = self.monitor.selected_rows();
        let count = selected.len() + self.desktop.extra.len();
        let bar = h_flex()
            .h(px(36.))
            .px(px(inset - 6.))
            .gap(px(8.))
            .flex_shrink_0()
            .w_full()
            .text_size(px(12.))
            .text_color(rgb(p.sub));
        if count > 0 {
            let single = (count == 1 && self.desktop.pointer.text.is_none())
                .then(|| {
                    selected.clone().next().or_else(|| {
                        self.desktop
                            .extra
                            .first()
                            .and_then(|&id| self.monitor.index_of(id))
                    })
                })
                .flatten();
            return bar
                .bg(rgb(p.wash))
                .child(format!("已选 {count} 行"))
                .when_some(single, |s, index| {
                    let data = self.monitor.row(index).data.clone();
                    s.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(MONO)
                            .child(format!("HEX  {}", hex_bytes(&data))),
                    )
                    .child(
                        button("recall-row", "填回发送区")
                            .text_color(rgb(p.active))
                            .child(icon(IconName::CornerDownLeft, 15., p.active))
                            .child("填回发送区")
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.monitor.clear_selection();
                                m.desktop.clear_selection();
                                cx.emit(MonitorEvent::Recall(data.clone()));
                                cx.notify();
                            })),
                    )
                })
                .when(single.is_none(), |s| s.child(spacer()))
                .child(self.selection_button(false, cx))
                .child(
                    tool("discard-selection", X, "取消选中", p.sub).on_click(cx.listener(
                        |m, _, _, cx| {
                            m.monitor.clear_selection();
                            m.desktop.clear_selection();
                            cx.notify();
                        },
                    )),
                );
        }
        bar.child(
            tool(
                "follow",
                FOLLOW,
                if following {
                    "关闭自动跟随"
                } else {
                    "跟随最新记录"
                },
                if following { p.active } else { p.sub },
            )
            .size(px(26.))
            .on_click(cx.listener(|m, _, _, cx| m.toggle_follow(cx))),
        )
        .child(format!("{} 行", self.monitor.len()))
        .child(spacer())
        .child(
            tool(
                "expand",
                if self.desktop.wide {
                    IconName::Minimize2
                } else {
                    IconName::Maximize2
                },
                if self.desktop.wide {
                    "还原窗口"
                } else {
                    "最大化日志"
                },
                p.sub,
            )
            .size(px(26.))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(MonitorEvent::ToggleWide))),
        )
    }
}

impl Render for MonitorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let viewport = window.viewport_size();
        let width = viewport.width.as_f32();
        let inset = if width <= 1100. {
            17.
        } else if width <= 1220. {
            20.
        } else {
            (width * 0.02).clamp(18., 34.)
        };
        let empty = self.monitor.is_empty();
        let paused = self.paused();
        let return_to_tail = !self.list.is_following_tail()
            && !empty
            && self.list.max_offset_for_scrollbar().y > px(0.);
        let font = cx.global::<Preferences>().log_font as f32;
        let view = cx.weak_entity();
        self.desktop.pointer.lines.borrow_mut().clear();
        v_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(rgb(p.terminal))
            .track_focus(&self.log_focus)
            .on_mouse_move(cx.listener(Self::move_log))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(Self::release_log))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(Self::release_log))
            .capture_key_down(cx.listener(Self::log_key))
            .child(self.log_bar(viewport.height < px(780.), inset, cx))
            .when(self.searching(), |s| s.child(self.search_bar(inset, cx)))
            .when(empty, |s| {
                s.child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .justify_center()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(9.))
                                .text_color(rgb(p.sub))
                                .text_size(px(13.))
                                .child(icon(TERMINAL, 23., p.active))
                                .child(if self.monitor.view().rows.is_empty() {
                                    "等待串口数据"
                                } else {
                                    "没有匹配的记录"
                                }),
                        ),
                )
            })
            .when(!empty, |s| {
                s.child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .on_children_prepainted(move |bounds, window, cx| {
                            let (stride, remainder) = row_layout(
                                bounds[0].size.height.as_f32(),
                                window.scale_factor(),
                                font,
                            );
                            let _ = view.update(cx, |m, cx| {
                                if (m.desktop.row_height, m.desktop.row_remainder)
                                    != (stride, remainder)
                                {
                                    m.desktop.row_height = stride;
                                    m.desktop.row_remainder = remainder;
                                    m.list.remeasure();
                                    cx.notify();
                                }
                            });
                        })
                        .child(
                            div()
                                .size_full()
                                .pt(px(10.))
                                .pb(px(4. + self.desktop.row_remainder))
                                .child(
                                    list(
                                        self.list.clone(),
                                        cx.processor(move |m, index, _, cx| {
                                            m.log_row(index, inset, cx)
                                        }),
                                    )
                                    .size_full(),
                                ),
                        ),
                )
            })
            .child(self.log_footer(inset, cx))
            .when(paused || return_to_tail, |s| {
                s.child(
                    button("resume", "继续显示")
                        .absolute()
                        .bottom(px(42.))
                        .right(px(inset))
                        .border_1()
                        .border_color(rgb(p.line))
                        .h(px(31.))
                        .px(px(11.))
                        .shadow_sm()
                        .bg(rgb(p.surface))
                        .text_color(rgb(p.active))
                        .child(icon(
                            if paused { PLAY } else { IconName::ArrowDown },
                            14.,
                            p.active,
                        ))
                        .child(if paused {
                            match self.monitor.pending_rows() {
                                0 => "继续显示".to_owned(),
                                n => format!("继续显示 · {n} 条新数据"),
                            }
                        } else {
                            "回到最新".to_owned()
                        })
                        .on_click(cx.listener(|m, _, _, cx| {
                            if m.paused() {
                                m.pause(cx)
                            }
                            m.list.set_follow_mode(FollowMode::Tail);
                            m.list.scroll_to_end();
                            cx.notify();
                        })),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::row_layout;
    #[test]
    fn rows_align_to_physical_pixels_at_fractional_scales() {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            for height in [218.4, 435.2, 513., 606.] {
                let (row, tail) = row_layout(height, scale, 15.);
                assert!((row * scale - (row * scale).round()).abs() < 0.001);
                let cell_count = (((height - 14.) * scale).round() - tail * scale) / (row * scale);
                assert!((cell_count - cell_count.round()).abs() < 0.001);
            }
        }
    }
}
