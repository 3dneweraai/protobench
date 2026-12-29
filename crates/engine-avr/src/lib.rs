//! `ATmega328P` engine, in Rust, exact to the cycle.
//!
//! The whole instruction set but BREAK and SPM, the RAM, the three ports as
//! digital pins, the analog converter, the three timers with their PWM, the
//! interrupts of timers, pins and converter, and idle sleep.
//!
//! No serial, I²C or SPI yet, and of what is there a few corners are left
//! out: a timer clocked from a pin or from a watch crystal, the noise
//! canceler of the capture, a sleep deeper than idle, a converter that
//! starts by itself. A program that touches any of it stops the run with
//! [`EngineError::Unsupported`], which says what it was.
//!
//! [`EngineError::Unsupported`]: protobench_contracts::EngineError::Unsupported

mod cpu;
mod engine;
mod op;
mod pads;
mod timer;

pub use engine::{Atmega328p, FlashError, HexError, parse_hex};
pub use pads::{PINS, Pads, Port, pb, pc, pd};
