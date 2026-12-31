//! A part as its folder tells it.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{
    Deed, Formula, Need, Setting,
    drawing::{Drawing, Known},
    needs::WrittenDeed,
    symbol::Symbol,
};

/// The version of the format this reads.
pub const FORMAT: u32 = 1;

/// The most legs a part has.
const LEGS: usize = 40;
/// The longest a name in it is, in letters.
const NAME: usize = 40;

/// What a way through a part does to a current.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// The same metal.
    Metal,
    /// A contact that opens and closes.
    Contact,
    /// A transistor, from its collector to its emitter: open or closed, and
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
#[derive(Debug, Clone)]
pub struct Package {
    /// Its name in a project, such as `light_sensor`.
    pub id: String,
    /// The letter parts like it are named with, as schematics do.
    pub letter: String,
    /// Whether its legs are all the same to it, so that it goes either way
    /// around.
    pub is_alike: bool,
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
    /// How many of them, from the first, shine.
    pub lights: usize,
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
    /// What is printed on each of its keys, in the order of its branches,
    /// where it has keys.
    pub keys: String,
    /// The legs that what comes out of it is read by, the first bit first.
    pub bits: Vec<usize>,
    /// What is said of it, where that is its own.
    pub words: Words,
    /// What a scenario can see of it.
    pub shows: Vec<Shows>,
    /// What is told to whoever puts it in its place.
    pub assembly: Vec<Note>,
    /// What it is called in a shop.
    pub shopping: Shopping,
    /// How it is drawn in a schematic.
    pub symbol: Symbol,
    /// What it looks like on the bench.
    pub drawing: Drawing,
    /// How much it takes before it breaks.
    pub limits: Limits,
    /// How it stands on the table.
    pub stands: Stands,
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
}

/// Who a part is on an I²C bus, and the legs it is on it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnBus {
    /// The address it answers at.
    pub address: u8,
    /// Its leg for the data.
    pub sda: usize,
    /// Its leg for the clock.
    pub scl: usize,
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
}

/// What a setting is measured in, by which it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Ω, kΩ, MΩ.
    Ohm,
    /// pF, nF, µF.
    Farad,
    /// From nothing to all of it, written in percent.
    Share,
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
}

impl Unit {
    /// Whether there is anything between one of it and another.
    pub fn is_smooth(self) -> bool {
        !matches!(self, Self::YesOrNo | Self::Clicks)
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

/// What a part is called in a shop.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Shopping {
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
}

/// What a setting that is a number can be.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    /// Its name in a project.
    pub name: String,
    /// The least and the most it can be.
    #[serde(default)]
    pub from: Option<f64>,
    /// See [`Range::from`].
    #[serde(default)]
    pub to: Option<f64>,
    /// What it is above, where there is no most.
    #[serde(default)]
    pub above: Option<f64>,
    /// Whether only an assistant is held to it: projects from before it was
    /// asked for are opened as they are.
    #[serde(default)]
    pub only_told: bool,
    /// What it is at when nobody touches it, where a hand sets it while it
    /// runs. That is not part of what was built.
    #[serde(default)]
    pub rest: Option<f64>,
    /// What it is measured in, by which it is written and read.
    #[serde(default)]
    pub unit: Option<Unit>,
}

impl Shopping {
    fn check(&self, choices: &[Choice], is_written: &dyn Fn(&str) -> bool) -> Result<(), String> {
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
                Err(
                    "`shopping` has its `name`, or its `names` by all its only choice can be"
                        .into(),
                )
            };
        };
        let mut pieces = names.iter().flat_map(|name| name.split('{').skip(1));
        let is_known = |piece: &str| {
            piece
                .split_once('}')
                .is_some_and(|(name, _)| is_written(name))
        };
        match pieces.find(|piece| !is_known(piece)) {
            Some(piece) => Err(format!("`{{{piece}` in its name is not a setting")),
            None => Ok(()),
        }
    }
}

impl Range {
    /// Whether it is a value the part is picked with, such as its resistance.
    pub fn is_measured(&self) -> bool {
        matches!(self.unit, Some(Unit::Ohm | Unit::Farad))
    }

