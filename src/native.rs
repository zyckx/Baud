use super::{Direction, Event, Parity, Receiver, Sender, Settings};
use serialport::{DataBits, FlowControl, SerialPort, StopBits};
use std::{io::ErrorKind, thread, time::Duration};

pub fn clock() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%H:%M:%S%.3f")
        .to_string()
}

fn commands_file() -> Result<std::path::PathBuf, String> {
    std::env::home_dir()
        .map(|path| path.join(".serial-gpui/commands.json"))
        .ok_or_else(|| "未找到用户目录".to_string())
}

pub fn load_commands() -> Result<Option<String>, String> {
    match std::fs::read_to_string(commands_file()?) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn save_commands(text: &str) -> Result<(), String> {
    let path = commands_file()?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| std::fs::write(&temp, text))
        .and_then(|_| std::fs::rename(temp, path))
        .map_err(|e| e.to_string())
}

pub fn ports() -> Result<Vec<String>, String> {
    let mut ports = serialport::available_ports()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| p.port_name)
        .collect::<Vec<_>>();
    ports.sort();
    Ok(ports)
}

pub(super) fn start(
    name: String,
    config: Settings,
    commands: Receiver<Vec<u8>>,
    events: Sender<Event>,
) {
    thread::spawn(move || {
        let port = serialport::new(name, config.baud)
            .data_bits(if config.bits == 7 {
                DataBits::Seven
            } else {
                DataBits::Eight
            })
            .stop_bits(if config.stop == 2 {
                StopBits::Two
            } else {
                StopBits::One
            })
            .parity(match config.parity {
                Parity::None => serialport::Parity::None,
                Parity::Odd => serialport::Parity::Odd,
                Parity::Even => serialport::Parity::Even,
            })
            .flow_control(if config.hardware_flow {
                FlowControl::Hardware
            } else {
                FlowControl::None
            })
            .timeout(Duration::from_millis(15))
            .open();
        let result = match port {
            Ok(mut port) => pump(port.as_mut(), &commands, &events),
            Err(e) => Err(format!("打开失败 · {e}")),
        };
        let _ = events.send_blocking(Event::Closed(result));
    });
}

fn pump(
    port: &mut dyn SerialPort,
    commands: &Receiver<Vec<u8>>,
    events: &Sender<Event>,
) -> Result<(), String> {
    let send = |event| {
        events
            .send_blocking(event)
            .map_err(|_| "窗口已关闭".to_string())
    };
    send(Event::Open)?;
    let mut buffer = [0u8; 8192];
    loop {
        match commands.try_recv() {
            Ok(data) => {
                let mut pending = data.as_slice();
                while !pending.is_empty() {
                    match port.write(pending) {
                        Ok(0) => return Err("写入超时，检查流控后重连".into()),
                        Ok(n) => {
                            send(Event::Data(Direction::Tx, pending[..n].to_vec()))?;
                            pending = &pending[n..];
                        }
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(e) => return Err(format!("发送失败 · {e}")),
                    }
                }
            }
            Err(async_channel::TryRecvError::Closed) => return Ok(()),
            Err(async_channel::TryRecvError::Empty) => {}
        }
        match port.read(&mut buffer) {
            Ok(0) => return Err("串口已断开".into()),
            Ok(n) => send(Event::Data(Direction::Rx, buffer[..n].to_vec()))?,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock
                ) => {}
            Err(e) => return Err(format!("接收中断 · {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_is_local_with_milliseconds() {
        let stamp = clock();
        assert_eq!(stamp.len(), 12, "{stamp}");
        assert_eq!(&stamp[8..9], ".");
    }

    #[test]
    fn missing_port_reports_open_failure() {
        let link =
            crate::transport::connect("serial-gpui-missing-device".into(), Settings::default());
        assert!(matches!(
            link.events.recv_blocking(),
            Ok(Event::Closed(Err(_)))
        ));
        assert!(link.events.recv_blocking().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn unix_pseudoterminal_bidirectional() {
        use std::io::{Read, Write};
        let (mut master, mut slave) = serialport::TTYPort::pair().unwrap();
        master.set_timeout(Duration::from_secs(3)).unwrap();
        slave.set_timeout(Duration::from_millis(15)).unwrap();
        let (writes, commands) = async_channel::bounded(1);
        let (events, output) = async_channel::bounded(16);
        let worker = thread::spawn(move || pump(&mut slave, &commands, &events));
        assert!(matches!(output.recv_blocking().unwrap(), Event::Open));
        let frame = vec![0x00, 0xff, b'A', b'\r', b'\n'];
        writes.send_blocking(frame.clone()).unwrap();
        let mut buf = [0u8; 5];
        master.read_exact(&mut buf).unwrap();
        assert_eq!(buf.as_slice(), frame);
        assert!(
            matches!(output.recv_blocking().unwrap(), Event::Data(Direction::Tx, b) if b == frame)
        );
        master.write_all(&frame).unwrap();
        let mut received = Vec::new();
        while received.len() < frame.len() {
            let Event::Data(Direction::Rx, bytes) = output.recv_blocking().unwrap() else {
                panic!("unexpected event")
            };
            received.extend(bytes);
        }
        assert_eq!(received, frame);
        writes.close();
        worker.join().unwrap().unwrap();
    }
}
