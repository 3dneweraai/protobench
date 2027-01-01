//! A part as a project has it: which one it is, by its package, and what each
//! of its settings is at.

use std::fmt;

use protobench_library::{MOST_CHOICES, MOST_SETTINGS, Package, Setting, Unit, date, names, ours};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error, ser::SerializeMap};
use serde_json::{Map, Value};

use crate::{LedColor, libraries::of_another};

/// What a part is, and what it is set to.
///
/// In a project it is `kind`, the name of its package, and each setting by its
/// name. It is small and copied freely: what its package says is kept once,
/// for as long as the program runs.
#[derive(Clone, Copy)]
pub struct Kind {
    package: &'static Package,
    /// What each setting that is a number is at, in the order of the package.
    /// One that is on or off is 1 or 0.
    at: [f64; MOST_SETTINGS],
    /// Which of what it can be each choice is, in the order of the package.
    chosen: [u8; MOST_CHOICES],
}

impl PartialEq for Kind {
    fn eq(&self, other: &Self) -> bool {
        self.is_like(*other) && self.at == other.at && self.chosen == other.chosen
    }
}

/// As `resistor { ohms: 220.0 }`: not the whole of its package.
// Its name stands for the package.
#[allow(clippy::missing_fields_in_debug)]
impl fmt::Debug for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut told = f.debug_struct(&self.package.id);
        for (name, at) in self.settings() {
            told.field(name, &at);
        }
        for choice in &self.package.choices {
            told.field(&choice.name, &self.chosen(&choice.name));
        }
        told.finish()
    }
}

/// A setting as a project has it.
fn told(unit: Option<Unit>, at: f64) -> Value {
    match unit {
        Some(Unit::YesOrNo) => Value::from(at != 0.0),
        // Whole clicks, as they are kept.
        #[allow(clippy::cast_possible_truncation)]
        Some(Unit::Clicks) => Value::from(at as i32),
        Some(Unit::Date) => Value::from(date::written(at)),
        _ => Value::from(at),
    }
}

/// What a project says a setting is at.
fn read(unit: Option<Unit>, told: Value) -> Result<f64, serde_json::Error> {
    Ok(match unit {
        Some(Unit::YesOrNo) => f64::from(u8::from(bool::deserialize(told)?)),
        Some(Unit::Clicks) => f64::from(i32::deserialize(told)?),
        Some(Unit::Date) => {
            let text = String::deserialize(told)?;
            date::read(&text).ok_or_else(|| {
                let wrong = format!("`{text}` is no date: one goes as {}", date::DATE);
                serde_json::Error::custom(wrong)
            })?
        }
        _ => f64::deserialize(told)?,
    })
}

impl Serialize for Kind {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let package = self.package;
        let many = 1 + package.settings.len() + package.choices.len() + package.unread.len();
        let mut map = to.serialize_map(Some(many))?;
        map.serialize_entry("kind", &package.id)?;
        for (name, said) in &package.unread {
            map.serialize_entry(name, said)?;
        }
        for (range, (name, at)) in package.settings.iter().zip(self.settings()) {
            map.serialize_entry(name, &told(range.unit, at))?;
        }
        for choice in &package.choices {
            map.serialize_entry(&choice.name, &self.chosen(&choice.name))?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut said = Map::deserialize(from)?;
        let id = said.remove("kind");
        let id = id.ok_or_else(|| D::Error::missing_field("kind"))?;
        let id = String::deserialize(id).map_err(D::Error::custom)?;
        let kind = if id.contains(':') {
            Self::of(of_another(&id, &said).map_err(D::Error::custom)?)
        } else {
            Self::new(&id).ok_or_else(|| D::Error::unknown_variant(&id, names()))?
        };
        kind.set_to(said)
    }
}

fn place_of(nth: Option<usize>) -> Option<u8> {
    u8::try_from(nth?).ok()
}

