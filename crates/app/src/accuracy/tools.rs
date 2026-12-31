//! `accuracy`: how close to the real thing a simulation comes, for an
//! assistant to say it in numbers and not from memory.

use std::fmt::Write as _;

use protobench_accuracy::{Case, Measure, Reference, Unit, report::Report};
use protobench_publish::PAGE;
use serde_json::Value;

use super::FOLDER;
use crate::{
    gallery,
    mcp::tool::{Call, Done, Effect, Given, Takes, Tool, say},
};

/// What an assistant can ask of it.
pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "accuracy",
    "How accurate the simulation is",
    "How close the simulated board and circuits come to the datasheet of the chip, to simavr \
     and to ngspice: how many things were compared, how many came out the same, how far the \
     others were and why, and what is not simulated at all. The numbers are of the last run \
     that was published when this version was made. Use it when the person asks whether a \
     result can be trusted, or before you say how exact a time or a current is.",
    Effect::Reads,
    |call| say(accuracy(call)),
)
.at(170)
.takes(&[Takes::new(
    "about",
    Given::Text,
    "One thing to tell more of: a word such as \"analogRead\", \"I2C\", \"PWM\" or \"ADD\", or \
     the name of a measure. Without it, a line for each measure and what is not simulated.",
)])
.for_strangers()
.did(Done::Said([
    "looked up how accurate it is",
    "viu qual é a precisão",
]))];

/// What the page shows: the last run, and the words for it.
const REPORT: &str = include_str!("../../../../web/accuracy/accuracy.json");
const CATALOGUE: &str = include_str!("../../../../web/accuracy/catalogue.json");

fn accuracy(call: &Call) -> Result<String, String> {
    let report: Report = serde_json::from_str(REPORT).map_err(|e| e.to_string())?;
    let catalogue: Value = serde_json::from_str(CATALOGUE).map_err(|e| e.to_string())?;
    let all: Vec<Told> = report
        .measures
        .iter()
        .map(|measure| Told::new(measure, &catalogue))
        .collect();
    let missing: Vec<&Value> = list(&catalogue["missing"]).collect();
    let about = call.args["about"].as_str().unwrap_or_default();
    let words = words(about);
    let mut told = whole(&report);
    if words.is_empty() {
        for one in &all {
            let _ = writeln!(told, "- {}", one.line());
        }
        told += "\nNot simulated. A program that uses one of these stops, and says so:\n";
        for one in missing {
            let _ = writeln!(told, "- {}", english(one));
        }
        let _ = writeln!(
            told,
            "\nWith `about`, it tells the cases of a measure and why it differs. A person can \
             see all of it at {PAGE}{FOLDER}"
        );
        return Ok(told);
    }

    let mut found: Vec<&Told> = all.iter().filter(|one| one.measure.id == about).collect();
    for text in [Told::name, Told::text] {
        if found.is_empty() {
            found = all.iter().filter(|one| has(&text(one), &words)).collect();
        }
    }
    let missing: Vec<&str> = missing
        .into_iter()
        .filter(|one| has(&one.to_string(), &words))
        .map(english)
        .collect();
    if found.is_empty() && missing.is_empty() {
        let names: Vec<&str> = all.iter().map(|one| one.measure.id.as_str()).collect();
        return Err(format!(
            "nothing that was measured is called `{about}`, so there is no number to give for \
             it. What was measured: {}",
            names.join(", ")
        ));
    }
    for one in found {
        let _ = writeln!(told, "\n{}", one.line());
        one.cases(&words, &mut told);
        for reason in one.known() {
            let _ = writeln!(told, "  Note: {reason}");
        }
    }
    for one in missing {
        let _ = writeln!(told, "\nNot simulated: {one}");
    }
    Ok(told)
}

/// The run, and all of it in a line.
fn whole(report: &Report) -> String {
    let sum = |of: fn(&Measure) -> u64| report.measures.iter().map(of).sum::<u64>();
    let (compared, matched) = (sum(Measure::compared), sum(Measure::matched));
    let run = report.run.as_deref();
    let run = run.map_or(String::new(), |run| format!(", in the run {run}"));
    format!(
        "Measured on {} at commit {}{run}: {compared} comparisons, {} of them different.\n",
        report.date,
        report.commit.get(..7).unwrap_or(&report.commit),
        compared - matched,
    )
}

/// A measure, and what the page says of it. One that is newer than the words
/// goes by its id.
struct Told<'a> {
    measure: &'a Measure,
    words: &'a Value,
}

impl<'a> Told<'a> {
    fn new(measure: &'a Measure, catalogue: &'a Value) -> Self {
        let groups = list(&catalogue["groups"]);
        let mut words = groups.flat_map(|group| list(&group["measures"]));
        let words = words.find(|words| words["id"] == measure.id.as_str());
        Self {
            measure,
            words: words.unwrap_or(&Value::Null),
        }
    }

    /// What it is called, in both languages.
    fn name(&self) -> String {
        format!("{} {}", self.measure.id, self.words["title"])
    }

    /// All there is to find it by.
    fn text(&self) -> String {
        let cases = self.measure.cases.iter().map(|case| case.name.as_str());
        let cases: Vec<&str> = cases.collect();
        format!("{} {} {}", self.name(), self.words, cases.join(" "))
    }

