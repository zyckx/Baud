use super::MonitorView;
use gpui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TextLayout,
    Window, px,
};
use serial_core::Monitor;
use std::{cell::RefCell, ops::Range, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Caret {
    id: usize,
    byte: usize,
}

impl Caret {
    fn at(id: usize, layout: &TextLayout, position: Point<Pixels>) -> Self {
        let local = position - layout.bounds().origin;
        let byte = layout.line_layout_for_index(0).map_or(0, |line| {
            line.closest_index_for_position(local, layout.line_height())
                .unwrap_or_else(|edge| edge)
        });
        Self { id, byte }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextSpan {
    start: Caret,
    end: Caret,
}

impl TextSpan {
    fn between(a: Caret, b: Caret) -> Self {
        Self {
            start: a.min(b),
            end: a.max(b),
        }
    }

    // Record IDs survive eviction and filtering. The tail may grow or finish a split character.
    pub(crate) fn range(self, id: usize, text: &str) -> Option<Range<usize>> {
        if id < self.start.id || id > self.end.id {
            return None;
        }
        let start = if id == self.start.id {
            text.floor_char_boundary(self.start.byte)
        } else {
            0
        };
        let end = if id == self.end.id {
            text.floor_char_boundary(self.end.byte)
        } else {
            text.len()
        };
        (start < end).then_some(start..end)
    }

    pub(crate) fn copy(self, monitor: &Monitor) -> String {
        let mut out = String::new();
        for (n, i) in monitor.selected_rows().enumerate() {
            let row = monitor.row(i).display(monitor.format());
            if n > 0 {
                out.push('\n')
            }
            if let Some(range) = self.range(monitor.row_id(i), &row) {
                out.push_str(&row[range]);
            }
        }
        out
    }
}

struct Press {
    start: Caret,
    origin: Point<Pixels>,
    position: Point<Pixels>,
    by_row: bool,
    moved: bool,
    scrolling: bool,
}

#[derive(Default)]
pub(crate) struct Selection {
    // Text layout belongs to the visible, prepainted rows. The selection itself only needs two IDs and offsets.
    pub(super) lines: Rc<RefCell<Vec<(usize, TextLayout)>>>,
    press: Option<Press>,
    pub(crate) text: Option<TextSpan>,
}

impl Selection {
    pub(super) fn clear(&mut self) {
        self.press = None;
        self.text = None;
    }
}

impl MonitorView {
    pub(super) fn press_log(
        &mut self,
        id: usize,
        layout: &TextLayout,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = e.modifiers;
        self.desktop.pointer.clear();
        if mods.shift || mods.control || mods.platform {
            self.pick_row(id, mods.shift, mods.control || mods.platform, w, cx);
            return;
        }
        self.log_focus.focus(w, cx);
        self.list.pause_following_tail();
        self.monitor.clear_selection();
        self.desktop.extra.clear();
        self.desktop.pointer.press = Some(Press {
            start: Caret::at(id, layout, e.position),
            origin: e.position,
            position: e.position,
            by_row: e.position.x < layout.bounds().left() - px(5.),
            moved: false,
            scrolling: false,
        });
        cx.notify()
    }

    pub(super) fn move_log(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.desktop.pointer.press = None;
            return;
        }
        if let Some(press) = self.desktop.pointer.press.as_mut() {
            press.position = e.position;
            self.extend_log(w, cx)
        }
    }

    pub(super) fn release_log(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(press) = self.desktop.pointer.press.as_mut() {
            press.position = e.position;
            self.extend_log(w, cx);
            if let Some(press) = self.desktop.pointer.press.take()
                && !press.moved
            {
                self.pick_row(press.start.id, false, false, w, cx)
            } else if self.desktop.pointer.text.is_some_and(|s| s.start == s.end) {
                self.monitor.clear_selection();
                self.desktop.pointer.clear();
                cx.notify();
            }
        }
    }

    fn extend_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.desktop.pointer.press.as_mut() else {
            return;
        };
        let mut pos = press.position;
        if !press.moved {
            let delta = pos - press.origin;
            if delta.x.abs().max(delta.y.abs()) < px(3.) {
                return;
            }
            let Some(index) = self.monitor.index_of(press.start.id) else {
                return;
            };
            self.monitor.select(index, false);
            press.moved = true;
            cx.notify();
        }
        let viewport = self.list.viewport_bounds();
        let above = viewport.top() + px(9.) - pos.y;
        let below = pos.y - viewport.bottom() + px(9.);
        let speed = if above > px(0.) {
            -above
        } else {
            below.max(px(0.))
        }
        .clamp(px(-26.), px(26.));
        pos.y = pos.y.max(viewport.top()).min(viewport.bottom() - px(1.));
        let target = self
            .desktop
            .pointer
            .lines
            .borrow()
            .iter()
            .filter(|(_, layout)| {
                layout.bounds().bottom() > viewport.top()
                    && layout.bounds().top() < viewport.bottom()
            })
            .min_by_key(|(_, layout)| {
                let b = layout.bounds();
                (b.top() - pos.y).max(pos.y - b.bottom()).max(px(0.))
            })
            .map(|(id, layout)| {
                pos.y = pos
                    .y
                    .max(layout.bounds().top())
                    .min(layout.bounds().bottom() - px(0.1));
                Caret::at(*id, layout, pos)
            });
        if let Some(end) = target
            && let Some(i) = self.monitor.index_of(end.id)
        {
            let span = (!press.by_row).then(|| TextSpan::between(press.start, end));
            if self.monitor.cursor() != Some(i) || self.desktop.pointer.text != span {
                self.monitor.select(i, true);
                self.desktop.pointer.text = span;
                cx.notify();
            }
        }
        if speed != px(0.) && !press.scrolling {
            let offset = -self.list.scroll_px_offset_for_scrollbar().y;
            if (speed < px(0.) && offset <= px(0.))
                || (speed > px(0.) && offset >= self.list.max_offset_for_scrollbar().y)
            {
                return;
            }
            press.scrolling = true;
            self.list.scroll_by(speed);
            cx.notify();
            let view = cx.weak_entity();
            window.on_next_frame(move |w, cx| {
                let _ = view.update(cx, |m, cx| {
                    if let Some(press) = m.desktop.pointer.press.as_mut()
                        && press.scrolling
                    {
                        press.scrolling = false;
                        m.extend_log(w, cx);
                    }
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_core::{Direction::Rx, Format};

    #[test]
    fn copy_in_both_directions_uses_only_the_visible_payload() {
        let mut log = Monitor::new(Format::Utf8);
        log.push(Rx, "α开头\n\x1b[31m带颜色\x1b[0m\n结尾✅\n".as_bytes(), "t");
        log.select(0, false);
        log.select(2, true);
        let a = Caret {
            id: 0,
            byte: "α".len(),
        };
        let b = Caret {
            id: 2,
            byte: "结".len(),
        };
        for span in [TextSpan::between(a, b), TextSpan::between(b, a)] {
            assert_eq!(span.copy(&log), "开头\n带颜色\n结");
        }
        log.select(1, false);
        assert_eq!(
            TextSpan::between(Caret { id: 1, byte: 3 }, Caret { id: 1, byte: 6 }).copy(&log),
            "颜"
        );
    }

    #[test]
    fn selection_respects_search_pause_and_hex() {
        let mut log = Monitor::new(Format::Utf8);
        log.push(Rx, b"foo A\nignore\nfoo B\n", "t");
        log.filter(Format::Utf8, None, "foo");
        log.toggle_pause();
        log.push(Rx, b"foo C\n", "t");
        log.select(0, false);
        log.select(1, true);
        assert_eq!(
            TextSpan::between(Caret { id: 0, byte: 4 }, Caret { id: 2, byte: 4 }).copy(&log),
            "A\nfoo "
        );
        log.filter(Format::Hex, None, "");
        log.select(0, false);
        assert_eq!(
            TextSpan::between(Caret { id: 0, byte: 3 }, Caret { id: 0, byte: 8 }).copy(&log),
            "6F 6F"
        );
    }
}
