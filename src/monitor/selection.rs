use super::MonitorView;
use crate::ui::{controls::*, feedback, icons::*, theme::*};
use gpui::{
    ClipboardItem, Context, Div, Focusable, FollowMode, KeyDownEvent, ListOffset, Pixels,
    WeakFocusHandle, Window, div, prelude::*, px, rgb,
};
use gpui_kit::component::{Disableable, h_flex, input::Input};

pub(super) struct SearchOrigin {
    focus: Option<WeakFocusHandle>,
    pub(super) following: bool,
    pub(super) top: Option<(usize, Pixels)>,
}

impl MonitorView {
    pub fn searching(&self) -> bool {
        self.search_origin.is_some()
    }

    pub fn search(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if enabled {
            if !self.searching() {
                let offset = self.list.logical_scroll_top();
                self.search_origin = Some(SearchOrigin {
                    focus: window.focused(cx).map(|h| h.downgrade()),
                    following: self.list.is_following_tail(),
                    top: (offset.item_ix < self.monitor.len())
                        .then(|| (self.monitor.row_id(offset.item_ix), offset.offset_in_item)),
                });
            }
            self.search.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
            cx.notify();
        } else if let Some(origin) = self.search_origin.take() {
            self.search
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.refilter(self.monitor.format(), self.monitor.direction(), cx);
            if origin.following {
                self.list.set_follow_mode(FollowMode::Tail);
            } else if let Some((id, offset_in_item)) = origin.top {
                self.list.pause_following_tail();
                if let Some(item_ix) = self.monitor.index_of(id) {
                    self.list.scroll_to(ListOffset {
                        item_ix,
                        offset_in_item,
                    });
                }
            }
            let previous = origin
                .focus
                .and_then(|h| h.upgrade())
                .filter(|h| h.is_rendered(window));
            previous
                .as_ref()
                .unwrap_or(&self.log_focus)
                .focus(window, cx);
        }
    }

    pub(super) fn select_row(
        &mut self,
        id: usize,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.monitor.index_of(id) else {
            return;
        };
        self.log_focus.focus(window, cx);
        self.list.pause_following_tail();
        self.monitor.select(index, extend);
        cx.notify();
    }

