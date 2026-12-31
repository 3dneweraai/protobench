//! A part as its `part.json` tells it.

use serde::Deserialize;

use crate::{Formula, Setting};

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
}

/// How a part stands on the table.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stands {
    /// Whether it is beside the breadboard, joined to it by a cable.
    #[serde(default)]
    pub apart: bool,
    /// When a hand puts it in: from 0, what only fits across the gap, by the
    /// height, to 5, what stands beside the breadboard.
    pub placed: u8,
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
    #[serde(default)]
    limits: Limits,
    stands: Stands,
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

/// A leg, by its name or by its place, counted from 1.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Which {
    Place(usize),
    Name(String),
}

impl Which {
    fn among(&self, legs: &[Leg]) -> Result<usize, String> {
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
    /// Reads a `part.json`.
    ///
    /// The names of the legs are kept for as long as the program runs, so that
    /// what is said of a part can be passed around freely: whoever reads parts
    /// has to read each once.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it, for whoever wrote it.
    pub fn read(text: &str) -> Result<Self, String> {
        let written: Written = serde_json::from_str(text).map_err(|wrong| wrong.to_string())?;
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
            "stands": {"placed": 3}
        }"#;

    fn with(changed: &str, to: &str) -> Result<Package, String> {
        assert!(GOOD.contains(changed), "{changed}");
        Package::read(&GOOD.replacen(changed, to, 1))
    }

    #[test]
    fn a_leg_is_told_by_its_name_or_by_its_place_from_1() {
        let lamp = Package::read(GOOD).unwrap();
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
        ] {
            let wrong = with(changed, to).unwrap_err();
            assert!(wrong.contains(told), "{to}: {wrong}");
        }
    }
}
