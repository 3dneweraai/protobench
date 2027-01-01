//! `arrange`: a circuit put in order for an assistant.

use std::fmt::Write as _;

use protobench_arrange::{Measure, Way, Why, measure};
use protobench_project::{Board, Project, Severity, findings};
use protobench_view::Scene;

use super::{crosses_more, is_worth_it};
use crate::mcp::tool::{Call, Done, Effect, Given, PATH, Takes, Tool, say};

/// What an assistant can ask of it.
pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "arrange",
    "Put a circuit in order",
    "Moves the parts of a project and lays every wire again, for the circuit to take fewer and \
     shorter wires and be easy to read. What the circuit does never changes: its parts, their \
     settings, what is joined to what and the program stay as they are, and so does a mistake \
     in the wiring. Locked parts are not moved. Answers how many wires and crossings there were \
     and there are, or why it cannot be done, and then nothing is written. Use it when the \
     person asks for a tidier bench, and not after each `build`: they may have put the parts \
     where they want them. Do it last: a `build` that tells the `parts` again places anew the \
     ones it gives no `legs`.",
    Effect::Replaces,
    |call| say(arrange(call)),
)
.at(65)
.takes(&[
    PATH,
    Takes::new(
        "way",
        Given::OneOf(&["breadboard", "direct"]),
        "`breadboard`: everything in a breadboard, with power by its rails. `direct`: no \
         breadboard, with the parts on the desk and wires from leg to leg.",
    )
    .needed(),
])
.same_again()
.for_strangers()
.doing(["arranging the circuit…", "organizando o circuito…"])
.did(Done::Changed)];

fn arrange(call: &mut Call) -> Result<String, String> {
    let way = match call.args["way"].as_str() {
        Some("breadboard") => Way::Breadboard,
        Some("direct") => Way::Direct,
        _ => return Err("`way` is \"breadboard\" or \"direct\"".to_owned()),
    };
    let mut counts = [Measure::default(); 2];
    let done = call.rewrite(|was| {
        let found = protobench_arrange::arrange(was, way);
        let found = found.map_err(|why| refusal(&why, way, was))?.project;
        counts = [was, &found].map(|one| measure(one, &Scene::new(one)));
        let [before, after] = counts;
        let is_better = is_worth_it(was, way, before, after);
        Ok(if is_better { found } else { was.clone() })
    })?;
    let is_crossed = crosses_more(counts[0], counts[1]);
    let [before, after] = counts.map(counted);
    let mut told = if done.was == done.now {
        format!(
            "Nothing was written: the circuit has {before}, and the best that was found has \
             {after}.\n"
        )
    } else {
        format!(
            "{}It is the same circuit. Before: {before}. Now: {after}. `read` tells where \
             everything is.\n",
            done.said
        )
    };
    if is_crossed {
        let _ = writeln!(
            told,
            "Wires cross more in what was found than they did, and that is the least that was \
             found: how it was is easier to follow."
        );
    }
    let found = findings(&done.now, None);
    if found.iter().any(|found| found.severity == Severity::Breaks) {
        let _ = writeln!(
            told,
            "Something in it would burn, as it would before: that is in what is joined, which \
             was not touched. `check` tells what."
        );
    }
    Ok(told)
}

/// The same circuit laid on another board, or why it cannot be.
pub(crate) fn onto(project: &Project, board: Board) -> Result<Project, String> {
    let done = protobench_arrange::change_board(project, board);
    let way = protobench_arrange::way_onto(project, board);
    let done = done.map_err(|why| refusal(&why, way, project))?;
    Ok(done.project)
}

/// What a circuit takes, in words.
fn counted(of: Measure) -> String {
    let many = |count: usize, one: &str| {
        let more = if count == 1 { "" } else { "s" };
        format!("{count} {one}{more}")
    };
    let (wires, crossings) = (many(of.wires, "wire"), many(of.crossings, "crossing"));
    format!("{wires} of {} mm in all, with {crossings}", of.length)
}

