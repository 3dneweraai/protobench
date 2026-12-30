//! What each kind of part has: legs, what is between them, and how much it
//! takes.

use protobench_parts::{Keys, ShiftRegister, Sort};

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

/// The pins a shift register drives, in the order of its branches: `Q0` to
/// `Q7`, then the one that goes to the next chip.
pub(crate) const SHIFTED: [protobench_contracts::PinId; 9] = {
    let mut all = [ShiftRegister::Q7S; 9];
    let mut n = 0;
    while n < 8 {
        all[n] = ShiftRegister::Q[n];
        n += 1;
    }
    all
};

/// The ways through a shift register: the little it takes for itself, from
/// `VCC` to `GND`; then what it gives each pin it drives, which comes in by
/// `VCC`; then what it takes from each, which leaves by `GND`.
const SHIFT_REGISTER: [(usize, usize); 19] = {
    let (supply, ground) = (ShiftRegister::VCC.0 as usize, ShiftRegister::GND.0 as usize);
    let mut all = [(supply, ground); 19];
    let mut n = 0;
    while n < 9 {
        let pin = SHIFTED[n].0 as usize;
        all[1 + n] = (supply, pin);
        all[10 + n] = (pin, ground);
        n += 1;
    }
    all
};

/// The keys of a keypad in the order of its branches, each from its row to
/// its column.
const KEYS: [(usize, usize); Keys::COUNT] = {
    let mut all = [(0, 0); Keys::COUNT];
    let mut key = 0;
    while key < Keys::COUNT {
        all[key] = Keys::wires(key);
        key += 1;
    }
    all
};

/// What a common resistor takes, in watts.
const WATTS: f64 = 0.25;

impl Kind {
    /// It as it is when nobody touches it: how a switch was left or what a
    /// sensor feels is not part of what was built.
    #[must_use]
    pub fn at_rest(self) -> Self {
        match self {
            Self::Switch { .. } => Self::Switch { closed: false },
            Self::LightSensor { .. } => Self::LightSensor { light: 0.0 },
            Self::Potentiometer { ohms, .. } => Self::Potentiometer { ohms, turn: 0.0 },
            Self::TemperatureSensor { .. } => Self::TemperatureSensor { celsius: 0.0 },
            Self::DistanceSensor { .. } => Self::DistanceSensor { cm: 0.0 },
            Self::MotionSensor { .. } => Self::MotionSensor { moving: false },
            Self::Encoder { .. } => Self::Encoder { position: 0 },
            Self::Dht11 { .. } => Self::Dht11 {
                celsius: 0.0,
                humidity: 0.0,
            },
            Self::Dht22 { .. } => Self::Dht22 {
                celsius: 0.0,
                humidity: 0.0,
            },
            other => other,
        }
    }

