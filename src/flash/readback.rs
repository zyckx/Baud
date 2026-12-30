use super::{
    firmware::{hex, size},
    program::{Job, Reporter, Stage},
};
use md5::Md5;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    ops::Range,
    path::{Path, PathBuf},
};

const BLOCK: usize = 256 * 1024;

#[derive(Clone)]
pub(super) enum Request {
    Read {
        address: u32,
        length: u32,
        path: PathBuf,
    },
    Backup(PathBuf),
    Verify,
}

impl Request {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Read { .. } => "读取",
            Self::Backup(_) => "备份",
            Self::Verify => "校验",
        }
    }
}

// A reader cannot issue any erase or download operation.
pub(super) trait Reader {
    fn read(&mut self, address: u32, length: u32) -> Result<Vec<u8>, String>;
    fn digest(&mut self, _address: u32, _length: u32) -> Result<Option<[u8; 16]>, String> {
        Ok(None)
    }
}

fn check(memory: &Range<u64>, start: u32, len: u64) -> Result<(), String> {
    if len == 0 {
        return Err("读取长度必须大于 0".into());
    }
    if u64::from(start) < memory.start || u64::from(start) + len > memory.end {
        return Err(format!(
            "超出 Flash 范围 0x{:08X} – 0x{:08X}",
            memory.start,
            memory.end - 1
        ));
    }
    Ok(())
}

fn compare(address: u32, bytes: &[u8], expected: &[u8]) -> Result<(), String> {
    if let Some(i) = bytes.iter().zip(expected).position(|(a, b)| a != b) {
        return Err(format!(
            "校验不一致 · 首个差异地址 0x{:08X}",
            u64::from(address) + i as u64
        ));
    }
    Ok(())
}

fn blocks(
    reader: &mut impl Reader,
    report: &Reporter,
    start: u32,
    len: u32,
    mut consume: impl FnMut(usize, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    for offset in (0..len as usize).step_by(BLOCK) {
        report.check()?;
        let address = start + offset as u32;
        let count = BLOCK.min(len as usize - offset);
        let bytes = reader.read(address, count as u32)?;
        if bytes.len() != count {
            return Err(format!("读取不完整 · 地址 0x{address:08X}"));
        }
        report.check()?;
        consume(offset, &bytes)?;
    }
    Ok(())
}

pub(super) fn transfer(
    job: &Job,
    request: &Request,
    report: &Reporter,
    memory: Range<u64>,
    reader: &mut impl Reader,
) -> Result<(), String> {
    report.check()?;
    let (start, length, path) = match request {
        Request::Read {
            address,
            length,
            path,
        } => (*address, *length, path),
        Request::Backup(path) => (
            memory.start as u32,
            (memory.end - memory.start) as u32,
            path,
        ),
        Request::Verify => {
            if job.segments.is_empty() {
                return Err("请选择校验固件".into());
            }
            for s in &job.segments {
                check(&memory, s.address, s.data.len() as u64)?;
            }
            report.stage(Stage::Verifying);
            let mut done = 0;
            for part in &job.segments {
                blocks(
                    reader,
                    report,
                    part.address,
                    part.data.len() as u32,
                    |offset, data| {
                        compare(
                            part.address + offset as u32,
                            data,
                            &part.data[offset..offset + data.len()],
                        )?;
                        done += data.len() as u64;
                        report.progress(done);
                        Ok(())
                    },
                )?;
            }
            return report.check();
        }
    };
    check(&memory, start, length.into())?;
    report.total(length.into());
    report.stage(Stage::Reading);
    report.log(format!(
        "{} · {}",
        hex(start.into(), job.model >= 3),
        size(length.into())
    ));
    let error = |e: std::io::Error| format!("保存固件失败 · {e}");
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new("."))).map_err(error)?;
    let before = reader.digest(start, length)?;
    let passes = if before.is_some() { 1 } else { 2 };
    blocks(reader, report, start, length, |offset, data| {
        temp.write_all(data).map_err(error)?;
        report.progress((offset + data.len()) as u64 / passes);
        Ok(())
    })?;
    temp.as_file().sync_all().map_err(error)?;
    report.stage(Stage::Verifying);
    report.check()?;
    let image = fs::read(temp.path()).map_err(error)?;
    if image.len() != length as usize {
        return Err("备份文件长度不符".into());
    }
    if let Some(expected) = before {
        let actual: [u8; 16] = Md5::digest(&image).into();
        if actual != expected || reader.digest(start, length)? != Some(expected) {
            return Err("读取前后数据不一致，未保存文件".into());
        }
    } else {
        blocks(reader, report, start, length, |offset, bytes| {
            compare(
                start + offset as u32,
                bytes,
                &image[offset..offset + bytes.len()],
            )?;
            report.progress((length as u64 + (offset + bytes.len()) as u64) / 2);
            Ok(())
        })?;
    }
    let sha: String = Sha256::digest(&image)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    report.check()?;
    temp.persist(path).map_err(|e| error(e.error))?;
    report.log(format!(
        "已保存 {} · 校验通过",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    report.log(format!("SHA-256 {sha}"));
    report.progress(length.into());
    Ok(())
}

pub(super) fn range(address: &str, length: &str, memory: Range<u64>) -> Result<(u32, u32), String> {
    fn number(s: &str) -> Option<u32> {
        let s = s.trim();
        if let Some(digits) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
            u32::from_str_radix(digits, 16).ok()
        } else {
            s.parse().ok()
        }
    }
    let start = number(address).ok_or("起始地址格式错误")?;
    let len = number(length).ok_or("请输入字节数或十六进制长度")?;
    check(&memory, start, len.into())?;
    Ok((start, len))
}