    fn step(&mut self, back: bool, extend: bool, wrap: bool, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            self.desktop.clear_selection();
            if wrap && self.searching() && !self.monitor.is_empty() {
                let total = self.monitor.len();
                let index = match self.desktop.hit {
                    Some(hit) if back => (hit + total - 1) % total,
                    Some(hit) => (hit + 1) % total,
                    None if back => total - 1,
                    None => 0,
                };
                self.desktop.hit = Some(index);
                self.list.pause_following_tail();
                self.list.scroll_to_reveal_item(index);
                cx.notify();
                return;
            }
        }
        if let Some(i) = self.monitor.step(back, extend, wrap) {
            self.list.pause_following_tail();
            self.list.scroll_to_reveal_item(i);
            cx.notify();
        }
    }

    pub(super) fn copy_selection(&self, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(span) = self.desktop.pointer.text {
            let text = span.copy(&self.monitor);
            if !text.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                feedback("已复制选中文字", false, cx);
            }
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        if !self.desktop.extra.is_empty() {
            use std::fmt::Write;
            let mut text = String::new();
            for id in &self.desktop.extra {
                if let Some(i) = self.monitor.index_of(*id) {
                    let row = self.monitor.row(i);
                    if self.show_time {
                        write!(text, "{}\t", row.time).unwrap();
                    }
                    writeln!(
                        text,
                        "{}\t{}",
                        row.direction.label(),
                        row.display(self.monitor.format())
                    )
                    .unwrap();
                }
            }
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            return feedback(format!("已复制 {} 行", self.desktop.extra.len()), false, cx);
        }
        let count = self.monitor.selected_rows().len();
        if count > 0 {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.monitor.selected_text(self.show_time),
            ));
            feedback(format!("已复制 {count} 行"), false, cx);
        }
    }

    pub(super) fn log_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.plotting {
            return;
        }
        let stroke = &event.keystroke;
        let shift = stroke.modifiers.shift;
        let command = stroke.modifiers.control || stroke.modifiers.platform;
        if self.searching() && self.search.focus_handle(cx).is_focused(window) {
            if stroke.key != "enter" {
                return;
            }
            self.step(shift, false, true, cx);
        } else if self.log_focus.is_focused(window) && !self.monitor.is_empty() {
            match stroke.key.as_str() {
                "c" if command && shift => self.copy_log(cx),
                "c" if command => self.copy_selection(cx),
                "a" if command => {
                    #[cfg(not(target_family = "wasm"))]
                    self.desktop.clear_selection();
                    self.monitor.select(0, false);
                    self.monitor.select(self.monitor.len() - 1, true);
                    cx.notify();
                }
                "up" | "down" => self.step(stroke.key == "up", shift, false, cx),
                "escape" => {
                    #[cfg(not(target_family = "wasm"))]
                    self.desktop.clear_selection();
                    self.monitor.clear_selection();
                    cx.notify();
                }
                _ => return,
            }
        } else {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    pub(super) fn selection_button(&self, narrow: bool, cx: &Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        #[cfg(not(target_family = "wasm"))]
        let label = if self.desktop.pointer.text.is_some() {
            "复制选中文字"
        } else {
            "复制选中行"
        };
        #[cfg(target_family = "wasm")]
        let label = "复制选中行";
        button("copy-selection", label)
            .text_color(rgb(p.active))
            .font_family(SANS)
            .h(px(26.))
            .px(px(5.))
            .hover(|s| s.bg(rgb(p.wash)))
            .child(icon(COPY, 14., p.active))
            .when(!narrow, |s| {
                #[cfg(not(target_family = "wasm"))]
                {
                    s.child(label)
                }
                #[cfg(target_family = "wasm")]
                s.child(format!(
                    "复制选中 {} 行",
                    self.monitor.selected_rows().len()
                ))
            })
            .on_click(cx.listener(|this, _, _, cx| this.copy_selection(cx)))
    }

    pub(super) fn search_bar(&self, inset: f32, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let total = self.monitor.len();
        #[cfg(target_family = "wasm")]
        let current = self.monitor.cursor();
        #[cfg(not(target_family = "wasm"))]
        let current = self.desktop.hit.filter(|&k| k < total);
        let counter = match current {
            Some(i) if !self.plotting => format!("{} / {total}", i + 1),
            _ => format!("{total} 行"),
        };
        let embedded = cfg!(not(target_family = "wasm"));
        h_flex()
            .key_context("LogFilter")
            .when(embedded, |s| {
                s.mx(px(inset))
                    .mt(px(10.))
                    .h(px(34.))
                    .pl(px(10.))
                    .pr(px(4.))
                    .border_1()
                    .border_color(rgb(p.active))
                    .rounded(px(4.))
                    .bg(rgb(p.soft))
            })
            .when(!embedded, |s| s.h(px(43.)).px(px(inset)).pb(px(8.)))
            .gap(px(4.))
            .flex_shrink_0()
            .child(
                div().flex_1().min_w_0().mr(px(6.)).child(
                    Input::new(&self.search)
                        .when(embedded, |s| {
                            s.appearance(false).bordered(false).focus_bordered(false)
                        })
                        .aria_label("筛选日志")
                        .h(px(32.))
                        .prefix(icon(SEARCH, 15., p.sub))
                        .cleanable(true),
                ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(p.sub))
                    .child(counter),
            )
            .when(!self.plotting, |s| {
                s.children(
                    [
                        ("prev-hit", CHEVRON_UP, "上一行  Shift + Enter", true),
                        ("next-hit", CHEVRON, "下一行  Enter", false),
                    ]
                    .map(|(id, name, label, back)| {
                        tool(id, name, label, p.sub)
                            .disabled(total == 0)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.search.focus_handle(cx).focus(window, cx);
                                this.step(back, false, true, cx);
                            }))
                    }),
                )
            })
            .child(
                tool("close-search", X, "结束筛选  Esc", p.sub)
                    .on_click(cx.listener(|this, _, window, cx| this.search(false, window, cx))),
            )
    }
}
