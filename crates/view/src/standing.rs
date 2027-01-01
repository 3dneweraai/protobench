//! A board that stands on the breadboard: the room it takes there.

use glam::Vec3;
use protobench_project::Board;

use crate::{place::terminal, scene::Body};

/// How far a small board goes past its pins, to each side and to the front, and
/// how high it is over the breadboard, in millimeters.
const PAST: Vec3 = Vec3::new(3.81, 0.0, 1.27);
const HIGH: f32 = 10.0;

/// The room a board takes over the breadboard, when it stands on it.
pub fn standing(board: Board) -> Option<Body> {
    let mut pins = board.seats().iter().map(|(_, hole)| terminal(*hole));
    let first = pins.next()?;
    let (min, max) = pins.fold((first, first), |(min, max), at| (min.min(at), max.max(at)));
    Some(Body {
        min: min - PAST,
        max: max + PAST + Vec3::Y * HIGH,
    })
}
