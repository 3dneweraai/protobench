//! A part as its folder tells it.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::{
    Deed, Element, Formula, Inside, Need, Reach, Setting,
    circuit::{Junction, Told, Transistor},
    code::{self, Code},
    date,
    drawing::{Drawing, Known, Rgb, maybe_color},
    guide::{self, Guide, check_filled},
    needs::WrittenDeed,
    steered::{self, INSIDE, Places},
    symbol::Symbol,
};

/// The version of the format this reads.
pub const FORMAT: u32 = 1;

/// The most legs a part has.
const LEGS: usize = 40;

/// The most settings that are numbers a part has.
pub const MOST_SETTINGS: usize = 8;

/// The most settings that are one of a few a part has.
pub const MOST_CHOICES: usize = 4;
/// The longest a name in it is, in letters.
const NAME: usize = 40;

/// The most volts what works at 5 V is fed with.
const FED: f64 = 5.5;

/// A contact that is open, in ohms.
pub const OPEN: f64 = 1e10;

/// What a way through a part does to a current.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// The same metal.
    Metal,
    /// A contact that opens and closes.
    Contact,
    /// A transistor, from its collector to its emitter, or from its drain to
    /// its source: open or closed, and
    /// one way only.
    Channel,
    /// One way only, and as much as there is.
    Diode,
    /// The same, and it burns with it: an LED.
    Light,
    /// Holds it back.
    Resists,
    /// What a module takes for itself. It holds nothing up.
    Supply,
    /// Fills up and gives back, and lets no direct current through.
    Holds,
    /// What a leg that pushes gives, or takes.
    Pushes,
}

/// What becomes of a part that is the wrong way around.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reversed {
    /// It does not shine.
    Dark,
    /// Nothing goes through it. It is put like that on purpose too, to protect
    /// what is beside it.
    Blocks,
    /// It swells and bursts, by the voltage and not by the current.
    Bursts,
}

/// What a part says of itself.
// Each is true of some parts and has nothing to do with the others.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct Package {
    /// Its name in a project, such as `light_sensor`.
    pub id: String,
    /// Whether it only stands for a part whose library is not at hand: see
    /// [`Package::blank`].
    pub is_missing: bool,
    /// What a project says of one that is missing, as it is there: what it is
    /// set to, which only its library could read.
    pub unread: serde_json::Map<String, serde_json::Value>,
    /// The letter parts like it are named with, as schematics do.
    pub letter: String,
    /// Whether its legs are all the same to it, so that it goes either way
    /// around.
    pub is_alike: bool,
    /// Whether a meter across it shows no sign, for it has no side that is the
    /// positive one.
    pub is_unsigned: bool,
    /// The legs of its coil, which gives back what it took when it is let go.
    pub coil: Option<[usize; 2]>,
    /// The leg that a pulse on asks it by, for one that answers when it is
    /// done.
    pub asked_by: Option<usize>,
    /// Whether what its outputs are at goes by what came before, so that no
    /// look at the circuit tells it.
    pub remembers: bool,
    /// Its legs, in the order a project lists them.
    pub legs: Vec<Leg>,
    /// The name of each leg, in the same order. Empty where it needs none.
    pub names: Vec<&'static str>,
    /// The legs that push a voltage by themselves.
    pub outputs: Vec<usize>,
    /// The ways current takes inside it. The first is the one its current is
    /// read at.
    pub branches: Vec<Branch>,
    /// Where each of them goes, from one leg to another.
    pub ends: Vec<(usize, usize)>,
    /// How many of them, from the first, shine. For what is there to shine: a
    /// module with lights on it is no light.
    pub lights: usize,
    /// Which of them shine: the first ones, or the ones right after what a
    /// module takes for itself.
    pub shining: std::ops::Range<usize>,
    /// How many of them, from the first, add up to the current it takes.
    pub taking: usize,
    /// The legs by which it takes more than a pin of the board gives.
    pub heavy: Vec<usize>,
    /// What becomes of it the wrong way around, where it has one.
    pub reversed: Option<Reversed>,
    /// Who it is on an I²C bus, where it is on one.
    pub i2c: Option<OnBus>,
    /// Which of its legs have to be joined for it to do anything.
    pub must_join: Vec<Group>,
    /// What it is there to do, the usual first, and what each takes.
    pub deeds: Vec<(Deed, Vec<Need>)>,
    /// What can be set on it that is a number.
    pub settings: Vec<Range>,
    /// What can be set on it that is one of a few.
    pub choices: Vec<Choice>,
    /// The branch that a hand closes by pressing it, where it is a button.
    pub presses: Option<usize>,
    /// Its keys, where it has many.
    pub keys: Keypad,
    /// The legs that what comes out of it is read by, the first bit first.
    pub bits: Vec<usize>,
    /// What is said of it, where that is its own.
    pub words: Words,
    /// What a scenario can see of it.
    pub shows: Vec<Shows>,
    /// What is told to whoever puts it in its place.
    pub assembly: Vec<Note>,
    /// What it is called in a shop.
    pub shopping: Named,
    /// What is told of it to whoever builds with it.
    pub guide: Guide,
    /// How it is drawn in a schematic.
    pub symbol: Symbol,
    /// What it looks like on the bench.
    pub drawing: Drawing,
    /// How much it takes before it breaks.
    pub limits: Limits,
    /// How it stands on the table.
    pub stands: Stands,
    /// What it does in time, where that takes code.
    pub code: Option<Code>,
    /// What is in it that no leg reaches.
    pub inside: Inside,
}

/// A leg of a part.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Leg {
    /// What is written beside it. Empty where it needs none.
    pub name: String,
    /// Whether it pushes a voltage by itself.
    pub pushes: bool,
    /// Whether it takes, or gives, more than a pin of the board can.
    pub heavy: bool,
    /// How it is told from the others by someone with the part in hand.
    pub told: Option<Both>,
    /// Which side of the supply it wants, where its name does not say so: a
    /// `+` and a `VCC` want the positive one, and a `-` and a `GND` the other.
    pub wants: Option<Side>,
}

/// A side of the supply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Side {
    /// The positive one.
    #[serde(rename = "+")]
    Plus,
    /// The ground.
    #[serde(rename = "-")]
    Minus,
}

/// The keys of a part that has many: what is printed on each, and where they
/// are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keypad {
    /// What is printed on each, row after row from the top. Where its code does
    /// not hear them, each closes the branch in its place.
    pub names: Vec<String>,
    /// How many there are in a row.
    pub across: usize,
    /// Whether its code hears them, and no branch of it closes.
    pub is_heard: bool,
}

impl Keypad {
    /// The most keys, and the most letters of what is printed on one.
    pub const MOST: usize = 64;
    const LETTERS: usize = 6;

    /// How many there are.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether it has none, as most parts do.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The key with this printed on it. A letter goes in either case.
    pub fn named(&self, name: &str) -> Option<usize> {
        let mut names = self.names.iter();
        names.position(|key| key.eq_ignore_ascii_case(name))
    }

    /// Whether each has one letter, so that a line types them one after the other.
    fn are_letters(&self) -> bool {
        self.names.iter().all(|name| name.chars().count() == 1)
    }

    /// One of them, for an example: 5, where there is one.
    pub fn any(&self) -> &str {
        let key = self.named("5").unwrap_or(0);
        self.names.get(key).map_or("", String::as_str)
    }

    /// The keys of a line that types them. Where each has one letter they go one
    /// after the other, and with a space between two where any has more. `None`
    /// if one of them is not here.
    pub fn typed(&self, line: &str) -> Option<Vec<usize>> {
        if self.are_letters() {
            let mut letter = [0; 4];
            let mut key = |one: char| self.named(one.encode_utf8(&mut letter));
            return line.chars().map(&mut key).collect();
        }
        let names = line.split_whitespace();
        names.map(|name| self.named(name)).collect()
    }

    /// The line that types them all.
    pub fn line(&self) -> String {
        self.names.join(if self.are_letters() { "" } else { " " })
    }
}

/// Who a part is on an I²C bus, and the legs it is on it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnBus {
    /// The address it answers at, with none of [`OnBus::adds`] high.
    pub address: u8,
    /// The legs that change its address, and what each adds to it while it is
    /// high: above half the supply, as the bus starts.
    pub adds: Vec<(usize, u8)>,
    /// Its leg for the data.
    pub sda: usize,
    /// Its leg for the clock.
    pub scl: usize,
}

impl OnBus {
    /// The address it answers at with these legs high.
    pub fn address_with(&self, is_high: impl Fn(usize) -> bool) -> u8 {
        let high = self.adds.iter().filter(|(leg, _)| is_high(*leg));
        // Every sum there can be was looked at as it was read.
        high.fold(self.address, |all, (_, adds)| all.wrapping_add(*adds))
    }
}

