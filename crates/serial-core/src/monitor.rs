use crate::{Direction, Format, Record, Trace, hex_bytes, parse_hex};
use std::{collections::VecDeque, fmt::Write, ops::Range};

mod selection;
use selection::Selection;

/// Changes to a virtual list: evict the prefix, keep stable rows, replace the tail.
#[derive(Debug, PartialEq, Eq)]
pub struct ListDelta {
    pub dropped: usize,
    pub retained: usize,
}

#[derive(Default)]
pub struct Monitor {
    pub live: Trace,
    counter_origin: [u64; 2],
    selection: Option<Selection>,
    frozen: Option<Trace>,
    pub format: Format,
    pub direction: Option<Direction>,
    needle: String,
    // Absolute row numbers stay valid when the oldest rows fall out of the ring.
    visible: VecDeque<usize>,
    // Keep both directions before applying the active segment, including while paused.
    matched: VecDeque<(usize, Direction)>,
    counts: [usize; 2],
}

impl Monitor {
    pub fn new(format: Format) -> Self {
        Self {
            format,
            ..Self::default()
        }
    }

    pub fn start_session(&mut self) {
        self.live.start_session();
    }

    pub fn reset_counters(&mut self) {
        self.counter_origin = [self.live.received, self.live.sent];
    }

    pub fn counters(&self) -> [u64; 2] {
        [
            self.live.received - self.counter_origin[0],
            self.live.sent - self.counter_origin[1],
        ]
    }

    pub fn format(&self) -> Format {
        self.format
    }

    pub fn direction(&self) -> Option<Direction> {
        self.direction
    }

    pub fn view(&self) -> &Trace {
        self.frozen.as_ref().unwrap_or(&self.live)
    }

    pub fn live(&self) -> &Trace {
        &self.live
    }

    pub fn direction_counts(&self) -> [usize; 2] {
        self.counts
    }

    pub fn paused(&self) -> bool {
        self.frozen.is_some()
    }

    pub fn pending_bytes(&self) -> u64 {
        self.live.received + self.live.sent - self.view().received - self.view().sent
    }

    pub fn pending_rows(&self) -> usize {
        let view = self.view();
        self.live.discarded + self.live.rows.len() - (view.discarded + view.rows.len())
    }

    pub fn toggle_pause(&mut self) {
        if self.frozen.take().is_some() {
            self.rebuild();
        } else {
            self.frozen = Some(self.live.clone());
        }
    }

    pub fn clear(&mut self) {
        self.live = Trace::default();
        self.counter_origin = [0; 2];
        self.selection = None;
        if self.paused() {
            self.frozen = Some(Trace::default());
        }
        self.visible.clear();
        self.matched.clear();
        self.counts = [0; 2];
    }

    pub fn filter(&mut self, format: Format, direction: Option<Direction>, query: &str) {
        self.selection = None;
        self.format = format;
        self.direction = direction;
        self.needle = if format == Format::Hex && !query.trim().is_empty() {
            parse_hex(query)
                .ok()
                .filter(|b| !b.is_empty())
                .map(|b| hex_bytes(&b))
                .unwrap_or_else(|| query.to_owned())
        } else {
            query.to_owned()
        }
        .to_ascii_lowercase();
        self.rebuild();
    }

    fn rebuild(&mut self) {
        self.visible.clear();
        self.matched.clear();
        self.counts = [0; 2];
        self.include_from(0);
    }

    fn include_from(&mut self, start: usize) {
        let view = self.frozen.as_ref().unwrap_or(&self.live);
        let format = self.format;
        let direction = self.direction;
        let needle = &self.needle;
        for (i, row) in view.rows.range(start..).enumerate() {
            if !needle.is_empty() && !row.display(format).to_ascii_lowercase().contains(needle) {
                continue;
            }
            let id = view.discarded + start + i;
            self.matched.push_back((id, row.direction));
            self.counts[usize::from(row.direction == Direction::Tx)] += 1;
            if direction.is_none_or(|dir| dir == row.direction) {
                self.visible.push_back(id);
            }
        }
    }

    pub fn push(&mut self, dir: Direction, data: &[u8], time: &str) -> Option<ListDelta> {
        self.push_batch([(dir, data)], time)
    }

