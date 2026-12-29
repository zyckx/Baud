use crate::{Direction, Format, Record, Trace, hex_bytes, parse_hex};
use std::{collections::VecDeque, fmt::Write, ops::Range};

#[derive(Default)]
pub struct Monitor {
    pub live: Trace,
    frozen: Option<Trace>,
    pub format: Format,
    pub direction: Option<Direction>,
    needle: String,
    // Absolute row numbers stay valid when the oldest rows fall out of the ring.
    visible: VecDeque<usize>,
}

impl Monitor {
    pub fn view(&self) -> &Trace {
        self.frozen.as_ref().unwrap_or(&self.live)
    }

    pub fn paused(&self) -> bool {
        self.frozen.is_some()
    }

    pub fn pending_bytes(&self) -> u64 {
        self.live.received + self.live.sent - self.view().received - self.view().sent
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
        if self.paused() {
            self.frozen = Some(Trace::default());
        }
        self.visible.clear();
    }

    pub fn filter(&mut self, format: Format, direction: Option<Direction>, query: &str) {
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
        self.include_from(0);
    }

    fn include_from(&mut self, start: usize) {
        let view = self.frozen.as_ref().unwrap_or(&self.live);
        let format = self.format;
        let direction = self.direction;
        let needle = &self.needle;
        self.visible
            .extend(view.rows.range(start..).enumerate().filter_map(|(i, row)| {
                if direction.is_some_and(|d| d != row.direction) {
                    return None;
                }
                if !needle.is_empty() && !row.display(format).to_ascii_lowercase().contains(needle)
                {
                    return None;
                }
                Some(view.discarded + start + i)
            }));
    }

    // Return the dropped prefix length and the stable part of the remaining virtual list.
    pub fn push(&mut self, dir: Direction, data: &[u8], time: &str) -> Option<(usize, usize)> {
        let dirty = self.live.discarded + self.live.rows.len().saturating_sub(1);
        self.live.push(dir, data, time);
        if self.paused() {
            return None;
        }
        let start = self.live.discarded;
        let removed = self.visible.partition_point(|&n| n < start);
        self.visible.drain(..removed);
        if self.visible.back().is_some_and(|&n| n >= dirty) {
            self.visible.pop_back();
        }
        let kept = self.visible.len();
        self.include_from(dirty.saturating_sub(start));
        Some((removed, kept))
    }

    pub fn len(&self) -> usize {
        self.visible.len()
    }

    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    pub fn row(&self, index: usize) -> &Record {
        let view = self.view();
        &view.rows[self.visible[index] - view.discarded]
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
        let mut text = String::new();
        for i in 0..self.len() {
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