/// Legs that have to be joined: every one of some, and any one of others.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Group {
    /// Only once one of these is. Empty where it is always asked.
    pub when: Vec<usize>,
    /// Each of these.
    pub all: Vec<usize>,
    /// Any one of these.
    pub any: Vec<usize>,
    /// Legs of the part itself that one of `all` is joined by too, as RESET of
    /// a driver is to its SLEEP. Joined to any other it is still loose.
    pub or_to: Vec<usize>,
}

impl Group {
    /// The legs that are missing, of those that `is_joined` does not hold for.
    /// With none of what any one is enough of, all are.
    pub fn missing(&self, is_joined: impl Fn(usize) -> bool) -> Vec<usize> {
        if !self.when.is_empty() && !self.when.iter().any(|leg| is_joined(*leg)) {
            return Vec::new();
        }
        let every = self.all.iter().copied().filter(|leg| !is_joined(*leg));
        let any = &self.any;
        let any = if any.iter().any(|leg| is_joined(*leg)) {
            &[]
        } else {
            any.as_slice()
        };
        every.chain(any.iter().copied()).collect()
    }
}

/// The files of the folder of a part.
#[derive(Debug, Clone, Copy)]
pub struct Files<'a> {
    /// Its `part.json`.
    pub part: &'a str,
    /// Its `symbol.json`.
    pub symbol: &'a str,
    /// Its `drawing.json`.
    pub drawing: &'a str,
    /// Its `guide.json`.
    pub guide: &'a str,
    /// Its `practice.ino`.
    pub practice: &'a str,
    /// Its `code.wasm`, where it has code.
    pub code: Option<&'a [u8]>,
}

/// What a setting is measured in, by which it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Ω, kΩ, MΩ.
    Ohm,
    /// pF, nF, µF.
    Farad,
    /// µH, mH.
    Henry,
    /// From nothing to all of it, written in percent.
    Share,
    /// V.
    Volt,
    /// A.
    Ampere,
    /// °C.
    Celsius,
    /// cm.
    Centimeters,
    /// %.
    Percent,
    /// Yes or no.
    YesOrNo,
    /// Whole clicks, to one side or the other.
    Clicks,
    /// A date and a time of no zone: see [`date`].
    Date,
}

impl Unit {
    /// Whether there is anything between one of it and another.
    pub fn is_smooth(self) -> bool {
        !matches!(self, Self::YesOrNo | Self::Clicks | Self::Date)
    }
}

/// What a scenario can see of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shows {
    /// It is lit or dark, and blinks.
    Light,
    /// The color it shines in.
    Color,
    /// What is written on it.
    Text,
    /// How many dots of it are lit.
    Dots,
    /// The color of each of its lights.
    Colors,
    /// Where it points.
    Angle,
    /// How fast it turns.
    Speed,
    /// Whether it is pulled.
    Pull,
    /// Whether it sounds.
    Sound,
    /// The note it sounds.
    Note,
    /// What comes out of it.
    Outputs,
}

/// A text in English and in Portuguese.
pub type Both = [String; 2];

/// What a part is called, by what it is set to.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Named {
    /// Its name. What is between braces is what a setting is at: `{ohms}`.
    pub name: Option<Both>,
    /// Its name by what its only choice is, such as its color.
    pub names: BTreeMap<String, Both>,
}

/// What the end of a wire needs to hold on to a leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tip {
    /// To go in a socket.
    Pin,
    /// To take a pin.
    Socket,
    /// To bite a leg.
    #[default]
    Clip,
}

/// A setting that is one of a few, such as the color of an LED.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// Its name in a project.
    pub name: String,
    /// What it can be.
    pub of: Vec<Chosen>,
}

/// One of what a choice can be.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chosen {
    /// Its name in a project.
    pub is: String,
    /// What a person calls it.
    pub told: Both,
    /// Words someone may look for it by, in both languages.
    #[serde(default)]
    pub search: String,
    /// The color it is chosen by, as in `1c58a8`, where that shows it.
    #[serde(default, deserialize_with = "maybe_color")]
    pub swatch: Option<Rgb>,
}

/// What a setting that is a number can be.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    /// Its name in a project.
    pub name: String,
    /// The least and the most it can be.
    #[serde(default, deserialize_with = "date::maybe")]
    pub from: Option<f64>,
    /// See [`Range::from`].
    #[serde(default, deserialize_with = "date::maybe")]
    pub to: Option<f64>,
    /// What it is above, where there is no most.
    #[serde(default)]
    pub above: Option<f64>,
    /// Whether only an assistant is held to it: projects from before it was
    /// asked for are opened as they are.
    #[serde(default)]
    pub only_told: bool,
    /// The least and the most it is made with, where someone who looks for a
    /// value is to find it.
    #[serde(default)]
    pub made: Option<[f64; 2]>,
    /// What it is at when the part comes out of the box.
    #[serde(deserialize_with = "date::amount")]
    pub new: f64,
    /// What it is at when nobody touches it, where a hand sets it while it
    /// runs. That is not part of what was built.
    #[serde(default, deserialize_with = "date::maybe")]
    pub rest: Option<f64>,
    /// What it is measured in, by which it is written and read.
    #[serde(default)]
    pub unit: Option<Unit>,
    /// How many digits after the point it is written with.
    #[serde(default)]
    pub decimals: u8,
    /// How a hand, or the weather, sets it while it runs.
    #[serde(default)]
    pub hand: Option<Hand>,
    /// The values that are offered to whoever chooses it, where it is chosen
    /// from a few.
    #[serde(default)]
    pub values: Vec<f64>,
    /// Whether any other can be written beside them.
    #[serde(default)]
    pub typed: bool,
}

/// How a setting is reached while it runs.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hand {
    /// What a visitor of the bench reads beside it.
    pub name: Both,
    /// From where to where it goes, where that is not all it can be.
    #[serde(default)]
    pub reach: Option<[f64; 2]>,
    /// How much it goes at a time, in what it is written in.
    #[serde(default = "one")]
    pub step: f64,
    /// What it is at one end and at the other, in words: `Dark` and `Bright`,
    /// `Off` and `On`.
    #[serde(default)]
    pub ends: Option<[Both; 2]>,
    /// What a person says of doing it: `when I turn`.
    #[serde(default)]
    pub when: Option<Both>,
    /// Whether a click on the part itself changes it to the other.
    #[serde(default)]
    pub by_click: bool,
}

fn one() -> f64 {
    1.0
}

impl Named {
    /// Whether it says a name for all the part can be. `what` is what it is in
    /// the file.
    pub(crate) fn check(
        &self,
        what: &str,
        choices: &[Choice],
        is_written: &dyn Fn(&str) -> bool,
    ) -> Result<(), String> {
        let Some(names) = &self.name else {
            let told = self.names.keys().map(String::as_str);
            let mut chosen: Vec<&str> = match choices {
                [only] => only.of.iter().map(|one| one.is.as_str()).collect(),
                _ => Vec::new(),
            };
            chosen.sort_unstable();
            return if !chosen.is_empty() && told.eq(chosen) {
                Ok(())
            } else {
                Err(format!(
                    "`{what}` has its `name`, or its `names` by all its only choice can be"
                ))
            };
        };
        let mut names = names.iter();
        names.try_for_each(|name| check_filled(name, is_written))
    }
}

impl Range {
    /// Whether it is a value the part is picked with, such as its resistance.
    pub fn is_measured(&self) -> bool {
        matches!(
            self.unit,
            Some(Unit::Ohm | Unit::Farad | Unit::Henry | Unit::Volt)
        )
    }

    /// From where to where a hand takes it, where it goes little by little.
    pub fn reach(&self) -> Option<[f64; 2]> {
        let all = || Some([self.from?, self.to?]);
        self.hand.as_ref()?.reach.or_else(all)
    }

    /// The two things it can be, in words, where that is what a hand sets.
    pub fn ends(&self) -> Option<&[Both; 2]> {
        let hand = self.hand.as_ref()?;
        hand.ends
            .as_ref()
            .filter(|_| self.unit == Some(Unit::YesOrNo))
    }

