//! `ATmega328P` engine, in Rust, exact to the cycle.
//!
//! The whole instruction set but BREAK and SPM, the RAM, the three ports as
//! digital pins, the analog converter, the three timers with their PWM, the
//! serial port, SPI as the master of its bus, the interrupts of timers, pins,
//! converter, serial port and SPI, idle sleep, and I²C as a master.
//!
//! The serial port is the asynchronous one: frames of 5 to 9 bits, with or
//! without parity and with one or two stop bits, at any rate. What it sends
//! is a wave on `TXD`, each bit at its cycle, and what it receives is sampled
//! from `RXD` as the chip samples it. [`Atmega328p::serial`] tells how it is
//! set, for a monitor to follow.
//!
//! I²C is on its two pins bit by bit, open drain: a START, an address, bytes
//! sent and received, each answer, a repeated START and a STOP, at the rate
//! its registers give, with the status codes of the datasheet, its interrupt,
//! a clock another device holds, and a bus lost to another master. It needs
//! what pulls the two wires up, as the chip does.
//!
//! Of what is there a few corners are left out: a timer clocked from a pin or
//! from a watch crystal, the noise canceler of the capture, a sleep deeper
//! than idle, a converter that starts by itself; and a serial port that is
//! synchronous, an SPI master, in multi-processor mode, or turned off in
//! `PRR`. Of I²C: the chip as a slave, called by its own address or by the
//! general call; going on after refusing a byte as master receiver, which the
//! datasheet does not define; a START or a STOP another master puts in the
//! middle of a byte; a STOP or a repeated START while a device holds SDA low;
//! and turning it off in the power reduction register while it is on. Of the
//! SPI: the chip as a slave, whether the program makes it one or SS, as an
//! input, is pulled low and something then talks to it; its setup changed in
//! the middle of a byte; and its clock turned off in `PRR`. A program that
//! touches any of it stops the run with [`EngineError::Unsupported`], which
//! says what it was.
//!
//! [`EngineError::Unsupported`]: protobench_contracts::EngineError::Unsupported

mod cpu;
mod engine;
mod op;
mod pads;
mod serial;
mod spi;
mod timer;
mod twi;
mod uart;

pub use engine::{Atmega328p, FlashError, HexError, parse_hex};
pub use pads::{PINS, Pads, Port, pb, pc, pd};
pub use serial::{Serial, SerialSetup};
