//! `drive`: generators on the bench, that put a signal on a point with no
//! program for it.

use std::fmt::Write as _;

use protobench_project::{Generator, Project, Trouble, findings};
use serde_json::{Value, json};

use crate::mcp::tool::{Call, Done, Effect, Given, PATH, Takes, Tool, say, terminal};

/// How many a call sets or takes away at most, on a server open to all.
const MOST: usize = 16;

/// What an assistant can ask of them.
pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "drive",
    "Put a signal on a point of a circuit",
    "Puts generators on the bench of a project, changes them, or takes them away, and writes the \
     project: each drives a pin, a leg or a hole with a wave or a message, with no program for \
     it. It goes through the circuit as all else: 5 V behind 50 Ω unless told otherwise, so one \
     on a pin the program also drives fights it, and that is told. `run` and `capture` then show \
     what comes of it. With neither `generators` nor `remove`, tells the ones there are.",
    Effect::Replaces,
    |call| say(drive(call)),
)
.at(74)
.takes(&[
    PATH,
    Takes::new(
        "generators",
        Given::Objects,
        "Each with a `wave` and with `to`, the points it goes to. With the `id` of one there is, \
         such as \"G1\", it takes its place. {\"wave\": \"square\", \"hertz\": 1000, \"duty\": \
         0.5, \"to\": [\"D2\"]}; \"pulses\" with count, high, low (seconds); \"sine\" with hertz, \
         low, high (volts); \"ramp\" with start, end (volts), seconds; \"serial\" with text, baud; \
         \"i2c\" with address, write (bytes), read (how many), hertz, and `to` SDA and SCL; \
         \"spi\" with bytes, hertz, mode, and `to` SCK, MOSI and SS; \"table\" with steps, \
         [[seconds, volts], ..], null to let go. The messages, the pulses and the table go once, \
         or with `every`, again after so many seconds. All take `volts`, 5 at most, `ohms`, and \
         `on`, false to leave it there turned off.",
    )
    .at_most(MOST),
    Takes::new(
        "remove",
        Given::Texts,
        "The `id` of each generator to take away, such as [\"G1\"].",
    )
    .at_most(MOST),
])
.for_strangers()
.doing(["setting up a generator…", "montando um gerador…"])
.did(Done::Said([
    "set up the generators",
    "ajustou os geradores",
]))];

const SHAPE: &str = "a generator is {\"wave\": \"square\", \"hertz\": 1000, \"to\": [\"D2\"]}";

/// A generator as an assistant tells it, for the project it goes to. One with
/// no `id` has none yet.
fn read(project: &Project, told: &Value) -> Result<Generator, String> {
    let mut told = told.clone();
    let all = told.as_object_mut().ok_or(SHAPE)?;
    let points = match all.get("to") {
        Some(Value::Array(points)) => points.clone(),
        Some(one @ Value::String(_)) => vec![one.clone()],
        _ => {
            return Err(format!(
                "`to` is the list of the points it goes to: {SHAPE}"
            ));
        }
    };
    let mut to = Vec::new();
    for point in &points {
        to.push(match point {
            Value::Null => Value::Null,
            Value::String(name) => json!(terminal(project, name)?),
            _ => return Err(format!("{point} in `to` is no name of a point")),
        });
    }
    all.insert("to".to_owned(), json!(to));
    all.entry("id").or_insert_with(|| json!(""));
    if all.get("wave") == Some(&json!("square")) {
        all.entry("duty").or_insert_with(|| json!(0.5));
    }
    let given = all.clone();
    let read: Generator = serde_json::from_value(told).map_err(|e| format!("{e}: {SHAPE}"))?;
    // What was misspelled would be left out with no word of it. What is as it
    // is with nothing said may not be there again.
    let known = serde_json::to_value(&read).map_err(|e| e.to_string())?;
    let usual = ["every", "write", "read", "mode", "lowest_first"];
    let is_odd = |key: &&String| known.get(*key).is_none() && !usual.contains(&key.as_str());
    match given.keys().find(is_odd) {
        Some(key) => Err(format!("a generator with this `wave` has no `{key}`")),
        None => Ok(read),
    }
}

/// The project with what was asked for done to its generators.
fn changed(was: &Project, args: &Value) -> Result<Project, String> {
    let mut project = was.clone();
    for id in args["remove"].as_array().into_iter().flatten() {
        let id = id.as_str().unwrap_or_default();
        let known = project.generators.iter().position(|one| one.id == id);
        project.generators.remove(known.ok_or_else(|| {
            let all: Vec<&str> = was.generators.iter().map(|one| &*one.id).collect();
            format!("there is no generator {id:?}: there is {}", listed(&all))
        })?);
    }
    let asked = args["generators"].as_array();
    for told in asked.into_iter().flatten() {
        let mut new = read(&project, told).map_err(|why| format!("{told}: {why}"))?;
        let mut all = project.generators.iter_mut();
        if let Some(known) = all.find(|one| one.id == new.id) {
            *known = new;
        } else if new.id.is_empty() {
            let place = project.add_generator(new.wave.clone(), Vec::new());
            let known = &mut project.generators[place];
            new.id.clone_from(&known.id);
            *known = new;
        } else {
            project.generators.push(new);
        }
    }
    project.check()?;
    Ok(project)
}

