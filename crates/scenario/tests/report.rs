//! How what came of the scenarios is written, for a person and for a CI.

use protobench_project::Pick;
use protobench_scenario::{End, Failure, Flaw, Mark, Missed, Outcome, Report, Tried};

const ENGLISH: Pick = |english, _| english;
const PORTUGUESE: Pick = |_, portuguese| portuguese;

/// One that passed, one that failed, one that was stopped and a file that
/// could not be read, with what no format takes as it is.
fn report() -> Report {
    let step = |line, text: &str, mark| (line, text.to_owned(), mark);
    let passed = Outcome {
        name: "The light blinks".to_owned(),
        line: 1,
        end: End::Passed,
        ms: 1_001,
        steps: vec![step(3, "expect: {D1: blinking}", Mark::Passed(1_001))],
        said: vec!["hello".to_owned()],
        done: Vec::new(),
    };
    let failed = Outcome {
        name: "The button & the light".to_owned(),
        line: 6,
        end: End::Failed(Failure {
            line: 10,
            ms: 51,
            step: "expect: {D1: lit}".to_owned(),
            missed: vec![Missed {
                line: 10,
                expected: "D1 should be lit".to_owned(),
                seen: "it was dark, with 0 A through it".to_owned(),
            }],
            hint: Some("It came true 20 ms later: `within: 30 ms` waits for it.".to_owned()),
        }),
        ms: 51,
        steps: vec![
            step(8, "press: S1", Mark::Passed(0)),
            step(9, "expect: {D1: lit}", Mark::Failed(51)),
            step(12, "wait: 1 s", Mark::Waiting),
        ],
        said: vec!["T < 5".to_owned(), "\u{1b}[31mred".to_owned()],
        done: Vec::new(),
    };
    let stopped = Outcome {
        name: "It goes on".to_owned(),
        line: 14,
        end: End::Broke("simulating it took too long".to_owned()),
        ms: 2_000,
        steps: vec![step(15, "wait: 60 min", Mark::Failed(2_000))],
        said: Vec::new(),
        done: Vec::new(),
    };
    Report {
        project: "Blink with a button".to_owned(),
        tried: vec![
            Tried {
                file: "tests/blink.yaml".to_owned(),
                outcomes: vec![passed, failed, stopped],
                flaws: Vec::new(),
            },
            Tried {
                file: "tests/other.yaml".to_owned(),
                outcomes: Vec::new(),
                flaws: vec![Flaw {
                    line: 3,
                    said: "there is no part called `D9`: there is D1".to_owned(),
                }],
            },
        ],
    }
}

/// Compares with the file of that name, or writes it when
/// `PROTOBENCH_GOLDEN` is set.
fn golden(name: &str, text: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("PROTOBENCH_GOLDEN").is_some() {
        std::fs::write(&path, text).unwrap();
    }
    let kept = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(kept, text, "{name}");
}

#[test]
fn a_person_reads_what_failed_and_where() {
    golden("report.txt", &report().human(0.5, ENGLISH));
    golden("report.pt.txt", &report().human(0.5, PORTUGUESE));
}

#[test]
fn a_ci_reads_it_as_junit_writes_one() {
    golden("report.xml", &report().junit());
}

#[test]
fn a_program_reads_it_as_json() {
    let text = serde_json::to_string_pretty(&report().json(0.5)).unwrap();
    golden("report.json", &(text + "\n"));
}

#[test]
fn github_marks_the_lines_that_failed() {
    golden("marks.txt", &report().marks("examples/blink/"));
}

#[test]
fn nothing_tried_is_not_a_pass() {
    let mut report = report();
    assert!(!report.is_passed());
    assert!(!report.is_read());
    report.tried.truncate(1);
    report.tried[0].outcomes.truncate(1);
    assert!(report.is_passed());
    report.tried[0].outcomes.clear();
    assert!(!report.is_passed());
}
