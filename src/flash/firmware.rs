use super::program::Segment;
use std::{fs, ops::Range, path::PathBuf, sync::Arc};

pub(super) const STM_BASE: u64 = 0x0800_0000;
pub(super) const STM_MODELS: [(&str, u64); 3] =
    [("Cortex-M3", 64), ("Cortex-M4", 512), ("Cortex-M4", 1024)];

pub(super) fn memory(model: usize, capacity: Option<u64>) -> Range<u64> {
    if model < 3 {
        0..capacity.unwrap_or(1 << 32)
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
    pub segments: Vec<Range<u64>>,
    data: Vec<Arc<[u8]>>,
}

impl Firmware {
    fn bin(name: String, data: Vec<u8>, address: u64, stm: bool) -> Self {
        Self {
            name,
            bytes: data.len() as u64,
            address: hex(address, stm),
            selected: true,
            segments: Vec::new(),
            data: vec![data.into()],
        }
    }

    fn intel_hex(name: String, text: &str) -> Result<Self, String> {
        let blocks = parse_hex(text).map_err(|e| format!("{name} · {e}"))?;
        let bytes = blocks.iter().map(|(_, data)| data.len() as u64).sum();
        let address = hex(blocks[0].0, true);
        let (segments, data) = blocks
            .into_iter()
            .map(|(start, bytes)| (start..start + bytes.len() as u64, Arc::<[u8]>::from(bytes)))
            .unzip();
        Ok(Self {
            name,
            bytes,
            address,
            selected: true,
            segments,
            data,
        })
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
                    let data = fs::read(&path).map_err(|e| format!("{name} · {e}"))?;
                    Self::bin(
                        name,
                        data,
                        end.next_multiple_of(if stm { 1024 } else { 4096 }),
                        stm,
                    )
                }
                "hex" if stm => {
                    let text = fs::read_to_string(&path).map_err(|e| format!("{name} · {e}"))?;
                    Self::intel_hex(name, &text)?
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
    pub fn check<'a>(
        model: usize,
        capacity: Option<u64>,
        files: impl Iterator<Item = &'a Firmware>,
    ) -> Self {
        let mut result = Self::default();
        let flash = memory(model, capacity);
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

    pub fn segments<'a>(&self, files: impl Iterator<Item = &'a Firmware>) -> Vec<Segment> {
        // Each file's blocks and the validated layout are both in address order.
        let mut blocks: Vec<_> = files.map(|f| f.data.iter()).collect();
        self.parts
            .iter()
            .map(|(row, range)| Segment {
                row: *row,
                address: range.start as u32,
                data: blocks[*row].next().unwrap().clone(),
            })
            .collect()
    }

    pub fn error(&self) -> Option<&str> {
        self.issues.iter().find_map(Option::as_deref)
    }
}

// Intel HEX type 02 wraps offsets at 64 KiB. Type 04 uses linear addresses.
fn parse_hex(text: &str) -> Result<Vec<(u64, Vec<u8>)>, String> {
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
            let mut data: Vec<_> = (4..4 + length as usize).map(byte).collect();
            if first < length {
                spans.push((base, data.split_off(first as usize)));
            }
            spans.push((address, data));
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
    spans.sort_unstable_by_key(|(address, _)| *address);
    let mut blocks = Vec::<(u64, Vec<u8>)>::new();
    for (start, data) in spans {
        if let Some((address, bytes)) = blocks.last_mut() {
            let end = *address + bytes.len() as u64;
            if start < end {
                return Err(format!("HEX 地址重叠 · {}", hex(start, true)));
            }
            if start == end {
                bytes.extend(data);
                continue;
            }
        }
        blocks.push((start, data));
    }
    Ok(blocks)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SPARSE: &str = ":020000040800F2\n:0410000005060708D2\n:0400000001020304F2\n:00000001FF";
    #[test]
    fn intel_segment_wrap_linear_carry_and_entry_records() {
        let wrap = ":020000021000EC\n:02FFFF000102FD\n:0400000300000000F9\n:00000001FF";
        assert_eq!(
            parse_hex(wrap).unwrap(),
            [(0x10000, vec![2]), (0x1FFFF, vec![1])]
        );
        let linear = ":020000040800F2\n:02FFFF000102FD\n:0400000508000001EE\n:00000001FF";
        assert_eq!(parse_hex(linear).unwrap(), [(0x0800FFFF, vec![1, 2])]);
        let top = ":02000004FFFFFC\n:01FFFF000100\n:00000001FF";
        assert_eq!(
            Firmware::intel_hex("top.hex".into(), top).unwrap().end(),
            Some(1u64 << 32)
        );
        assert!(parse_hex(&top.replace(":01FFFF000100", ":02FFFF000102FD")).is_err());
    }

    #[test]
    fn adjacent_records_merge_in_address_order() {
        let reversed = ":020002000304F5\n:020000000102FB\n:00000001FF";
        assert_eq!(parse_hex(reversed).unwrap(), [(0, vec![1, 2, 3, 4])]);
    }
    #[test]
    fn bin_and_sparse_hex_file_import_aligns_after_highest_address() {
        let dir = std::env::temp_dir().join(format!("baud-flash-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let binary = dir.join("config.bin");
        let intel = dir.join("app.HEX");
        fs::write(&binary, [1, 2, 3]).unwrap();
        fs::write(&intel, SPARSE).unwrap();
        let mut files =
            Firmware::load(vec![intel.clone(), binary.clone()], true, STM_BASE).unwrap();
        assert_eq!(files[0].bytes, 8);
        assert_eq!(files[1].address, "0x08001400");
        assert!(Firmware::load(vec![intel.clone()], false, 0).is_err());
        fs::remove_file(binary).unwrap();
        fs::remove_file(intel).unwrap();
        fs::remove_dir(dir).unwrap();

        files[1].address = "0x08000400".into();
        let layout = Layout::check(3, None, files.iter());
        assert_eq!(layout.bytes, 11);
        let segments = layout.segments(files.iter());
        assert_eq!(
            segments
                .iter()
                .map(|s| (s.row, s.address, &*s.data))
                .collect::<Vec<_>>(),
            [
                (0, 0x08000000, &[1, 2, 3, 4][..]),
                (1, 0x08000400, &[1, 2, 3][..]),
                (0, 0x08001000, &[5, 6, 7, 8][..]),
            ]
        );
        assert!(Arc::ptr_eq(&segments[1].data, &files[1].data[0]));
        files[0].selected = false;
        let selected = Layout::check(3, None, files.iter()).segments(files.iter());
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].row, 1);
    }
    #[test]
    fn validates_checksum_structure_and_sparse_addresses() {
        assert_eq!(
            Firmware::intel_hex("app.hex".into(), SPARSE)
                .unwrap()
                .segments,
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
            parse_hex(&SPARSE.replace(":0410000005060708D2", ":0400000001020304F2"))
                .unwrap_err()
                .contains("重叠")
        );
    }
    #[test]
    fn bounds_and_gaps_follow_model_and_selection() {
        let mut files = [
            Firmware::bin("data.bin".into(), vec![0; 1024], STM_BASE + 1024, true),
            Firmware::intel_hex("app.hex".into(), SPARSE).unwrap(),
        ];
        assert!(Layout::check(3, None, files.iter()).error().is_none());
        files[0].address = "0x08001000".into();
        assert_eq!(
            Layout::check(3, None, files.iter()).error(),
            Some("固件地址重叠")
        );
        files[0].address = "0x0800FC00".into();
        assert!(Layout::check(3, None, files.iter()).error().is_none());
        files[0].address = "0x0800FC01".into();
        assert!(
            Layout::check(3, Some(16 << 20), files.iter())
                .error()
                .is_some()
        );
        assert!(Layout::check(4, None, files.iter()).error().is_none());
        files[0].selected = false;
        assert!(Layout::check(3, None, files.iter()).error().is_none());
    }

    #[test]
    fn esp_uses_detected_capacity_or_full_address_space() {
        let capacity = Some(16 << 20);
        let mut files = [Firmware::bin(
            "app.bin".into(),
            vec![0, 1],
            0x00FF_FFFE,
            false,
        )];
        assert!(Layout::check(0, capacity, files.iter()).error().is_none());
        files[0].address = "0x00FFFFFF".into();
        assert!(Layout::check(0, capacity, files.iter()).error().is_some());
        files[0].address = "0xFFFFFFFE".into();
        assert!(Layout::check(0, None, files.iter()).error().is_none());
        files[0].address = "0xFFFFFFFF".into();
        assert!(Layout::check(0, None, files.iter()).error().is_some());
    }
}
