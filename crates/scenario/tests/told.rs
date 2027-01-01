//! What is told of a scenario that does not hold, and of one that is not
//! written right.

use std::sync::Arc;
use std::time::Duration;

use protobench_engine_avr::parse_hex;
use protobench_project::{Pick, Project};
use protobench_scenario::{End, Failure, Mark, Outcome, read, run};

const ENGLISH: Pick = |english, _| english;
const PORTUGUESE: Pick = |_, portuguese| portuguese;

const BLINK: [&str; 2] = [
    include_str!("../../../examples/blink/blink.json"),
    include_str!("../../../examples/blink/blink.hex"),
];
const TALK: [&str; 2] = [
    include_str!("../../../examples/talk/talk.json"),
    include_str!("../../../examples/talk/talk.hex"),
];
const SAFE: [&str; 2] = [
    include_str!("../../../examples/safe/safe.json"),
    include_str!("../../../examples/safe/safe.hex"),
];

fn go(project: &Project, firmware: &str, text: &str, pick: Pick) -> Outcome {
    let all = read(text, "test", project, pick).unwrap();
    let [scenario] = &all[..] else {
        panic!("{all:?}")
    };
    let program = parse_hex(firmware).unwrap();
    run(project, &program, &Arc::new(scenario.clone()), pick, None)
}

fn failure(outcome: &Outcome) -> &Failure {
    match &outcome.end {
        End::Failed(failure) => failure,
        end => panic!("{end:?}"),
    }
}

fn missed([project, firmware]: [&str; 2], text: &str) -> Outcome {
    go(&Project::read(project).unwrap(), firmware, text, ENGLISH)
}

fn flaws([project, _]: [&str; 2], text: &str) -> Vec<String> {
    let project = Project::read(project).unwrap();
    let flaws = read(text, "test", &project, ENGLISH).unwrap_err();
    flaws.iter().map(ToString::to_string).collect()
}

#[test]
fn a_failure_says_what_should_be_what_was_and_when() {
    let outcome = missed(
        BLINK,
        "steps:\n  - wait: 100 ms\n  - expect:\n      D1: lit\n      pin 8: low\n  - wait: 1 s\n",
    );
    let failure = failure(&outcome);
    assert_eq!((failure.line, failure.ms, outcome.ms), (5, 100, 100));
    assert_eq!(failure.step, "expect: {D1: lit, pin 8: low}");
    let [missed] = &failure.missed[..] else {
        panic!("{failure:?}")
    };
    assert_eq!(missed.expected, "pin 8 should be low");
    assert!(missed.seen.starts_with("it was high, at 4."), "{missed:?}");
    // An eye sees it lit a little after the pin went down.
    assert!(failure.hint.is_some(), "{failure:?}");
    let marks: Vec<Mark> = outcome.steps.iter().map(|(_, _, mark)| *mark).collect();
    assert_eq!(marks, [Mark::Passed(100), Mark::Failed(100), Mark::Waiting]);
}

#[test]
fn what_was_only_late_is_told_with_how_late() {
    let outcome = missed(
        BLINK,
        "steps:\n  - wait: 100 ms\n  - expect: { D1: dark }\n",
    );
    let hint = failure(&outcome).hint.clone().unwrap();
    // Off at 250 ms, and an eye takes some 20 ms to see it.
    assert!(hint.starts_with("It came true 17"), "{hint}");
    assert!(hint.ends_with("`within: 300 ms` waits for it."), "{hint}");
}

#[test]
fn what_does_not_last_is_told_with_how_long_it_did() {
    let outcome = missed(
        BLINK,
        "steps:\n  - expect: { D1: lit }\n    within: 100 ms\n    for: 1 s\n",
    );
    let hint = failure(&outcome).hint.clone().unwrap();
    assert!(hint.starts_with("It was true for 2"), "{hint}");
    assert!(hint.ends_with("and it should be for 1 s."), "{hint}");
}

#[test]
fn what_the_board_said_comes_with_the_failure() {
    let outcome = missed(
        TALK,
        "steps:
  - expect: { serial: { prints: Hello } }
    within: 200 ms
  - type: on
  - expect: { serial: { prints: The light is off. } }
    within: 300 ms
",
    );
    let failure = failure(&outcome);
    let missed = &failure.missed[0];
    assert_eq!(
        missed.expected,
        "the board should say \"The light is off.\""
    );
    assert!(missed.seen.contains("The light is on."), "{missed:?}");
    assert_eq!(
        outcome.said,
        ["Hello. Type on, off or knob.", "The light is on."]
    );
}

