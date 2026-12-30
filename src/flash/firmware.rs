use std::{fs, ops::Range, path::PathBuf};

pub(super) const STM_BASE: u64 = 0x0800_0000;
pub(super) const STM_MODELS: [(&str, u64); 3] =
    [("Cortex-M3", 64), ("Cortex-M4", 512), ("Cortex-M4", 1024)];

pub(super) fn memory(model: usize) -> Range<u64> {
    if model < 3 {
        0..8 * 1024 * 1024
    } else {
        STM_BASE..STM_BASE + STM_MODELS[model - 3].1 * 1024
    }
}

pub(super) fn hex(address: u64, stm: bool) -> String {
    if stm {
        format!("0x{address:08X}")
    } else {
        format!("0x{address:04X}")
    }
}

pub(super) fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1048576 if bytes.is_multiple_of(1024) => format!("{} KB", bytes / 1024),
        1024..1048576 => format!("{:.1} KB", bytes as f64 / 1024.),
        _ if bytes.is_multiple_of(1048576) => format!("{} MB", bytes / 1048576),
        _ => format!("{:.2} MB", bytes as f64 / 1048576.),
    }
}

pub(super) struct Firmware {
    pub name: String,
    pub bytes: u64,
    pub address: String,
    pub selected: bool,
    pub example: bool,
    pub segments: Vec<Range<u64>>,
}

impl Firmware {
    fn bin(name: String, bytes: u64, address: u64, stm: bool) -> Self {
        Self {
            name,
            bytes,
            address: hex(address, stm),
            selected: true,
            example: false,
            segments: Vec::new(),
        }
    }

    pub fn examples(stm: bool) -> Vec<Self> {
        let images: &[(&str, u64, u64)] = if stm {
            &[
                ("controller.bin", 32768, STM_BASE),
                ("settings.hex", 2048, STM_BASE + 0xC000),
            ]
        } else {
            &[
                ("bootloader.bin", 24576, 0),
                ("partition-table.bin", 3072, 0x8000),
                ("firmware.bin", 1474560, 0x10000),
            ]
        };
        images
            .iter()
            .map(|&(name, bytes, address)| {
                let mut f = Self::bin(name.into(), bytes, address, stm);
                f.example = true;
                if name.ends_with(".hex") {
                    f.segments.push(address..address + bytes)
                }
                f
            })
            .collect()
    }

    fn bin_range(&self) -> Option<Range<u64>> {
        let s = self.address.trim();
        let digits = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let start = u32::from_str_radix(digits, 16).ok()? as u64;
        Some(start..start.saturating_add(self.bytes))
    }

    pub fn end(&self) -> Option<u64> {
        self.segments
            .last()
            .map(|r| r.end)
            .or_else(|| self.bin_range().map(|r| r.end))
    }

    pub fn load(paths: Vec<PathBuf>, stm: bool, mut end: u64) -> Result<Vec<Self>, String> {
        let mut files = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let ext = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            let image = match ext.as_str() {
                "bin" => {
                    let meta = fs::metadata(&path).map_err(|e| format!("{name} · {e}"))?;
                    if !meta.is_file() {
                        return Err(format!("{name} 不是固件文件"));
                    }
                    Self::bin(
                        name,
                        meta.len(),
                        end.next_multiple_of(if stm { 1024 } else { 4096 }),
                        stm,
                    )
                }
                "hex" if stm => {
                    let text = fs::read_to_string(&path).map_err(|e| format!("{name} · {e}"))?;
                    let segments = parse_hex(&text).map_err(|e| format!("{name} · {e}"))?;
                    let bytes = segments.iter().map(|r| r.end - r.start).sum();
                    let mut f = Self::bin(name, bytes, segments[0].start, true);
                    f.segments = segments;
                    f
                }
                _ => {
                    return Err(if stm {
                        "请添加 .bin 或 .hex 固件"
                    } else {
                        "请添加 .bin 固件"
                    }
                    .to_string());
                }
            };
            end = end.max(image.end().unwrap_or(0));
            files.push(image);
        }
        Ok(files)
    }
}

