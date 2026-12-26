//! `ATmega328P` engine, in Rust, exact to the cycle.
//!
//! The whole instruction set but SLEEP, BREAK and SPM, the RAM, and the three
//! ports as digital pins. No timers, interrupts, ADC or serial yet: a program
//! that touches them stops the run with [`EngineError::Unsupported`], which
//! says which register it was.
//!
//! [`EngineError::Unsupported`]: protobench_contracts::EngineError::Unsupported

mod cpu;
mod engine;
mod op;
mod pads;

pub use engine::{Atmega328p, FlashError, HexError, parse_hex};
pub use pads::{PINS, Pads, Port, pb, pc, pd};