impl Kind {
    /// The same part with all its settings as a project says them. What else is
    /// there is passed over.
    fn set_to<E: Error>(self, mut said: Map<String, Value>) -> Result<Self, E> {
        let mut kind = self;
        let package = kind.package;
        for (range, at) in package.settings.iter().zip(&mut kind.at) {
            let one = said.remove(&range.name);
            let one = one.ok_or_else(|| E::missing_field(&range.name))?;
            *at = read(range.unit, one).map_err(E::custom)?;
        }
        for (choice, nth) in package.choices.iter().zip(&mut kind.chosen) {
            let one = said.remove(&choice.name);
            let one = one.ok_or_else(|| E::missing_field(&choice.name))?;
            let one = String::deserialize(one).map_err(E::custom)?;
            *nth = place_of(choice.of.iter().position(|can| can.is == one)).ok_or_else(|| {
                let all: Vec<_> = choice
                    .of
                    .iter()
                    .map(|can| format!("`{}`", can.is))
                    .collect();
                let all = all.join(", ");
                E::custom(format!("unknown variant `{one}`, expected one of {all}"))
            })?;
        }
        Ok(kind)
    }

    /// The same part set to all this, each setting as a project has it.
    ///
    /// # Errors
    ///
    /// Returns what is missing, or cannot be.
    pub fn read_as(self, said: Map<String, Value>) -> Result<Self, serde_json::Error> {
        self.set_to(said)
    }

    /// The part of a package as it comes out of the box.
    pub fn of(package: &'static Package) -> Self {
        let mut at = [0.0; MOST_SETTINGS];
        for (at, range) in at.iter_mut().zip(&package.settings) {
            *at = range.new;
        }
        let chosen = [0; MOST_CHOICES];
        Self {
            package,
            at,
            chosen,
        }
    }

    /// The part with this name in a project, as it comes out of the box.
    pub fn new(id: &str) -> Option<Self> {
        let package = ours().iter().find(|package| package.id == id)?;
        Some(Self::of(package))
    }

    /// One of ours, by its name, for whoever writes it out: a test, or a
    /// circuit that is made up on the spot.
    ///
    /// # Panics
    ///
    /// When there is none by that name.
    pub fn ours(id: &str) -> Self {
        Self::new(id).unwrap_or_else(|| panic!("no part of ours is a `{id}`"))
    }

    /// Whether it is this part, whatever it is set to.
    pub fn is(self, id: &str) -> bool {
        self.package.id == id
    }

    /// Whether it is the same part as another, whatever each is set to.
    pub fn is_like(self, other: Self) -> bool {
        std::ptr::eq(self.package, other.package)
    }

