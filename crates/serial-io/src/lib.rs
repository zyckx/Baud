//! Serial workers and their asynchronous command/event boundary.
use async_channel::{Receiver, Sender};
use serial_core::Direction;

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(not(target_family = "wasm"))]
pub use native::{Port, ports};
#[cfg(target_family = "wasm")]
mod browser;
#[cfg(target_family = "wasm")]
pub use browser::{Port, request_port};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Parity {
    #[default]
    None,
    Odd,
    Even,
}

impl Parity {
    pub const ALL: [Self; 3] = [Self::None, Self::Odd, Self::Even];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无",
            Self::Odd => "奇校验",
            Self::Even => "偶校验",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub baud: u32,
    pub bits: u8,
    pub stop: u8,
    pub parity: Parity,
    pub hardware_flow: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            baud: 115200,
            bits: 8,
            stop: 1,
            parity: Parity::None,
            hardware_flow: false,
        }
    }
}

impl Settings {
    pub fn summary(self) -> String {
        let parity = match self.parity {
            Parity::None => 'N',
            Parity::Odd => 'O',
            Parity::Even => 'E',
        };
        format!("{} · {}{parity}{}", self.baud, self.bits, self.stop)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    Dtr,
    Rts,
}

impl Pin {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dtr => "DTR",
            Self::Rts => "RTS",
        }
    }
}

enum Request {
    Write(Vec<u8>, Sender<()>),
    Signal(Pin, bool),
    ReadPins,
}

#[derive(Debug)]
pub enum Event {
    Open,
    Data(Direction, Vec<u8>),
    Signal(Pin, Result<(), String>),
    Pins(Option<[bool; 4]>),
    Closed(Result<(), String>),
}

pub struct Connection {
    pub writer: Writer,
    pub events: Receiver<Event>,
}

#[derive(Clone)]
pub struct Writer {
    requests: Sender<Request>,
    #[cfg(target_family = "wasm")]
    stop: Option<futures::future::AbortHandle>,
}

impl Writer {
    pub fn try_write(&self, data: Vec<u8>) -> Result<Receiver<()>, &'static str> {
        let (done, ack) = async_channel::bounded(1);
        self.requests
            .try_send(Request::Write(data, done))
            .map_err(|_| "串口忙，请稍后重试")?;
        Ok(ack)
    }

    /// Wait for the transport to finish writing, not just for space in the queue.
    pub async fn write(&self, data: Vec<u8>) -> bool {
        let (done, ack) = async_channel::bounded(1);
        self.requests.send(Request::Write(data, done)).await.is_ok() && ack.recv().await.is_ok()
    }

    pub fn signal(&self, pin: Pin, level: bool) -> Result<(), &'static str> {
        self.requests
            .try_send(Request::Signal(pin, level))
            .map_err(|_| "串口忙，请稍后重试")
    }

    pub fn poll_pins(&self) {
        let _ = self.requests.try_send(Request::ReadPins);
    }

    pub fn close(&self) {
        self.requests.close();
        #[cfg(target_family = "wasm")]
        if let Some(stop) = &self.stop {
            stop.abort();
        }
    }
}

fn channels() -> (Connection, Receiver<Request>, Sender<Event>) {
    let (writes, commands) = async_channel::bounded(2);
    let (events, receiver) = async_channel::bounded(128);
    (
        Connection {
            writer: Writer {
                requests: writes,
                #[cfg(target_family = "wasm")]
                stop: None,
            },
            events: receiver,
        },
        commands,
        events,
    )
}

pub fn connect(port: Port, config: Settings) -> Connection {
    let (link, commands, events) = channels();
    #[cfg(not(target_family = "wasm"))]
    native::start(port.name, config, commands, events);
    #[cfg(target_family = "wasm")]
    let link = {
        let mut link = link;
        link.writer.stop = Some(browser::start(port, config, commands, events));
        link
    };
    link
}

pub fn loopback() -> (Connection, impl Future<Output = ()>) {
    let (link, commands, events) = channels();
    (link, async move {
        let _ = events.send(Event::Open).await;
        while let Ok(command) = commands.recv().await {
            if commands.is_closed() {
                break;
            }
            if let Request::Write(data, done) = command
                && !done.is_closed()
            {
                if events
                    .send(Event::Data(Direction::Tx, data.clone()))
                    .await
                    .is_err()
                    || events.send(Event::Data(Direction::Rx, data)).await.is_err()
                {
                    return;
                }
                let _ = done.try_send(());
            }
        }
        let _ = events.send(Event::Closed(Ok(()))).await;
    })
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn loopback_only_echoes_user_data() {
    use std::task::{Context, Waker};

    let (link, worker) = loopback();
    let mut worker = std::pin::pin!(worker);
    let mut cx = Context::from_waker(Waker::noop());
    assert!(worker.as_mut().poll(&mut cx).is_pending());
    assert!(matches!(link.events.try_recv(), Ok(Event::Open)));
    assert!(link.events.is_empty());
    let ack = link.writer.try_write(vec![0, 0xff]).unwrap();
    assert!(worker.as_mut().poll(&mut cx).is_pending());
    ack.try_recv().unwrap();
    for expected in [Direction::Tx, Direction::Rx] {
        assert!(
            matches!(link.events.try_recv(), Ok(Event::Data(dir, data)) if dir == expected && data == [0, 0xff])
        );
    }
    assert!(link.events.is_empty());
}