    /// Whether what is said of how it is set goes together.
    fn check_hand(&self) -> Result<(), String> {
        let wrong = |what: &str| Err(format!("`{}`: {what}", self.name));
        if self.values.iter().any(|value| self.check(*value).is_err()) {
            return wrong("one of its `values` is more or less than it can be");
        }
        let Some(hand) = &self.hand else {
            return Ok(());
        };
        if self.rest.is_none() {
            return wrong("what a hand sets has a `rest`: what it is at when nobody touches it");
        }
        match self.unit {
            Some(Unit::YesOrNo) if hand.ends.is_none() => {
                return wrong("a yes or no has its two `ends`, such as off and on");
            }
            Some(Unit::YesOrNo | Unit::Clicks) => {}
            _ if hand.by_click => return wrong("only a yes or no changes `by_click`"),
            _ => match self.reach() {
                Some([from, to]) if from < to => {}
                _ => return wrong("it has to be known from where to where a hand takes it"),
            },
        }
        if hand.step.is_nan() || hand.step <= 0.0 {
            return wrong("a `step` is above 0");
        }
        Ok(())
    }

    /// A value of it, as a file has it.
    fn written(&self, at: f64) -> String {
        match self.unit {
            Some(Unit::Date) => date::written(at),
            _ => at.to_string(),
        }
    }

    /// What it takes, in words: `from 0 to 1`, `above 0`. `None` where it takes
    /// anything.
    pub fn told(&self) -> Option<String> {
        let written = |at| self.written(at);
        match (self.from, self.to, self.above) {
            (Some(from), Some(to), _) => Some(format!("from {} to {}", written(from), written(to))),
            (.., Some(above)) => Some(format!("above {above}")),
            _ => None,
        }
    }

    /// Whether it can be at `value`.
    ///
    /// # Errors
    ///
    /// Returns what it takes, when it cannot.
    pub fn check(&self, value: f64) -> Result<(), String> {
        let is_within = match (self.from, self.to, self.above) {
            (Some(from), Some(to), _) => (from..=to).contains(&value),
            (.., Some(above)) => value.is_finite() && value > above,
            _ => true,
        };
        if is_within {
            return Ok(());
        }
        let takes = self.told().unwrap_or_default();
        let not = self.written(value);
        Err(format!("`{}` is {takes}, not {not}", self.name))
    }
}

/// A way current takes inside a part.
#[derive(Debug, Clone)]
pub struct Branch {
    /// What it does to a current.
    pub how: How,
    /// What it is in the circuit.
    pub is: Element,
    /// Whether it is closed with nobody's hand on it, where it is a contact.
    pub closed: Formula,
    /// Whether it lets by more than a pin should take, now or once a hand or a
    /// coil closes it.
    pub strong: Formula,
}

/// How much a part takes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Limits {
    /// The most current a branch of it takes before it burns, where that is
    /// what usually goes wrong.
    pub amperes: Option<Formula>,
    /// Whether it stands that all the time and more for a moment: what burns
    /// it is the heat, and not a peak.
    pub by_heat: bool,
    /// The most it is fed with, in volts, where it is a module that stands
    /// more than what works at 5 V does.
    pub volts: Option<f64>,
    /// The most it turns into heat all the time, in watts, as it is on a
    /// breadboard: with no heat sink.
    pub watts: Option<f64>,
}

/// How a part stands on the table.
// Each is a thing to say of its own, and most parts say none.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stands {
    /// Whether it is beside the breadboard, joined to it by a cable.
    #[serde(default)]
    pub apart: bool,
    /// The holes of a breadboard its legs go in.
    pub holes: Holes,
    /// How many holes there are from one row of its legs to the other on the
    /// real one, when it goes over the gap. Here it is always the three of the
    /// gap, and a circuit board has to have them where they are.
    #[serde(default)]
    pub rows: Option<u8>,
    /// When a hand puts it in: from 0, what only fits across the gap, by the
    /// height, to 5, what stands beside the breadboard.
    pub placed: u8,
    /// What a wire needs at its end to hold on to a leg of it that is not in a
    /// breadboard.
    #[serde(default)]
    pub wire_ends_in: Tip,
    /// Whether one side of it is the one to look at, when it is on the
    /// breadboard. What stands beside it always has one.
    #[serde(default)]
    pub front: bool,
    /// Whether that side is one to read, or to press, which is no use upside
    /// down.
    #[serde(default)]
    pub read: bool,
    /// Whether its size goes by what it is set to.
    #[serde(default)]
    pub grows: bool,
    /// What it has on a real table, where that is more than its legs here.
    #[serde(default)]
    pub real_legs: Option<RealLegs>,
}

/// How the legs of a part go into a breadboard.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holes {
    /// Two, so many holes apart, any way around.
    Pair(u8),
    /// Two, on both sides of the gap and two columns apart: opposite corners
    /// of a part of four legs.
    Gap,
    /// All of them side by side.
    Row,
    /// On both sides of the gap: the columns of those in front and of those
    /// behind, counting from the left.
    Across(Vec<u8>, Vec<u8>),
    /// A chip over the gap, half of them on each side: the first in front on
    /// the left, and around against the clock, as a chip counts them.
    Chip,
}

impl Holes {
    /// Whether so many legs can go in like this.
    fn check(&self, legs: usize) -> Result<(), String> {
        let is_so = match self {
            Self::Pair(apart) => legs == 2 && (1..=20).contains(apart),
            Self::Gap => legs == 2,
            Self::Row => legs <= 20,
            Self::Across(front, back) => {
                let is_far = front.iter().chain(back).any(|column| *column > 20);
                front.len() + back.len() == legs && !is_far
            }
            Self::Chip => legs >= 4 && legs.is_multiple_of(2),
        };
        if is_so {
            Ok(())
        } else {
            Err(format!("its {legs} legs do not go in `holes` like that"))
        }
    }
}

/// The legs of a part on a real table, where it has more of them than it has
/// here, joined in twos or to nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RealLegs {
    /// Two on each side of the gap: each leg here is two there.
    FourAcross,
    /// Three in a line, and the third joined to nothing.
    ThreeInLine,
}

/// What is said of a part where it is not what is said of most. `{part}` is
/// what the person calls it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Words {
    /// That it is the wrong way around.
    pub backwards: Option<Both>,
    /// The same, for who has it on a table: `{part}` is what it is called, and
    /// `{1}` and `{2}` where its first two legs go.
    pub turned: Option<Both>,
    /// What each of its legs is called there, where that is not the name that
    /// is printed by it.
    pub legs: Vec<Both>,
    /// Why that is wrong.
    pub why_backwards: Option<Both>,
    /// How to put it right.
    pub turn_it: Option<Both>,
    /// Where the resistor it misses goes.
    pub resist_it: Option<Both>,
    /// How to feed it, where a pin was meant to.
    pub feed_it: Option<Both>,
    /// What to do before another goes in the place of one that burned.
    pub replace_it: Option<Both>,
    /// That it did what it is there to do.
    pub does_it: Option<Both>,
    /// That nobody tried it yet.
    pub untried: Option<Both>,
    /// How to try it.
    pub try_it: Option<Both>,
    /// What to look at in the program, where it is told something and shows
    /// nothing.
    pub write_it: Option<Both>,
}

/// What is told to whoever puts a part in its place.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    /// Something to know.
    Note(Both),
    /// Something that goes wrong if it is not known, which is told first.
    Care(Both),
    /// The bands it is told from others by, of the setting with this name.
    Bands(String),
    /// Whether this, which is on its front, looks at the person.
    Front(Both),
    /// To which side the notch over its first pin goes.
    Notch,
    /// Where the point of a digit goes.
    Point,
    /// Where its [`RealLegs`] go.
    Legs,
}

/// The file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    format: u32,
    id: String,
    letter: String,
    #[serde(default)]
    alike: bool,
    #[serde(default)]
    unsigned: bool,
    coil: Option<[Which; 2]>,
    asked_by: Option<Which>,
    #[serde(default)]
    remembers: bool,
    legs: Vec<Leg>,
    branches: Vec<WrittenBranch>,
    takes_by: Option<usize>,
    reversed: Option<Reversed>,
    i2c: Option<WrittenBus>,
    #[serde(default)]
    must_join: Vec<WrittenGroup>,
    deeds: Vec<WrittenDeed>,
    #[serde(default)]
    settings: Vec<Range>,
    #[serde(default)]
    choices: Vec<Choice>,
    presses: Option<usize>,
    #[serde(default)]
    keys: WrittenKeys,
    #[serde(default)]
    shows: Vec<Shows>,
    #[serde(default)]
    bits: Vec<Which>,
    #[serde(default)]
    words: Words,
    shopping: Named,
    #[serde(default)]
    limits: Limits,
    stands: Stands,
    #[serde(default)]
    assembly: Vec<Note>,
    code: Option<code::Written>,
    #[serde(default)]
    inside: WrittenInside,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenInside {
    points: Vec<String>,
    #[serde(default)]
    branches: Vec<WrittenBranch>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenBranch {
    between: [Which; 2],
    how: How,
    #[serde(default)]
    ohms: Option<Formula>,
    #[serde(default)]
    farads: Option<Formula>,
    #[serde(default)]
    henries: Option<Formula>,
    #[serde(default)]
    junction: Option<Junction>,
    #[serde(default)]
    transistor: Option<Transistor>,
    steered: Option<steered::Written>,
    drop: Option<f64>,
    amperes: Option<f64>,
    #[serde(default)]
    closed: Formula,
    #[serde(default)]
    strong: Formula,
}

/// One letter for each branch that a key closes, or what is printed on each key
/// of a part whose code hears them.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "`keys` is a letter for each branch, or `names` and how many are `across`"
)]
enum WrittenKeys {
    Letters(String),
    Heard(Printed),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Printed {
    names: Vec<String>,
    across: usize,
}

impl Default for WrittenKeys {
    fn default() -> Self {
        Self::Letters(String::new())
    }
}

impl WrittenKeys {
    /// How many keys of a membrane are in a row.
    const ACROSS: usize = 4;

