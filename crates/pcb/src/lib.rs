//! From a circuit that works on the bench to a board that can be ordered.
//!
//! The board stands on the Arduino, as a shield does: the program is the same,
//! and so is every pin. The parts are placed and the copper is laid by this
//! crate, with nobody drawing, and it is only called done when a second look,
//! which shares nothing with what laid it, finds every connection there and
//! nothing too near to anything else.

mod board;
mod check;
mod font;
mod footprint;
mod gerber;
mod ink;
mod kicad;
mod pack;
mod place;
mod print;
mod route;
mod shape;
mod svg;
#[cfg(test)]
mod tests;

pub use board::{Board, Making, Note, Open, Placed, make, stands_on};
pub use check::{RULES, Rules, open, problems};
pub use footprint::Form;
pub use ink::{LAYERS, Layer};
pub use pack::Packed;
pub use place::Spot;
pub use route::{Side, Track, Via};
pub use shape::{Area, At, Blob, Length, MM};
pub use svg::{CORNER, GREEN, Painted};
