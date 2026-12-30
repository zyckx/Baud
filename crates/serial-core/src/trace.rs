use crate::{AnsiSpan, AnsiStyle, Format, ansi::AnsiState, hex_bytes};
use std::{collections::VecDeque, fmt::Write};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Rx,
    Tx,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rx => "RX",
            Self::Tx => "TX",
        }
    }
}

#[derive(Clone)]
pub struct Record {
    pub time: String,
    pub direction: Direction,
    pub data: Vec<u8>,
    binary: bool,
    // Keep the opening state even when the preceding row is filtered out or evicted.
    ansi: AnsiState,
}

impl Record {
    pub fn display(&self, format: Format) -> String {
        self.render(format, |_| {})
    }

    pub fn styled(&self, format: Format) -> (String, Vec<AnsiSpan>) {
        let mut spans = Vec::new();
        let text = self.render(format, |span| spans.push(span));
        (text, spans)
    }

    fn render(&self, format: Format, mut mark: impl FnMut(AnsiSpan)) -> String {
        if format == Format::Hex {
            return hex_bytes(&self.data);
        }
        let mut text = String::with_capacity(self.data.len());
        if self.binary {
            decode(&self.data, format, &mut text);
            return text;
        }
        let data = self
            .data
            .strip_suffix(b"\r\n")
            .or_else(|| self.data.strip_suffix(b"\n"))
            .unwrap_or(&self.data);
        self.ansi
            .clone()
            .scan(data, data.len() != self.data.len(), |bytes, style| {
                let start = text.len();
                decode(bytes, format, &mut text);
                if style != AnsiStyle::default() {
                    mark(AnsiSpan {
                        range: start..text.len(),
                        style,
                    });
                }
            });
        text
    }
}

fn decode(data: &[u8], format: Format, s: &mut String) {
    let decoded;
    let data = if format == Format::Gbk {
        (decoded, _) = encoding_rs::GBK.decode_without_bom_handling(data);
        decoded.as_bytes()
    } else {
        data
    };
    for chunk in data.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\t' => s.push_str("    "),
                '\r' => s.push_str("\\r"),
                c if c.is_control() => write!(s, "\\x{:02X}", c as u32).unwrap(),
                c => s.push(c),
            }
        }
        for byte in chunk.invalid() {
            write!(s, "\\x{byte:02X}").unwrap();
        }
    }
}

#[derive(Default, Clone)]
pub struct Trace {
    pub rows: VecDeque<Record>,
    pub received: u64,
    pub sent: u64,
    pub discarded: usize,
    continue_rx: bool,
    ansi: [AnsiState; 2],
}

pub const MAX_ROWS: usize = 10_000;
pub(crate) const LINE_BYTES: usize = 512;

// Extend a display row only far enough to finish the split UTF-8 or GBK character.
fn completes_character(row: &[u8], next: u8) -> bool {
    if row.len() >= LINE_BYTES + 3 {
        return false;
    }
    let Err(error) = std::str::from_utf8(row) else {
        return false;
    };
    if error.error_len().is_none() && next & 0xc0 == 0x80 {
        return true;
    }
    let is_gbk = |data: &[u8]| {
        encoding_rs::GBK
            .decode_without_bom_handling_and_without_replacement(data)
            .is_some()
    };
    row.len() == LINE_BYTES
        && matches!(next,0x40..=0x7e|0x80..=0xfe)
        && !is_gbk(row)
        && is_gbk(&row[..row.len() - 1])
}

impl Trace {
    pub fn start_session(&mut self) {
        self.continue_rx = false;
        self.ansi = Default::default();
    }

    /// Retain undecoded bytes and return the absolute index of the first changed row.
    pub fn push(&mut self, direction: Direction, data: &[u8], time: &str) -> usize {
        let mut first = self.discarded + self.rows.len();
        match direction {
            Direction::Tx => self.sent += data.len() as u64,
            Direction::Rx => self.received += data.len() as u64,
        }
        // An LF inside a binary block (e.g. a Modbus quantity) is payload, not a line break.
        let text_len = data
            .iter()
            .position(|b| b.is_ascii_control() && !matches!(b, b'\n' | b'\r' | b'\t' | 0x1b))
            .map(|i| {
                data[..i]
                    .iter()
                    .rposition(|&b| b == b'\n')
                    .map_or(0, |n| n + 1)
            })
            .unwrap_or(data.len());
        let (text, block) = data.split_at(text_len);
        let ansi = &mut self.ansi[usize::from(direction == Direction::Tx)];
        let mut join = !text.is_empty() && direction == Direction::Rx && self.continue_rx;
        self.continue_rx = block.is_empty() && direction == Direction::Rx;
        let lines = text
            .split_inclusive(|b| *b == b'\n')
            .map(|line| (line, false));
        for (line, binary) in lines.chain([(block, true)]) {
            if binary && !line.is_empty() {
                *ansi = AnsiState::default();
            }
            let mut rest = line;
            while !rest.is_empty() {
                if !join
                    || self.rows.back().is_none_or(|r| {
                        r.data.ends_with(b"\n")
                            || (r.data.len() >= LINE_BYTES
                                && !completes_character(&r.data, rest[0]))
                    })
                {
                    self.rows.push_back(Record {
                        time: time.to_owned(),
                        direction,
                        data: Vec::new(),
                        binary,
                        ansi: ansi.clone(),
                    });
                } else {
                    first -= 1;
                }
                let row = self.rows.back_mut().unwrap();
                let previous = row.data.len();
                let len = LINE_BYTES.saturating_sub(row.data.len()).min(rest.len());
                row.data.extend_from_slice(&rest[..len]);
                rest = &rest[len..];
                while !binary && !rest.is_empty() && completes_character(&row.data, rest[0]) {
                    row.data.push(rest[0]);
                    rest = &rest[1..];
                }
                if !binary {
                    ansi.scan(&row.data[previous..], row.data.ends_with(b"\n"), |_, _| {});
                }
                join = false;
            }
        }
        let excess = self.rows.len().saturating_sub(MAX_ROWS);
        self.rows.drain(..excess);
        self.discarded += excess;
        first
    }
}