    fn read(self, branches: &[WrittenBranch], has_code: bool) -> Result<Keypad, String> {
        let keys = match self {
            Self::Letters(letters) => Keypad {
                names: letters.chars().map(String::from).collect(),
                across: Self::ACROSS,
                is_heard: false,
            },
            Self::Heard(Printed { names, across }) => Keypad {
                names,
                across,
                is_heard: true,
            },
        };
        if !keys.is_heard {
            if keys.len() > branches.len() {
                return Err(format!(
                    "it has more `keys` than its {} branches",
                    branches.len()
                ));
            }
            return Ok(keys);
        }
        if !has_code {
            return Err("`keys` with `names` are for a part with `code`, which hears them".into());
        }
        if branches.iter().any(|branch| branch.how == How::Contact) {
            return Err("its code hears its `keys`, or they close contacts: not both".into());
        }
        if !(1..=Keypad::MOST).contains(&keys.len()) {
            return Err(format!("`keys` has 1 to {} `names`", Keypad::MOST));
        }
        if !(1..=keys.len()).contains(&keys.across) {
            return Err("`across` is how many `keys` are in a row".into());
        }
        for (n, name) in keys.names.iter().enumerate() {
            let is_short = (1..=Keypad::LETTERS).contains(&name.chars().count());
            if !is_short || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err(format!(
                    "the name of a key has 1 to {} letters and no space, not `{name}`",
                    Keypad::LETTERS
                ));
            }
            if keys.named(name) != Some(n) {
                return Err(format!("two `keys` are called `{name}`"));
            }
        }
        Ok(keys)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenBus {
    /// As people write it, such as `0x3C`.
    address: String,
    sda: Which,
    scl: Which,
    /// What each leg that changes the address adds to it, by its name.
    #[serde(default)]
    adds: BTreeMap<String, u8>,
}

/// The most legs that change an address: seven would make more than there are.
const ADDS: usize = 6;

impl WrittenBus {
    fn read(&self, legs: &[Leg]) -> Result<OnBus, String> {
        let number = self.address.strip_prefix("0x");
        let address = number.and_then(|number| u8::from_str_radix(number, 16).ok());
        let Some(address) = address.filter(|address| (0x08..0x78).contains(address)) else {
            return Err(format!(
                "an address on I²C is from 0x08 to 0x77, not `{}`",
                self.address
            ));
        };
        let (sda, scl) = (self.sda.among(legs)?, self.scl.among(legs)?);
        if self.adds.len() > ADDS {
            return Err(format!("{ADDS} legs at most add to an address on I²C"));
        }
        let mut adds: Vec<(usize, u8)> = Vec::new();
        for (name, more) in &self.adds {
            let leg = Which::Name(name.clone()).among(legs)?;
            if leg == sda || leg == scl {
                return Err(format!(
                    "`{name}` is a wire of the bus, and adds to no address"
                ));
            }
            adds.push((leg, *more));
        }
        // Each leg high or low, in all the ways there are.
        let mut all = BTreeSet::new();
        for high in 0_u32..1 << adds.len() {
            let legs = adds.iter().enumerate();
            let more = legs.filter(|(n, _)| high >> n & 1 == 1);
            let sum: u32 = more.map(|(_, (_, more))| u32::from(*more)).sum();
            let sum = u32::from(address) + sum;
            if !(0x08..0x78).contains(&sum) {
                return Err(format!(
                    "an address on I²C is from 0x08 to 0x77, and `adds` takes it to 0x{sum:02X}"
                ));
            }
            if !all.insert(sum) {
                return Err(format!("`adds` makes the address 0x{sum:02X} in two ways"));
            }
        }
        Ok(OnBus {
            address,
            adds,
            sda,
            scl,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenGroup {
    #[serde(default)]
    when: Vec<Which>,
    #[serde(default)]
    all: Vec<Which>,
    #[serde(default)]
    any: Vec<Which>,
    #[serde(default)]
    or_to: Vec<Which>,
}

impl WrittenGroup {
    fn read(&self, legs: &[Leg]) -> Result<Group, String> {
        let read = |some: &[Which]| -> Result<Vec<usize>, String> {
            some.iter().map(|leg| leg.among(legs)).collect()
        };
        Ok(Group {
            when: read(&self.when)?,
            all: read(&self.all)?,
            any: read(&self.any)?,
            or_to: read(&self.or_to)?,
        })
    }
}

/// A leg, by its name or by its place, counted from 1.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Which {
    Place(usize),
    Name(String),
}

impl Which {
    pub(crate) fn among(&self, legs: &[Leg]) -> Result<usize, String> {
        match self {
            Self::Place(n) if (1..=legs.len()).contains(n) => Ok(n - 1),
            Self::Place(n) => Err(format!("there is no leg {n}: it has {}", legs.len())),
            Self::Name(name) => {
                let mut named = (0..legs.len()).filter(|n| legs[*n].name == *name);
                match (named.next(), named.next()) {
                    (Some(leg), None) if !name.is_empty() => Ok(leg),
                    (Some(_), Some(_)) => Err(format!(
                        "more than one leg is called `{name}`: say which by its place, from 1"
                    )),
                    _ => Err(format!("no leg is called `{name}`")),
                }
            }
        }
    }
}

/// What a branch may be between, and go by.
struct Around<'a> {
    legs: &'a [Leg],
    points: &'a [String],
    is_number: &'a dyn Fn(&str) -> bool,
    choice: &'a dyn Fn(&str) -> Option<Vec<String>>,
}

/// A point inside a part, as if it were a leg.
fn point(name: &str) -> Leg {
    Leg {
        name: name.to_owned(),
        pushes: true,
        ..Leg::default()
    }
}

impl Around<'_> {
    /// What each of these is, between these `ends`.
    fn read(
        &self,
        written: Vec<WrittenBranch>,
        ends: &[(usize, usize)],
    ) -> Result<Vec<Branch>, String> {
        let all: Vec<Leg> = self
            .legs
            .iter()
            .cloned()
            .chain(self.points.iter().map(|name| point(name)))
            .collect();
        let places = Places {
            find: &|which| which.among(&all),
            pushes: &|leg| all[leg].pushes,
        };
        let mut branches: Vec<Branch> = Vec::new();
        for (n, branch) in written.into_iter().enumerate() {
            let wrong = |what: String| format!("branch {}: {what}", n + 1);
            let steered = branch.steered.map(|steered| steered.read(ends[n], &places));
            let is_steered = steered.is_some() || branch.drop.is_some() || branch.amperes.is_some();
            let reach = is_steered.then(|| Reach::read(branch.drop, branch.amperes));
            let told = Told {
                ohms: branch.ohms,
                farads: branch.farads,
                henries: branch.henries,
                junction: branch.junction,
                transistor: branch.transistor,
                steered: steered.transpose().map_err(wrong)?,
                reach: reach.transpose().map_err(wrong)?,
            };
            let before = branches.last().map(|branch| &branch.is);
            let is = told.read(branch.how, before, self.is_number, self.choice);
            branches.push(Branch {
                how: branch.how,
                is: is.map_err(wrong)?,
                closed: branch.closed,
                strong: branch.strong,
            });
        }
        for (n, branch) in branches.iter().enumerate() {
            let wrong = |what: &str| Err(format!("branch {}: {what}", n + 1));
            match &branch.is {
                // The two branches of a transistor share its emitter, or its
                // source.
                Element::Transistor(_) | Element::Field(_) => {
                    let is_field = matches!(branch.is, Element::Field(_));
                    let next = branches.get(n + 1).map(|next| (next.how, &next.is));
                    let is_next = match next {
                        Some((_, Element::Base)) => true,
                        Some((How::Holds, _)) => is_field,
                        _ => false,
                    };
                    if !(is_next && ends[n + 1].1 == ends[n].1) {
                        return wrong(if is_field {
                            "after a transistor comes its gate, which `holds`, to the same source"
                        } else {
                            "after a transistor comes its base, to the same emitter"
                        });
                    }
                }
                // What a leg gives comes before what it takes.
                Element::Shares(_) => {
                    let (given, taken) = (ends[n - 1], ends[n]);
                    let leg = match &branches[n - 1].is {
                        Element::Steered(steered, _) => Some(steered.leg),
                        _ => None,
                    };
                    if leg != Some(given.1) || given.1 != taken.0 {
                        return wrong(
                            "what a `steered` leg takes comes after what it gives, and from the same leg",
                        );
                    }
                }
                _ => {}
            }
        }
        Ok(branches)
    }

    /// What is in it that no leg reaches.
    fn inside(&self, written: Vec<WrittenBranch>) -> Result<Inside, String> {
        let wrong = |what: String| format!("`inside`: {what}");
        let all: Vec<Leg> = self
            .legs
            .iter()
            .cloned()
            .chain(self.points.iter().map(|name| point(name)))
            .collect();
        if self.points.len() > INSIDE || all.len() > LEGS {
            return Err(wrong(format!(
                "a part has up to {INSIDE} points inside, and {LEGS} with its legs"
            )));
        }
        for (n, name) in self.points.iter().enumerate() {
            let is_plain = (1..=NAME).contains(&name.chars().count());
            if !is_plain
                || all[..self.legs.len() + n]
                    .iter()
                    .any(|leg| leg.name == *name)
            {
                return Err(wrong(format!(
                    "`{name}` is no name for a point, or there is one"
                )));
            }
        }
        let mut ends = Vec::new();
        for branch in &written {
            let [from, to] = [0, 1].map(|end| branch.between[end].among(&all));
            let (from, to) = (from.map_err(wrong)?, to.map_err(wrong)?);
            if from == to {
                return Err(wrong("a branch goes from a point to itself".into()));
            }
            // A contact is closed by a hand, a light is seen, and what a module
            // takes is counted: none of that is inside.
            let is_hidden = match branch.how {
                How::Pushes => branch.amperes.is_some(),
                How::Resists | How::Metal | How::Holds | How::Diode | How::Channel => true,
                How::Contact | How::Light | How::Supply => false,
            };
            if !is_hidden {
                return Err(wrong(
                    "what a hand, an eye or the supply reaches is in `branches`".into(),
                ));
            }
            ends.push((from, to));
        }
        let branches = self.read(written, &ends).map_err(wrong)?;
        Ok(Inside {
            points: self.points.to_vec(),
            branches,
            ends,
        })
    }
}

impl Package {
    /// Reads the files of a part.
    ///
    /// The names of the legs are kept for as long as the program runs, so that
    /// what is said of a part can be passed around freely: whoever reads parts
    /// has to read each once.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it, for whoever wrote it.
    pub fn read(files: &Files) -> Result<Self, String> {
        let package = Self::read_even_blank(files)?;
        if package.branches.is_empty() {
            return Err("nothing is between its legs: `branches` is empty".into());
        }
        if package.deeds.is_empty() {
            return Err("it says nothing that it is there to do: `deeds` is empty".into());
        }
        Ok(package)
    }

