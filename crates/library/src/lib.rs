//! What each part says of itself.
//!
//! A part is a folder, and its `part.json` holds the facts that the rest of
//! the program asks it for: its legs, what is between them, how much it takes.
//! No other crate has to name a part to know them. How the format came to be,
//! and where it is going, is in `docs/part-packages.md`.

mod formula;
mod ours;
mod package;

pub use formula::{Formula, Setting};
pub use ours::{OURS, ours};
pub use package::{Branch, FORMAT, How, Leg, Limits, Package, Stands};
