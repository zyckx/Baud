use std::{borrow::Cow, error::Error, io::Read, time::Duration};

use espflash::{
    connection::{Connection, ResetAfterOperation, ResetBeforeOperation},
    flasher::{FlashSize, Flasher},
    target::{Chip, ProgressCallbacks},
};
use serialport::{SerialPortType, UsbPortInfo};

use super::{
    firmware::size,
    program::{Job, Reporter, Segment, Stage},
};

const CHIPS: [Chip; 3] = [Chip::Esp32s3, Chip::Esp32c6, Chip::Esp32p4];
const SECTOR: usize = 4096;
const ROM_BAUD: u32 = 115_200;

fn failure(action: &str, error: espflash::Error) -> String {
    let mut message = format!("{action} · {error}");
    let mut cause = error.source();
    while let Some(detail) = cause {
        message.push_str(" · ");
        message.push_str(&detail.to_string());
        cause = detail.source();
    }
    message
}

fn connect(port: &str, baud: u32, expected: Option<Chip>, verify: bool) -> Result<Flasher, String> {
    let info = serialport::available_ports()
        .map_err(|e| format!("无法枚举串口 · {e}"))?
        .into_iter()
        .find(|p| p.port_name == port)
        .ok_or_else(|| format!("找不到串口 {port}"))?;
    let usb = match info.port_type {
        SerialPortType::UsbPort(info) => info,
        _ => UsbPortInfo {
            vid: 0,
            pid: 0,
            serial_number: None,
            manufacturer: None,
            product: None,
        },
    };
    let serial = serialport::new(port, ROM_BAUD)
        .timeout(Duration::from_secs(3))
        .open_native()
        .map_err(|e| format!("无法打开 {port} · {e}"))?;
    let connection = Connection::new(
        serial,
        usb,
        ResetAfterOperation::NoResetNoStub,
        ResetBeforeOperation::DefaultReset,
        baud,
    );
    // Detection runs in ROM. Reading and writing flash use the RAM stub.
    Flasher::try_connect(
        connection,
        expected.is_some(),
        verify,
        false,
        expected,
        Some(baud),
    )
    .map_err(|err| {
        let (error, mut connection) = *err;
        let _ = connection.reset();
        failure("ESP32 连接失败", error)
    })
}

fn identify(flasher: &mut Flasher) -> Result<(usize, u64), String> {
    let chip = flasher.chip();
    if flasher.secure_download_mode() {
        return Err("安全下载模式无法检测 Flash 容量".into());
    }
    // espflash falls back to 4 MiB on unknown chips. Check the actual JEDEC
    // capacity byte left in SPI_W0 by flash_detect before permitting an erase.
    flasher
        .flash_detect()
        .map_err(|e| failure("读取 Flash ID 失败", e))?;
    let id = flasher
        .connection()
        .read_reg(chip.spi_registers().w0())
        .map_err(|e| failure("读取 Flash 容量失败", e))?;
    decode_info(chip, id)
}

fn decode_info(chip: Chip, id: u32) -> Result<(usize, u64), String> {
    let model = CHIPS
        .iter()
        .position(|&c| c == chip)
        .ok_or_else(|| format!("不支持此芯片 · {chip}"))?;
    let capacity = FlashSize::from_detected((id >> 16) as u8)
        .map_err(|_| format!("未知 Flash 容量 · ID 0x{id:06X}"))?;
    Ok((model, u64::from(capacity.size())))
}

pub(super) fn detect(port: &str) -> Result<(usize, u64), String> {
    let mut flasher = connect(port, ROM_BAUD, None, false)?;
    let info = identify(&mut flasher);
    let reset = flasher.connection().reset();
    let info = info?;
    reset.map_err(|e| failure("芯片复位失败", e))?;
    Ok(info)
}

// Used only to prevent combining data from two boards after a disconnect.
// The identifier stays in memory and is never included in events or errors.
#[derive(PartialEq)]
struct Device {
    model: usize,
    capacity: u64,
    id: String,
}

impl Device {
    fn identify(flasher: &mut Flasher) -> Result<Self, String> {
        let (model, capacity) = identify(flasher)?;
        let id = flasher
            .chip()
            .mac_address(flasher.connection())
            .map_err(|_| "无法确认 ESP32 设备身份")?;
        Ok(Self {
            model,
            capacity,
            id,
        })
    }

    fn confirm(&self, other: &Self) -> Result<(), String> {
        if self != other {
            return Err("重连后的设备与原设备不一致，已停止读取".into());
        }
        Ok(())
    }
}

struct FlashReader<'a> {
    link: &'a mut Option<Flasher>,
    port: &'a str,
    report: &'a Reporter,
    device: Device,
    retries: std::array::IntoIter<u32, 2>,
}

