//! Serial frames and log projection. No window, clock, filesystem or serial driver required.

mod frame;
mod monitor;
mod plan;
mod series;
mod trace;

pub use frame::{Checksum, Command, Ending, Format, hex_bytes, parse_hex};
pub use monitor::Monitor;
pub use plan::SendPlan;
pub use series::{Point, Series};
pub use trace::{Direction, MAX_ROWS, Record, Trace};
