//! The scenarios of the examples hold, and hold the same each time.

use std::sync::Arc;

use protobench_engine_avr::parse_hex;
use protobench_project::{Pick, Project};
use protobench_scenario::{Mark, read, run};

const ENGLISH: Pick = |english, _| english;

fn holds(name: &str, project: &str, firmware: &str, scenarios: &str) {
    let project = Project::read(project).unwrap();
    let program = parse_hex(firmware).unwrap();
    let all = read(scenarios, name, &project, ENGLISH).unwrap_or_else(|flaws| {
        let flaws: Vec<String> = flaws.iter().map(ToString::to_string).collect();
        panic!("{name}: {}", flaws.join("\n"))
    });
    for scenario in all {
        let scenario = Arc::new(scenario);
        let go = || run(&project, &program, &scenario, ENGLISH, None);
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
