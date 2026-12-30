use super::Monitor;
use std::ops::Range;

/// Absolute row numbers keep a selection on the same records as the ring rolls over.
#[derive(Clone, Copy)]
pub(super) struct Selection {
    anchor: usize,
    head: usize,
}

impl Monitor {
    pub fn select(&mut self, index: usize, extend: bool) {
        let head = self.visible[index];
        let anchor = self
            .selection
            .filter(|_| extend && !self.selected_rows().is_empty())
            .map_or(head, |s| s.anchor);
        self.selection = Some(Selection { anchor, head });
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub fn selected_rows(&self) -> Range<usize> {
        let Some(Selection { anchor, head }) = self.selection else {
            return 0..0;
        };
        let start = self.visible.partition_point(|&id| id < anchor.min(head));
        let end = self.visible.partition_point(|&id| id <= anchor.max(head));
        start..end
    }

    pub fn selected_text(&self, timestamps: bool) -> String {
        self.text_range(self.selected_rows(), timestamps)
    }

    pub fn cursor(&self) -> Option<usize> {
        self.index_of(self.selection?.head)
    }

    pub fn step(&mut self, back: bool, extend: bool, wrap: bool) -> Option<usize> {
        let last = self.len().checked_sub(1)?;
        let index = match (self.cursor(), back) {
            (None, true) => last,
            (None, false) => 0,
            (Some(0), true) if wrap => last,
            (Some(i), false) if wrap && i == last => 0,
            (Some(i), true) => i.saturating_sub(1),
            (Some(i), false) => (i + 1).min(last),
        };
        self.select(index, extend);
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction::*, Format, MAX_ROWS};

    #[test]
    fn selection_survives_partial_lines_pause_and_eviction() {
        let mut m = Monitor::default();
        m.push(Rx, b"old\nfirst\nlast", "a");
        m.select(2, false);
        m.select(1, true);
        m.push(Rx, b" part\n", "b");
        assert_eq!(m.selected_text(false), "RX\tfirst\nRX\tlast part\n");
        m.toggle_pause();
        m.push(Tx, &vec![b'\n'; MAX_ROWS - 2], "c");
        assert_eq!(m.selected_rows(), 1..3);
        m.toggle_pause();
        assert_eq!(m.selected_rows(), 0..2);
        assert_eq!(m.cursor(), Some(0));
        m.push(Tx, b"new\nnew\n", "d");
        assert!(m.selected_rows().is_empty());
        assert_eq!(m.cursor(), None);
        m.clear();
        m.push(Rx, b"new session\n", "e");
        assert!(m.selected_text(true).is_empty());
    }

    #[test]
    fn search_cycles_among_matching_rows_and_drops_stale_selection() {
        let mut m = Monitor::default();
        assert_eq!(m.step(false, false, true), None);
        m.push(Rx, b"PORT 1\nREADY\nPORT 2\n", "a");
        m.filter(Format::Utf8, None, "port");
        assert_eq!(m.step(true, false, true), Some(1));
        assert_eq!(m.step(false, false, true), Some(0));
        assert_eq!(m.step(false, true, false), Some(1));
        assert_eq!(m.selected_text(true), "a\tRX\tPORT 1\na\tRX\tPORT 2\n");
        m.filter(Format::Utf8, None, "ready");
        assert_eq!(m.cursor(), None);
        assert!(m.selected_rows().is_empty());
    }
}
