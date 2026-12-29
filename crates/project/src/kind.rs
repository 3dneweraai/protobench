//! What each kind of part has: legs, what is between them, and how much it
//! takes.

use crate::Kind;

/// The segments of a digit in the order of its branches: A to G, then the
/// point.
const SEGMENTS: [(usize, usize); 9] = [
    (8, 2),
    (9, 2),
    (3, 2),
    (1, 2),
    (0, 2),
    (6, 2),
    (5, 2),
    (4, 2),
    // Both negatives are the same metal.
    (7, 2),
];

impl Kind {
    /// The letter parts like it are named with, as schematics do.
    pub fn letter(self) -> &'static str {
        match self {
            Self::Resistor { .. }
            | Self::LightSensor { .. }
            | Self::Potentiometer { .. }
            | Self::TemperatureSensor { .. } => "R",
            Self::Led { .. } | Self::Diode | Self::RgbLed | Self::SevenSegment => "D",
            Self::Button | Self::Switch { .. } => "S",
            Self::Buzzer => "B",
            Self::Capacitor { .. } | Self::Electrolytic { .. } => "C",
            Self::Transistor => "Q",
            Self::DistanceSensor { .. } | Self::MotionSensor { .. } => "U",
            Self::Servo | Self::Motor => "M",
            Self::Relay => "K",
            Self::Lcd => "LCD",
        }
    }

    /// The name of each leg, in the order a project lists them. Empty where
    /// they need none.
    pub fn legs(self) -> &'static [&'static str] {
        match self {
            Self::Resistor { .. }
            | Self::Button
            | Self::Switch { .. }
            | Self::LightSensor { .. }
            | Self::TemperatureSensor { .. }
            | Self::Capacitor { .. }
            | Self::Motor => &["", ""],
            Self::Led { .. } | Self::Diode | Self::Buzzer | Self::Electrolytic { .. } => {
                &["+", "-"]
            }
            Self::Potentiometer { .. } => &["1", "OUT", "2"],
            Self::Transistor => &["C", "B", "E"],
            Self::DistanceSensor { .. } => &["VCC", "TRIG", "ECHO", "GND"],
            Self::MotionSensor { .. } => &["VCC", "OUT", "GND"],
            Self::RgbLed => &["R", "-", "G", "B"],
            Self::SevenSegment => &["E", "D", "-", "C", "DP", "G", "F", "-", "A", "B"],
            Self::Servo => &["GND", "VCC", "SIG"],
            Self::Relay => &["S1", "S2", "NC", "COM", "NO"],
            Self::Lcd => &["GND", "VCC", "SDA", "SCL"],
        }
    }

    /// The ways current takes inside it, each from one leg to another. The
    /// first is the one its current is read at.
    pub fn branches(self) -> &'static [(usize, usize)] {
        match self {
            Self::Potentiometer { .. } => &[(0, 1), (1, 2)],
            Self::Transistor => &[(0, 2), (1, 2)],
            Self::DistanceSensor { .. } => &[(0, 3)],
            Self::MotionSensor { .. } => &[(0, 2)],
            Self::RgbLed => &[(0, 1), (2, 1), (3, 1)],
            Self::SevenSegment => &SEGMENTS,
            Self::Servo => &[(1, 0)],
            Self::Relay => &[(0, 1), (3, 2), (3, 4)],
            // What it takes, and the two resistors that pull its bus up.
            Self::Lcd => &[(1, 0), (1, 2), (1, 3)],
            _ => &[(0, 1)],
        }
    }

    /// Whether it stands on the desk, joined to the breadboard by a cable.
    pub fn stands_apart(self) -> bool {
        matches!(
            self,
            Self::MotionSensor { .. } | Self::Servo | Self::Motor | Self::Lcd
        )
    }

    /// How many of its branches shine.
    pub fn lights(self) -> usize {
        match self {
            Self::Led { .. } => 1,
            Self::RgbLed => 3,
            Self::SevenSegment => 8,
            _ => 0,
        }
    }

    /// The most current a branch of it takes before it burns, in amperes, where
    /// that is what usually goes wrong.
    pub fn limit(self) -> Option<f64> {
        match self {
            Self::Led { .. } | Self::RgbLed | Self::SevenSegment => Some(0.030),
            Self::Diode => Some(0.200),
            Self::Transistor => Some(0.600),
            _ => None,
        }
    }
}

/// One of each kind.
#[cfg(test)]
pub(crate) fn every() -> Vec<Kind> {
    use crate::LedColor;

    vec![
        Kind::Resistor { ohms: 470.0 },
        Kind::Led {
            color: LedColor::White,
        },
        Kind::Diode,
        Kind::Button,
        Kind::Switch { closed: true },
        Kind::LightSensor { light: 0.25 },
        Kind::Buzzer,
        Kind::Potentiometer {
            ohms: 10e3,
            turn: 0.5,
        },
        Kind::Capacitor { farads: 100e-9 },
        Kind::Electrolytic { farads: 100e-6 },
        Kind::Transistor,
        Kind::TemperatureSensor { celsius: 25.0 },
        Kind::DistanceSensor { cm: 20.0 },
        Kind::MotionSensor { moving: false },
        Kind::RgbLed,
        Kind::SevenSegment,
        Kind::Servo,
        Kind::Motor,
        Kind::Relay,
        Kind::Lcd,
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn branches_go_between_legs_it_has() {
        for kind in super::every() {
            let legs = kind.legs().len();
            assert!(kind.branches().len() >= kind.lights());
            for (from, to) in kind.branches() {
                assert!(from != to && *from < legs && *to < legs, "{kind:?}");
            }
        }
    }
}
