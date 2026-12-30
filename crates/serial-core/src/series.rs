use crate::{Direction, Format, Monitor};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
pub struct Point {
    pub time: String,
    pub value: f64,
}

pub type Series = BTreeMap<String, Vec<Point>>;

impl Monitor {
    /// Read complete numeric lines from the current view. "All" plots RX, avoiding echoed TX.
    pub fn series(&self, window: usize) -> Series {
        let mut channels = Series::new();
        let direction = self.direction().unwrap_or(Direction::Rx);
        // Other-direction bursts and a partial last line do not consume sample slots.
        let complete = (0..self.len())
            .rev()
            .map(|i| self.row(i))
            .filter(|row| row.direction == direction && row.data.ends_with(b"\n"))
            .take(window)
            .collect::<Vec<_>>();
        for row in complete.into_iter().rev() {
            for (key, value) in row.numeric_fields(self.format()) {
                channels.entry(key).or_default().push(Point {
                    time: row.time.clone(),
                    value,
                });
            }
        }
        channels
    }
}

impl crate::Record {
    /// Extract complete samples once per record for independent live charts.
    pub fn numeric_fields(&self, format: Format) -> Vec<(String, f64)> {
        let mut out = Vec::new();
        let encoding = if format == Format::Gbk {
            Format::Gbk
        } else {
            Format::Utf8
        };
        let line = self.display(encoding);
        let fields = line
            .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .filter(|s| !s.is_empty());
        let mut name = None;
        let mut column = 0;
        for field in fields {
            let token = if let Some((label, value)) = field.split_once([':', '=']) {
                name = Some(label);
                if value.is_empty() {
                    continue;
                }
                value
            } else {
                field
            };
            column += 1;
            let label = name.take();
            let Ok(value) = token.parse::<f64>() else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            let key = match label {
                Some(label) if !label.is_empty() => label.to_owned(),
                _ => format!("CH{column}"),
            };
            out.push((key, value));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_labels_columns_split_reads_and_freeze() {
        let mut m = Monitor::default();
        m.push(
            Direction::Rx,
            b"T: 25.1, RH=64\r\n1.2\t-3e2\nnan,inf,ERR\nT:25",
            "time",
        );
        m.push(Direction::Rx, b".3\n", "later");
        m.push(Direction::Tx, b"T:99\n", "out");
        m.toggle_pause();
        m.push(Direction::Rx, b"T:100\n", "tail");
        let series = m.series(20);
        assert_eq!(series["T"].len(), 2);
        assert_eq!(series["T"][1].value, 25.3);
        assert_eq!(series["RH"][0].value, 64.);
        assert_eq!(series["CH1"].len(), 1);
        assert_eq!(series["CH2"][0].value, -300.);
        m.toggle_pause();
        assert_eq!(m.series(1)["T"][0].value, 100.);
        m.filter(Format::Utf8, Some(Direction::Tx), "");
        assert_eq!(m.series(12)["T"][0].value, 99.);
    }

    #[test]
    fn tx_bursts_and_partial_samples_do_not_push_rx_out_of_the_chart() {
        let mut m = Monitor::default();
        m.push(Direction::Rx, b"T:1\nT:2\nT:3\n", "a");
        m.push(Direction::Tx, b"T:9\nT:9\nT:9\n", "b");
        m.push(Direction::Rx, b"T:4", "c");
        assert_eq!(
            m.series(2)["T"].iter().map(|p| p.value).collect::<Vec<_>>(),
            [2., 3.]
        );
        m.push(Direction::Rx, b"\n", "d");
        assert_eq!(m.series(1)["T"][0].value, 4.);
    }

    #[test]
    fn incomplete_numbers_are_not_samples() {
        let mut m = Monitor::default();
        m.push(Direction::Rx, b"-1.", "time");
        assert!(m.series(20).is_empty());
        m.push(Direction::Rx, b"75\r\n", "more");
        assert_eq!(m.series(20)["CH1"][0].value, -1.75);
    }
}
