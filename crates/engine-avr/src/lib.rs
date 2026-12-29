//! `ATmega328P` engine, in Rust, exact to the cycle.
//!
//! The whole instruction set but BREAK and SPM, the RAM, the three ports as
//! digital pins, the analog converter, the three timers with their PWM, the
//! serial port, the interrupts of timers, pins, converter and serial port, and
//! idle sleep.
//!
//! The serial port is the asynchronous one: frames of 5 to 9 bits, with or
//! without parity and with one or two stop bits, at any rate. What it sends
//! is a wave on `TXD`, each bit at its cycle, and what it receives is sampled
//! from `RXD` as the chip samples it. [`Atmega328p::serial`] tells how it is
//! set, for a monitor to follow.
//!
//! No I²C or SPI yet, and of what is there a few corners are left out: a
//! timer clocked from a pin or from a watch crystal, the noise canceler of
//! the capture, a sleep deeper than idle, a converter that starts by itself;
//! and a serial port that is synchronous, an SPI master, in multi-processor
//! mode, or turned off in `PRR`. A program that touches any of it stops the
//! run with [`EngineError::Unsupported`], which says what it was.
//!
//! [`EngineError::Unsupported`]: protobench_contracts::EngineError::Unsupported

mod cpu;
mod engine;
mod op;
mod pads;
mod serial;
mod timer;
mod uart;

pub use engine::{Atmega328p, FlashError, HexError, parse_hex};
pub use pads::{PINS, Pads, Port, pb, pc, pd};
pub use serial::{Serial, SerialSetup};
