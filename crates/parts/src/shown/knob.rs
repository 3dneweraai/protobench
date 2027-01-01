//! A knob that turns forever and clicks into place.

use protobench_contracts::state;

/// The knob of an encoder: where it is, and where a hand is taking it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Knob {
    /// Where it is, in quarters of a click, clockwise.
    quarters: i64,
    /// The click a hand is taking it to.
    told: i64,
    /// How long since it last moved a quarter, in picoseconds.
    waited: u64,
}
state!(value Knob { quarters, told, waited });

impl Knob {
    /// Clicks in a whole turn.
    pub const CLICKS: i32 = 20;

    /// A knob at rest in a click.
    pub fn new(click: i32) -> Self {
        Self {
            quarters: i64::from(click) * 4,
            told: i64::from(click),
            waited: 0,
        }
    }

    /// Whether a hand is still turning it.
    pub fn is_turning(&self) -> bool {
        self.quarters != self.told * 4
    }

    /// Whether A and B are closed to the common leg now.
    pub fn contacts(&self) -> [bool; 2] {
        match self.quarters.rem_euclid(4) {
            0 => [false, false],
            1 => [true, false],
            2 => [true, true],
            _ => [false, true],
        }
    }

    /// The click it is in, or the last it left.
    pub fn click(&self) -> i64 {
        self.quarters.div_euclid(4)
    }

    /// How far it is turned, in degrees, clockwise.
    pub fn degrees(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let quarters = self.quarters as f64;
        quarters * 360.0 / f64::from(Self::CLICKS * 4)
    }
}
