use protobench_project::Kind;
use serde_json::json;

use super::*;
use crate::{
    Opened,
    mcp::tests::{bench, call},
};

/// This program for so many milliseconds, recorded.
fn ran(program: &[u16], ms: u64) -> Sim {
    let mut opened = Opened::blink().unwrap();
    opened.program = program.to_vec();
    let mut sim = Sim::new(opened).unwrap();
    sim.remember(Some(1 << 20));
    for _ in 0..ms {
        sim.run_for(Span::from_ms(1));
    }
    sim
}

/// Counts at 0x100 and turns pin 13 over, and waits, for ever:
/// 0 sbi DDRB,5; 2 inc r17; 4 sts 0x100,r17; 8 sbi PINB,5; 10 ldi r18,0;
/// 12 dec r18; 14 brne .-4; 16 rjmp to 2.
const COUNTS: [u16; 9] = [
    0x9a25, 0x9513, 0x9310, 0x0100, 0x9a1d, 0xe020, 0x952a, 0xf7f1, 0xcff8,
];

fn asked(sim: &mut Sim, args: &Value) -> Result<String, String> {
    go(sim, &Source::default(), args, PATIENCE)
}

#[test]
fn a_stranger_does_not_go_back_in_a_run() {
    crate::mcp::tool::tests::has("rewind", false);
}

#[test]
fn an_assistant_goes_back_change_by_change_and_forward_again() {
    let mut sim = ran(&COUNTS, 5);
    let end = sim.seconds();
    let told = asked(&mut sim, &json!({"before": "D13", "read": ["0x100:1"]})).unwrap();
    assert!(told.contains("D13 was "), "{told}");
    assert!(
        told.contains("The instruction right before was 0x0008 sbi PINB, 5."),
        "{told}"
    );
    assert!(told.contains("0x100:1"), "{told}");
    assert!(told.contains("The run ended at 0.005000 s"), "{told}");
    let first = sim.seconds();
    assert!(first < end);

    // Two at once are the same as one and one.
    asked(&mut sim, &json!({"before": "D13", "times": 2})).unwrap();
    let twice = sim.seconds();
    asked(&mut sim, &json!({"to": first})).unwrap();
    asked(&mut sim, &json!({"before": "D13"})).unwrap();
    assert!(twice < sim.seconds() && sim.seconds() < first);
    asked(&mut sim, &json!({"before": "D13"})).unwrap();
    assert!((sim.seconds() - twice).abs() < 1e-9);

    // What was written, with what was there.
    asked(&mut sim, &json!({"to": 1})).unwrap();
    assert!((sim.seconds() - end).abs() < 1e-9 && !sim.is_back());
    let told = asked(&mut sim, &json!({"before": "0x100:1"})).unwrap();
    assert!(told.contains("right before 0x100:1 went from "), "{told}");
    let told = asked(&mut sim, &json!({"before": "instruction"})).unwrap();
    assert!(told.contains("next is "), "{told}");
}

#[test]
fn what_cannot_be_gone_back_to_is_said_and_the_run_stays_where_it_was() {
    let mut sim = ran(&COUNTS, 3);
    let end = sim.seconds();
    for (args, why) in [
        (json!({}), "say where to go"),
        (json!({"to": 0, "before": "D13"}), "say where to go"),
        (json!({"to": 0, "times": 2}), "`times` goes with `before`"),
        (json!({"before": "D13", "times": 0}), "from 1 to 100"),
        (json!({"before": "count"}), "nothing is called `count`"),
        (json!({"before": "PC"}), "nothing the program writes to"),
        (json!({"before": "D7"}), "it did not change"),
        (json!({"before": "danger"}), "nothing took more"),
        (
            json!({"before": "D13", "read": ["count"]}),
            "nothing is called",
        ),
    ] {
        let told = asked(&mut sim, &args).unwrap_err();
        assert!(told.contains(why), "{args}: {told}");
        assert!((sim.seconds() - end).abs() < 1e-9, "{args}");
    }
    // Fewer than were asked for are what there is.
    let told = asked(&mut sim, &json!({"before": "DDRB", "times": 5})).unwrap();
    assert!(told.contains("changed only 1 times"), "{told}");
    assert!(sim.seconds() < 1e-9);
}

#[test]
fn a_run_that_stopped_at_an_error_is_gone_back_in() {
    // The same, and in place of the jump back something no chip does.
    let mut wrong = COUNTS;
    wrong[8] = 0xff0f;
    let mut sim = ran(&wrong, 3);
    assert!(sim.error.is_some());
    let told = asked(&mut sim, &json!({"before": "D13"})).unwrap();
    assert!(told.contains("D13 was low and is high"), "{told}");
    assert!(sim.error.is_none());
    // The end of it is right before the instruction that is none.
    let told = asked(&mut sim, &json!({"to": 1})).unwrap();
    assert!(told.contains("next is 0x0010"), "{told}");
}

#[test]
fn the_first_time_something_took_too_much_is_found() {
    let mut opened = Opened::blink().unwrap();
    let parts = &mut opened.project.parts;
    let resistor = parts
        .iter_mut()
        .find(|part| matches!(part.kind, Kind::Resistor { .. }));
    resistor.unwrap().kind = Kind::Resistor { ohms: 10.0 };
    let mut sim = Sim::new(opened).unwrap();
    sim.remember(Some(1 << 20));
    for _ in 0..1_500 {
        sim.run_for(Span::from_ms(1));
    }
    assert!(sim.danger().is_some());
    let told = asked(&mut sim, &json!({"before": "danger"})).unwrap();
    assert!(told.contains("right before this was first so"), "{told}");
    assert!(sim.danger().is_none(), "{told}");
    // And right after it is there.
    let to = sim.seconds() + 0.002;
    asked(&mut sim, &json!({"to": to})).unwrap();
    assert!(sim.danger().is_some());
}

#[test]
#[ignore = "only the last run is kept: it runs with no other test beside it"]
fn the_last_run_is_gone_back_in_and_goes_on_from_there() {
    let path = "example:blink-with-a-button";
    let (told, wrong) = call("rewind", &json!({"path": bench("nothing"), "before": "D8"}));
    assert!(wrong, "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 1200}]}));
    assert!(!wrong, "{told}");
    let (told, wrong) = call("rewind", &json!({"path": path, "before": "D8"}));
    assert!(!wrong && told.contains("D8 was "), "{told}");
    assert!(told.contains("The run ended at 1.200000 s"), "{told}");
    let on = json!({"path": path, "steps": [{"ms": 10}], "continue": true});
    let (told, wrong) = call("run", &on);
    assert!(!wrong, "{told}");
    let (told, wrong) = call("rewind", &json!({"path": path, "to": 9}));
    assert!(!wrong && !told.contains("At 1.2"), "{told}");
}