    /// Only the final pre-existing row can grow across reads.
    pub fn push_batch<'a>(
        &mut self,
        chunks: impl IntoIterator<Item = (Direction, &'a [u8])>,
        time: &str,
    ) -> Option<ListDelta> {
        let mut dirty = self.live.discarded + self.live.rows.len();
        for (dir, data) in chunks {
            dirty = dirty.min(self.live.push(dir, data, time));
        }
        if self.paused() {
            return None;
        }
        let start = self.live.discarded;
        while self.matched.front().is_some_and(|&(id, _)| id < start) {
            let (_, dir) = self.matched.pop_front().unwrap();
            self.counts[usize::from(dir == Direction::Tx)] -= 1;
        }
        if self.matched.back().is_some_and(|&(id, _)| id >= dirty) {
            let (_, dir) = self.matched.pop_back().unwrap();
            self.counts[usize::from(dir == Direction::Tx)] -= 1;
        }
        let removed = self.visible.partition_point(|&n| n < start);
        self.visible.drain(..removed);
        if self.visible.back().is_some_and(|&n| n >= dirty) {
            self.visible.pop_back();
        }
        let kept = self.visible.len();
        self.include_from(dirty.saturating_sub(start));
        Some(ListDelta {
            dropped: removed,
            retained: kept,
        })
    }

    pub fn len(&self) -> usize {
        self.visible.len()
    }

    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    pub fn row_id(&self, index: usize) -> usize {
        self.visible[index]
    }

    pub fn index_of(&self, id: usize) -> Option<usize> {
        self.visible.binary_search(&id).ok()
    }

    pub fn row(&self, index: usize) -> &Record {
        let view = self.view();
        &view.rows[self.row_id(index) - view.discarded]
    }

    pub fn highlights(&self, display: &str) -> Vec<Range<usize>> {
        if self.needle.is_empty() {
            return vec![];
        }
        display
            .to_ascii_lowercase()
            .match_indices(&self.needle)
            .map(|(start, value)| start..start + value.len())
            .collect()
    }

    pub fn text(&self, timestamps: bool) -> String {
        self.text_range(0..self.len(), timestamps)
    }

    fn text_range(&self, rows: Range<usize>, timestamps: bool) -> String {
        let mut text = String::new();
        for i in rows {
            let row = self.row(i);
            if timestamps {
                write!(text, "{}\t", row.time).unwrap();
            }
            writeln!(
                text,
                "{}\t{}",
                row.direction.label(),
                row.display(self.format)
            )
            .unwrap();
        }
        text
    }

    pub fn raw_rx(&self) -> Vec<u8> {
        self.view()
            .rows
            .iter()
            .filter(|row| row.direction == Direction::Rx)
            .flat_map(|row| row.data.iter().copied())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction::*, MAX_ROWS};

    #[test]
    fn unread_rows_count_both_directions_across_evictions() {
        let mut m = Monitor::default();
        m.push(Rx, b"first\n", "before");
        m.toggle_pause();
        assert_eq!(m.pending_rows(), 0);
        m.push(Tx, b"tx\n", "1");
        m.push(Rx, b"one\ntwo\n", "2");
        assert_eq!(m.pending_rows(), 3);
        m.push(Rx, &vec![b'\n'; MAX_ROWS], "3");
        assert_eq!(m.pending_rows(), 3 + MAX_ROWS);
        m.toggle_pause();
        assert_eq!(m.pending_rows(), 0);
        m.clear();
        assert_eq!(m.pending_rows(), 0);
    }

    #[test]
    fn direction_counts_track_query_tail_freeze_and_eviction() {
        let mut m = Monitor::default();
        m.filter(Format::Utf8, Some(Tx), "ok");
        m.push(Tx, b"OK\nno\n", "0");
        m.push(Rx, b"ok\no", "1");
        m.push(Rx, b"k!", "2");
        m.push(Rx, b"\n", "3");
        assert_eq!(m.direction_counts(), [2, 1]);
        assert_eq!(m.len(), 1);
        m.toggle_pause();
        m.push(Tx, &vec![b'\n'; MAX_ROWS], "4");
        assert_eq!(m.direction_counts(), [2, 1]);
        m.toggle_pause();
        assert_eq!(m.direction_counts(), [0, 0]);
        m.filter(Format::Utf8, None, "");
        m.push(Rx, b"hi\n", "5");
        assert_eq!(m.direction_counts(), [1, MAX_ROWS - 1]);
        m.clear();
        assert_eq!(m.direction_counts(), [0, 0]);
    }

