use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnsiColor {
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnsiStyle {
    pub foreground: Option<AnsiColor>,
    pub background: Option<AnsiColor>,
    pub bold: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnsiSpan {
    /// Byte offsets in the decoded, escape-free UTF-8 string.
    pub range: Range<usize>,
    pub style: AnsiStyle,
}

impl AnsiStyle {
    // Commit a whole SGR at once, so a malformed RGB parameter cannot leak a partial style.
    fn apply(mut self, params: &[u8]) -> Option<Self> {
        use AnsiColor::{Indexed, Rgb};
        let mut fields = std::str::from_utf8(params)
            .ok()?
            .split([';', ':'])
            .peekable();
        while let Some(field) = fields.next() {
            let code = if field.is_empty() {
                0
            } else {
                field.parse::<u8>().ok()?
            };
            match code {
                0 => self = Self::default(),
                1 | 22 => self.bold = code == 1,
                4 | 24 => self.underline = code == 4,
                30..=37 => self.foreground = Some(Indexed(code - 30)),
                40..=47 => self.background = Some(Indexed(code - 40)),
                90..=97 => self.foreground = Some(Indexed(code - 90 + 8)),
                100..=107 => self.background = Some(Indexed(code - 100 + 8)),
                39 => self.foreground = None,
                49 => self.background = None,
                38 | 48 => {
                    let color = match fields.next()? {
                        "5" => Indexed(fields.next()?.parse().ok()?),
                        "2" => {
                            // ISO 8613-6 also permits 38:2::r:g:b.
                            if fields.peek() == Some(&"") {
                                fields.next();
                            }
                            Rgb(
                                fields.next()?.parse().ok()?,
                                fields.next()?.parse().ok()?,
                                fields.next()?.parse().ok()?,
                            )
                        }
                        _ => return None,
                    };
                    if code == 38 {
                        self.foreground = Some(color)
                    } else {
                        self.background = Some(color)
                    }
                }
                _ => {}
            }
        }
        Some(self)
    }
}

#[derive(Clone, Default)]
pub(crate) struct AnsiState {
    style: AnsiStyle,
    pending: Vec<u8>,
}

impl AnsiState {
    pub fn scan(&mut self, data: &[u8], ends_line: bool, mut emit: impl FnMut(&[u8], AnsiStyle)) {
        let mut prefix = std::mem::take(&mut self.pending);
        let mut bytes = if prefix.is_empty() {
            data
        } else {
            prefix.extend_from_slice(data);
            &prefix
        };
        while let Some(i) = bytes.iter().position(|&b| b == 0x1b) {
            let (text, esc) = bytes.split_at(i);
            if !text.is_empty() {
                emit(text, self.style);
            }
            let end = if esc.starts_with(b"\x1b[") {
                2 + esc[2..]
                    .iter()
                    .take_while(|&&b| b.is_ascii_digit() || matches!(b, b';' | b':'))
                    .count()
            } else {
                1
            };
            if end == esc.len() && !ends_line && end <= crate::trace::LINE_BYTES {
                self.pending.extend_from_slice(esc);
                return;
            }
            if end >= 2
                && esc.get(end) == Some(&b'm')
                && let Some(style) = self.style.apply(&esc[2..end])
            {
                self.style = style;
                bytes = &esc[end + 1..];
            } else {
                // Unknown controls remain visible as escaped text, never terminal actions.
                emit(&esc[..end], self.style);
                bytes = &esc[end..];
            }
        }
        if !bytes.is_empty() {
            emit(bytes, self.style);
        }
    }
}
