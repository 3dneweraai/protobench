//! A part of a library whose code hears its keys: held and let go by a hand,
//! each by its name, and back in time with the rest.

use protobench_contracts::Span;
use protobench_library::{pack_folder, shelve};
use protobench_project::{Built, Project, Terminal, build};

const PROJECT: &str = r##"{
    "format": 2, "name": "Remote", "license": "MIT", "firmware": "a.hex",
    "libraries": [{"from": "ana/remotes", "commit": "COMMIT", "sha256": "HASH"}],
    "parts": [
        {"id": "U1", "kind": "ana/remotes:remote", "legs": ["a10", "a11", "a12"]}
    ],
    "wires": [
        {"from": "5V", "to": "b10", "color": "#ff0000"},
        {"from": "GND", "to": "b12", "color": "#000000"}
    ]
}"##;

fn project() -> Project {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/remote");
    let file = pack_folder(folder.as_ref()).unwrap();
    let (sha256, _) = shelve("ana/remotes", &file).unwrap();
    let text = PROJECT.replace("COMMIT", &"1".repeat(40));
    Project::read(&text.replace("HASH", &sha256)).unwrap()
}

/// A millisecond later, the voltage of its OUT.
fn out(built: &mut Built) -> f64 {
    let until = built.bench.now() + Span::from_ms(1);
    built.run_until(until).unwrap();
    let hole = Terminal::Hole { row: 0, column: 11 };
    let net = built.net(hole).unwrap();
    built.bench.voltage(net).unwrap().0
}

fn is(volts: f64, told: f64) {
    assert!((volts - told).abs() < 1e-3, "{volts} V, and not {told} V");
}

#[test]
fn its_code_hears_each_key_go_down_and_come_up() {
    let project = project();
    let keys = &project.parts[0].kind.package().keys;
    // A program that jumps to itself.
    let mut built = build(&project, &[0xcfff]).unwrap();
    is(out(&mut built), 0.0);
    for (name, volts) in [("1", 0.5), ("OK", 2.0), ("CH-", 3.0)] {
        let key = keys.named(name).unwrap();
        built.press_key(0, key, true).unwrap();
        is(out(&mut built), volts);
        assert!(built.keys(0).unwrap().held().eq([key]));
        built.press_key(0, key, false).unwrap();
        is(out(&mut built), 0.0);
    }
    assert!(built.press_key(0, keys.len(), true).is_err());
}

#[test]
fn a_key_that_is_held_is_held_again_when_time_goes_back() {
    let project = project();
    let mut built = build(&project, &[0xcfff]).unwrap();
    built.press_key(0, 4, true).unwrap();
    is(out(&mut built), 2.5);
    let mut held = Vec::new();
    built.snapshot(&mut held).unwrap();
    built.press_key(0, 4, false).unwrap();
    is(out(&mut built), 0.0);
    built.rewind(&held).unwrap();
    assert!(built.keys(0).unwrap().is_held(4));
    is(out(&mut built), 2.5);
}

/// Kept before anything came of it.
#[test]
fn a_key_pressed_just_before_it_was_kept_is_heard_from_there() {
    let project = project();
    let mut built = build(&project, &[0xcfff]).unwrap();
    is(out(&mut built), 0.0);
    built.press_key(0, 1, true).unwrap();
    let mut held = Vec::new();
    built.snapshot(&mut held).unwrap();
    for _ in 0..2 {
        built.rewind(&held).unwrap();
        is(out(&mut built), 1.0);
    }
    // And in one made again, which was never further than its beginning.
    let mut again = build(&project, &[0xcfff]).unwrap();
    again.rewind(&held).unwrap();
    is(out(&mut again), 1.0);
}
