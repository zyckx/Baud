use std::fmt::Write;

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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Deserialize, serde::Serialize)]
pub enum Format {
    #[default]
    Utf8,
    Gbk,
    Hex,
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Utf8, Self::Gbk, Self::Hex];
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Gbk => "GBK",
            Self::Hex => "HEX",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Deserialize, serde::Serialize)]
pub enum Checksum {
    #[default]
    None,
    Modbus,
    Xor8,
    Sum8,
}

impl Checksum {
    pub const ALL: [Self; 4] = [Self::None, Self::Modbus, Self::Xor8, Self::Sum8];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无校验",
            Self::Modbus => "CRC16/MODBUS",
            Self::Xor8 => "XOR8",
            Self::Sum8 => "SUM8",
        }
    }

    fn append(self, bytes: &mut Vec<u8>) {
        match self {
            Self::None => {}
            Self::Modbus => {
                let mut crc = 0xffff_u16;
                for &byte in bytes.iter() {
                    crc ^= u16::from(byte);
                    for _ in 0..8 {
                        crc = if crc & 1 == 0 {
                            crc >> 1
                        } else {
                            (crc >> 1) ^ 0xa001
                        };
                    }
                }
                bytes.extend(crc.to_le_bytes());
            }
            Self::Xor8 => bytes.push(bytes.iter().fold(0, |value, byte| value ^ byte)),
            Self::Sum8 => bytes.push(bytes.iter().copied().fold(0, u8::wrapping_add)),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct Command {
    #[serde(default)]
    pub name: String,
    pub text: String,
    #[serde(alias = "hex", deserialize_with = "read_format")]
    pub format: Format,
    pub ending: Ending,
    #[serde(default)]
    pub checksum: Checksum,
}

// v0.1.0 persisted "hex": true/false in place of a format.
fn read_format<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Format, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Mode(Format),
        Legacy(bool),
    }
    Ok(match serde::Deserialize::deserialize(d)? {
        Stored::Mode(mode) => mode,
        Stored::Legacy(true) => Format::Hex,
        Stored::Legacy(false) => Format::Utf8,
    })
}

impl Command {
    fn payload(&self) -> Result<Vec<u8>, &'static str> {
        Ok(match self.format {
            Format::Hex => parse_hex(&self.text)?,
            Format::Utf8 => self.text.as_bytes().to_vec(),
            Format::Gbk => {
                let (encoded, _, errors) = encoding_rs::GBK.encode(&self.text);
                if errors {
                    return Err("部分字符无法用 GBK 编码，请改用 UTF-8");
                }
                encoded.into_owned()
            }
        })
    }

    /// Changing the editor view converts the payload, never the checksum or ending.
    pub fn converted_text(&self, target: Format) -> Result<String, &'static str> {
        let payload = self.payload()?;
        match target {
            Format::Hex => Ok(hex_bytes(&payload)),
            Format::Utf8 => String::from_utf8(payload).map_err(|_| "无法按 UTF-8 解码，已保留 HEX"),
            Format::Gbk => encoding_rs::GBK
                .decode_without_bom_handling_and_without_replacement(&payload)
                .map(|s| s.into_owned())
                .ok_or("无法按 GBK 解码，已保留 HEX"),
        }
    }

    pub fn bytes(&self) -> Result<Vec<u8>, &'static str> {
        let mut bytes = self.payload()?;
        if bytes.is_empty() && (self.ending == Ending::None || self.checksum != Checksum::None) {
            return Err("请输入发送内容");
        }
        self.checksum.append(&mut bytes);
        bytes.extend_from_slice(self.ending.bytes());
        Ok(bytes)
    }

    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            self.name.clone()
        } else if self.text.is_empty() {
            self.ending.label().to_string()
        } else {
            self.text.replace(['\n', '\r'], " ")
        }
    }
}

pub fn parse_hex(input: &str) -> Result<Vec<u8>, &'static str> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_conversions_leave_framing_out_of_the_draft() {
        for format in [Format::Gbk, Format::Utf8] {
            let mut cmd = Command {
                text: "温度?".into(),
                format,
                ending: Ending::CrLf,
                checksum: Checksum::Modbus,
                ..Default::default()
            };
            let original = cmd.bytes().unwrap();
            cmd.text = cmd.converted_text(Format::Hex).unwrap();
            cmd.format = Format::Hex;
            assert_eq!(cmd.bytes().unwrap(), original);
            assert_eq!(cmd.converted_text(format).unwrap(), "温度?");
            cmd.text = "FF".into();
            assert!(cmd.converted_text(format).is_err());
        }
    }
}