    /// The same, of one that may have nothing between its legs.
    pub(crate) fn read_even_blank(files: &Files) -> Result<Self, String> {
        let written: Written =
            serde_json::from_str(files.part).map_err(|wrong| wrong.to_string())?;
        if written.format != FORMAT {
            return Err(format!(
                "it is in the format {}, and this reads {FORMAT}",
                written.format
            ));
        }
        let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        if !(1..=NAME).contains(&written.id.len()) || !written.id.chars().all(is_plain) {
            return Err(format!(
                "`id` is up to {NAME} small letters, digits and `_`, not `{}`",
                written.id
            ));
        }
        let legs = written.legs;
        if !(1..=LEGS).contains(&legs.len()) {
            return Err(format!("a part has 1 to {LEGS} legs, not {}", legs.len()));
        }
        let is_long = |name: &str| name.chars().count() > NAME;
        if is_long(&written.letter) || legs.iter().any(|leg| is_long(&leg.name)) {
            return Err(format!("a name is up to {NAME} letters"));
        }
        let (settings, choices) = (written.settings.len(), written.choices.len());
        if settings > MOST_SETTINGS || choices > MOST_CHOICES {
            return Err(format!(
                "a part has up to {MOST_SETTINGS} `settings` and {MOST_CHOICES} `choices`, not \
                 {settings} and {choices}"
            ));
        }
        let mut ends = Vec::new();
        for (n, branch) in written.branches.iter().enumerate() {
            let wrong = |what: String| format!("branch {}: {what}", n + 1);
            let from = branch.between[0].among(&legs).map_err(wrong)?;
            let to = branch.between[1].among(&legs).map_err(wrong)?;
            if from == to {
                return Err(wrong("it goes from a leg to itself".into()));
            }
            ends.push((from, to));
        }
        let shining = shining(&written.branches)?;
        let lights = if shining.start == 0 { shining.end } else { 0 };
        let taking = written.takes_by.unwrap_or(lights.max(1));
        if !ends.is_empty() && !(1..=ends.len()).contains(&taking) {
            return Err(format!(
                "`takes_by` is from 1 to its {} branches, not {taking}",
                ends.len()
            ));
        }
        let mut deeds: Vec<(Deed, Vec<Need>)> = Vec::new();
        for deed in written.deeds {
            let deed = deed.read(&legs, ends.len())?;
            if deeds.iter().any(|(known, _)| *known == deed.0) {
                return Err(format!("`{}` is told twice", deed.0.tag()));
            }
            deeds.push(deed);
        }
        let must_join = if written.must_join.is_empty() {
            vec![Group {
                all: (0..legs.len()).collect(),
                ..Group::default()
            }]
        } else {
            let groups = written.must_join.iter().map(|group| group.read(&legs));
            groups.collect::<Result<_, _>>()?
        };
        let (settings, choices) = (written.settings, written.choices);
        settings.iter().try_for_each(Range::check_hand)?;
        let is_written = |name: &str| {
            let is_told = |range: &Range| range.is_measured() || range.unit == Some(Unit::Ampere);
            let mut told = settings.iter().filter(|range| is_told(range));
            told.any(|range| range.name == name) || choices.iter().any(|choice| choice.name == name)
        };
        let symbol = Symbol::read(files.symbol, &legs, &is_written)
            .map_err(|wrong| format!("symbol.json: {wrong}"))?;
        written.stands.holes.check(legs.len())?;
        if let Some(rows) = written.stands.rows {
            let is_over = matches!(written.stands.holes, Holes::Across(..) | Holes::Chip);
            if !is_over || !(3..=12).contains(&rows) {
                return Err("`rows` is from 3 to 12, of a part that goes over the gap".into());
            }
        }
        let choice = |name: &str| {
            let choice = choices.iter().find(|choice| choice.name == name)?;
            Some(choice.of.iter().map(|one| one.is.clone()).collect())
        };
        let known = Known {
            legs: legs.len(),
            is_apart: written.stands.apart,
            is_number: &|name| settings.iter().any(|range| range.name == name),
            choice: &choice,
            seen: std::cell::RefCell::default(),
        };
        let drawing = Drawing::read(files.drawing, &known)
            .map_err(|wrong| format!("drawing.json: {wrong}"))?;
        let is_branch = |branch: &usize| (1..=ends.len()).contains(branch);
        if written.presses.is_some_and(|branch| !is_branch(&branch)) {
            return Err(format!("`presses` is one of its {} branches", ends.len()));
        }
        let keys = written
            .keys
            .read(&written.branches, written.code.is_some())?;
        if keys.is_heard && ![0, keys.len()].contains(&drawing.keys()) {
            return Err(format!(
                "drawing.json: it has {} `keys`, and {} `pressed` with a `key`: all or none",
                keys.len(),
                drawing.keys()
            ));
        }
        let by_wires = |(_, needs): &(Deed, Vec<Need>)| needs.contains(&Need::Keys);
        if keys.is_heard && deeds.iter().any(by_wires) {
            return Err("a need of `keys` is for those between its legs".into());
        }
        let is_banded = |note: &Note| match note {
            Note::Bands(name) => settings.iter().any(|range| range.name == *name),
            Note::Legs => written.stands.real_legs.is_some(),
            _ => true,
        };
        if !written.assembly.iter().all(is_banded) {
            return Err("`assembly` has `bands` of a setting, and `legs` with `real_legs`".into());
        }
        written.shopping.check("shopping", &choices, &is_written)?;
        let guide = guide::Known {
            legs: &legs,
            branches: ends.len(),
            has_bits: !written.bits.is_empty(),
            has_ends: settings.iter().any(|range| range.ends().is_some()),
            choices: &choices,
            is_setting: &|name| settings.iter().any(|range| range.name == name),
        };
        let guide = Guide::read(files.guide, files.practice, &guide)
            .map_err(|wrong| format!("guide.json: {wrong}"))?;
        let coil = written.coil.as_ref();
        let coil = coil.map(|[from, to]| Ok::<_, String>([from.among(&legs)?, to.among(&legs)?]));
        let coil = coil.transpose()?;
        let bits = written.bits.iter().map(|leg| leg.among(&legs));
        let bits = bits.collect::<Result<_, _>>()?;
        let i2c = written.i2c.map(|bus| bus.read(&legs)).transpose()?;
        let is_number = |name: &str| settings.iter().any(|range| range.name == name);
        let around = Around {
            legs: &legs,
            points: &written.inside.points,
            is_number: &is_number,
            choice: &choice,
        };
        let branches = around.read(written.branches, &ends)?;
        let inside = around.inside(written.inside.branches)?;
        let code = written.code;
        let code = code.map(|code| {
            // It reaches what is inside as it does a leg.
            let mut all = legs.clone();
            all.extend(inside.points.iter().map(|name| point(name)));
            let mut code = code.read(files.code, &all, i2c.as_ref())?;
            code.keys = keys.is_heard;
            Ok::<_, String>(code)
        });
        let code = code
            .transpose()
            .map_err(|wrong| format!("`code`: {wrong}"))?;
        if written
            .limits
            .watts
            .is_some_and(|watts| !(1e-3..=1e3).contains(&watts))
        {
            return Err("`limits`: its `watts` are from 0.001 to 1000".into());
        }
        Ok(Self {
            id: written.id,
            is_missing: false,
            unread: serde_json::Map::new(),
            letter: written.letter,
            is_alike: written.alike,
            is_unsigned: written.unsigned,
            coil,
            asked_by: written.asked_by.map(|leg| leg.among(&legs)).transpose()?,
            remembers: written.remembers,
            names: legs.iter().map(|leg| kept(&leg.name)).collect(),
            outputs: (0..legs.len()).filter(|n| legs[*n].pushes).collect(),
            heavy: (0..legs.len()).filter(|n| legs[*n].heavy).collect(),
            reversed: written.reversed,
            i2c,
            code,
            inside,
            must_join,
            deeds,
            settings,
            choices,
            symbol,
            drawing,
            presses: written.presses.map(|branch| branch - 1),
            keys,
            shows: written.shows,
            bits,
            words: written.words,
            shopping: written.shopping,
            guide,
            assembly: written.assembly,
            legs,
            branches,
            ends,
            lights,
            shining,
            taking,
            limits: written.limits,
            stands: written.stands,
        })
    }

