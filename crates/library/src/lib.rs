//! What each part says of itself.
//!
//! A part is a folder. Its `part.json` holds the facts that the rest of the
//! program asks it for: its legs, what is between them, how much it takes. Its
//! `symbol.json` is how it is drawn in a schematic, and its `drawing.json` what
//! it looks like on the bench.
//! No other crate has to name a part to know them. How the format came to be,
//! and where it is going, is in `docs/part-packages.md`.

pub mod drawing;
mod formula;
mod needs;
mod ours;
mod package;
pub mod symbol;

pub use formula::{Formula, Setting};
pub use needs::{Deed, Need, Talk};
pub use ours::{OURS, ours};
pub use package::{
    Both, Branch, Choice, Chosen, FORMAT, Files, Group, Holes, How, Leg, Limits, Note, OnBus,
    Package, Range, RealLegs, Reversed, Shopping, Shows, Stands, Tip, Unit, Words,
};
