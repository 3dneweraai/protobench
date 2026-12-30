//! The bench: engines, the circuit between them, and the power in every part.

mod bench;
mod solver;
mod watch;

pub use bench::{Bench, BenchError, EngineId, NetId, PartId, PinEnergy, Usage};
pub use solver::Resistive;
pub use watch::{Tally, WatchId, Watched};
