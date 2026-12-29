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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Deserialize, serde::Serialize)]
pub enum Ending {
    #[default]
    None,
    CrLf,
    Lf,
    Cr,
}

impl Ending {
    pub const ALL: [Self; 4] = [Self::None, Self::CrLf, Self::Lf, Self::Cr];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无结束符",
            Self::CrLf => "CRLF",
            Self::Lf => "LF",
            Self::Cr => "CR",
        }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            Self::None => b"",
            Self::CrLf => b"\r\n",
            Self::Lf => b"\n",
            Self::Cr => b"\r",
        }
    }
}

pub fn encode(input: &str, hex: bool, ending: Ending) -> Result<Vec<u8>, &'static str> {
    let mut bytes = if hex {
        let mut bytes = Vec::new();
        for part in input
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
        {
            let digits = part
                .strip_prefix("0x")
                .or_else(|| part.strip_prefix("0X"))
                .unwrap_or(part);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("HEX 只能包含 0–9 和 A–F");
            }
            if !digits.len().is_multiple_of(2) {
                return Err("每个字节需两位 HEX，例如 0A FF");
            }
            for i in (0..digits.len()).step_by(2) {
                bytes.push(u8::from_str_radix(&digits[i..i + 2], 16).unwrap());
            }
        }
        bytes
    } else {
        input.as_bytes().to_vec()
    };
    if bytes.is_empty() && ending == Ending::None {
        return Err("请输入发送内容");
    }
    bytes.extend_from_slice(ending.bytes());
    Ok(bytes)
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 3);
    for byte in bytes {
        if !s.is_empty() {
            s.push(' ');
        }
        write!(s, "{byte:02X}").unwrap();
    }
    s
}

pub struct Record {
    pub time: String,
    pub direction: Direction,
    pub data: Vec<u8>,
}

impl Record {
    pub fn display(&self, hex: bool) -> String {
        if hex {
            return hex_bytes(&self.data);
        }
        let data = self
            .data
            .strip_suffix(b"\r\n")
            .or_else(|| self.data.strip_suffix(b"\n"))
            .unwrap_or(&self.data);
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

#[derive(Default)]
pub struct Trace {
    pub rows: VecDeque<Record>,
    pub received: u64,
    pub sent: u64,
    pub discarded: usize,
    continue_rx: bool,
}

pub const MAX_ROWS: usize = 10_000;
const LINE_BYTES: usize = 512;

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
        let mut join = direction == Direction::Rx && self.continue_rx;
        self.continue_rx = direction == Direction::Rx;
        for line in data.split_inclusive(|b| *b == b'\n') {
            let mut rest = line;
            while !rest.is_empty() {
                if !join
                    || self.rows.back().is_none_or(|r| {
                        r.data.ends_with(b"\n")
                            || r.data.len() >= LINE_BYTES + 3
                            || (r.data.len() >= LINE_BYTES && rest[0] & 0xc0 != 0x80)
                    })
                {
                    self.rows.push_back(Record {
                        time: time.to_owned(),
                        direction,
                        data: Vec::new(),
                    });
                }
                let row = self.rows.back_mut().unwrap();
                let mut len = LINE_BYTES.saturating_sub(row.data.len()).min(rest.len());
                // Let a character straddling the display boundary finish on this row.
                while len < rest.len()
                    && len < LINE_BYTES + 3 - row.data.len()
                    && rest[len] & 0xc0 == 0x80
                {
                    len += 1;
                }
                row.data.extend_from_slice(&rest[..len]);
                rest = &rest[len..];
                join = false;
            }
        }
        let excess = self.rows.len().saturating_sub(MAX_ROWS);
        self.rows.drain(..excess);
        self.discarded += excess;
    }

    pub fn export(&self, hex: bool) -> String {
        let mut text = String::new();
        for row in &self.rows {
            writeln!(
                text,
                "{}\t{}\t{}",
                row.time,
                row.direction.label(),
                row.display(hex)
            )
            .unwrap();
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    #[test]
    fn exact_bytes_and_endings() {
        assert_eq!(
            encode("温度", false, Ending::CrLf).unwrap(),
            "温度\r\n".as_bytes()
        );
        assert_eq!(
            encode("0x00, ff 4142\n0XcD", true, Ending::None).unwrap(),
            [0, 255, 65, 66, 205]
        );
        assert_eq!(encode("", false, Ending::Lf).unwrap(), b"\n");
        assert_eq!(encode("0A", true, Ending::Cr).unwrap(), b"\n\r");
        for bad in ["0x", "123", "gg", " A A ", "雪", "   ", ","] {
            assert!(encode(bad, true, Ending::None).is_err(), "{bad}");
        }
        let bytes = (0..=255).collect::<Vec<_>>();
        assert_eq!(
            encode(&hex_bytes(&bytes), true, Ending::None).unwrap(),
            bytes
        );
    }

    #[test]
    fn split_frames_and_binary_round_trip() {
        let mut trace = Trace::default();
        for part in [b"\xe4".as_slice(), b"\xb8\xad\r", b"\n\x00\xff"] {
            trace.push(Rx, part, "12:33:11.012");
        }
        trace.push(Tx, b"AT", "12:33:12.044");
        trace.push(Tx, b"AT", "12:33:12.045");
        assert_eq!(trace.rows.len(), 4);
        assert_eq!(trace.rows[0].display(false), "中");
        assert_eq!(trace.rows[1].display(true), "00 FF");
        assert_eq!(trace.rows[1].display(false), "\\x00\\xFF");
        assert_eq!(trace.received, 7);
        assert_eq!(trace.sent, 4);
        assert!(
            trace
                .export(true)
                .starts_with("12:33:11.012\tRX\tE4 B8 AD 0D 0A\n")
        );
    }

    #[test]
    fn reconnect_does_not_extend_an_unfinished_packet() {
        let mut trace = Trace::default();
        trace.push(Rx, &[0xaa, 0x55], "first");
        trace.start_session();
        trace.push(Rx, b"boot\r\n", "second");
        assert_eq!(trace.rows.len(), 2);
        assert_eq!(trace.rows[1].time, "second");
        assert_eq!(trace.rows[1].display(false), "boot");
    }

    #[test]
    fn fragmented_unicode_crosses_the_display_boundary() {
        let text = format!("{}温度🌡", "a".repeat(LINE_BYTES - 1));
        let mut trace = Trace::default();
        for byte in text.as_bytes() {
            trace.push(Rx, &[*byte], "now");
        }
        assert_eq!(
            trace
                .rows
                .iter()
                .map(|r| r.display(false))
                .collect::<String>(),
            text
        );
    }

    #[test]
    fn long_lines_and_retention() {
        let mut trace = Trace::default();
        let text = "串口".repeat(1000);
        trace.push(Rx, text.as_bytes(), "now");
        assert_eq!(
            trace
                .rows
                .iter()
                .map(|r| r.display(false))
                .collect::<String>(),
            text
        );
        trace.push(Tx, &vec![b'\n'; MAX_ROWS + 2], "then");
        assert_eq!(trace.rows.len(), MAX_ROWS);
        assert!(trace.discarded > 2);
        assert_eq!(trace.sent, (MAX_ROWS + 2) as u64);
    }
}