#[derive(Default)]
pub(super) struct Layout {
    pub bytes: u64,
    pub picks: Vec<usize>,
    pub issues: Vec<Option<String>>,
    pub parts: Vec<(usize, Range<u64>)>,
}

impl Layout {
    pub fn check<'a>(model: usize, files: impl Iterator<Item = &'a Firmware>) -> Self {
        let mut result = Self::default();
        let flash = memory(model);
        for (i, f) in files.enumerate() {
            result.issues.push(None);
            if !f.selected {
                continue;
            }
            result.picks.push(i);
            result.bytes = result.bytes.saturating_add(f.bytes);
            if f.bytes == 0 {
                result.issues[i] = Some("请移除空文件".into());
            } else if !f.segments.is_empty() {
                result
                    .parts
                    .extend(f.segments.iter().cloned().map(|part| (i, part)));
            } else if let Some(range) = f.bin_range() {
                result.parts.push((i, range));
            } else {
                result.issues[i] = Some(format!("地址格式示例 {}", hex(flash.start, model >= 3)));
            }
        }
        result.parts.sort_unstable_by_key(|(_, r)| r.start);
        let mut last = None;
        for (i, r) in &result.parts {
            if r.start < flash.start || r.end > flash.end {
                result.issues[*i] = Some(format!(
                    "地址超出 Flash 范围 {} – {}",
                    hex(flash.start, model >= 3),
                    hex(flash.end - 1, model >= 3)
                ));
            }
            if let Some((prev, end)) = last
                && r.start < end
            {
                for idx in [prev, *i] {
                    result.issues[idx] = Some("固件地址重叠".into());
                }
            }
            if last.is_none_or(|(_, end)| r.end > end) {
                last = Some((*i, r.end))
            }
        }
        result
    }
    pub fn error(&self) -> Option<&str> {
        self.issues.iter().find_map(Option::as_deref)
    }
}

