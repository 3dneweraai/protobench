//! `ATmega328P` and `ATmega2560` engine, in Rust, exact to the cycle.
//!
//! The whole instruction set, the RAM, the three ports as digital pins, the
//! analog converter, the three timers with their PWM, the serial port, SPI as
//! the master of its bus, I²C as a master, the EEPROM, the watchdog, the
//! analog comparator, every sleep, and the interrupts of them all. BREAK stops
//! the run and says what it is: no debugger is connected.
//!
//! The EEPROM starts erased and lasts for the run: a write takes its 3.4 ms,
//! and a reset keeps what was written. The watchdog interrupts, resets, or
//! warns once and then resets; a reset by it starts the program again in one
//! cycle, with `WDRF` in `MCUSR` and the watchdog left on at 16 ms. The
//! converter measures against the supply, against the 1.1 V of the chip, or
//! against `AREF`, which has nothing on it here, so that any voltage above
//! ground reads as the most; and it starts when told, by itself one
//! conversion after the other, or at a compare match or an overflow of timer
//! 0 or timer 1. A sleep is woken only by what wakes it on the chip, and
//! where it stops the crystal the program goes on 16 384 cycles later, as an
//! Uno is fused. Timers 0 and 1 count the edges of T0 and T1.
//!
//! A program in the boot section writes to the flash with SPM, page by page, as
//! the bootloader of an Uno does: [`Atmega328p::with_bootloader`] starts it
//! there. Power coming on again finds the program the chip was given.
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
//! Of what is there a few corners are left out: timer 2 on a watch crystal,
//! the noise canceler of the capture, a converter started by the comparator,
//! by INT0 or by a capture, reading the temperature of the chip, or turned off
//! in `PRR` while it is on, an EEPROM write in the mode the chip has not, the
//! lock bits, the fuses and the signature read by the program, the interrupt of
//! SPM, the interrupt vectors moved to the boot section, a sleep that begins in
//! the middle of a frame or of a byte on a bus; and a serial port that is synchronous, an SPI master, in
//! multi-processor mode, or turned off in `PRR`. Of I²C: the chip as a slave, called by its own address or by the
//! general call; going on after refusing a byte as master receiver, which the
//! datasheet does not define; a START or a STOP another master puts in the
//! middle of a byte; a STOP or a repeated START while a device holds SDA low;
//! and turning it off in the power reduction register while it is on. Of the
//! SPI: the chip as a slave, whether the program makes it one or SS, as an
//! input, is pulled low and something then talks to it; its setup changed in
//! the middle of a byte; and its clock turned off in `PRR`. A program that
//! touches any of it stops the run with [`EngineError::Unsupported`], which
//! says what it was: the feature, the register by its name, and its address.
//!
//! A debugger looks inside it where it is on the bench, with nothing moved by
//! the looking, and tells it where to stop the program:
//! [`Atmega328p::stop_at`]. In a run that is done again it finds what was
//! last done to a variable: [`Atmega328p::look_for`].
//!
//! It also tells what the program does with each pin, for who says what is
//! wired where the program does not expect it: [`Atmega328p::pin_use`].
//!
//! The [`Atmega2560`] is made of the same parts, and all of this is true of it
//! too, with what it has more of: 86 pins on eleven ports, eight external
//! interrupts and three groups of pin changes, six timers, four of them of 16
//! bits with three outputs, four serial ports, sixteen analog inputs and a
//! reference of 2.56 V, 256 KB of flash, 8 KB of RAM and 4 KB of EEPROM. Of
//! what only it has, two things stop the run: its external memory interface,
//! and the difference of two analog inputs.
//!
//! [`EngineError::Unsupported`]: protobench_contracts::EngineError::Unsupported

mod adc;
mod any;
mod burst;
mod chip;
mod chips;
mod comparator;
mod cpu;
mod diary;
mod disassemble;
mod eeprom;
mod engine;
mod flash;
mod look;
mod model;
mod names;
mod op;
mod pads;
mod serial;
mod spi;
mod timer;
mod twi;
mod uart;
mod uses;
mod watchdog;

pub use any::AnyAvr;
pub use chips::{Atmega328p, Atmega2560};
pub use diary::{Mark, Trail};
pub use disassemble::disassemble;
pub use engine::{FlashError, HexError, parse_hex};
pub use look::{ConverterLook, register_name};
pub use model::Model;
pub use pads::{ADC6, ADC7, PINS, Pads, Port, pb, pc, pd};
pub use protobench_contracts::{PinUse, Reads};
pub use serial::{Serial, SerialSetup};
pub use timer::{Counts, Look as TimerLook, OutputLook, Wave};
