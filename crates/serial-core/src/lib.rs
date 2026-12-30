//! Serial frames and log projection. No window, clock, filesystem or serial driver required.

mod ansi;
mod frame;
mod monitor;
mod plan;
mod series;
mod trace;

pub use ansi::{AnsiColor, AnsiSpan, AnsiStyle};
pub use frame::{Checksum, Command, Ending, Format, hex_bytes, parse_hex};
pub use monitor::{ListDelta, Monitor};
pub use plan::SendPlan;
pub use series::{Point, Series};
pub use trace::{Direction, MAX_ROWS, Record, Trace};
