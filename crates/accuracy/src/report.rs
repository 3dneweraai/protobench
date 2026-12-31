//! All that one run measured, what is published of it, and whether the next
//! run is any worse.

use std::{collections::BTreeMap, fmt, fs, io, path::Path};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{Case, Measure, Unit};

/// The file with all that the last published run measured. It is in the
/// repository, with the page that shows it.
pub const REPORT: &str = "accuracy.json";
/// The file with the sums of every run that was published.
pub const HISTORY: &str = "history.json";

/// Two solvers of circuits may differ in the last digits from one version of a
/// library to the next, in parts of the distance there was.
const NOISE: f64 = 0.05;

/// What one run found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// The commit that was measured.
    pub commit: String,
    /// The day it was, as in 2026-12-30.
    pub date: String,
    /// Where the log of the run is, when it was not on somebody's computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// All it measured, by name.
    pub measures: Vec<Measure>,
}

/// One measure on one day.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sum {
    /// How many comparisons there were.
    pub compared: u64,
    /// How many came out as the reference says.
    pub matched: u64,
    /// The largest distance.
    pub worst: f64,
}

/// One run that was published.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Day {
    /// The commit that was measured.
    pub commit: String,
    /// The day it was.
    pub date: String,
    /// Each measure, by its name.
    pub measures: BTreeMap<String, Sum>,
}

/// What changed from what is published to a new run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Verdict {
    /// Anything here fails the run.
    pub worse: Vec<String>,
    /// Anything here is worth publishing.
    pub better: Vec<String>,
}

impl Report {
    /// Reads one. `None` when nothing was published yet.
    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        read(path)
    }

    /// Writes it into a folder, and its line into the history that is there.
    pub fn publish(&self, folder: &Path) -> io::Result<()> {
        let mut days: Vec<Day> = read(&folder.join(HISTORY))?.unwrap_or_default();
        // The same commit measured again takes the place of the first.
        days.retain(|day| day.commit != self.commit);
        days.push(self.day());
        write(&folder.join(HISTORY), &days)?;
        write(&folder.join(REPORT), self)
    }

    fn day(&self) -> Day {
        let sum = |measure: &Measure| Sum {
            compared: measure.compared(),
            matched: measure.matched(),
            worst: measure.worst(),
        };
        let measures = self.measures.iter();
        Day {
            commit: self.commit.clone(),
            date: self.date.clone(),
            measures: measures.map(|m| (m.id.clone(), sum(m))).collect(),
        }
    }

    /// Holds a new run to this one: each thing that was measured is measured
    /// again, as many times, with no more differences and none larger.
    pub fn judge(&self, new: &Self) -> Verdict {
        let mut verdict = Verdict::default();
        for was in &self.measures {
            let Some(is) = new.measures.iter().find(|m| m.id == was.id) else {
                verdict.worse.push(format!("{} was not measured", was.id));
                continue;
            };
            if (was.unit, was.against) != (is.unit, is.against) {
                let what = format!("{} is compared with something else", was.id);
                verdict.worse.push(what);
                continue;
            }
            for case in &was.cases {
                let name = format!("{}, {}", was.id, case.name);
                match is.cases.iter().find(|c| c.name == case.name) {
                    None => verdict.worse.push(format!("{name}: was not measured")),
                    Some(new) => verdict.compare(&name, was.unit, case, new),
                }
            }
            verdict.news(was, is);
        }
        for is in &new.measures {
            if !self.measures.iter().any(|was| was.id == is.id) {
                verdict.better.push(format!("{} is new", is.id));
            }
        }
        verdict
    }
}

impl Verdict {
    fn compare(&mut self, name: &str, unit: Unit, was: &Case, is: &Case) {
        let mut tell = |is_worse, is_better, what: String| {
            if is_worse {
                self.worse.push(format!("{name}: {what}"));
            } else if is_better {
                self.better.push(format!("{name}: {what}"));
            }
        };
        let (before, now) = (was.compared - was.matched, is.compared - is.matched);
        let what = format!("{now} differences, and there were {before}");
        tell(now > before, now < before, what);

        let noise = match unit {
            Unit::Cycles | Unit::Steps => 0.0,
            Unit::Percent => was.worst * NOISE,
        };
        let what = format!("{} apart at most, and it was {}", is.worst, was.worst);
        let far = is.worst - was.worst;
        tell(far > noise, far < -noise, what);

        // Fewer things compared would hide what they would have found.
        let what = format!("{} compared, and there were {}", is.compared, was.compared);
        let (is_less, is_more) = (is.compared < was.compared, is.compared > was.compared);
        tell(is_less, is_more, what);
        for (fact, before) in &was.facts {
            let now = is.facts.get(fact).copied().unwrap_or(0);
            let what = format!("{now} {fact}, and there were {before}");
            tell(now < *before, now > *before, what);
        }
    }