#[test]
fn what_must_hold_all_the_while_ends_it_when_it_does_not() {
    let outcome = missed(
        BLINK,
        "always:\n  D1: { current: below 1 mA }\nsteps:\n  - wait: 1 s\n",
    );
    let failure = failure(&outcome);
    assert_eq!(failure.line, 2);
    assert!(failure.ms < 10, "{failure:?}");
    assert!(failure.missed[0].expected.contains("below 1 mA"));
    let outcome = missed(
        TALK,
        "always:\n  serial: { does not print: knob is at }\nsteps:\n  - type: knob\n  - wait: 1 s\n",
    );
    assert!(failure_ms(&outcome) < 200, "{outcome:?}");
}

fn failure_ms(outcome: &Outcome) -> u64 {
    failure(outcome).ms
}

#[test]
fn a_circuit_that_would_burn_fails_by_itself_unless_it_is_meant_to() {
    let mut project = Project::read(BLINK[0]).unwrap();
    for part in &mut project.parts {
        if part.kind.is("resistor") {
            part.kind = part.kind.with("ohms", 1.0);
        }
    }
    let outcome = go(&project, BLINK[1], "steps:\n  - wait: 1 s\n", ENGLISH);
    let failed = failure(&outcome);
    assert_eq!(
        failed.missed[0].expected,
        "nothing should be about to break"
    );
    assert!(failed.missed[0].seen.contains("D1"), "{failed:?}");
    let meant = "dangers: allowed\nsteps:\n  - expect: { D1: burning }\n    within: 1 s\n";
    let outcome = go(&project, BLINK[1], meant, ENGLISH);
    assert!(outcome.is_passed(), "{outcome:#?}");
}

#[test]
fn the_pins_of_a_nano_are_told_by_name_as_those_of_an_uno() {
    let nano = protobench_project::Board::named("nano").unwrap();
    let project = Project::read(BLINK[0]).unwrap();
    let project = protobench_arrange::change_board(&project, nano);
    let project = project.unwrap().project;
    let text = "steps:\n  - expect: { pin 8: high, D1: lit }\n    within: 1 s\n";
    let outcome = go(&project, BLINK[1], text, ENGLISH);
    assert!(outcome.is_passed(), "{outcome:#?}");
    let flaws = read(
        "steps:\n  - expect: { pin 7: high }\n",
        "test",
        &project,
        ENGLISH,
    )
    .unwrap_err();
    let told = flaws[0].to_string();
    assert!(told.contains("nothing is plugged into D7"), "{told}");
}

#[test]
fn it_is_told_in_portuguese_too() {
    let project = Project::read(BLINK[0]).unwrap();
    let text = "steps:\n  - wait: 100 ms\n  - expect: { D1: dark }\n";
    let outcome = go(&project, BLINK[1], text, PORTUGUESE);
    let failure = failure(&outcome);
    assert_eq!(failure.missed[0].expected, "D1 deveria estar apagado");
    assert!(failure.missed[0].seen.starts_with("estava aceso, com "));
    assert!(failure.hint.as_ref().unwrap().contains("Virou verdade"));
}

#[test]
fn what_takes_too_long_is_stopped() {
    let project = Project::read(BLINK[0]).unwrap();
    let program = parse_hex(BLINK[1]).unwrap();
    let all = read("steps:\n  - wait: 60 min\n", "long", &project, ENGLISH).unwrap();
    let most = Some(Duration::from_millis(50));
    let outcome = run(&project, &program, &Arc::new(all[0].clone()), ENGLISH, most);
    let End::Broke(why) = &outcome.end else {
        panic!("{outcome:?}")
    };
    assert!(why.contains("took too long"), "{why}");
}

