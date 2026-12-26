use crate::{Ohm, Volt};

/// What a pin does to the net it is on: a voltage behind a resistance.
///
/// Not just 0 or 1, because current and power come out of the resistance: a
/// push-pull output, a pull-up and a resistor to ground differ only in it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Drive {
    /// Lets go of the net.
    #[default]
    HighZ,
    /// Pulls the net to `voltage` through `resistance`, which has to be
    /// positive: an ideal source would make infinite currents possible.
    Source {
        /// Open-circuit voltage.
        voltage: Volt,
        /// Series resistance.
        resistance: Ohm,
    },
}

impl Drive {
    /// Whether the numbers make physical sense.
    pub fn is_valid(self) -> bool {
        match self {
            Self::HighZ => true,
            Self::Source {
                voltage,
                resistance,
            } => voltage.0.is_finite() && resistance.0.is_finite() && resistance.0 > 0.0,
        }
    }
}

/// How a digital input reads a voltage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Below the low threshold.
    Low,
    /// Above the high threshold.
    High,
    /// Between the two, or floating. A real chip may read either.
    Undefined,
}

/// Input thresholds of a digital pin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    /// Highest voltage that is surely low.
    pub low_max: Volt,
    /// Lowest voltage that is surely high.
    pub high_min: Volt,
}

impl Thresholds {
    /// Reads a net; `None` is a floating one.
    pub fn read(self, voltage: Option<Volt>) -> Level {
        match voltage {
            Some(v) if v <= self.low_max => Level::Low,
            Some(v) if v >= self.high_min => Level::High,
            _ => Level::Undefined,
        }
    }
}