    /// What each way that a hand changes comes to, in ohms, with these
    /// settings: a light sensor by the light, a switch by how it is left.
    /// Nothing where they make no sense.
    pub fn moved(&self, settings: &[Setting]) -> Vec<(usize, f64)> {
        let mut all = Vec::new();
        let branches = self.branches.iter().chain(&self.inside.branches);
        for (n, branch) in branches.enumerate() {
            let is_moved = self.is_by_hand(branch);
            let Some(ohms) = branch.is.ohms(settings).filter(|_| is_moved) else {
                continue;
            };
            let is_open = branch.how == How::Contact && !branch.closed.holds(settings);
            all.push((n, if is_open { OPEN } else { ohms }));
        }
        let is_there = |range: &Range| {
            let at = settings.iter().find(|(name, _)| *name == range.name);
            range.rest.is_none() || at.is_some_and(|(_, at)| range.check(*at).is_ok())
        };
        let is_some = |(_, ohms): &(usize, f64)| ohms.is_finite() && *ohms > 0.0;
        if self.settings.iter().all(is_there) && all.iter().all(is_some) {
            all
        } else {
            Vec::new()
        }
    }

    /// What is added to what steers each of its legs that go by what a hand
    /// changes, in volts, with these settings: by its branch, those inside
    /// after the others.
    pub fn aims(&self, settings: &[Setting]) -> Vec<(usize, f64)> {
        let all = self.branches.iter().chain(&self.inside.branches);
        let aims = all.enumerate().filter_map(|(n, branch)| {
            let volts = match &branch.is {
                Element::Steered(steered, _) if self.is_by_hand(branch) => &steered.volts,
                _ => return None,
            };
            Some((n, volts.with(settings)))
        });
        aims.filter(|(_, volts)| volts.is_finite()).collect()
    }

    /// Whether what a way through it is goes by this setting.
    pub fn is_felt(&self, setting: &str) -> bool {
        let all = self.branches.iter().chain(&self.inside.branches);
        all.into_iter().any(|branch| {
            branch.is.goes_by(|name| name == setting)
                || branch.closed.names().any(|name| name == setting)
        })
    }

    /// Whether a hand changes what this way of it is.
    pub fn is_moved(&self, branch: usize) -> bool {
        let mut all = self.branches.iter().chain(&self.inside.branches);
        all.nth(branch)
            .is_some_and(|branch| self.is_by_hand(branch))
    }

    fn is_by_hand(&self, branch: &Branch) -> bool {
        let is_by_hand = |name: &str| {
            let mut all = self.settings.iter();
            all.any(|range| range.name == name && range.rest.is_some())
        };
        branch.is.goes_by(is_by_hand) || branch.closed.names().any(is_by_hand)
    }

    /// The ways through it that `is` tells, each from one leg to another.
    pub fn ways(&self, is: impl Fn(&Branch) -> bool) -> Vec<(usize, usize)> {
        let all = self.branches.iter().zip(&self.ends);
        all.filter(|(branch, _)| is(branch))
            .map(|(_, ends)| *ends)
            .collect()
    }

    /// Whether what is written on it is on a screen, and not made of its
    /// lights.
    pub fn has_screen(&self) -> bool {
        self.lights == 0 && self.shows.contains(&Shows::Text)
    }

    /// Whether it says something only once something happens in front of it,
    /// which is not a contact that a hand closes.
    pub fn waits(&self) -> bool {
        let is_set = |range: &Range| range.rest.is_some() && range.unit == Some(Unit::YesOrNo);
        self.settings.iter().any(is_set) && !self.is_contact()
    }

    /// Whether it has a + and a −, one at each end.
    pub fn is_polar(&self) -> bool {
        self.names == ["+", "-"]
    }

    /// Whether one side of it is the one to look at.
    pub fn has_front(&self) -> bool {
        self.stands.apart || self.stands.front
    }

    /// The leg that is the gate of its field-effect transistor, where it is
    /// one, with that of its source and the voltage it opens at.
    pub fn gate(&self) -> Option<(usize, usize, f64)> {
        let Element::Field(field) = self.branches.first()?.is else {
            return None;
        };
        let (gate, source) = *self.ends.get(1)?;
        Some((gate, source, field.threshold))
    }

    /// Whether it is a contact that a hand closes, and nothing else.
    pub fn is_contact(&self) -> bool {
        matches!(self.branches.as_slice(), [only] if only.how == How::Contact)
    }

    /// How many things of it a finger holds down: one of a button, and each key
    /// of what has many.
    pub fn buttons(&self) -> usize {
        if self.keys.is_empty() {
            usize::from(self.presses.is_some())
        } else {
            self.keys.len()
        }
    }

    /// Whether it only fills up and gives back.
    pub fn is_store(&self) -> bool {
        self.branches.iter().all(|way| way.how == How::Holds)
    }

    /// Whether it looks and works the same from both ends where it is plugged:
    /// there is no side to choose.
    pub fn is_the_same_around(&self) -> bool {
        self.is_alike && self.stands.holes == Holes::Gap
    }

    /// Whether its legs are on both sides of the gap, some here and some there.
    pub fn is_two_sided(&self) -> bool {
        matches!(self.stands.holes, Holes::Across(..) | Holes::Chip)
    }

    /// Whether it has two legs and nothing but a resistance between them that is
    /// the same all the time.
    pub fn is_plain_resistor(&self) -> bool {
        let resists =
            |branch: &Branch| matches!((branch.how, &branch.is), (How::Resists, Element::Ohms(_)));
        self.is_seen_through()
            && self.branches.iter().all(resists)
            && self.settings.iter().all(|range| range.rest.is_none())
    }

