//! `ATmega328P` engine, in Rust, exact to the cycle.
//!
//! Port B and the instructions a blink needs, so far: enough to prove the
//! contracts against a real processor. An instruction that is not here stops
//! the run with [`EngineError::Unsupported`]; it is never skipped.
//!
//! [`EngineError::Unsupported`]: protobench_contracts::EngineError::Unsupported

mod cpu;
mod engine;
mod pads;

pub use engine::{Atmega328p, FlashError};
pub use pads::{PORT_B_PINS, Pads, Port};