    fn news(&mut self, was: &Measure, is: &Measure) {
        for case in &is.cases {
            if !was.cases.iter().any(|c| c.name == case.name) {
                self.better.push(format!("{}, {} is new", is.id, case.name));
            }
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.worse.is_empty() && self.better.is_empty() {
            return writeln!(f, "The same as what is published.");
        }
        for (title, lines) in [("Worse", &self.worse), ("Better", &self.better)] {
            if !lines.is_empty() {
                writeln!(f, "{title} than what is published:")?;
            }
            for line in lines {
                writeln!(f, "- {line}")?;
            }
        }
        Ok(())
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(serde_json::from_str(&text)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn write<T: Serialize>(path: &Path, what: &T) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, serde_json::to_string_pretty(what)? + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reference;

    /// A run made up: 100 things compared, 98 the same, 3 apart at most.
    fn run() -> Report {
        let mut case = Case::new("a pin");
        (case.compared, case.matched, case.worst) = (100, 98, 3.0);
        case.facts.insert("programs".into(), 7);
        Report {
            commit: "aaaa".into(),
            date: "2026-12-30".into(),
            run: None,
            measures: vec![Measure {
                id: "pins".into(),
                against: Reference::Simavr,
                unit: Unit::Cycles,
                cases: vec![case],
            }],
        }
    }

    /// The verdict on a run that is like the one published but for a change.
    fn after(change: impl FnOnce(&mut Report)) -> Verdict {
        let mut new = run();
        change(&mut new);
        run().judge(&new)
    }

    fn after_case(change: impl FnOnce(&mut Case)) -> Verdict {
        after(|new| change(&mut new.measures[0].cases[0]))
    }

    #[test]
    fn the_same_run_again_is_neither_worse_nor_better() {
        let verdict = after(|new| new.commit = "bbbb".into());
        assert_eq!(verdict, Verdict::default());
        assert!(verdict.to_string().starts_with("The same"));
    }

    #[test]
    fn whatever_gets_worse_is_told() {
        let one_more = after_case(|case| case.matched = 97);
        let what = "pins, a pin: 3 differences, and there were 2";
        assert_eq!(one_more.worse, [what]);
        let farther = after_case(|case| case.worst = 4.0);
        assert_eq!(
            farther.worse,
            ["pins, a pin: 4 apart at most, and it was 3"]
        );
        assert_eq!(farther.better, Vec::<String>::new());
        assert!(
            farther
                .to_string()
                .contains("Worse than what is published:\n- pins")
        );
    }

    #[test]
    fn what_is_no_longer_measured_is_worse() {
        // One fewer comparison, and it was one that came out right.
        let fewer = after_case(|case| (case.compared, case.matched) = (99, 97));
        assert_eq!(
            fewer.worse,
            ["pins, a pin: 99 compared, and there were 100"]
        );
        let fact = after_case(|case| case.facts.clear());
        assert_eq!(fact.worse, ["pins, a pin: 0 programs, and there were 7"]);
        let case = after(|new| new.measures[0].cases.clear());
        assert_eq!(case.worse, ["pins, a pin: was not measured"]);
        let all = after(|new| new.measures.clear());
        assert_eq!(all.worse, ["pins was not measured"]);
        let other = after(|new| new.measures[0].against = Reference::Datasheet);
        assert_eq!(other.worse, ["pins is compared with something else"]);
    }

    #[test]
    fn what_gets_better_is_told_and_is_no_failure() {
        let verdict = after_case(|case| {
            (case.compared, case.matched, case.worst) = (120, 120, 0.0);
        });
        assert_eq!(verdict.worse, Vec::<String>::new());
        assert_eq!(verdict.better.len(), 3, "{verdict}");
        let new = after(|new| {
            new.measures[0].cases.push(Case::new("another pin"));
            let mut measure = new.measures[0].clone();
            measure.id = "timers".into();
            new.measures.push(measure);
        });
        assert_eq!(new.worse, Vec::<String>::new());
        assert_eq!(new.better, ["pins, another pin is new", "timers is new"]);
    }

    #[test]
    fn the_last_digits_of_a_circuit_are_noise_and_cycles_are_not() {
        let percent = |worst| {
            let mut was = run();
            was.measures[0].unit = Unit::Percent;
            let mut is = was.clone();
            is.measures[0].cases[0].worst = worst;
            was.judge(&is)
        };
        assert_eq!(percent(3.1), Verdict::default());
        assert_eq!(percent(3.2).worse.len(), 1);
        assert_eq!(percent(2.8).better.len(), 1);
    }

    #[test]
    fn a_run_is_published_with_those_before_it() {
        let folder = std::env::temp_dir().join(format!("protobench-report-{}", std::process::id()));
        assert_eq!(Report::read(&folder.join(REPORT)).unwrap(), None);
        let mut second = run();
        (second.commit, second.date) = ("bbbb".into(), "2026-12-31".into());
        // The first commit is measured twice.
        for report in [&run(), &run(), &second] {
            report.publish(&folder).unwrap();
        }
        let kept = Report::read(&folder.join(REPORT)).unwrap();
        let days: Option<Vec<Day>> = read(&folder.join(HISTORY)).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(kept, Some(second));
        let days = days.unwrap();
        let commits: Vec<&str> = days.iter().map(|day| day.commit.as_str()).collect();
        assert_eq!(commits, ["aaaa", "bbbb"]);
        let sum = days[0].measures["pins"];
        assert_eq!((sum.compared, sum.matched), (100, 98));
    }
}