/// Why it was not done, for who can do something about it.
fn refusal(why: &Why, way: Way, project: &Project) -> String {
    let id = |part: usize| project.parts.get(part).map_or("?", |part| part.id.as_str());
    let why = match why {
        Why::Empty => "there is no part in it to arrange".to_owned(),
        Why::Broken(what) => format!("no bench can have it as it is: {what}"),
        Why::NoRoom { part } => {
            let place = match way {
                Way::Breadboard => "in one breadboard",
                Way::Direct => "on the desk",
            };
            let left = part.map(|part| format!(", and {} was left out", id(part)));
            format!(
                "no room was found for all of it {place}{}",
                left.unwrap_or_default()
            )
        }
        Why::Held { part } => format!(
            "{} is locked, and where it is there is no way to do it. Unlock it only if the \
             person wants that, or ask for the other `way`",
            id(*part)
        ),
        Why::Pins { pins } => {
            let pins: Vec<String> = pins.iter().map(ToString::to_string).collect();
            format!(
                "{} are joined to each other and to no part: a pin takes one wire, so that takes \
                 holes with nothing in them",
                pins.join(", ")
            )
        }
        Why::Stands => "the board of this project stands on the breadboard, so the only way is \
                        `breadboard`"
            .to_owned(),
        Why::NoPin { pin } => format!("something is joined to {pin}, which that board has not"),
        Why::NotTheSame | Why::Worse => {
            "no arrangement was found that keeps the circuit just as it is".to_owned()
        }
    };
    format!("nothing was changed: {why}")
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use protobench_arrange::is_same_circuit;
    use protobench_project::Terminal;
    use serde_json::{Value, json};

    use super::*;
    use crate::mcp::{tests::call, tool::tests::has};

    /// A project file in an empty folder of its own, with these parts.
    fn built(name: &str, parts: &Value, nets: &Value) -> PathBuf {
        let folder = format!("protobench-test-{}-arrange-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bench.json");
        does(
            "build",
            &json!({"path": path, "parts": parts, "nets": nets}),
        );
        path
    }

    /// A light and its resistor, far from each other.
    fn light(name: &str) -> PathBuf {
        let parts = json!([
            {"id": "R1", "kind": "resistor", "ohms": 220, "legs": ["a20", "a24"]},
            {"id": "D1", "kind": "led", "legs": ["j10", "j11"], "name": "Red light"},
        ]);
        let nets = json!([["D9", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]]);
        built(name, &parts, &nets)
    }

    fn does(tool: &str, args: &Value) -> String {
        let (told, wrong) = call(tool, args);
        assert!(!wrong, "{told}");
        told
    }

    fn refused(args: &Value) -> String {
        let (told, wrong) = call("arrange", args);
        assert!(wrong, "{told}");
        told
    }

    fn on_file(path: &Path) -> Project {
        Project::read(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn end(path: &Path) {
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn anybody_may_put_a_circuit_in_order() {
        has("arrange", true);
    }

    #[test]
    fn a_circuit_is_put_in_order_both_ways_and_is_the_same() {
        let path = light("ways");
        let was = on_file(&path);
        let program = std::fs::read(path.with_extension("hex")).unwrap();
        for (way, is_on_breadboard) in [("direct", false), ("breadboard", true)] {
            let args = json!({"path": path, "way": way});
            let told = does("arrange", &args);
            assert!(told.starts_with("Wrote "), "{told}");
            assert!(
                told.contains("Before: ") && told.contains("Now: "),
                "{told}"
            );
            assert!(!told.contains("burn"), "{told}");
            let now = on_file(&path);
            assert_eq!(now.breadboard, is_on_breadboard);
            assert!(is_same_circuit(&was, &now));
            let there = std::fs::read(path.with_extension("hex")).unwrap();
            assert_eq!(there, program);

            // Asked again there is nothing to gain, and it stays.
            let told = does("arrange", &args);
            assert!(told.starts_with("Nothing was written"), "{told}");
            assert_eq!(on_file(&path), now);
        }
        // The two of them share a row now, which takes a wire less.
        let now = on_file(&path);
        assert!(now.wires.len() < was.wires.len());

        // What is told of the rest keeps where things are.
        does("build", &json!({"path": path, "author": "Ada"}));
        assert_eq!(on_file(&path).parts, now.parts);
        assert_eq!(on_file(&path).wires, now.wires);
        end(&path);
    }

    #[test]
    fn how_the_circuit_was_is_a_version_to_go_back_to() {
        let path = light("versions");
        let was = on_file(&path);
        let told = does("arrange", &json!({"path": path, "way": "direct"}));
        assert!(told.contains("`restore`"), "{told}");
        assert_ne!(on_file(&path).parts, was.parts);
        does("restore", &json!({"path": path, "version": "0"}));
        let back = on_file(&path);
        assert_eq!((back.parts, back.wires), (was.parts, was.wires));
        end(&path);
    }

    #[test]
    fn what_cannot_be_put_in_order_is_told_and_left_as_it_was() {
        let path = light("held");
        let mut held = on_file(&path);
        held.parts[0].locked = true;
        std::fs::write(&path, held.write().unwrap()).unwrap();
        let told = refused(&json!({"path": path, "way": "direct"}));
        assert!(told.contains("R1 is locked"), "{told}");
        for args in [json!({"path": path}), json!({"path": path, "way": "tidy"})] {
            let told = refused(&args);
            assert!(told.contains("`way` is"), "{told}");
        }
        assert_eq!(on_file(&path), held);

        // On the breadboard it stays, and the light comes to it.
        does("arrange", &json!({"path": path, "way": "breadboard"}));
        let now = on_file(&path);
        assert_eq!(now.parts[0].legs, held.parts[0].legs);
        assert_ne!(now.parts[1].legs, held.parts[1].legs);

        let nowhere = path.with_file_name("none.json");
        let told = refused(&json!({"path": nowhere, "way": "direct"}));
        assert!(told.contains("`build` it first"), "{told}");
        assert!(!nowhere.exists());
        let told = refused(&json!({"path": "example:crossing", "way": "direct"}));
        assert!(told.contains("only read and run"), "{told}");
        end(&path);
    }

    #[test]
    fn what_a_person_did_since_is_kept_and_told() {
        let path = light("person");
        let mut theirs = on_file(&path);
        let mut spare = theirs.parts[0].clone();
        spare.id = "R9".to_owned();
        spare.legs = ["b1", "b5"]
            .map(|hole| Terminal::parse(hole).unwrap())
            .to_vec();
        theirs.parts.push(spare);
        std::fs::write(&path, theirs.write().unwrap()).unwrap();
        let told = does("arrange", &json!({"path": path, "way": "direct"}));
        assert!(told.contains("added R9"), "{told}");
        assert!(is_same_circuit(&theirs, &on_file(&path)));
        end(&path);
    }

    #[test]
    fn a_mistake_in_the_wiring_is_kept_and_told() {
        let parts = json!([{"id": "D1", "kind": "led"}]);
        let nets = json!([["D9", "D1.+"], ["D1.-", "GND"]]);
        let path = built("mistake", &parts, &nets);
        let was = on_file(&path);
        let told = does("arrange", &json!({"path": path, "way": "direct"}));
        assert!(told.contains("would burn"), "{told}");
        assert!(is_same_circuit(&was, &on_file(&path)));
        end(&path);
    }

    #[test]
    fn every_reason_names_what_is_in_the_way() {
        let path = light("reasons");
        let project = on_file(&path);
        let pins = [5, 6, 7].map(Terminal::Digital).to_vec();
        for (why, said) in [
            (Why::Empty, "no part"),
            (Why::Broken("two parts called R1".to_owned()), "called R1"),
            (Why::NoRoom { part: Some(1) }, "D1 was left out"),
            (Why::NoRoom { part: None }, "one breadboard"),
            (Why::Held { part: 0 }, "R1 is locked"),
            (Why::Pins { pins }, "D5, D6, D7"),
            (Why::Stands, "stands on the breadboard"),
            (
                Why::NoPin {
                    pin: Terminal::Three,
                },
                "joined to 3V3",
            ),
            (Why::Worse, "no arrangement"),
        ] {
            let told = refusal(&why, Way::Breadboard, &project);
            assert!(told.starts_with("nothing was changed"), "{told}");
            assert!(told.contains(said), "{told}");
        }
        end(&path);
    }
}
