//! What each part says of itself.
//!
//! A part is a folder, and its `part.json` holds the facts that the rest of
//! the program asks it for: its legs, what is between them, how much it takes.
//! No other crate has to name a part to know them. A board is a folder too, with
//! a `board.json`: its pins, what feeds them and which chip they are of. How the
//! format came to be, and where it is going, is in `docs/part-packages.md`.

mod board;
mod boards;
mod formula;
mod ours;
mod package;

pub use board::{Board, BoardPin, Gives, Light, OnDesk, Program, Supply, Usb};
pub use boards::{OUR_BOARDS, our_boards};
pub use formula::{Formula, Setting};
pub use ours::{OURS, ours};
pub use package::{Branch, FORMAT, How, Leg, Limits, Package, Stands};
