//! Sending a program to a real Arduino: an Uno, a Nano or a Mega 2560.
//!
//! An Uno has a small program in the last 512 bytes of its flash, the
//! bootloader, called optiboot. After a reset it listens to the serial port
//! for a second, at 115200 baud, and whoever talks to it as an STK500
//! programmer would can put another program in the chip: [`send`] does. The
//! computer resets the board itself, by moving a line of the port. A Nano has
//! either that one or an older one that listens at 57600 baud, and both are
//! tried. That of a Mega speaks the second version of the protocol. [`Way`] has
//! what is different from one board to another.
//!
//! Nothing here opens a port. Whoever has one gives it as a [`Transport`], so
//! the same code runs on a desktop, in a browser and in a test. It is
//! `async` for the browser, where nothing may wait; a transport that waits
//! never yields, and what this returns is then done the first time it is
//! asked.
//!
//! What goes wrong is a [`Problem`], which says what happened and what to do.

mod chip;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
#[cfg(any(test, feature = "fake"))]
pub mod fake_mega;
mod image;
mod problem;
mod stk500;
#[cfg(test)]
mod tests;
mod transport;
mod way;

pub use chip::Chip;
pub use image::Image;
pub use problem::{Failure, Problem};
pub use stk500::{Board, Progress, Sent, identify, send};
pub use transport::{Lost, Transport};
pub use way::{BAUD, Way};