    /// What it says of itself, in its folder of the library.
    pub fn package(self) -> &'static Package {
        self.package
    }

    /// What each of its settings that is a number is at, for the formulas of
    /// its package.
    pub fn settings(self) -> Vec<Setting> {
        let names = self.package.settings.iter().map(|range| &*range.name);
        names.zip(self.at).collect()
    }

    /// What its code is told of how it is set: its numbers, and after them
    /// which of each choice is made, counted from 0.
    pub fn for_code(self) -> Vec<Setting> {
        let choices = self.package.choices.iter().map(|choice| &*choice.name);
        let chosen = choices.zip(self.chosen.map(f64::from));
        self.settings().into_iter().chain(chosen).collect()
    }

    /// What a setting that is a number is at. `None` for one it does not have.
    pub fn at(self, name: &str) -> Option<f64> {
        let nth = self.package.settings.iter().position(|r| r.name == name)?;
        self.at.get(nth).copied()
    }

    /// It as it is when nobody touches it: how a switch was left or what a
    /// sensor feels is not part of what was built.
    #[must_use]
    pub fn at_rest(self) -> Self {
        let ranges = self.package.settings.iter();
        let rests = ranges.filter_map(|range| Some((range.name.as_str(), range.rest?)));
        rests.fold(self, |kind, (name, rest)| kind.with(name, rest))
    }

    /// The color it shines in, where that is chosen.
    pub fn color(self) -> Option<LedColor> {
        let is = self.chosen("color")?;
        LedColor::ALL.into_iter().find(|color| color.word() == is)
    }

    /// What a setting that is one of a few is, by its name in a project.
    pub fn chosen(self, name: &str) -> Option<&'static str> {
        let mut choices = self.package.choices.iter().zip(self.chosen);
        let (choice, nth) = choices.find(|(choice, _)| choice.name == name)?;
        choice.of.get(usize::from(nth)).map(|one| &*one.is)
    }

    /// The same part with a setting that is a number at another. One it does
    /// not have changes nothing.
    #[must_use]
    pub fn with(mut self, name: &str, to: f64) -> Self {
        let mut all = self.package.settings.iter().zip(&mut self.at);
        if let Some((range, at)) = all.find(|(range, _)| range.name == name) {
            *at = match range.unit {
                Some(Unit::YesOrNo) => f64::from(u8::from(to != 0.0)),
                // Whole clicks, and far fewer than would not fit.
                #[allow(clippy::cast_possible_truncation)]
                Some(Unit::Clicks) => f64::from(to as i32),
                Some(Unit::Date) => libm::floor(to),
                _ => to,
            };
        }
        self
    }

    /// The same part with a setting that is one of a few at another. One it
    /// cannot be changes nothing.
    #[must_use]
    pub fn with_chosen(mut self, name: &str, is: &str) -> Self {
        let mut all = self.package.choices.iter().zip(&mut self.chosen);
        if let Some((choice, nth)) = all.find(|(choice, _)| choice.name == name) {
            *nth = place_of(choice.of.iter().position(|one| one.is == is)).unwrap_or(*nth);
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
        self.is_like(other)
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

    /// What a setting is told as by what measures it: as coarse as it is
    /// written, and no further than it goes. `None` for one it does not have.
    pub fn told(self, name: &str) -> Option<f64> {
        let range = self.package.settings.iter().find(|r| r.name == name)?;
        let fine = (0..range.decimals).fold(1.0, |fine, _| fine * 10.0);
        let least = range.from.unwrap_or(f64::NEG_INFINITY);
        let most = range.to.unwrap_or(f64::INFINITY);
        Some((self.at(name)?.clamp(least, most) * fine).round() / fine)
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
    vec![
        Kind::ours("resistor").with("ohms", 470.0),
        Kind::ours("led").with_chosen("color", "white"),
        Kind::ours("diode"),
        Kind::ours("button"),
        Kind::ours("switch").with("closed", 1.0),
        Kind::ours("light_sensor").with("light", 0.25),
        Kind::ours("buzzer"),
        Kind::ours("potentiometer")
            .with("ohms", 10e3)
            .with("turn", 0.5),
        Kind::ours("capacitor").with("farads", 100e-9),
        Kind::ours("electrolytic").with("farads", 100e-6),
        Kind::ours("transistor"),
        Kind::ours("temperature_sensor").with("celsius", 25.0),
        Kind::ours("distance_sensor").with("cm", 20.0),
        Kind::ours("motion_sensor").with("moving", 0.0),
        Kind::ours("rgb_led"),
        Kind::ours("seven_segment"),
        Kind::ours("servo"),
        Kind::ours("stepper"),
        Kind::ours("supply").with("volts", 9.0),
        Kind::ours("motor"),
        Kind::ours("relay"),
        Kind::ours("lcd"),
        Kind::ours("shift_register"),
        Kind::ours("oled"),
        Kind::ours("dht11")
            .with("celsius", 24.0)
            .with("humidity", 40.0),
        Kind::ours("dht22")
            .with("celsius", -3.5)
            .with("humidity", 71.2),
        Kind::ours("encoder").with("position", 3.0),
        Kind::ours("keypad"),
        Kind::ours("ws2812"),
        Kind::ours("passive_buzzer"),
    ]
}

#[cfg(test)]
mod tests {
    use crate::Kind;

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

    #[test]
    fn a_date_is_written_as_one_and_what_is_none_is_refused() {
        let text =
            r#"{"kind":"ds3231","time":"2027-03-14T15:09:26","battery":true,"celsius":25.0}"#;
        let kind: Kind = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&kind).unwrap(), text);
        assert_eq!(kind.written("time").unwrap(), "2027-03-14 15:09:26");
        // To the second, and no less.
        let at = kind.at("time").unwrap();
        assert_eq!(kind.with("time", at + 0.7), kind);
        for wrong in ["\"2027-02-30T00:00:00\"", "\"today\"", "852107400"] {
            let told = text.replace("\"2027-03-14T15:09:26\"", wrong);
            let error = serde_json::from_str::<Kind>(&told).unwrap_err();
            assert_ne!(error.to_string(), "");
        }
        let range = &kind.package().settings[0];
        assert_eq!(
            range.told().unwrap(),
            "from 2000-01-01T00:00:00 to 2099-12-31T23:59:59"
        );
        let past = range.check(at + 3e9).unwrap_err();
        assert!(past.ends_with("not 2122-04-07T20:29:26"), "{past}");
    }
}