// Intel HEX type 02 wraps offsets at 64 KiB. Type 04 uses linear addresses.
fn parse_hex(text: &str) -> Result<Vec<Range<u64>>, String> {
    let (mut base, mut segmented, mut end) = (0u64, false, false);
    let mut spans = Vec::new();
    for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let fail = |msg: &str| format!("HEX 第 {} 行{msg}", index + 1);
        if end {
            return Err(fail("在结束记录之后"));
        }
        let digits = line.strip_prefix(':').ok_or_else(|| fail("缺少冒号"))?;
        if digits.len() < 10
            || !digits.len().is_multiple_of(2)
            || !digits.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(fail("格式错误"));
        }
        let byte = |i: usize| u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).unwrap();
        let length = byte(0) as u64;
        if digits.len() != 10 + length as usize * 2 {
            return Err(fail("长度错误"));
        }
        if (0..digits.len() / 2).map(byte).fold(0u8, u8::wrapping_add) != 0 {
            return Err(fail("校验失败"));
        }
        let word = |i| u16::from_be_bytes([byte(i), byte(i + 1)]) as u64;
        let offset = word(1);
        let kind = byte(3);
        if kind == 0 {
            if length == 0 {
                continue;
            }
            let address = base + offset;
            if address + length > 1u64 << 32 {
                return Err(fail("超出 32 位地址范围"));
            }
            let first = if segmented {
                length.min(0x10000 - offset)
            } else {
                length
            };
            spans.push(address..address + first);
            if first < length {
                spans.push(base..base + length - first)
            }
        } else {
            if offset != 0 || [0, 0, 2, 4, 2, 4].get(kind as usize) != Some(&length) {
                return Err(fail("记录类型、地址或长度错误"));
            }
            match kind {
                1 => end = true,
                2 | 4 => {
                    segmented = kind == 2;
                    base = word(4) * if segmented { 16 } else { 65536 };
                }
                _ => {} // Entry-point records 03 and 05 carry no firmware bytes.
            }
        }
    }
    if !end {
        return Err("HEX 缺少结束记录".into());
    }
    if spans.is_empty() {
        return Err("HEX 没有固件数据".into());
    }
    spans.sort_unstable_by_key(|r| r.start);
    let mut ranges = Vec::<Range<u64>>::new();
    for span in spans {
        if let Some(last) = ranges.last_mut() {
            if span.start < last.end {
                return Err(format!("HEX 地址重叠 · {}", hex(span.start, true)));
            }
            if span.start == last.end {
                last.end = span.end;
                continue;
            }
        }
        ranges.push(span);
    }
    Ok(ranges)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SPARSE: &str = ":020000040800F2\n:0410000001020304E2\n:0400000001020304F2\n:00000001FF";
    #[test]
    fn intel_segment_wrap_linear_carry_and_entry_records() {
        let wrap = ":020000021000EC\n:02FFFF000102FD\n:0400000300000000F9\n:00000001FF";
        assert_eq!(
            parse_hex(wrap).unwrap(),
            [0x10000..0x10001, 0x1FFFF..0x20000]
        );
        let linear = ":020000040800F2\n:02FFFF000102FD\n:0400000508000001EE\n:00000001FF";
        assert_eq!(
            parse_hex(linear).unwrap().as_slice(),
            std::slice::from_ref(&(0x0800FFFF..0x08010001))
        );
        let top = ":02000004FFFFFC\n:01FFFF000100\n:00000001FF";
        assert_eq!(parse_hex(top).unwrap()[0].end, 1u64 << 32);
        assert!(parse_hex(&top.replace(":01FFFF000100", ":02FFFF000102FD")).is_err());
    }
    #[test]
    fn bin_and_sparse_hex_file_import_aligns_after_highest_address() {
        let dir = std::env::temp_dir().join(format!("baud-flash-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let binary = dir.join("config.bin");
        let intel = dir.join("app.HEX");
        fs::write(&binary, [1, 2, 3]).unwrap();
        fs::write(&intel, SPARSE).unwrap();
        let files = Firmware::load(vec![intel.clone(), binary.clone()], true, STM_BASE).unwrap();
        assert_eq!(files[0].bytes, 8);
        assert_eq!(files[1].address, "0x08001400");
        assert_eq!(Layout::check(3, files.iter()).bytes, 11);
        assert!(Firmware::load(vec![intel.clone()], false, 0).is_err());
        fs::remove_file(binary).unwrap();
        fs::remove_file(intel).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn validates_checksum_structure_and_sparse_addresses() {
        assert_eq!(
            parse_hex(SPARSE).unwrap(),
            [STM_BASE..STM_BASE + 4, STM_BASE + 0x1000..STM_BASE + 0x1004]
        );
        assert!(
            parse_hex(&SPARSE.replace("F2", "F3"))
                .unwrap_err()
                .contains("校验失败")
        );
        assert!(parse_hex(&SPARSE.replace(":00000001FF", "")).is_err());
        assert!(parse_hex(&format!("{SPARSE}\n:00000001FF")).is_err());
        assert!(
            parse_hex(&SPARSE.replace(":0410000001020304E2", ":0400000001020304F2"))
                .unwrap_err()
                .contains("重叠")
        );
    }
    #[test]
    fn bounds_and_gaps_follow_model_and_selection() {
        let mut files = Firmware::examples(true);
        files[1].segments = parse_hex(SPARSE).unwrap();
        files[0].bytes = 1024;
        files[0].address = "0x08000400".into();
        assert!(Layout::check(3, files.iter()).error().is_none());
        files[0].address = "0x08001000".into();
        assert_eq!(Layout::check(3, files.iter()).error(), Some("固件地址重叠"));
        files[0].address = "0x0800FC00".into();
        assert!(Layout::check(3, files.iter()).error().is_none());
        files[0].bytes += 1;
        assert!(Layout::check(3, files.iter()).error().is_some());
        assert!(Layout::check(4, files.iter()).error().is_none());
        files[0].selected = false;
        assert!(Layout::check(3, files.iter()).error().is_none());
    }
}
