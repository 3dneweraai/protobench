//! The bench: engines, the nets between them, and the power on each pin.

mod bench;
mod net;

pub use bench::{Bench, BenchError, EngineId, NetId, PinEnergy};
pub use net::{Solved, solve};