    fn known(&self) -> impl Iterator<Item = &'a str> {
        list(&self.words["known"]).map(english)
    }

    fn line(&self) -> String {
        let Measure { id, against, .. } = self.measure;
        let title = match english(&self.words["title"]) {
            "" => id,
            title => title,
        };
        let against = match against {
            Reference::Simavr => "simavr",
            Reference::Ngspice => "ngspice",
            Reference::Datasheet => "the datasheet",
        };
        format!(
            "{title} (`{id}`), against {against}: {} of {} the same, {}",
            self.measure.matched(),
            self.measure.compared(),
            self.apart(self.measure.worst()),
        )
    }

    /// How far from the reference, in words.
    fn apart(&self, worst: f64) -> String {
        let is_exact = worst <= 0.0;
        match self.measure.unit {
            _ if self.words["untimed"] == true => "values and order, not times".to_owned(),
            Unit::Cycles if is_exact => "exact to the clock cycle".to_owned(),
            Unit::Cycles => format!("{worst} cycles apart at most ({} µs)", short(worst / 16.0)),
            Unit::Percent => format!("{} % apart at most", short(worst)),
            Unit::Steps if is_exact => "the same number every time".to_owned(),
            Unit::Steps => format!("{worst} of 1024 apart at most"),
        }
    }

    /// Its cases: all, or of many the ones that were asked for and the ones
    /// that differ.
    fn cases(&self, words: &[String], told: &mut String) {
        const MANY: usize = 40;
        let all = &self.measure.cases;
        let is_shown = |case: &&Case| {
            all.len() <= MANY || case.matched < case.compared || has(&case.name, words)
        };
        let shown: Vec<&Case> = all.iter().filter(is_shown).collect();
        for case in &shown {
            let _ = writeln!(
                told,
                "  - {}: {} of {} the same, {}",
                case.name,
                case.matched,
                case.compared,
                self.apart(case.worst)
            );
            for what in &case.differs {
                let _ = writeln!(told, "    {what}");
            }
        }
        if shown.len() < all.len() {
            let _ = writeln!(
                told,
                "  - {} more, all the same as the reference",
                all.len() - shown.len()
            );
        }
    }
}

/// A number with two digits that say something.
fn short(number: f64) -> String {
    let told = format!("{number:.1e}");
    let told: f64 = told.parse().unwrap_or(number);
    told.to_string()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// The first of a text in two languages.
fn english(both: &Value) -> &str {
    both[0].as_str().unwrap_or_default()
}

/// The words of a text, in small letters with no accents.
fn words(text: &str) -> Vec<String> {
    let letters = text.chars().flat_map(char::to_lowercase);
    let plain: String = letters
        .map(|letter| match gallery::bare(letter) {
            '²' => '2',
            letter if letter.is_alphanumeric() => letter,
            _ => ' ',
        })
        .collect();
    plain.split_whitespace().map(str::to_owned).collect()
}

/// Whether each of these words begins some word of a text.
fn has(text: &str, wanted: &[String]) -> bool {
    let all = words(text);
    wanted
        .iter()
        .all(|word| all.iter().any(|one| one.starts_with(word.as_str())))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::mcp::{tests::call, tool::tests::has as is_given};

    fn told(about: &str) -> String {
        let (told, wrong) = call("accuracy", &json!({"about": about}));
        assert!(!wrong, "{told}");
        told
    }

    #[test]
    fn anybody_may_ask_how_accurate_it_is() {
        is_given("accuracy", true);
    }

    #[test]
    fn every_measure_is_told_with_the_numbers_that_were_published() {
        let (told, wrong) = call("accuracy", &json!({}));
        assert!(!wrong, "{told}");
        let report: Report = serde_json::from_str(REPORT).unwrap();
        for measure in &report.measures {
            let (matched, compared) = (measure.matched(), measure.compared());
            let line = told.lines().find(|line| {
                line.contains(&format!("(`{}`)", measure.id))
                    && line.contains(&format!("{matched} of {compared} the same"))
            });
            assert!(line.is_some(), "{}: {told}", measure.id);
        }
        assert!(told.contains(&report.commit[..7]), "{told}");
        assert!(told.contains("Not simulated"), "{told}");
        assert!(told.contains("/protobench/accuracy/"), "{told}");
    }

    #[test]
    fn one_thing_is_found_by_its_name_by_a_word_and_in_the_other_language() {
        for about in ["converter-time", "analogRead", "analogread  gives"] {
            assert!(told(about).contains("analogRead"), "{about}");
        }
        assert!(told("I2C").contains("(`i2c`)"));
        assert!(told("Interrupções").contains("(`interrupts`)"));
        // One case among many, and the others are only counted.
        let add = told("ADD");
        assert!(add.contains("- ADD "), "{add}");
        assert!(add.contains("more, all the same"), "{add}");
    }

    #[test]
    fn what_differs_comes_with_the_reason() {
        let fan = told("examples");
        assert!(fan.contains("fan, currents"), "{fan}");
        assert!(fan.contains("Note: The current of a capacitor"), "{fan}");
    }

    #[test]
    fn what_is_not_simulated_is_said_and_what_was_not_measured_has_no_number() {
        let told = told("temperature of the chip itself");
        assert!(told.contains("Not simulated: Reading"), "{told}");
        let (told, wrong) = call("accuracy", &json!({"about": "bluetooth"}));
        assert!(wrong && told.contains("no number"), "{told}");
        assert!(told.contains("instructions"), "{told}");
    }

    #[test]
    fn a_distance_is_told_in_a_few_digits() {
        for (number, told) in [(0.058_334, "0.058"), (550.0, "550"), (8.5625, "8.6")] {
            assert_eq!(short(number), told);
        }
    }
}
