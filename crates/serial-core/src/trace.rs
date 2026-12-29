use crate::{Format, hex_bytes};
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
}

impl Record {
    pub fn display(&self, format: Format) -> String {
        if format == Format::Hex {
            return hex_bytes(&self.data);
        }
        let data = if self.binary {
            self.data.as_slice()
        } else {
            self.data
                .strip_suffix(b"\r\n")
                .or_else(|| self.data.strip_suffix(b"\n"))
                .unwrap_or(&self.data)
        };
        let decoded;
        let data = if format == Format::Gbk {
            (decoded, _) = encoding_rs::GBK.decode_without_bom_handling(data);
            decoded.as_bytes()
        } else {
            data
        };
        let mut s = String::new();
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
        s
    }
}

#[derive(Default, Clone)]
pub struct Trace {
    pub rows: VecDeque<Record>,
    pub received: u64,
    pub sent: u64,
    pub discarded: usize,
    continue_rx: bool,
}

pub const MAX_ROWS: usize = 10_000;
const LINE_BYTES: usize = 512;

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
    }

    // A read can end inside a UTF-8 character. Keep bytes until the line is rendered.
    pub fn push(&mut self, direction: Direction, data: &[u8], time: &str) {
        match direction {
            Direction::Tx => self.sent += data.len() as u64,
            Direction::Rx => self.received += data.len() as u64,
        }
        // An LF inside a binary block (e.g. a Modbus quantity) is payload, not a line break.
        let text_len = data
            .iter()
            .position(|b| b.is_ascii_control() && !matches!(b, b'\n' | b'\r' | b'\t'))
            .map(|i| {
                data[..i]
                    .iter()
                    .rposition(|&b| b == b'\n')
                    .map_or(0, |n| n + 1)
            })
            .unwrap_or(data.len());
        let (text, block) = data.split_at(text_len);
        let mut join = !text.is_empty() && direction == Direction::Rx && self.continue_rx;
        self.continue_rx = block.is_empty() && direction == Direction::Rx;
        let lines = text
            .split_inclusive(|b| *b == b'\n')
            .map(|line| (line, false));
        for (line, binary) in lines.chain([(block, true)]) {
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
                    });
                }
                let row = self.rows.back_mut().unwrap();
                let len = LINE_BYTES.saturating_sub(row.data.len()).min(rest.len());
                row.data.extend_from_slice(&rest[..len]);
                rest = &rest[len..];
                while !binary && !rest.is_empty() && completes_character(&row.data, rest[0]) {
                    row.data.push(rest[0]);
                    rest = &rest[1..];
                }
                join = false;
            }
        }
        let excess = self.rows.len().saturating_sub(MAX_ROWS);
        self.rows.drain(..excess);
        self.discarded += excess;
    }
}