fn listed(all: &[&str]) -> String {
    if all.is_empty() {
        "none".to_owned()
    } else {
        all.join(", ")
    }
}

/// The generators there are, a line each, and what is wrong with where they
/// are.
fn told(project: &Project) -> Result<String, String> {
    if project.generators.is_empty() {
        return Ok("There are no generators on this bench.\n".to_owned());
    }
    let mut told = String::new();
    for generator in &project.generators {
        let line = serde_json::to_string(generator).map_err(|e| e.to_string())?;
        let _ = writeln!(told, "{line}");
    }
    for finding in findings(project, None) {
        if matches!(finding.trouble, Trouble::GeneratorFights { .. }) {
            let words = finding.words(project, |english, _| english, |part| &part.id);
            let _ = writeln!(told, "WRONG: {} {} {}", words.what, words.why, words.cure);
        }
    }
    Ok(told)
}

fn drive(call: &mut Call) -> Result<String, String> {
    let args = call.args;
    let done = call.rewrite(|was| changed(was, args))?;
    Ok(done.said + &told(&done.now)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::call;

    #[test]
    fn anybody_may_put_a_signal_on_a_circuit() {
        crate::mcp::tool::tests::has("drive", true);
    }

    /// A resistor from pin 2 to ground, on file, with a program that does
    /// nothing.
    fn on_file(name: &str) -> String {
        let folder = format!("protobench-test-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bench.json").to_string_lossy().into_owned();
        let mut project = Project::empty("Test", "bench.hex");
        let legs = ["c3", "c7"].map(|at| protobench_project::Terminal::parse(at).unwrap());
        project.add_part(
            protobench_project::Kind::ours("resistor").with("ohms", 1_000.0),
            legs.to_vec(),
        );
        std::fs::write(&path, project.write().unwrap()).unwrap();
        // `rjmp .-2`, over and over.
        let idle = ":02000000FFCF30\n:00000001FF\n";
        std::fs::write(path.replace(".json", ".hex"), idle).unwrap();
        path
    }

    #[test]
    fn a_generator_is_put_changed_seen_and_taken_away() {
        let path = on_file("drive");
        let drive = |more: Value| {
            let mut args = json!({"path": path});
            for (key, value) in more.as_object().unwrap() {
                args[key] = value.clone();
            }
            let (told, wrong) = call("drive", &args);
            assert!(!wrong, "{told}");
            told
        };
        assert!(drive(json!({})).contains("no generators"));
        let wave = json!({"wave": "square", "hertz": 2000, "to": ["R1.1"]});
        let told = drive(json!({"generators": [wave]}));
        assert!(
            told.contains("\"id\":\"G1\"") && !told.contains("WRONG"),
            "{told}"
        );

        // Seen by who records that leg.
        let args = json!({"path": path, "lines": ["R1.1"], "ms": 5});
        let (seen, wrong) = call("capture", &args);
        assert!(!wrong && seen.contains("2 kHz, high 50.0%"), "{seen}");

        // The same one plays something else, on the supply.
        let wave = json!({"id": "G1", "wave": "serial", "text": "on", "baud": 9600, "to": "5V"});
        let told = drive(json!({"generators": [wave]}));
        assert!(told.contains("WRONG: G1 and "), "{told}");
        assert_eq!(told.matches("\"id\"").count(), 1, "{told}");

        assert!(drive(json!({"remove": ["G1"]})).contains("no generators"));
        let left = std::fs::read_to_string(&path).unwrap();
        assert!(!left.contains("generators"), "{left}");
    }

    #[test]
    fn what_no_generator_does_is_said_and_nothing_is_written() {
        let path = on_file("drive-wrong");
        let before = std::fs::read_to_string(&path).unwrap();
        for (one, why) in [
            (json!({"wave": "square", "hertz": 9}), "`to` is the list"),
            (
                json!({"wave": "square", "hertz": 9, "to": ["D99"]}),
                "is no pin, hole or leg",
            ),
            (json!({"wave": "saw", "to": ["D2"]}), "saw"),
            (
                json!({"wave": "square", "hertz": 9, "too": 1, "to": ["D2"]}),
                "has no `too`",
            ),
            (
                json!({"wave": "square", "hertz": 9, "volts": 12, "to": ["D2"]}),
                "`volts` is from 0 to 5",
            ),
            (
                json!({"wave": "i2c", "address": 39, "hertz": 100_000, "to": ["A4"]}),
                "SDA, SCL",
            ),
        ] {
            let (told, wrong) = call("drive", &json!({"path": path, "generators": [one]}));
            assert!(wrong && told.contains(why), "{one}: {told}");
        }
        let (told, wrong) = call("drive", &json!({"path": path, "remove": ["G9"]}));
        assert!(wrong && told.contains("there is none"), "{told}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }
}