    #[test]
    fn a_batch_reprojects_the_changed_tail_once_even_when_the_ring_wraps() {
        let mut m = Monitor::default();
        m.filter(Format::Utf8, Some(Rx), "ok");
        m.push(Rx, b"ok1\nok2\no", "first");
        let delta = m.push_batch(
            [(Rx, b"k3\n".as_slice()), (Tx, b"okTX\n"), (Rx, b"ok4\n")],
            "second",
        );
        assert_eq!(
            delta,
            Some(ListDelta {
                dropped: 0,
                retained: 2
            })
        );
        assert_eq!(m.text(false), "RX\tok1\nRX\tok2\nRX\tok3\nRX\tok4\n");
        let filler = vec![b'\n'; MAX_ROWS - 4];
        let delta = m.push_batch([(Rx, filler.as_slice()), (Rx, b"ok5\n")], "next");
        assert_eq!(
            delta,
            Some(ListDelta {
                dropped: 2,
                retained: 2
            })
        );
        assert_eq!(m.text(false), "RX\tok3\nRX\tok4\nRX\tok5\n");
    }

    #[test]
    fn resetting_counters_preserves_the_snapshot_and_raw_bytes() {
        let mut m = Monitor::default();
        m.push(Rx, b"1\n", "before");
        m.toggle_pause();
        m.reset_counters();
        assert_eq!(
            m.push_batch([(Rx, b"2\n".as_slice()), (Tx, b"X")], "after"),
            None
        );
        assert_eq!(m.counters(), [2, 1]);
        assert_eq!(m.pending_bytes(), 3);
        assert_eq!(m.raw_rx(), b"1\n");
        m.toggle_pause();
        assert_eq!(m.raw_rx(), b"1\n2\n");
        m.clear();
        assert_eq!(m.counters(), [0, 0]);
    }

    #[test]
    fn partial_line_enters_and_leaves_search_results() {
        let mut m = Monitor::default();
        m.filter(Format::Utf8, Some(Rx), "tEmp");
        m.push(Tx, b"temp request\n", "a");
        m.push(Rx, b"te", "b");
        assert_eq!(m.len(), 0);
        m.push(Rx, b"MP temp\r\nok\r\n", "c");
        assert_eq!(m.text(true), "b\tRX\tteMP temp\n");
        assert_eq!(m.highlights("teMP temp"), vec![0..4, 5..9]);
        m.filter(Format::Hex, Some(Tx), "74656D70");
        assert_eq!(m.len(), 1);
        assert!(m.text(false).starts_with("TX\t74 65 6D 70"));
        assert_eq!(m.raw_rx(), b"teMP temp\r\nok\r\n");
        m.filter(Format::Utf8, None, "");
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn frozen_view_survives_changes_and_eviction() {
        let mut m = Monitor::default();
        m.push(Rx, b"before", "a");
        m.toggle_pause();
        m.push(Rx, b" after\n", "b");
        m.push(Tx, &vec![b'\n'; MAX_ROWS + 1], "c");
        assert_eq!(m.pending_bytes(), MAX_ROWS as u64 + 8);
        assert_eq!(m.text(false), "RX\tbefore\n");
        m.filter(Format::Hex, None, "");
        assert_eq!(m.raw_rx(), b"before");
        m.toggle_pause();
        assert_eq!(m.len(), MAX_ROWS);
        assert_eq!(m.row(0).direction, Tx);
        assert_eq!(m.pending_bytes(), 0);
        m.toggle_pause();
        m.clear();
        assert_eq!(m.len(), 0);
        assert_eq!(m.pending_bytes(), 0);
    }

    #[test]
    fn filtered_rollover_matches_a_full_scan() {
        let mut m = Monitor::default();
        m.filter(Format::Utf8, Some(Rx), "OK");
        for n in 0..MAX_ROWS + 2000 {
            m.push(
                if n % 3 == 0 { Tx } else { Rx },
                format!("{n} OK\n").as_bytes(),
                "now",
            );
        }
        let expected = m
            .live
            .rows
            .iter()
            .filter(|r| r.direction == Rx)
            .map(|r| r.data.to_vec())
            .collect::<Vec<_>>();
        assert_eq!(expected.len(), m.len());
        for (i, data) in expected.iter().enumerate() {
            assert_eq!(data, &m.row(i).data);
        }
    }
}