    /// What it takes, in words: `from 0 to 1`, `above 0`. `None` where it takes
    /// anything.
    pub fn told(&self) -> Option<String> {
        match (self.from, self.to, self.above) {
            (Some(from), Some(to), _) => Some(format!("from {from} to {to}")),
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
        Err(format!("`{}` is {takes}, not {value}", self.name))
    }
}

/// A way current takes inside a part.
#[derive(Debug, Clone)]
pub struct Branch {
    /// What it does to a current.
    pub how: How,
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
    keys: String,
    #[serde(default)]
    shows: Vec<Shows>,
    #[serde(default)]
    bits: Vec<Which>,
    #[serde(default)]
    words: Words,
    shopping: Shopping,
    #[serde(default)]
    limits: Limits,
    stands: Stands,
    #[serde(default)]
    assembly: Vec<Note>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenBranch {
    between: [Which; 2],
    how: How,
    #[serde(default)]
    closed: Formula,
    #[serde(default)]
    strong: Formula,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenBus {
    /// As people write it, such as `0x3C`.
    address: String,
    sda: Which,
    scl: Which,
}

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
        Ok(OnBus {
            address,
            sda: self.sda.among(legs)?,
            scl: self.scl.among(legs)?,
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
        if written.branches.is_empty() {
            return Err("nothing is between its legs: `branches` is empty".into());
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
        let is_light = |branch: &WrittenBranch| branch.how == How::Light;
        let lights = written.branches.iter().filter(|b| is_light(b)).count();
        if !written.branches.iter().take(lights).all(is_light) {
            return Err("the branches that shine come before the others".into());
        }
        let taking = written.takes_by.unwrap_or(lights.max(1));
        if !(1..=ends.len()).contains(&taking) {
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
        if deeds.is_empty() {
            return Err("it says nothing that it is there to do: `deeds` is empty".into());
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
        let is_written = |name: &str| {
            let mut measured = settings.iter().filter(|range| range.is_measured());
            measured.any(|range| range.name == name)
                || choices.iter().any(|choice| choice.name == name)
        };
        let symbol = Symbol::read(files.symbol, &legs, &is_written)
            .map_err(|wrong| format!("symbol.json: {wrong}"))?;
        written.stands.holes.check(legs.len())?;
        let choice = |name: &str| {
            let choice = choices.iter().find(|choice| choice.name == name)?;
            Some(choice.of.iter().map(|one| one.is.clone()).collect())
        };
        let known = Known {
            legs: legs.len(),
            is_apart: written.stands.apart,
            is_number: &|name| settings.iter().any(|range| range.name == name),
            choice: &choice,
        };
        let drawing = Drawing::read(files.drawing, &known)
            .map_err(|wrong| format!("drawing.json: {wrong}"))?;
        let is_branch = |branch: &usize| (1..=ends.len()).contains(branch);
        if written.presses.is_some_and(|branch| !is_branch(&branch)) {
            return Err(format!("`presses` is one of its {} branches", ends.len()));
        }
        if written.keys.chars().count() > ends.len() {
            return Err(format!(
                "it has more `keys` than its {} branches",
                ends.len()
            ));
        }
        let is_banded = |note: &Note| match note {
            Note::Bands(name) => settings.iter().any(|range| range.name == *name),
            Note::Legs => written.stands.real_legs.is_some(),
            _ => true,
        };
        if !written.assembly.iter().all(is_banded) {
            return Err("`assembly` has `bands` of a setting, and `legs` with `real_legs`".into());
        }
        written.shopping.check(&choices, &is_written)?;
        let bits = written.bits.iter().map(|leg| leg.among(&legs));
        let bits = bits.collect::<Result<_, _>>()?;
        let i2c = written.i2c.map(|bus| bus.read(&legs)).transpose()?;
        let read = |branch: WrittenBranch| Branch {
            how: branch.how,
            closed: branch.closed,
            strong: branch.strong,
        };
        Ok(Self {
            id: written.id,
            letter: written.letter,
            is_alike: written.alike,
            names: legs.iter().map(|leg| kept(&leg.name)).collect(),
            outputs: (0..legs.len()).filter(|n| legs[*n].pushes).collect(),
            heavy: (0..legs.len()).filter(|n| legs[*n].heavy).collect(),
            reversed: written.reversed,
            i2c,
            must_join,
            deeds,
            settings,
            choices,
            symbol,
            drawing,
            presses: written.presses.map(|branch| branch - 1),
            keys: written.keys,
            shows: written.shows,
            bits,
            words: written.words,
            shopping: written.shopping,
            assembly: written.assembly,
            legs,
            branches: written.branches.into_iter().map(read).collect(),
            ends,
            lights,
            taking,
            limits: written.limits,
            stands: written.stands,
        })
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

    /// Whether it is a contact that a hand closes, and nothing else.
    pub fn is_contact(&self) -> bool {
        matches!(self.branches.as_slice(), [only] if only.how == How::Contact)
    }

    /// Whether it only fills up and gives back.
    pub fn is_store(&self) -> bool {
        self.branches.iter().all(|way| way.how == How::Holds)
    }

    /// The most current a branch of it takes, with these settings. `None`
    /// where that is not what goes wrong, or for settings no part has.
    pub fn amperes(&self, settings: &[Setting]) -> Option<f64> {
        let most = self.limits.amperes.as_ref()?.with(settings);
        (most.is_finite() && most > 0.0).then_some(most)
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
                {"between": ["+", 2], "how": "light"},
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

    fn read(part: &str) -> Result<Package, String> {
        Package::read(&Files {
            part,
            symbol: SYMBOL,
            drawing: DRAWING,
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
        assert_eq!(lamp.ways(|branch| branch.how == How::Metal), [(1, 2)]);
        assert_eq!(lamp.amperes(&[]), None);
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
            ("\"stands\"", "\"takes_by\": 3, \"stands\"", "`takes_by`"),
            ("\"Lamp\"", "\"{ohms} lamp\"", "ohms"),
            ("\"stands\"", "\"presses\": 3, \"stands\"", "`presses`"),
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
        ] {
            let wrong = with(changed, to).unwrap_err();
            assert!(wrong.contains(told), "{to}: {wrong}");
        }
    }

    #[test]
    fn of_some_legs_each_is_asked_for_and_of_others_any_one() {
        let relay = Group {
            when: vec![2, 4],
            all: vec![3],
            any: vec![5, 6],
        };
        assert_eq!(relay.missing(|leg| leg == 0), [0_usize; 0]);
        assert_eq!(relay.missing(|leg| leg == 4), [3, 5, 6]);
        assert_eq!(relay.missing(|leg| leg == 4 || leg == 6), [3]);
    }
}
