//! The scenarios of the examples hold, and hold the same each time, on the Uno
//! they are made for and on a Nano.

use std::sync::Arc;

use protobench_engine_avr::parse_hex;
use protobench_project::{Board, Pick, Project};
use protobench_scenario::{Mark, read, run};

const ENGLISH: Pick = |english, _| english;

/// Those with more on the breadboard than fits beside a Nano.
const TOO_LARGE: [&str; 2] = ["chaser", "crossing"];

fn holds(name: &str, project: &str, firmware: &str, scenarios: &str) {
    let project = Project::read(project).unwrap();
    holds_on(name, &project, firmware, scenarios);
    // The same program, on another board with the same chip.
    let nano = Board::named("nano").unwrap();
    match protobench_arrange::change_board(&project, nano) {
        Ok(on_it) => {
            assert!(!TOO_LARGE.contains(&name), "{name} fits");
            holds_on(name, &on_it.project, firmware, scenarios);
        }
        Err(why) => assert!(TOO_LARGE.contains(&name), "{name}: {why:?}"),
    }
}

fn holds_on(name: &str, project: &Project, firmware: &str, scenarios: &str) {
    let program = parse_hex(firmware).unwrap();
    let all = read(scenarios, name, project, ENGLISH).unwrap_or_else(|flaws| {
        let flaws: Vec<String> = flaws.iter().map(ToString::to_string).collect();
        panic!("{name}: {}", flaws.join("\n"))
    });
    for scenario in all {
        let scenario = Arc::new(scenario);
        let go = || run(project, &program, &scenario, ENGLISH, None);
        let outcome = go();
        assert!(outcome.is_passed(), "{name}: {outcome:#?}");
        // Time is of the simulation: another go is the same to the last bit.
        assert_eq!(outcome, go(), "{name}");
        for (line, _, mark) in &outcome.steps {
            assert!(matches!(mark, Mark::Passed(_)), "{name}, line {line}");
        }
    }
}

macro_rules! examples {
    ($($name:ident)*) => {
        $(
            #[test]
            fn $name() {
                holds(
                    stringify!($name),
                    include_str!(concat!(
                        "../../../examples/", stringify!($name), "/", stringify!($name), ".json"
                    )),
                    include_str!(concat!(
                        "../../../examples/", stringify!($name), "/", stringify!($name), ".hex"
                    )),
                    include_str!(concat!(
                        "../../../examples/", stringify!($name), "/tests/", stringify!($name),
                        ".yaml"
                    )),
                );
            }
        )*
    };
}

examples! {
    blink chaser crossing dimmer fan melody nightlight parking plotter rainbow safe talk
    thermometer volume weather
}