#[test]
fn a_file_is_told_all_that_is_wrong_with_it_by_its_lines() {
    let told = flaws(
        BLINK,
        "name: Wrong all over
steps:
  - wait: 500
  - press: D1
  - press: S9
  - expect: { D1: on }
  - expect: { D8: high }
  - expect: { pin 7: high }
  - set: S1
  - wait: 1 s
    for: 2 s
  - jump: S1
  - expect: { D1: { angle: 90 } }
  - expect: { D1: { current: below 20 } }
  - press: S1
    key: 5
",
    );
    let begins: Vec<&str> = told
        .iter()
        .map(|flaw| flaw.split(':').next().unwrap())
        .collect();
    let lines = [3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14, 16];
    let lines: Vec<String> = lines.iter().map(|line| format!("line {line}")).collect();
    assert_eq!(begins, lines, "{told:#?}");
    for (flaw, has) in told.iter().zip([
        "as in 500 ms",
        "D1 is no button",
        "there is R1, D1, S1",
        "`lit`, `dark`, `blinking` or `burning`",
        "write `pin 8`",
        "nothing is plugged into D7",
        "nothing to set on S1",
        "`wait` goes alone",
        "a step begins with",
        "`current`",
        "as in 20 mA",
        "`press` goes `for`",
    ]) {
        assert!(flaw.contains(has), "{flaw}, not {has}");
    }
}

#[test]
fn a_file_with_no_scenario_or_with_words_nobody_knows_is_refused() {
    assert!(flaws(BLINK, "")[0].contains("begins with `steps:`"));
    assert!(flaws(BLINK, "# nothing yet\n")[0].contains("no scenario here"));
    assert!(flaws(BLINK, "name: One\n")[0].contains("has `steps:`"));
    assert!(flaws(BLINK, "stps: []\nsteps: []\n")[0].contains("and not `stps`"));
    assert!(flaws(BLINK, "just words\n")[0].contains("has `steps:`"));
    assert!(flaws(BLINK, "dangers: some\nsteps: []\n")[0].contains("`allowed`"));
    assert!(flaws(BLINK, "steps: press\n")[0].contains("are a list"));
    for empty in ["{}", "", "{ D1: {} }", "{ D1: }"] {
        let text = format!("steps:\n  - expect: {empty}\n");
        assert!(flaws(BLINK, &text)[0].starts_with("line 2"), "{empty}");
    }
    assert!(flaws(TALK, "steps:\n  - set: R1\n    turn: 120%\n")[0].contains("line 2"));
    assert!(flaws(TALK, "steps:\n  - set: R1\n    light: 1\n")[0].contains("it has `turn`"));
    assert!(flaws(SAFE, "steps:\n  - press: KP1\n")[0].contains("which key"));
    assert!(flaws(SAFE, "steps:\n  - press: KP1\n    keys: 12x\n")[0].contains("123A456B"));
}

#[test]
fn a_part_is_called_by_its_id_or_by_the_name_it_was_given() {
    let mut project = Project::read(BLINK[0]).unwrap();
    let light = project.parts.iter_mut().find(|part| part.id == "D1");
    light.unwrap().name = Some("Lamp".to_owned());
    let text = "steps:\n  - expect: { Lamp: lit, D1: lit }\n    within: 100 ms\n";
    assert!(go(&project, BLINK[1], text, ENGLISH).is_passed());
    for part in &mut project.parts {
        part.name = Some("Lamp".to_owned());
    }
    assert!(read(text, "test", &project, ENGLISH).is_err());
}

#[test]
fn a_problem_the_window_lists_is_asked_about_by_its_name() {
    let project = Project::read(BLINK[0]).unwrap();
    let text = "steps:\n  - wait: 1 s\n  - expect: { problems: none, dangers: none }\n";
    let outcome = go(&project, BLINK[1], text, ENGLISH);
    assert!(outcome.is_passed(), "{outcome:#?}");
    let text = "steps:\n  - expect: { problems: { found: no-resistor } }\n";
    let outcome = go(&project, BLINK[1], text, ENGLISH);
    assert_eq!(failure(&outcome).missed[0].seen, "there was none");
}

#[test]
fn a_date_is_one_there_is_and_has_nothing_between_it_and_another() {
    let alarm = [include_str!("../../../examples/alarm/alarm.json"), ""];
    let set = |more: &str| flaws(alarm, &format!("steps:\n  - set: U1\n    time: {more}\n"));
    assert_eq!(
        set("2027-02-29T07:00:00"),
        ["line 3: `time` is a date and a time, such as 2027-01-01T08:30:00"]
    );
    let [told] = &set("2027-02-28 07:00\n    over: 1 s")[..] else {
        panic!("it may be taken there little by little");
    };
    assert!(told.contains("leave `over` out"), "{told}");
}
