//! The block of memory by which a module and the bench talk.
//!
//! It is in the memory of the module, which says where. All numbers are little
//! endian. The bench writes the first four before each call; the rest is what
//! the module says, and is read after it. A leg and a branch are told by their
//! place in `part.json`; a mask has the bit of each, the first in bit 0.

/// Legs and branches a block has room for.
pub(super) const LEGS: usize = 40;
pub(super) const BRANCHES: usize = 64;
pub(super) const SETTINGS: usize = 8;
pub(super) const CHOICES: usize = 4;

/// The voltage of each leg, an `f64` each. One that nothing holds is at 0.
pub(super) const VOLTS: usize = 0;
/// What each setting is at, an `f64` each, in their order.
pub(super) const SET: usize = VOLTS + LEGS * 8;
/// Which of each choice is made, an `i32` each, counted from 0.
pub(super) const CHOSEN: usize = SET + SETTINGS * 8;
/// The legs that are high, of those it hears the level of: a mask.
pub(super) const LEVELS: usize = CHOSEN + CHOICES * 4;

/// When it is to be woken, in picoseconds. Below zero, never. As the block
/// begins at 0, the first time is as the bench starts.
pub(super) const WAKES: usize = LEVELS + 8;
/// Where what moves in it is, in degrees; how fast it turns, from 0 to 1; and
/// whether it is pulled, as 1 or 0. An `f64` each.
pub(super) const MOVES: usize = WAKES + 8;
/// The legs it told something new of in [`DRIVES`]: a mask, which the bench
/// clears.
pub(super) const DRIVEN: usize = MOVES + 24;
/// The branches it told something new of in [`OHMS`], in the same way.
pub(super) const RESISTS: usize = DRIVEN + 8;
/// What each leg does, 24 bytes each: an `i32`, the leg it is pulled to,
/// counted from 1, or 0 where it lets go; at byte 8 an `f64`, the volts above
/// that leg; and at byte 16 an `f64`, by how many ohms.
pub(super) const DRIVES: usize = RESISTS + 8;
pub(super) const DRIVE: usize = 24;
/// What each branch resists, in ohms, an `f64` each.
pub(super) const OHMS: usize = DRIVES + LEGS * DRIVE;
/// Where what it shows is, an `i32`, and how many times it showed something
/// new, another.
pub(super) const SHOWN: usize = OHMS + BRANCHES * 8;
/// Why it goes no further, in UTF-8: where that is and how long, an `i32`
/// each. With no length, it goes on.
pub(super) const REFUSES: usize = SHOWN + 8;
/// Where the pulses of a burst are to be written, and room for how many, an
/// `i32` each. Each is a `u64`, for how many picoseconds the wire was high.
pub(super) const PULSES: usize = REFUSES + 8;
/// How long the block is.
pub(super) const SIZE: usize = PULSES + 8;

/// After the block of one that hears what `leaves`: for each of those, in their
/// order, 24 bytes of three `f64`. The first is what it is at, which the bench
/// writes; then from where to where it is nothing to the part.
pub(super) const LEAVES: usize = SIZE;
pub(super) const LEAVE: usize = 24;