    /// Whether current goes through it one way only, and it goes in the
    /// breadboard either way.
    pub fn has_sides(&self) -> bool {
        let is_one_way = |branch: &Branch| {
            matches!(
                branch.is,
                Element::Junction(_) | Element::Transistor(_) | Element::Field(_)
            )
        };
        !self.is_two_sided() && self.branches.iter().any(is_one_way)
    }

    /// Whether what it looks like changes with this setting.
    pub fn is_drawn_by(&self, setting: &str) -> bool {
        self.drawing.follows.iter().any(|known| known == setting)
    }

    /// The least current it sounds with, for what sounds by itself.
    pub fn sounds_from(&self) -> Option<f64> {
        let mut deeds = self.deeds.iter();
        let (_, needs) = deeds.find(|(deed, _)| *deed == Deed::Sounds)?;
        needs.iter().find_map(|need| match need {
            Need::Current { least, .. } => Some(*least),
            _ => None,
        })
    }

    /// Whether it is one light, on two legs.
    pub fn is_one_light(&self) -> bool {
        self.lights == 1 && self.legs.len() == 2
    }

    /// Whether current goes through it as easily both ways and it is two legs
    /// alone, so that what is past it tells what is on this side.
    pub fn is_seen_through(&self) -> bool {
        let lets_by = |branch: &Branch| matches!(branch.how, How::Resists | How::Contact);
        self.is_alike
            && self.legs.len() == 2
            && self.coil.is_none()
            && self.branches.iter().all(lets_by)
    }

    /// The legs it feeds others by, its + and its −, where that is what it is
    /// there for.
    pub fn feeds(&self) -> Option<(usize, usize)> {
        let ends = self.ends.first().copied();
        ends.filter(|(plus, _)| self.is_module() && self.legs[*plus].pushes)
    }

    /// The most volts a module is fed with. `None` for what is no module, or
    /// feeds itself.
    pub fn most_volts(&self) -> Option<f64> {
        let is_fed = self.is_module() && self.feeds().is_none();
        is_fed.then(|| self.limits.volts.unwrap_or(FED))
    }

    /// The legs it gives a current between, one way or the other, as what
    /// drives a motor does to each of its coils.
    pub fn bridges(&self) -> Vec<(usize, usize)> {
        let mut all = self.ways(|branch| branch.is == Element::Pushes);
        all.retain(|(one, other)| self.legs[*one].pushes && self.legs[*other].pushes);
        all
    }

    /// Whether what goes through it first is what it takes for itself.
    fn is_module(&self) -> bool {
        self.branches.first().is_some_and(|b| b.how == How::Supply)
    }

    /// The most current a branch of it takes, with these settings. `None`
    /// where that is not what goes wrong, or for settings no part has.
    pub fn amperes(&self, settings: &[Setting]) -> Option<f64> {
        let most = self.limits.amperes.as_ref()?.with(settings);
        (most.is_finite() && most > 0.0).then_some(most)
    }
}

/// Which branches shine: the first ones, or in a module the ones right after
/// what it takes for itself.
fn shining(branches: &[WrittenBranch]) -> Result<std::ops::Range<usize>, String> {
    let is_light = |branch: &WrittenBranch| branch.how == How::Light;
    let is_module = branches.first().is_some_and(|b| b.how == How::Supply);
    let many = branches.iter().filter(|b| is_light(b)).count();
    let shining = usize::from(is_module)..usize::from(is_module) + many;
    if branches[shining.clone()].iter().all(is_light) {
        Ok(shining)
    } else if is_module {
        Err("the branches that shine come right after the `supply`".into())
    } else {
        Err("the branches that shine come before the others".into())
    }
}

/// A name for as long as the program runs.
fn kept(name: &str) -> &'static str {
    if name.is_empty() {
        ""
    } else {
        Box::leak(name.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
            "format": 1, "id": "lamp", "letter": "D",
            "legs": [{"name": "+"}, {"name": "-"}, {"name": "-"}],
            "branches": [
                {"between": ["+", 2], "how": "light", "junction": {"volts": 2, "ohms": 5}},
                {"between": [2, 3], "how": "metal"}
            ],
            "deeds": [{"does": "lights", "needs": ["joined", {"current": {"least": 0.001}}]}],
            "shopping": {"name": ["Lamp", "Lâmpada"]},
            "stands": {"holes": "row", "placed": 3}
        }"#;

    const SYMBOL: &str =
        r#"{"kicad": [{"library": "Device", "name": "LED", "footprint": "LED_THT:LED"}]}"#;

    const DRAWING: &str =
        r#"{"body": {"half": [1, 1], "tall": [0, 1]}, "paints": {}, "shapes": []}"#;

    const GUIDE: &str = r#"{
        "name": {"name": ["Lamp", "Lâmpada"]}, "short": "Lamp", "search": "lamp", "shelf": "shows",
        "hint": ["Lights up", "Acende"], "what": ["A lamp.", "Uma lâmpada."],
        "how": ["It lights.", "Ela acende."], "note": "a lamp", "facts": [], "needs": [],
        "practice": ["It blinks.", "Ela pisca."], "wiring": {"rows": []}
    }"#;

    fn read(part: &str) -> Result<Package, String> {
        Package::read(&Files {
            part,
            symbol: SYMBOL,
            drawing: DRAWING,
            guide: GUIDE,
            practice: "void setup() {}",
            code: None,
        })
    }

    fn with(changed: &str, to: &str) -> Result<Package, String> {
        assert!(GOOD.contains(changed), "{changed}");
        read(&GOOD.replacen(changed, to, 1))
    }

    #[test]
    fn a_leg_is_told_by_its_name_or_by_its_place_from_1() {
        let lamp = read(GOOD).unwrap();
        assert_eq!(lamp.ends, [(0, 1), (1, 2)]);
        assert_eq!(lamp.names, ["+", "-", "-"]);
        assert_eq!((lamp.lights, lamp.taking), (1, 1));
        assert_eq!(lamp.shining, 0..1);
        assert_eq!(lamp.ways(|branch| branch.how == How::Metal), [(1, 2)]);
        assert_eq!(lamp.amperes(&[]), None);
    }

    #[test]
    fn a_module_has_lights_right_after_its_supply_and_is_no_light() {
        let takes = "\"supply\", \"ohms\": 1000}, {\"between\": [1, 3], \"how\": \"light\"";
        let module = with("\"light\"", takes).unwrap();
        assert_eq!((module.lights, module.taking), (0, 1));
        assert_eq!(module.shining, 1..2);
    }

