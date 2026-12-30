//! The scenarios of a project tried for an assistant: the ones beside it, or
//! one it has just written.

use std::{
    fmt::Write as _,
    sync::Arc,
    time::{Duration, Instant},
};

use protobench_scenario::{Report, Tried, read, run};

use super::{
    PATIENCE, files,
    tool::{Call, Done, Effect, Given, PATH_TOO, Takes, Tool, say},
};
use crate::trials::{ENGLISH, beside, chosen, stem};

macro_rules! example {
    () => {
        "name: The button lights it\n\
         steps:\n\
         \x20 - press: S1\n\
         \x20 - expect: { D1: lit, pin 8: high }\n\
         \x20   within: 50 ms\n\
         \x20 - release: S1\n\
         \x20 - wait: 1 s\n\
         \x20 - expect: { D1: dark, serial: { prints: \"off\" }, problems: none }\n"
    };
}

macro_rules! about {
    ($which:literal) => {
        concat!(
            "Tries scenarios on a project, or on `example:<name>`. A scenario says, over the \
             circuit's own time, what a person does on the bench and what must then be true, \
             and it ends the same every time: it is how to know that what worked still does \
             after a change. ",
            $which,
            " Answers which passed, and for one that failed the line, what should be true, what \
             was, when, and the last the board said. One is written in YAML:\n",
            example!(),
            "Others are `set: R1` with `turn: 80%` and `over: 2 s`, and `type: on`. What cannot \
             be read is told by its line, with what may go there."
        )
    };
}

/// What the scenarios add to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "test",
    "Try the scenarios of a project",
    about!(
        "With no `scenario`, it tries the files `tests/*.yaml` beside the project; with one, \
         that one alone, which is not written anywhere."
    ),
    Effect::Reads,
    |call| say(test(call)),
)
.at(75)
.takes(&[
    PATH_TOO,
    Takes::new(
        "scenario",
        Given::Text,
        "A scenario to try, as the text of its file. Several go in one text, with `---` on a \
         line of its own between them.",
    ),
    Takes::new(
        "only",
        Given::Texts,
        "Which of them to try, by their names. All of them, when left out.",
    )
    .at_most(50),
])
.for_strangers_as(
    "Try scenarios on a project",
    about!("It tries the ones given as `scenario`."),
)
.doing(["trying its scenarios…", "testando os cenários…"])
.did(Done::Said(["tried its scenarios", "testou os cenários"]))];

