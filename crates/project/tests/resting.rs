//! A part that has nothing to do, when a hand changes it.

use protobench_contracts::Span;
use protobench_project::{Kind, Project, build};

/// The screw of the driver of a stepper motor is turned while nothing moves.
#[test]
fn a_part_at_rest_that_a_hand_sets_goes_on_from_now() {
    let text = include_str!("../../../examples/conveyor/conveyor.json");
    let project = Project::read(text).unwrap();
    let is_driver = |kind: Kind| kind.is("a4988");
    let driver = project.parts.iter().position(|part| is_driver(part.kind));
    let driver = driver.unwrap();
    // A program that jumps to itself.
    let mut built = build(&project, &[0xcfff]).unwrap();
    for limit in [0.35, 2.0, 1.0] {
        let until = built.bench.now() + Span::from_ms(50);
        built.run_until(until).unwrap();
        let now = built.kind(driver).unwrap();
        built.set(driver, now.with("limit", limit)).unwrap();
    }
    let until = built.bench.now() + Span::from_ms(50);
    built.run_until(until).unwrap();
}
