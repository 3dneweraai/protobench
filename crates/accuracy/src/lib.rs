//! How close to a reference something comes, in numbers a run found.
//!
//! A test that compares two things fails at the first difference. A measure
//! goes on to the end: it counts what was compared and what came out the same,
//! and keeps the largest distance between the two and the first few
//! differences. Each test that measures writes its measures to a folder, when
//! [`FOLDER`] names one, and what is published is put together from there. So
//! no number is published that no run found.

pub mod report;

use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// The variable that names the folder measures are written to. Without it they
/// are written nowhere.
pub const FOLDER: &str = "PROTOBENCH_ACCURACY";

/// Differences a case tells of. The rest are only counted.
const TOLD: usize = 3;

/// What something is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reference {
    /// The emulator of the chip everyone checks theirs against.
    Simavr,
    /// The simulator of circuits everyone checks theirs against.
    Ngspice,
    /// What the maker of the chip says, worked out by hand.
    Datasheet,
}

/// What a distance is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Cycles of the chip's clock: 62.5 ns on an Uno.
    Cycles,
    /// Parts in a hundred of the reference's value.
    Percent,
    /// Steps of the analog converter: 1 of 1024.
    Steps,
}

/// One thing compared many times over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// What it is, as whoever knows the subject calls it.
    pub name: String,
    /// How many times it was compared.
    pub compared: u64,
    /// How many of those came out as the reference says.
    pub matched: u64,
    /// The largest distance from the reference, in the unit of the measure.
    pub worst: f64,
    /// Other numbers worth telling, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<String, u64>,
    /// The first few differences, for whoever looks for the reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differs: Vec<String>,
}

impl Case {
    /// Nothing compared yet.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            compared: 0,
            matched: 0,
            worst: 0.0,
            facts: BTreeMap::new(),
            differs: Vec::new(),
        }
    }

    /// Counts one comparison: whether it came out as the reference says, how
    /// far from it, and what to say if it did not.
    ///
    /// A distance that is no number is a difference, whatever `is_alike` says.
    pub fn saw(&mut self, is_alike: bool, apart: f64, what: impl FnOnce() -> String) {
        self.compared += 1;
        if apart.is_finite() {
            self.worst = self.worst.max(apart.abs());
        }
        if is_alike && apart.is_finite() {
            self.matched += 1;
        } else if self.differs.len() < TOLD {
            self.differs.push(what());
        }
    }
}

/// Several things of a kind, compared with the same reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    /// The name it is known by: small letters and dashes.
    pub id: String,
    /// What it was compared with.
    pub against: Reference,
    /// What its distances are counted in.
    pub unit: Unit,
    /// Each of those things.
    pub cases: Vec<Case>,
}

impl Measure {
    /// How many comparisons there were in all.
    pub fn compared(&self) -> u64 {
        self.cases.iter().map(|case| case.compared).sum()
    }

    /// How many of them came out as the reference says.
    pub fn matched(&self) -> u64 {
        self.cases.iter().map(|case| case.matched).sum()
    }

    /// The largest distance of all.
    pub fn worst(&self) -> f64 {
        self.cases
            .iter()
            .fold(0.0, |most, case| most.max(case.worst))
    }

    /// Whether anything was compared, and all of it came out as the reference
    /// says.
    pub fn is_whole(&self) -> bool {
        self.compared() > 0 && self.compared() == self.matched()
    }

    /// Writes it to the folder [`FOLDER`] names, if it names one.
    pub fn keep(&self) -> io::Result<()> {
        match env::var_os(FOLDER) {
            Some(folder) => self.write(Path::new(&folder)),
            None => Ok(()),
        }
    }

    /// Writes it to a folder, in the place of what was there by its name.
    pub fn write(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let text = serde_json::to_string_pretty(self)?;
        fs::write(folder.join(format!("{}.json", self.id)), text + "\n")
    }

    /// Reads all that were written to a folder, in the order of their names.
    pub fn read_all(folder: &Path) -> io::Result<Vec<Self>> {
        let mut paths = fs::read_dir(folder)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<PathBuf>>>()?;
        paths.retain(|path| path.extension().is_some_and(|kind| kind == "json"));
        paths.sort();
        let read = |path: PathBuf| -> io::Result<Self> {
            let text = fs::read_to_string(path)?;
            Ok(serde_json::from_str(&text)?)
        };
        paths.into_iter().map(read).collect()
    }

    /// Itself in a few lines, for a person reading a log: the whole, and each
    /// case that is not as the reference says.
    pub fn told(&self) -> String {
        let unit = match self.unit {
            Unit::Cycles => "cycles",
            Unit::Percent => "%",
            Unit::Steps => "steps",
        };
        let line = |name: &str, matched, compared, worst| {
            format!("{name}: {matched} of {compared}, {worst} {unit} apart at most")
        };
        let (matched, compared) = (self.matched(), self.compared());
        let mut lines = vec![line(&self.id, matched, compared, self.worst())];
        for case in self.cases.iter().filter(|c| c.matched < c.compared) {
            let told = line(&case.name, case.matched, case.compared, case.worst);
            lines.push(format!("  {told}"));
            lines.extend(case.differs.iter().map(|what| format!("    {what}")));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thing that adds one, and a reference that forgets to above 200: what
    /// is measured is made up to differ, and by how much is known.
    fn made_up() -> Measure {
        let mut case = Case::new("add one");
        for n in 0..=255_u8 {
            let (ours, theirs) = (u16::from(n) + 1, u16::from(n) + u16::from(n <= 200));
            let apart = f64::from(ours.abs_diff(theirs));
            case.saw(ours == theirs, apart, || {
                format!("{n}: {ours}, not {theirs}")
            });
        }
        Measure {
            id: "made-up".into(),
            against: Reference::Datasheet,
            unit: Unit::Steps,
            cases: vec![Case::new("nothing"), case],
        }
    }

    #[test]
    fn what_differs_on_purpose_is_counted_as_differing() {
        let measure = made_up();
        assert_eq!((measure.compared(), measure.matched()), (256, 201));
        assert!((measure.worst() - 1.0).abs() < f64::EPSILON);
        assert!(!measure.is_whole());
        // Only the first few are told, and all are counted.
        let told = &measure.cases[1].differs;
        assert_eq!(told.len(), TOLD);
        assert_eq!(told[0], "201: 202, not 201");
        assert!(measure.told().contains("add one: 201 of 256"));
        assert!(!measure.told().contains("nothing"));
    }

    #[test]
    fn nothing_compared_is_not_everything_right() {
        let mut measure = made_up();
        measure.cases.truncate(1);
        assert!(!measure.is_whole());
        measure.cases[0].saw(true, 0.0, String::new);
        assert!(measure.is_whole());
    }

    #[test]
    fn a_distance_that_is_no_number_is_a_difference() {
        let mut case = Case::new("a division by zero");
        case.saw(true, f64::NAN, || "no number".into());
        case.saw(true, f64::INFINITY, || "no end".into());
        case.saw(true, -2.0, || "never told".into());
        assert_eq!((case.compared, case.matched), (3, 1));
        assert!((case.worst - 2.0).abs() < f64::EPSILON);
        assert_eq!(case.differs, ["no number", "no end"]);
    }

    #[test]
    fn what_is_written_is_what_is_read() {
        let folder = env::temp_dir().join(format!("protobench-measures-{}", std::process::id()));
        let first = made_up();
        let second = Measure {
            id: "another".into(),
            ..first.clone()
        };
        first.write(&folder).unwrap();
        second.write(&folder).unwrap();
        let read = Measure::read_all(&folder);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(read.unwrap(), [second, first]);
    }
}
