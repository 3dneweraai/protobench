//! What each kind of part has: legs, what is between them, and how much it
//! takes, as its folder in the library says.

use protobench_library::{Package, Setting, ours};
use protobench_parts::Sort;

use crate::{Kind, LedColor};

impl Kind {
    /// What it says of itself, in its folder of the library.
    pub fn package(self) -> &'static Package {
        &ours()[self.place()]
    }

    /// Its place in [`protobench_library::OURS`].
    const fn place(self) -> usize {
        match self {
            Self::Resistor { .. } => 0,
            Self::Led { .. } => 27,
            Self::Button => 6,
            Self::Diode => 4,
            Self::Switch { .. } => 7,
            Self::LightSensor { .. } => 10,
            Self::Buzzer => 21,
            Self::Potentiometer { .. } => 1,
            Self::Capacitor { .. } => 2,
            Self::Electrolytic { .. } => 3,
            Self::Transistor => 5,
            Self::TemperatureSensor { .. } => 11,
            Self::DistanceSensor { .. } => 12,
            Self::MotionSensor { .. } => 13,
            Self::RgbLed => 16,
            Self::SevenSegment => 17,
            Self::Servo => 23,
            Self::Motor => 24,
            Self::Relay => 25,
            Self::Lcd => 18,
            Self::ShiftRegister => 26,
            Self::Oled => 19,
            Self::Dht11 { .. } => 14,
            Self::Dht22 { .. } => 15,
            Self::Encoder { .. } => 8,
            Self::Keypad => 9,
            Self::Ws2812 => 20,
            Self::PassiveBuzzer => 22,
        }
    }

    /// What each of its settings that is a number is at, for the formulas of
    /// its package.
    pub fn settings(self) -> Vec<Setting> {
        match self {
            Self::Resistor { ohms } => vec![("ohms", ohms)],
            Self::Switch { closed } => vec![("closed", f64::from(u8::from(closed)))],
            Self::LightSensor { light } => vec![("light", light)],
            Self::Potentiometer { ohms, turn } => vec![("ohms", ohms), ("turn", turn)],
            Self::Capacitor { farads } | Self::Electrolytic { farads } => vec![("farads", farads)],
            Self::TemperatureSensor { celsius } => vec![("celsius", celsius)],
            Self::DistanceSensor { cm } => vec![("cm", cm)],
            Self::MotionSensor { moving } => vec![("moving", f64::from(u8::from(moving)))],
            Self::Dht11 { celsius, humidity } | Self::Dht22 { celsius, humidity } => {
                vec![("celsius", celsius), ("humidity", humidity)]
            }
            Self::Encoder { position } => vec![("position", f64::from(position))],
            _ => Vec::new(),
        }
    }

    /// It as it is when nobody touches it: how a switch was left or what a
    /// sensor feels is not part of what was built.
    #[must_use]
    pub fn at_rest(self) -> Self {
        let ranges = self.package().settings.iter();
        let rests = ranges.filter_map(|range| Some((range.name.as_str(), range.rest?)));
        rests.fold(self, |kind, (name, rest)| kind.with(name, rest))
    }

    /// The color it shines in, where that is chosen.
    pub fn color(self) -> Option<LedColor> {
        match self {
            Self::Led { color } => Some(color),
            _ => None,
        }
    }

    /// What a setting that is one of a few is, by its name in a project.
    pub fn chosen(self, name: &str) -> Option<&'static str> {
        (name == "color").then(|| self.color().map(LedColor::word))?
    }

    /// The same part with a setting that is a number at another. One it does
    /// not have changes nothing.
    #[must_use]
    pub fn with(mut self, name: &str, to: f64) -> Self {
        let is_on = to != 0.0;
        match (&mut self, name) {
            (Self::Resistor { ohms } | Self::Potentiometer { ohms, .. }, "ohms") => *ohms = to,
            (Self::Potentiometer { turn, .. }, "turn") => *turn = to,
            (Self::Capacitor { farads } | Self::Electrolytic { farads }, "farads") => *farads = to,
            (Self::Switch { closed }, "closed") => *closed = is_on,
            (Self::MotionSensor { moving }, "moving") => *moving = is_on,
            (Self::LightSensor { light }, "light") => *light = to,
            (Self::DistanceSensor { cm }, "cm") => *cm = to,
            (
                Self::TemperatureSensor { celsius }
                | Self::Dht11 { celsius, .. }
                | Self::Dht22 { celsius, .. },
                "celsius",
            ) => *celsius = to,
            (Self::Dht11 { humidity, .. } | Self::Dht22 { humidity, .. }, "humidity") => {
                *humidity = to;
            }
            // Whole clicks, and far fewer than would not fit.
            #[allow(clippy::cast_possible_truncation)]
            (Self::Encoder { position }, "position") => *position = to as i32,
            _ => {}
        }
        self
    }

    /// Whether it looks the same as another: the same part, with all that it is
    /// drawn by at the same.
    pub fn looks_like(self, other: Self) -> bool {
        let package = self.package();
        let is_same = |((name, one), (_, two)): ((&str, f64), (&str, f64))| {
            one.to_bits() == two.to_bits() || !package.is_drawn_by(name)
        };
        let mut choices = package.choices.iter();
        std::ptr::eq(package, other.package())
            && choices.all(|choice| self.chosen(&choice.name) == other.chosen(&choice.name))
            && self
                .settings()
                .into_iter()
                .zip(other.settings())
                .all(is_same)
    }

    /// What is between its legs, in ohms, where it is a resistor and nothing
    /// else.
    pub fn resistance(self) -> Option<f64> {
        let package = self.package();
        let is_plain = package.is_plain_resistor();
        let branch = package.branches.first().filter(|_| is_plain)?;
        branch.is.ohms(&self.settings())
    }

    /// How much it holds for each volt, in farads, where it holds anything.
    pub fn capacitance(self) -> Option<f64> {
        let mut branches = self.package().branches.iter();
        branches.find_map(|branch| branch.is.farads(&self.settings()))
    }

    /// The same part with a setting that is one of a few at another. One it
    /// cannot be changes nothing.
    #[must_use]
    pub fn with_chosen(mut self, name: &str, is: &str) -> Self {
        if let (Self::Led { color }, "color") = (&mut self, name) {
            let mut all = LedColor::ALL.into_iter();
            *color = all.find(|one| one.word() == is).unwrap_or(*color);
        }
        self
    }

    /// The letter parts like it are named with, as schematics do.
    pub fn letter(self) -> &'static str {
        &self.package().letter
    }

    /// The name of each leg, in the order a project lists them. Empty where
    /// they need none.
    pub fn legs(self) -> &'static [&'static str] {
        &self.package().names
    }

    /// The ways current takes inside it, each from one leg to another. The
    /// first is the one its current is read at.
    pub fn branches(self) -> &'static [(usize, usize)] {
        &self.package().ends
    }

    /// Whether it stands on the desk, joined to the breadboard by a cable.
    pub fn stands_apart(self) -> bool {
        self.package().stands.apart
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
        self.package().lights
    }

    /// How many of its branches, from the first, add up to the current it
    /// takes: every light of what has lights, and all that comes into a shift
    /// register by its supply, for itself and for its outputs.
    pub fn taking(self) -> usize {
        self.package().taking
    }

    /// The most current a branch of it takes before it burns, in amperes, where
    /// that is what usually goes wrong.
    pub fn limit(self) -> Option<f64> {
        self.package().amperes(&self.settings())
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
    fn each_kind_finds_its_own_folder() {
        for kind in super::every() {
            let written = serde_json::to_value(kind).unwrap();
            assert_eq!(written["kind"], kind.package().id);
        }
    }

    #[test]
    fn its_settings_are_the_ones_its_folder_tells_and_can_be_set() {
        for kind in super::every() {
            let settings = kind.settings();
            let told = kind.package().settings.iter();
            let told: Vec<&str> = told.map(|range| range.name.as_str()).collect();
            let has: Vec<&str> = settings.iter().map(|(name, _)| *name).collect();
            assert_eq!(told, has, "{kind:?}");
            for (n, (name, _)) in settings.iter().enumerate() {
                assert!((kind.with(name, 1.0).settings()[n].1 - 1.0).abs() < 1e-9);
            }
        }
    }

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