    /// The letter parts like it are named with, as schematics do.
    pub fn letter(self) -> &'static str {
        match self {
            Self::Resistor { .. }
            | Self::LightSensor { .. }
            | Self::Potentiometer { .. }
            | Self::TemperatureSensor { .. } => "R",
            Self::Led { .. } | Self::Diode | Self::RgbLed | Self::SevenSegment => "D",
            Self::Button | Self::Switch { .. } => "S",
            Self::Buzzer | Self::PassiveBuzzer => "B",
            Self::Capacitor { .. } | Self::Electrolytic { .. } => "C",
            Self::Transistor => "Q",
            Self::DistanceSensor { .. }
            | Self::MotionSensor { .. }
            | Self::ShiftRegister
            | Self::Dht11 { .. }
            | Self::Dht22 { .. } => "U",
            Self::Servo | Self::Motor => "M",
            Self::Relay => "K",
            Self::Lcd => "LCD",
            Self::Oled => "OLED",
            Self::Encoder { .. } => "ENC",
            Self::Keypad => "KP",
            Self::Ws2812 => "PX",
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
            Self::Led { .. }
            | Self::Diode
            | Self::Buzzer
            | Self::PassiveBuzzer
            | Self::Electrolytic { .. } => &["+", "-"],
            Self::Potentiometer { .. } => &["1", "OUT", "2"],
            Self::Transistor => &["C", "B", "E"],
            Self::DistanceSensor { .. } => &["VCC", "TRIG", "ECHO", "GND"],
            Self::MotionSensor { .. } => &["VCC", "OUT", "GND"],
            // As seen from its grid, from left to right; the third is joined
            // to nothing.
            Self::Dht11 { .. } | Self::Dht22 { .. } => &["VCC", "DATA", "NC", "GND"],
            Self::RgbLed => &["R", "-", "G", "B"],
            Self::SevenSegment => &["E", "D", "-", "C", "DP", "G", "F", "-", "A", "B"],
            Self::Servo => &["GND", "VCC", "SIG"],
            Self::Relay => &["S1", "S2", "NC", "COM", "NO"],
            Self::Lcd => &["GND", "VCC", "SDA", "SCL"],
            // As they are printed on the module, from left to right.
            Self::Oled => &["GND", "VCC", "SCL", "SDA"],
            Self::Encoder { .. } => &["GND", "+", "SW", "DT", "CLK"],
            // As its tail has them, seen from the front: the rows from the
            // top, then the columns from the left.
            Self::Keypad => &["R1", "R2", "R3", "R4", "C1", "C2", "C3", "C4"],
            Self::Ws2812 => &["VCC", "DIN", "GND"],
            // As the chip numbers them, from 1 to 16.
            Self::ShiftRegister => &[
                "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7", "GND", "Q7S", "MR", "SHCP", "STCP", "OE",
                "DS", "Q0", "VCC",
            ],
        }
    }

    /// The ways current takes inside it, each from one leg to another. The
    /// first is the one its current is read at.
    pub fn branches(self) -> &'static [(usize, usize)] {
        match self {
            Self::Potentiometer { .. } => &[(0, 1), (1, 2)],
            Self::Transistor => &[(0, 2), (1, 2)],
            Self::DistanceSensor { .. } | Self::Dht11 { .. } | Self::Dht22 { .. } => &[(0, 3)],
            Self::MotionSensor { .. } | Self::Ws2812 => &[(0, 2)],
            Self::RgbLed => &[(0, 1), (2, 1), (3, 1)],
            Self::SevenSegment => &SEGMENTS,
            Self::Servo => &[(1, 0)],
            Self::Relay => &[(0, 1), (3, 2), (3, 4)],
            // What it takes, and the two resistors that pull its bus up.
            Self::Lcd => &[(1, 0), (1, 2), (1, 3)],
            Self::Oled => &[(1, 0), (1, 3), (1, 2)],
            Self::ShiftRegister => &SHIFT_REGISTER,
            // The two resistors that pull its contacts up, the contacts, A
            // on `CLK` and B on `DT`, and the button.
            Self::Encoder { .. } => &[(1, 4), (1, 3), (4, 0), (3, 0), (2, 0)],
            Self::Keypad => &KEYS,
            _ => &[(0, 1)],
        }
    }

    /// Whether it stands on the desk, joined to the breadboard by a cable.
    pub fn stands_apart(self) -> bool {
        matches!(
            self,
            Self::MotionSensor { .. }
                | Self::Servo
                | Self::Motor
                | Self::Lcd
                | Self::Oled
                | Self::Encoder { .. }
                | Self::Keypad
                | Self::Ws2812
        )
    }

    /// What a sensor of temperature and humidity tells of the air it is in,
    /// in degrees and in percent: as coarse as it measures, and no further
    /// than it goes.
    pub fn tells(self) -> Option<(f64, f64)> {
        match self {
            Self::Dht11 { celsius, humidity } => Some(Sort::Dht11.tells(celsius, humidity)),
            Self::Dht22 { celsius, humidity } => Some(Sort::Dht22.tells(celsius, humidity)),
            _ => None,
        }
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

    /// How many of its branches, from the first, add up to the current it
    /// takes: every light of what has lights, and all that comes into a shift
    /// register by its supply, for itself and for its outputs.
    pub fn taking(self) -> usize {
        match self {
            Self::ShiftRegister => 1 + SHIFTED.len(),
            // What comes in by its `+`, through both resistors.
            Self::Encoder { .. } => 2,
            // What goes through all its keys, from rows to columns.
            Self::Keypad => Keys::COUNT,
            kind => kind.lights().max(1),
        }
    }

    /// The most current a branch of it takes before it burns, in amperes, where
    /// that is what usually goes wrong.
    pub fn limit(self) -> Option<f64> {
        match self {
            Self::Led { .. } | Self::RgbLed | Self::SevenSegment => Some(0.030),
            Self::Diode => Some(0.200),
            // Any one of its outputs.
            Self::ShiftRegister => Some(0.035),
            Self::Transistor => Some(0.600),
            // The common one takes a quarter of a watt: this much, all the
            // time.
            Self::Resistor { ohms } if ohms > 0.0 => Some((WATTS / ohms).sqrt()),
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
        Kind::ShiftRegister,
        Kind::Oled,
        Kind::Dht11 {
            celsius: 24.0,
            humidity: 40.0,
        },
        Kind::Dht22 {
            celsius: -3.5,
            humidity: 71.2,
        },
        Kind::Encoder { position: 3 },
        Kind::Keypad,
        Kind::Ws2812,
        Kind::PassiveBuzzer,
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