fn retry_speeds(baud: u32) -> [u32; 2] {
    [(baud / 2).max(ROM_BAUD), (baud / 4).max(ROM_BAUD)]
}

impl FlashReader<'_> {
    fn request<T>(
        &mut self,
        mut operation: impl FnMut(&mut Flasher) -> Result<T, espflash::Error>,
    ) -> Result<T, String> {
        loop {
            self.report.check()?;
            if let Some(flasher) = self.link.as_mut()
                && let Ok(value) = operation(flasher)
            {
                return Ok(value);
            }
            self.report.check()?;
            let baud = self
                .retries
                .next()
                .ok_or("ESP32 读取失败，重试次数已用尽")?;
            // Drop the previous native handle before reopening the same port.
            *self.link = None;
            self.report
                .log(format!("读取中断，正在以 {baud} baud 重新连接"));
            std::thread::sleep(Duration::from_millis(200));
            self.report.check()?;
            if let Ok(mut flasher) = connect(self.port, baud, Some(CHIPS[self.device.model]), false)
            {
                let observed = Device::identify(&mut flasher);
                *self.link = Some(flasher);
                self.device.confirm(&observed?)?;
            }
        }
    }
}

fn read_window(address: u32, length: u32) -> (u32, u32, std::ops::Range<usize>) {
    let offset = address % SECTOR as u32;
    let end = offset + length;
    (
        address - offset,
        end.next_multiple_of(SECTOR as u32),
        offset as usize..end as usize,
    )
}

impl super::readback::Reader for FlashReader<'_> {
    fn read(&mut self, address: u32, length: u32) -> Result<Vec<u8>, String> {
        // The stub receives full 4 KiB packets. Only the requested bytes are
        // returned, even for an unaligned range ending at the last flash byte.
        let (base, count, range) = read_window(address, length);
        let path = tempfile::NamedTempFile::new()
            .map_err(|e| e.to_string())?
            .into_temp_path();
        self.request(|f| f.read_flash(base, count, SECTOR as u32, 1, path.to_path_buf()))?;
        let data = std::fs::read(&path).map_err(|e| e.to_string())?;
        if data.len() != count as usize {
            return Err("Flash 回读长度不符".into());
        }
        if range.len() == data.len() {
            Ok(data)
        } else {
            Ok(data[range].to_vec())
        }
    }

    fn digest(&mut self, address: u32, length: u32) -> Result<Option<[u8; 16]>, String> {
        // Never round an MD5 range. Use the caller's byte comparison for tails.
        if !(address | length).is_multiple_of(4) {
            return Ok(None);
        }
        self.request(|f| f.checksum_md5(address, length))
            .map(|hash| Some(hash.to_be_bytes()))
    }
}

pub(super) fn inspect(
    job: &Job,
    request: &super::readback::Request,
    report: &Reporter,
) -> Result<(), String> {
    report.check()?;
    report.stage(Stage::Connecting);
    let mut flasher = connect(&job.port, job.baud, Some(CHIPS[job.model]), false)?;
    let device = Device::identify(&mut flasher);
    let mut link = Some(flasher);
    let result = device.and_then(|device| {
        let capacity = device.capacity;
        report.detected(device.model, capacity);
        let mut reader = FlashReader {
            link: &mut link,
            port: &job.port,
            report,
            device,
            retries: retry_speeds(job.baud).into_iter(),
        };
        super::readback::transfer(job, request, report, 0..capacity, &mut reader)
    });
    if job.reset
        && let Some(mut flasher) = link
    {
        report.stage(Stage::Resetting);
        let reset = flasher
            .connection()
            .reset()
            .map_err(|e| failure("芯片复位失败", e));
        return result.and(reset);
    }
    result
}

// A complete run of sectors, or all fragments touching one partial sector.
// Fragment offsets are relative to the sector, not the source file.
struct Block<'a> {
    address: u32,
    row: usize,
    parts: Vec<(usize, &'a [u8])>,
}

impl<'a> Block<'a> {
    fn bytes(&self) -> u64 {
        self.parts.iter().map(|(_, part)| part.len() as u64).sum()
    }

    fn image(
        &self,
        read: impl FnOnce(u32) -> Result<Vec<u8>, String>,
    ) -> Result<Cow<'a, [u8]>, String> {
        if let [(0, data)] = self.parts.as_slice()
            && data.len().is_multiple_of(SECTOR)
        {
            return Ok(Cow::Borrowed(data));
        }
        let mut sector = read(self.address)?;
        for &(offset, data) in &self.parts {
            sector[offset..offset + data.len()].copy_from_slice(data);
        }
        Ok(Cow::Owned(sector))
    }
}

