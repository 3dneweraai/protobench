//! The instruments of the bench, with no window: what they measure, what they
//! find in it, and the files they write.
//!
//! This is a simulator, so nothing is sampled. A line is known by the instants
//! at which it changed, to the picosecond, and a glitch of one cycle of the
//! chip is as sure to be there as a pulse of a second.

mod capture;
mod decode;
mod export;
mod line;
mod player;
mod response;
mod signal;
mod spectrum;
mod trigger;
mod wave;

pub use capture::{Capture, MOST_EDGES};
pub use decode::{Decoded, Decoder, Fault, Item, Names, Read, Row, Said, What, hertz, rows, time};
pub use export::{csv, vcd};
pub use line::{Edge, Level, Line, Measure};
pub use player::Player;
pub use response::{Corner, Response, Through};
pub use spectrum::{Spectrum, Tone, Tones};
pub use trigger::{Limit, Look, Trigger, Want, Way};
pub use wave::{MOST_VOLTS, Wave};