fn test(call: &Call) -> Result<String, String> {
    let (place, args) = (call.place, call.args);
    let opened = call.opened()?;
    let path = args["path"].as_str().unwrap_or_default();
    let all = if let Some(text) = args["scenario"].as_str() {
        vec![("scenario".to_owned(), text.to_owned())]
    } else if !place.is_here() || path.starts_with("example:") {
        return Err("`scenario` is the text of a scenario to try: none is kept here".to_owned());
    } else {
        beside(&files(place, args)?.project)?
    };
    if all.is_empty() {
        return Err(
            "there is no scenario beside this project: they go in the folder tests, in files \
             that end in .yaml. Or give one as `scenario`"
                .to_owned(),
        );
    }
    let all = all.into_iter().map(|(file, text)| {
        let scenes = read(&text, stem(&file), &opened.project, ENGLISH);
        (file, scenes)
    });
    let only = args["only"].as_array().into_iter().flatten();
    let only: Option<Vec<String>> = only.map(|name| Some(name.as_str()?.to_owned())).collect();
    let only = only.ok_or("`only` has the names of scenarios")?;
    let all = chosen(all.collect(), &only)?;

    let _turn = place.turn()?;
    let start = Instant::now();
    let left = || PATIENCE.saturating_sub(start.elapsed());
    let mut late = 0;
    let mut tried = Vec::new();
    for (file, scenes) in all {
        let (scenes, flaws) = match scenes {
            Ok(scenes) => (scenes, Vec::new()),
            Err(flaws) => (Vec::new(), flaws),
        };
        let mut outcomes = Vec::new();
        for scene in scenes {
            if left() == Duration::ZERO {
                late += 1;
                continue;
            }
            let (project, program) = (&opened.project, &opened.program);
            let outcome = run(project, program, &Arc::new(scene), ENGLISH, Some(left()));
            outcomes.push(outcome);
        }
        tried.push(Tried {
            file,
            outcomes,
            flaws,
        });
    }
    let report = Report {
        project: opened.project.name.clone(),
        tried,
    };
    let mut told = report.human(start.elapsed().as_secs_f64(), ENGLISH);
    if late > 0 {
        let most = PATIENCE.as_secs();
        let _ = writeln!(
            told,
            "{late} more were not tried: a call takes {most} s at most. Name them in `only`."
        );
    }
    // One that fails is an answer. One that is no scenario yet is to be mended.
    if report.is_read() {
        Ok(told)
    } else {
        Err(told)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::super::{
        tests::{bench, call},
        tool::tests::has,
    };
    use super::*;
    use crate::Opened;

    const HELD: &str = "name: It stays on while held\nsteps:\n  - press: S1\n  - wait: 30 ms\n  \
                        - expect: { D1: lit }\n";

    #[test]
    fn it_is_there_for_strangers_too() {
        has("test", true);
    }

    #[test]
    fn what_it_says_a_scenario_is_can_be_read() {
        let project = Opened::from_example("blink-with-a-button").unwrap().project;
        let scenes = read(example!(), "", &project, ENGLISH).unwrap();
        assert_eq!(scenes[0].name, "The button lights it");
        assert_eq!(scenes[0].steps.len(), 5);
    }

    #[test]
    fn a_scenario_that_was_just_written_is_tried() {
        let ask = |text: &str| {
            call(
                "test",
                &json!({"path": "example:blink-with-a-button", "scenario": text}),
            )
        };
        let (told, wrong) = ask(HELD);
        assert!(
            !wrong && told.contains("ok   It stays on while held"),
            "{told}"
        );
        assert!(told.contains("1 passed, 0 failed."), "{told}");

        // It failing is what was asked, and not something wrong with the call.
        let (told, wrong) = ask(&HELD.replace("lit", "dark"));
        assert!(!wrong && told.contains("0 passed, 1 failed"), "{told}");
        assert!(told.contains("line 5, at "), "{told}");
        assert!(told.contains("D1 should be dark."), "{told}");

        let (told, wrong) = ask("steps:\n  - press: S9\n");
        assert!(wrong && told.contains("line 2: "), "{told}");
    }

    #[test]
    fn the_scenarios_beside_a_project_are_tried_and_one_can_be_named() {
        let path = bench("scenarios");
        let folder = Path::new(&path).parent().unwrap();
        let hex = include_str!("../../../../examples/blink/blink.hex");
        let project = include_str!("../../../../examples/blink/blink.json");
        std::fs::write(&path, project).unwrap();
        std::fs::write(folder.join("blink.hex"), hex).unwrap();
        let _ = std::fs::remove_dir_all(folder.join("tests"));
        let (told, wrong) = call("test", &json!({ "path": path }));
        assert!(wrong && told.contains("no scenario beside"), "{told}");

        std::fs::create_dir_all(folder.join("tests")).unwrap();
        std::fs::write(folder.join("tests/held.yaml"), HELD).unwrap();
        let other = "name: Another\nsteps:\n  - wait: 5 ms\n";
        std::fs::write(folder.join("tests/other.yaml"), other).unwrap();
        let (told, wrong) = call("test", &json!({ "path": path }));
        assert!(!wrong && told.contains("2 passed, 0 failed."), "{told}");
        assert!(told.contains("tests/held.yaml\n"), "{told}");
        let (told, wrong) = call("test", &json!({"path": path, "only": ["another"]}));
        assert!(!wrong && told.contains("1 passed, 0 failed."), "{told}");
        let (told, wrong) = call("test", &json!({"path": path, "only": ["none"]}));
        assert!(wrong && told.contains("no scenario called none"), "{told}");
    }

    #[test]
    fn an_example_has_none_of_its_own_here() {
        let (told, wrong) = call("test", &json!({"path": "example:blink-with-a-button"}));
        assert!(wrong && told.contains("`scenario` is the text"), "{told}");
    }
}
