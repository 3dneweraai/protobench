//! The current of what feeds the others, as a scenario asks for it: all that
//! goes out by its legs, and not only what it takes for itself.

use std::sync::Arc;

use protobench_engine_avr::parse_hex;
use protobench_project::{Pick, Project};
use protobench_scenario::{End, read, run};

const ENGLISH: Pick = |english, _| english;

const BLINK: &str = include_str!("../../../examples/blink/blink.hex");
const CHASER: [&str; 2] = [
    include_str!("../../../examples/chaser/chaser.json"),
    include_str!("../../../examples/chaser/chaser.hex"),
];

/// A supply of 12 V across a resistor of 1 kΩ.
const SUPPLY: &str = r##"{
  "format": 1,
  "name": "A supply at work",
  "license": "MIT",
  "firmware": "blink.hex",
  "parts": [
    {"id": "PS1", "kind": "supply", "volts": 12, "legs": ["a10", "a11"]},
    {"id": "R1", "kind": "resistor", "ohms": 1000, "legs": ["c10", "c11"]}
  ],
  "wires": [{"from": "GND", "to": "b11", "color": "#2b2d31"}]
}"##;

fn holds([project, firmware]: [&str; 2], text: &str) {
    let project = Project::read(project).unwrap();
    let all = read(text, "test", &project, ENGLISH).unwrap();
    let [scenario] = &all[..] else {
        panic!("{all:?}")
    };
    let program = parse_hex(firmware).unwrap();
    let scenario = Arc::new(scenario.clone());
    let outcome = run(&project, &program, &scenario, ENGLISH, None);
    assert!(matches!(outcome.end, End::Passed), "{:?}", outcome.end);
}

#[test]
fn a_supply_gives_what_goes_through_what_it_feeds() {
    holds(
        [SUPPLY, BLINK],
        "steps:
  - wait: 200 ms
  - expect:
      R1: { current: 12 mA ± 0.2 }
      PS1: { current: 12 mA ± 0.5, peak: below 13 mA }
",
    );
}

#[test]
fn a_chip_takes_what_its_outputs_give() {
    // One of its eight lights is on at any time, behind 470 Ω.
    holds(
        CHASER,
        "steps:
  - wait: 300 ms
  - expect:
      U1: { current: between 4 and 8 mA }
",
    );
}
