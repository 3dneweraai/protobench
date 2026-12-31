//! What each part says of itself.
//!
//! A part is a folder. Its `part.json` holds the facts that the rest of the
//! program asks it for: its legs, what is between them, how much it takes. Its
//! `symbol.json` is how it is drawn in a schematic, and its `drawing.json` what
//! it looks like on the bench. Its `guide.json` is what is told of it to whoever
//! builds with it, and `practice.ino` the sketch that shows it at work.
//! No other crate has to name a part to know them. A board is a folder too, with
//! a `board.json`: its pins, what feeds them and which chip they are of. How the
//! format came to be, and where it is going, is in `docs/part-packages.md`.

mod board;
mod boards;
mod circuit;
pub mod drawing;
mod formula;
pub mod guide;
mod needs;
mod ours;
mod package;
pub mod symbol;

pub use board::{
    Board, BoardPin, Gives, InKicad, Light, OnDesk, Piece, PieceKind, Program, Supply, Usb,
};
pub use boards::{OUR_BOARDS, our_boards};
pub use circuit::{Diode, Element, Junction, Lit, Model, Npn};
pub use formula::{Formula, Setting};
pub use needs::{Deed, Need, Talk};
pub use ours::{OURS, ours};
pub use package::{
    Both, Branch, Choice, Chosen, FORMAT, Files, Group, Hand, Holes, How, Leg, Limits,
    MOST_CHOICES, MOST_SETTINGS, Named, Note, OPEN, OnBus, Package, Range, RealLegs, Reversed,
    Shows, Side, Stands, Tip, Unit, Words,
};
