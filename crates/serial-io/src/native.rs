use super::{Direction, Event, Parity, Pin, Receiver, Request, Sender, Settings};
use serialport::{DataBits, FlowControl, SerialPort, StopBits};
use std::{io::ErrorKind, thread, time::Duration};

#[derive(Clone)]
pub struct Port {
    pub name: String,
    pub label: String,
}

pub fn ports() -> Result<Vec<Port>, String> {
    let mut ports = serialport::available_ports()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| {
            let name = p.port_name;
            let label = match p.port_type {
                serialport::SerialPortType::UsbPort(info) => format!(
                    "{name} · {} {:04X}:{:04X}",
                    info.product.as_deref().unwrap_or("USB"),
                    info.vid,
                    info.pid
                ),
                serialport::SerialPortType::BluetoothPort => format!("{name} · Bluetooth"),
                _ => name.clone(),
            };
            Port { name, label }
        })
        .collect::<Vec<_>>();
    ports.sort_by_key(|p| {
        (
            p.name
                .strip_prefix("COM")
                .and_then(|n| n.parse::<u32>().ok()),
            p.name.clone(),
        )
    });
    Ok(ports)
}

pub(super) fn start(
    name: String,
    config: Settings,
    commands: Receiver<Request>,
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
    commands: &Receiver<Request>,
    events: &Sender<Event>,
) -> Result<(), String> {
    let send = |event| {
        events
            .send_blocking(event)
            .map_err(|_| "窗口已关闭".to_string())
    };
    send(Event::Open)?;
    let mut buffer = [0u8; 8192];
    while !commands.is_closed() {
        match commands.try_recv() {
            Ok(Request::Signal(pin, level)) => {
                let result = match pin {
                    Pin::Dtr => port.write_data_terminal_ready(level),
                    Pin::Rts => port.write_request_to_send(level),
                };
                send(Event::Signal(pin, level, result.map_err(|e| e.to_string())))?;
            }
            Ok(Request::ReadPins) => {
                let inputs = (|| -> serialport::Result<_> {
                    Ok([
                        port.read_clear_to_send()?,
                        port.read_data_set_ready()?,
                        port.read_carrier_detect()?,
                        port.read_ring_indicator()?,
                    ])
                })();
                send(Event::Pins(inputs.ok()))?;
            }
            Ok(Request::Write(data, ack)) => {
                let mut pending = data.as_slice();
                while !pending.is_empty() {
                    if commands.is_closed() {
                        return Ok(());
                    }
                    if ack.is_closed() {
                        break;
                    }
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
                let _ = ack.try_send(());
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
    Ok(())
}

impl Port {
    pub fn named(name: String) -> Self {
        Self {
            label: name.clone(),
            name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_port_reports_open_failure() {
        let link = crate::connect(
            Port::named("serial-gpui-missing-device".into()),
            Settings::default(),
        );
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
        let (done, ack) = async_channel::bounded(1);
        writes
            .send_blocking(Request::Write(frame.clone(), done))
            .unwrap();
        let mut buf = [0u8; 5];
        master.read_exact(&mut buf).unwrap();
        assert_eq!(buf.as_slice(), frame);
        ack.recv_blocking().unwrap();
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