fn plan(segments: &[Segment], capacity: u64, limit: usize) -> Result<Vec<Block<'_>>, String> {
    let mut blocks: Vec<Block<'_>> = Vec::new();
    let mut end = 0;
    for segment in segments {
        let mut address = segment.address;
        let mut data = &*segment.data;
        if u64::from(address) < end {
            return Err("固件地址重叠".into());
        }
        end = u64::from(address) + data.len() as u64;
        if end > capacity {
            return Err(format!(
                "固件结束地址 0x{end:X} 超出实际 Flash 容量 {}",
                size(capacity)
            ));
        }
        while !data.is_empty() {
            let offset = address as usize % SECTOR;
            let base = address - offset as u32;
            let count = if offset == 0 && data.len() >= SECTOR {
                (data.len() / SECTOR * SECTOR).min(limit)
            } else {
                (SECTOR - offset).min(data.len())
            };
            let (part, rest) = data.split_at(count);
            if let Some(block) = blocks.last_mut()
                && block.address == base
            {
                block.parts.push((offset, part));
            } else {
                blocks.push(Block {
                    address: base,
                    row: segment.row,
                    parts: vec![(offset, part)],
                });
            }
            data = rest;
            address += count as u32;
        }
    }
    if blocks.is_empty() {
        return Err("没有可写入的固件".into());
    }
    Ok(blocks)
}

fn read_sector(flasher: &mut Flasher, address: u32) -> Result<Vec<u8>, String> {
    // espflash verifies the returned MD5 before writing the sector to this file.
    let path = tempfile::NamedTempFile::new()
        .map_err(|e| e.to_string())?
        .into_temp_path();
    flasher
        .read_flash(address, SECTOR as u32, SECTOR as u32, 1, path.to_path_buf())
        .map_err(|e| failure(&format!("读取扇区 0x{address:X} 失败"), e))?;
    let mut data = vec![0; SECTOR];
    std::fs::File::open(&path)
        .and_then(|mut file| file.read_exact(&mut data))
        .map_err(|e| e.to_string())?;
    Ok(data)
}

struct Progress<'a>(&'a Reporter);

impl ProgressCallbacks for Progress<'_> {
    // espflash reports compressed packets. Count acknowledged firmware bytes
    // in the caller after each bounded write, excluding preserved bytes.
    fn init(&mut self, _: u32, _: usize) {}
    fn update(&mut self, _: usize) {}
    fn verifying(&mut self) {
        self.0.stage(Stage::Verifying);
    }
    fn finish(&mut self, _: bool) {}
}