#[cfg(test)]
mod tests {
    use super::super::program::{Event, Segment, channel};
    use super::*;

    #[derive(Default)]
    struct Flash {
        reads: Vec<(u32, u32)>,
        bad_read: Option<usize>,
        digest: Option<[u8; 16]>,
    }

    impl Reader for Flash {
        fn read(&mut self, address: u32, length: u32) -> Result<Vec<u8>, String> {
            self.reads.push((address, length));
            let mut bytes: Vec<_> = (address..address + length).map(|i| i as u8).collect();
            if self.bad_read == Some(self.reads.len()) {
                bytes[0] ^= 1;
            }
            Ok(bytes)
        }
        fn digest(&mut self, _: u32, _: u32) -> Result<Option<[u8; 16]>, String> {
            Ok(self.digest)
        }
    }
    fn job() -> Job {
        Job {
            model: 0,
            port: String::new(),
            baud: 115200,
            probe: String::new(),
            frequency: 0,
            erase_all: false,
            verify: true,
            reset: false,
            segments: vec![],
        }
    }

    #[test]
    fn checked_range_accepts_hex_and_decimal_and_rejects_overflows() {
        assert_eq!(
            range("0X08000001", "4096", 0x8000000..0x8010000),
            Ok((0x8000001, 4096))
        );
        assert_eq!(range(" 64 ", "0x10", 0..80), Ok((64, 16)));
        for (start, length) in [
            ("0", "0"),
            ("0xffffffff", "2"),
            ("0x80", "2"),
            ("x", "4"),
            ("1", "-1"),
        ] {
            assert!(range(start, length, 0..128).is_err());
        }
    }

    #[test]
    fn whole_backup_uses_detected_size_and_verifies_before_replace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("original.bin");
        let len = BLOCK + 17;
        let expected: Vec<_> = (0..len).map(|i| i as u8).collect();
        let mut flash = Flash {
            digest: Some(Md5::digest(&expected).into()),
            ..Default::default()
        };
        let (report, rx) = channel();
        transfer(
            &job(),
            &Request::Backup(path.clone()),
            &report,
            0..len as u64,
            &mut flash,
        )
        .unwrap();
        assert_eq!(flash.reads, [(0, BLOCK as u32), (BLOCK as u32, 17)]);
        assert_eq!(fs::read(&path).unwrap(), expected);
        assert!(std::iter::from_fn(|| rx.try_recv().ok()).any(
            |event| matches!(event,Event::Log(s) if s.starts_with("SHA-256 ") && s.len()==72)
        ));
        flash.digest = Some([0; 16]);
        assert!(
            transfer(
                &job(),
                &Request::Backup(path.clone()),
                &report,
                0..4,
                &mut flash
            )
            .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), expected);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn unaligned_read_rechecks_bytes_and_cleans_up_on_mismatch_or_stop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("part.bin");
        let req = Request::Read {
            address: 7,
            length: 3,
            path: path.clone(),
        };
        let (report, rx) = channel();
        let mut flash = Flash {
            bad_read: Some(2),
            ..Default::default()
        };
        let err = transfer(&job(), &req, &report, 0..10, &mut flash).unwrap_err();
        assert!(err.contains("0x00000007"));
        assert_eq!(flash.reads, [(7, 3), (7, 3)]);
        assert!(!path.exists());
        transfer(&job(), &req, &report, 0..10, &mut flash).unwrap();
        assert_eq!(fs::read(&path).unwrap(), [7, 8, 9]);
        drop(rx);
        assert!(transfer(&job(), &req, &report, 0..10, &mut flash).is_err());
        assert_eq!(flash.reads.len(), 4);
    }

    #[test]
    fn verify_compares_selected_addresses_without_reading_gaps() {
        let (report, _rx) = channel();
        let mut job = job();
        job.segments = vec![
            Segment {
                row: 2,
                address: 0x1001,
                data: [1, 2].into(),
            },
            Segment {
                row: 0,
                address: 0x2001,
                data: [1, 2, 3].into(),
            },
        ];
        let mut flash = Flash::default();
        transfer(&job, &Request::Verify, &report, 0..0x3000, &mut flash).unwrap();
        assert_eq!(flash.reads, [(0x1001, 2), (0x2001, 3)]);
        job.segments[1].data = [1, 2, 0].into();
        assert!(
            transfer(&job, &Request::Verify, &report, 0..0x3000, &mut flash)
                .unwrap_err()
                .contains("0x00002003")
        );
        flash.reads.clear();
        assert!(transfer(&job, &Request::Verify, &report, 0..0x2003, &mut flash).is_err());
        assert!(flash.reads.is_empty());
    }
}