    #[test]
    fn a_transistor_has_its_base_or_its_gate_right_after_it() {
        let ways = |first: &str, second: &str| {
            let all = format!(
                r#"{{"between": ["+", 3], "how": "channel", "transistor": {first}}}, {second}"#
            );
            let of = r#"{"between": ["+", 2], "how": "light", "junction": {"volts": 2, "ohms": 5}},
                {"between": [2, 3], "how": "metal"}"#;
            with(of, &all)
        };
        let gated = r#"{"threshold": 2, "ohms": 5, "at": 4.5}"#;
        let based = r#"{"saturation": 1e-14, "gain": 200, "reverse_gain": 3}"#;
        let ideal = r#"{"between": [2, 3], "how": "holds"}"#;
        let real = r#"{"between": [2, 3], "how": "holds", "farads": 5e-11}"#;
        for gate in [ideal, real] {
            let fet = ways(gated, gate).unwrap();
            assert_eq!(fet.gate(), Some((1, 2, 2.0)));
            let Element::Field(field) = fet.branches[0].is else {
                panic!("{:?}", fet.branches[0].is)
            };
            // 2.5 V over its threshold it is 5 Ω.
            assert!((field.steepness() * 2.5 * 5.0 - 1.0).abs() < 1e-12);
        }
        assert_eq!(
            ways(based, r#"{"between": [2, 3], "how": "diode"}"#)
                .unwrap()
                .gate(),
            None
        );
        for (first, second, told) in [
            (gated, r#"{"between": [2, 3], "how": "metal"}"#, "its gate"),
            (
                gated,
                r#"{"between": [3, 2], "how": "holds"}"#,
                "the same source",
            ),
            (gated, r#"{"between": [2, 3], "how": "diode"}"#, "`how`"),
            (based, real, "its base"),
            (based, ideal, "`how`"),
        ] {
            let said = ways(first, second).unwrap_err();
            assert!(said.contains(told), "{second}: {said}");
        }
    }

    #[test]
    fn what_is_wrong_is_told_to_whoever_wrote_it() {
        for (changed, to, told) in [
            ("\"format\": 1", "\"format\": 9", "format 9"),
            ("lamp", "Lamp!", "`id`"),
            ("\"letter\"", "\"leter\"", "leter"),
            ("[\"+\", 2]", "[\"+\", \"-\"]", "more than one leg"),
            ("[\"+\", 2]", "[\"+\", \"A\"]", "no leg is called `A`"),
            ("[\"+\", 2]", "[\"+\", 4]", "no leg 4"),
            ("[\"+\", 2]", "[\"+\", 0]", "no leg 0"),
            ("[\"+\", 2]", "[\"+\", 1]", "itself"),
            ("\"light\"", "\"glows\"", "glows"),
            ("\"light\"", "\"light\", \"strong\": \"ohms <\"", "ohms <"),
            (
                "\"light\"",
                "\"metal\"}, {\"between\": [1, 3], \"how\": \"light\"",
                "shine come before",
            ),
            (
                "\"light\"",
                "\"supply\", \"ohms\": 1000}, {\"between\": [1, 2], \"how\": \"metal\"}, \
                 {\"between\": [1, 3], \"how\": \"light\"",
                "right after",
            ),
            ("\"stands\"", "\"takes_by\": 3, \"stands\"", "`takes_by`"),
            ("\"Lamp\"", "\"{ohms} lamp\"", "ohms"),
            ("\"stands\"", "\"presses\": 3, \"stands\"", "`presses`"),
            ("\"row\"", "\"row\", \"rows\": 6", "`rows`"),
            (
                "\"stands\"",
                "\"assembly\": [\"legs\"], \"stands\"",
                "`real_legs`",
            ),
            ("\"stands\"", "\"keys\": \"123\", \"stands\"", "`keys`"),
            ("\"lights\"", "\"glows\"", "glows"),
            ("0.001", "0.001, \"ways\": 3", "more ways"),
            ("[\"joined\", ", "[", "`joined` first"),
            (
                "{\"current\"",
                "{\"pin\": \"A\"}, {\"current\"",
                "called `A`",
            ),
            (
                "\"stands\"",
                "\"i2c\": {\"address\": \"0x80\", \"sda\": 1, \"scl\": 2}, \"stands\"",
                "0x77",
            ),
            (
                "\"stands\"",
                "\"i2c\": {\"address\": \"0x77\", \"sda\": 2, \"scl\": 3, \"adds\": {\"+\": 1}}, \"stands\"",
                "takes it to 0x78",
            ),
            (
                "\"stands\"",
                "\"i2c\": {\"address\": \"0x20\", \"sda\": 2, \"scl\": 3, \"adds\": {\"+\": 0}}, \"stands\"",
                "0x20 in two ways",
            ),
            (
                "\"stands\"",
                "\"i2c\": {\"address\": \"0x20\", \"sda\": 1, \"scl\": 2, \"adds\": {\"+\": 1}}, \"stands\"",
                "a wire of the bus",
            ),
            (
                "\"stands\"",
                "\"i2c\": {\"address\": \"0x20\", \"sda\": 2, \"scl\": 3, \"adds\": {\"A0\": 1}}, \"stands\"",
                "no leg is called `A0`",
            ),
        ] {
            let wrong = with(changed, to).unwrap_err();
            assert!(wrong.contains(told), "{to}: {wrong}");
        }
    }

    /// A part whose code hears its keys, with one thing of its `part.json` put
    /// another way.
    fn heard(changed: &str, to: &str) -> Result<Package, String> {
        drawn(changed, to, 0)
    }

    /// The same, with so many of its keys in its drawing.
    fn drawn(changed: &str, to: &str, keys: usize) -> Result<Package, String> {
        const PART: &str = include_str!("../tests/remote/parts/remote/part.json");
        assert!(PART.contains(changed), "{changed}");
        let key = r#"{"pressed": {"key": [1, 1, 1], "shapes": []}}"#;
        let shapes = format!("\"shapes\": [{}]", vec![key; keys].join(", "));
        Package::read(&Files {
            part: &PART.replacen(changed, to, 1),
            symbol: include_str!("../tests/remote/parts/remote/symbol.json"),
            drawing: &DRAWING.replace("\"shapes\": []", &shapes),
            guide: GUIDE,
            practice: "void setup() {}",
            code: Some(include_bytes!("../tests/remote/parts/remote/code.wasm")),
        })
    }

    #[test]
    fn a_key_that_the_code_hears_has_a_name_of_its_own() {
        let keys = heard("remote", "remote").unwrap().keys;
        assert!(keys.is_heard);
        assert_eq!((keys.len(), keys.across), (6, 3));
        assert_eq!(keys.named("vol+"), Some(4));
        assert_eq!(keys.named("VOL"), None);
        // With names of more than one letter, a line has them apart.
        assert_eq!(keys.typed("2 OK VOL+"), Some(vec![1, 3, 4]));
        assert_eq!(keys.typed("12"), None);
        assert_eq!(keys.line(), "1 2 3 OK VOL+ CH-");
        // And those of a membrane are typed one after the other.
        let membrane = Keypad {
            names: ["1", "2", "A"].map(String::from).to_vec(),
            across: 4,
            is_heard: false,
        };
        assert_eq!(membrane.typed("2a1"), Some(vec![1, 2, 0]));
        assert_eq!(membrane.typed("2x"), None);
        assert_eq!(membrane.line(), "12A");
    }

    #[test]
    fn keys_that_cannot_be_told_apart_or_found_are_refused() {
        for (changed, to, told) in [
            ("\"CH-\"", "\"vol+\"", "two `keys`"),
            ("\"CH-\"", "\"CHANNEL\"", "1 to 6 letters"),
            ("\"CH-\"", "\"C -\"", "no space"),
            ("\"CH-\"", "\"\"", "1 to 6 letters"),
            ("\"across\": 3", "\"across\": 7", "`across`"),
            ("\"across\": 3", "\"across\": 0", "`across`"),
            ("\"across\": 3", "\"down\": 3", "how many are `across`"),
            ("\"supply\"", "\"contact\"", "not both"),
            ("\"joined\",", "\"joined\", \"keys\",", "between its legs"),
        ] {
            let wrong = heard(changed, to).unwrap_err();
            assert!(wrong.contains(told), "{to}: {wrong}");
        }
        let wrong = with(
            "\"stands\"",
            "\"keys\": {\"names\": [\"OK\"], \"across\": 1}, \"stands\"",
        );
        assert!(wrong.unwrap_err().contains("with `code`"));
        // All of them are in the drawing, or none is.
        assert_eq!(drawn("remote", "remote", 6).unwrap().buttons(), 6);
        let wrong = drawn("remote", "remote", 5).unwrap_err();
        assert!(wrong.contains("6 `keys`, and 5 `pressed`"), "{wrong}");
    }

    #[test]
    fn a_part_can_ask_for_one_of_its_legs_whichever_it_is() {
        let needs = "{\"current\": {\"least\": 0.001}}";
        let either = |legs: &str| with(needs, &format!("{{\"either\": {legs}}}"));
        let lamp = either("[\"+\", 3]").unwrap();
        assert_eq!(lamp.deeds[0].1, [Need::Joined, Need::Either(&[0, 2])]);
        for legs in ["[]", "[\"+\"]", "[\"+\", 2, 1]"] {
            let wrong = either(legs).unwrap_err();
            assert!(wrong.contains("two legs or more"), "{legs}: {wrong}");
        }
        assert!(either("[\"+\", \"A\"]").unwrap_err().contains("`A`"));
    }

    #[test]
    fn a_leg_that_is_high_adds_to_the_address() {
        let bus = "\"i2c\": {\"address\": \"0x68\", \"sda\": 2, \"scl\": 3, \"adds\": {\"+\": 1}}";
        let lamp = with("\"stands\"", &format!("{bus}, \"stands\"")).unwrap();
        let bus = lamp.i2c.unwrap();
        assert_eq!(bus.adds, [(0, 1)]);
        assert_eq!(bus.address_with(|_| false), 0x68);
        assert_eq!(bus.address_with(|leg| leg == 0), 0x69);
    }

    #[test]
    fn of_some_legs_each_is_asked_for_and_of_others_any_one() {
        let relay = Group {
            when: vec![2, 4],
            all: vec![3],
            any: vec![5, 6],
            or_to: vec![],
        };
        assert_eq!(relay.missing(|leg| leg == 0), [0_usize; 0]);
        assert_eq!(relay.missing(|leg| leg == 4), [3, 5, 6]);
        assert_eq!(relay.missing(|leg| leg == 4 || leg == 6), [3]);
    }
}