pub(super) fn flash(job: &Job, report: &Reporter) -> Result<(), String> {
    report.check()?;
    report.stage(Stage::Connecting);
    let chip = CHIPS[job.model];
    let mut flasher = connect(&job.port, job.baud, Some(chip), job.verify)?;
    let (model, capacity) = identify(&mut flasher)?;
    report.detected(model, capacity);
    let blocks = plan(&job.segments, capacity, chip.stub_flash_write_size())?;
    if job.erase_all {
        report.check()?;
        report.stage(Stage::Erasing);
        flasher
            .erase_flash()
            .map_err(|e| failure("整片擦除失败", e))?;
    }
    let mut written = 0;
    for block in blocks {
        report.check()?;
        report.stage(Stage::Writing(block.row));
        let data = block.image(|address| {
            if job.erase_all {
                Ok(vec![0xff; SECTOR])
            } else {
                read_sector(&mut flasher, address)
            }
        })?;
        report.check()?;
        flasher
            .write_bin_to_flash(block.address, &data, &mut Progress(report))
            .map_err(|e| failure(&format!("烧录 0x{:X} 失败", block.address), e))?;
        written += block.bytes();
        report.progress(written);
    }
    report.check()?;
    if job.reset {
        report.stage(Stage::Resetting);
        flasher
            .connection()
            .reset()
            .map_err(|e| failure("芯片复位失败", e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Device {
        Device {
            model: 0,
            capacity: 16 << 20,
            id: "first-board".into(),
        }
    }

    #[test]
    fn reconnect_preserves_device_and_limits_speed_fallback() {
        assert_eq!(retry_speeds(921_600), [460_800, 230_400]);
        assert_eq!(retry_speeds(115_200), [115_200, 115_200]);
        let first = board();
        assert!(first.confirm(&board()).is_ok());
        for other in [
            Device {
                model: 1,
                ..board()
            },
            Device {
                capacity: 8 << 20,
                ..board()
            },
            Device {
                id: "replacement".into(),
                ..board()
            },
        ] {
            let error = first.confirm(&other).unwrap_err();
            assert!(!error.contains(&first.id) && !error.contains(&other.id));
        }
    }

    #[test]
    fn readback_crops_partial_packets_without_crossing_the_flash_end() {
        let capacity = 16 << 20;
        for (address, length) in [
            (0, 256 * 1024),
            (4095, 3),
            (4097, 256 * 1024),
            (capacity - 7, 7),
            (capacity - 4097, 4097),
        ] {
            let (base, count, range) = read_window(address, length);
            assert!(base.is_multiple_of(4096) && count.is_multiple_of(4096));
            assert!(base + count <= capacity);
            assert_eq!(base + range.start as u32, address);
            assert_eq!(range.len() as u32, length);
            assert!(range.end <= count as usize);
        }
    }

    #[test]
    fn unaligned_digest_falls_back_to_exact_byte_comparison() {
        use super::super::readback::Reader;
        let (report, rx) = super::super::program::channel();
        drop(rx);
        let mut reader = FlashReader {
            link: &mut None,
            port: "",
            report: &report,
            device: board(),
            retries: retry_speeds(ROM_BAUD).into_iter(),
        };
        assert_eq!(reader.digest(1, 4096), Ok(None));
        assert_eq!(reader.digest(0, 7), Ok(None));
        assert!(reader.digest(0, 4096).is_err());
    }

    fn segment(row: usize, address: u32, data: &[u8]) -> Segment {
        Segment {
            row,
            address,
            data: data.into(),
        }
    }

    #[test]
    fn detection_requires_a_supported_model_and_known_jedec_capacity() {
        assert_eq!(decode_info(Chip::Esp32s3, 0x1840ef), Ok((0, 16 << 20)));
        assert_eq!(decode_info(Chip::Esp32c6, 0x1640ef), Ok((1, 4 << 20)));
        assert_eq!(decode_info(Chip::Esp32p4, 0x1940ef), Ok((2, 32 << 20)));
        assert!(decode_info(Chip::Esp32c3, 0x1840ef).is_err());
        assert!(decode_info(Chip::Esp32s3, 0xffffff).is_err());
        assert!(decode_info(Chip::Esp32s3, 0).is_err());
    }

    #[test]
    fn shared_sector_is_written_once_and_keeps_unselected_bytes() {
        let segments = [segment(1, 0x1001, &[1, 2]), segment(0, 0x1005, &[3])];
        let blocks = plan(&segments, 8192, 16384).unwrap();
        assert_eq!(blocks.len(), 1);
        let block = &blocks[0];
        assert_eq!(block.bytes(), 3);
        let data = block
            .image(|address| {
                assert_eq!(address, 0x1000);
                Ok(vec![0xaa; SECTOR])
            })
            .unwrap();
        assert_eq!(&data[..7], &[0xaa, 1, 2, 0xaa, 0xaa, 3, 0xaa]);
        assert_eq!(data.len(), SECTOR);
        assert!(block.image(|_| Err("读取失败".into())).is_err());
    }

    #[test]
    fn unaligned_firmware_preserves_edges_and_splits_at_block_boundaries() {
        let bytes: Vec<_> = (0..(SECTOR * 5 + 2)).map(|n| n as u8).collect();
        let segments = [segment(2, 0xfff, &bytes)];
        let blocks = plan(&segments, 32768, 16384).unwrap();
        let starts: Vec<_> = blocks.iter().map(|b| b.address).collect();
        assert_eq!(starts, [0, 4096, 20480, 24576]);
        assert_eq!(
            blocks.iter().map(Block::bytes).sum::<u64>(),
            bytes.len() as u64
        );
        let mut result = Vec::new();
        for block in blocks {
            assert_eq!(block.row, 2);
            let image = block
                .image(|address| {
                    assert!(matches!(address, 0 | 24576));
                    Ok(vec![0xff; SECTOR])
                })
                .unwrap();
            assert_eq!(result.len(), block.address as usize);
            result.extend_from_slice(&image);
        }
        assert_eq!(&result[4095..4095 + bytes.len()], bytes);
        assert!(result[..4095].iter().all(|&b| b == 0xff));
        assert!(result[4095 + bytes.len()..].iter().all(|&b| b == 0xff));
    }

    #[test]
    fn reject_overlaps_empty_jobs_and_capacity_overruns_before_erase() {
        let segments = [segment(0, 0, &[1, 2]), segment(1, 1, &[3])];
        assert!(plan(&segments, 4096, 16384).is_err());
        assert!(plan(&[], 4096, 16384).is_err());
        assert!(plan(&[segment(0, u32::MAX, &[0])], 4096, 16384).is_err());
        assert!(plan(&[segment(0, 4095, &[0])], 4096, 16384).is_ok());
        assert!(plan(&[segment(0, 4095, &[0, 1])], 4096, 16384).is_err());
    }
}
