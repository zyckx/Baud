use crate::protocol::Direction;
use async_channel::{Receiver, Sender};

#[cfg(not(target_family = "wasm"))]
#[path = "native.rs"]
mod backend;
#[cfg(target_family = "wasm")]
#[path = "browser.rs"]
mod backend;
pub use backend::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy)]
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

#[derive(Debug)]
pub enum Event {
    Open,
    Data(Direction, Vec<u8>),
    Closed(Result<(), String>),
}

pub struct Connection {
    pub writes: Sender<Vec<u8>>,
    pub events: Receiver<Event>,
}

pub fn connect(name: String, config: Settings) -> Connection {
    let (writes, commands) = async_channel::bounded(1);
    let (events, receiver) = async_channel::bounded(128);
    backend::start(name, config, commands, events);
    Connection {
        writes,
        events: receiver,
    }
}
