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

mod blank;
mod board;
mod boards;
mod circuit;
mod code;
pub mod date;
pub mod drawing;
mod formula;
pub mod guide;
mod needs;
mod ours;
mod package;
mod packed;
mod shelf;
mod steered;
pub mod symbol;

pub use blank::Placed;
pub use board::{
    Board, BoardPin, Buses, Gives, InKicad, Light, OnDesk, Piece, PieceKind, Program, Supply, Usb,
};
pub use boards::{OUR_BOARDS, our_boards};
pub use circuit::{Diode, Element, Field, Junction, Lit, Model, Npn};
pub use code::{Across, Code, Ear, Face, Fed, INTERFACE, Threshold};
pub use formula::{Formula, Setting};
pub use needs::{Deed, Need, Talk};
pub use ours::{names, our_pin, ours};
pub use package::{
    Both, Branch, Choice, Chosen, FORMAT, Files, Group, Hand, Holes, How, Keypad, Leg, Limits,
    MOST_CHOICES, MOST_SETTINGS, Named, Note, OPEN, OnBus, Package, Range, RealLegs, Reversed,
    Shows, Side, Stands, Tip, Unit, Words,
};
#[cfg(not(target_arch = "wasm32"))]
pub use packed::pack_folder;
pub use packed::{FILE, LARGEST, Library, MOST_PARTS, pack, paths, unpack};
pub use shelf::{
    MOST_LIBRARIES, NotThis, Pin, check_pinned, find, hash, is_repository, is_version, shelve,
    shelve_pinned, shelved,
};
pub use steered::{Inside, Reach, Steered};
