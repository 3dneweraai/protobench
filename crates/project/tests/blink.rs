//! The example project, with firmware compiled by avr-gcc, from file to light.

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Project, ReadError, Terminal, build};

const PROJECT: &str = include_str!("../../../examples/blink/blink.json");
const FIRMWARE: &str = include_str!("../../../examples/blink/blink.hex");

const RESISTOR: usize = 0;
const LED: usize = 1;
const BUTTON: usize = 2;

fn blink() -> Built {
    let project = Project::read(PROJECT).unwrap();
    build(&project, &parse_hex(FIRMWARE).unwrap()).unwrap()
}

fn run(built: &mut Built, ms: u64) {
    let to = built.bench.now() + Span::from_ms(ms);
    built.run_until(to).unwrap();
}

fn milliamps(built: &Built, part: usize) -> f64 {
    built.current(part) * 1e3
}

#[test]
fn it_blinks_twice_a_second() {
    let mut built = blink();
    // In the middle of each quarter of a second; the loop runs a little slow.
    run(&mut built, 125);
    for beat in 0..6 {
        let on = milliamps(&built, LED);
        if beat % 2 == 0 {
            assert!((12.0..14.0).contains(&on), "beat {beat}: {on} mA");
        } else {
            assert!(on.abs() < 0.001, "beat {beat}: {on} mA");
        }
        assert!((milliamps(&built, RESISTOR) - on).abs() < 1e-6);
        run(&mut built, 250);
    }
}

#[test]
fn the_button_holds_it_on() {
    let mut built = blink();
    run(&mut built, 375);
    assert!(milliamps(&built, LED).abs() < 0.001);
    let pin = built.net(Terminal::Digital(2)).unwrap();
    assert!(built.bench.voltage(pin).unwrap().0 > 4.9);

    built.press(BUTTON, true).unwrap();
    run(&mut built, 5);
    assert!(built.bench.voltage(pin).unwrap().0 < 0.01);
    assert!(milliamps(&built, LED) > 12.0);
    let board = built.bench.part_current(built.board_led).unwrap().0;
    assert!((0.002..0.004).contains(&board), "{board} A");

    built.press(BUTTON, false).unwrap();
    run(&mut built, 5);
    assert!(milliamps(&built, LED).abs() < 0.001);
}

#[test]
fn every_project_is_open() {
    let closed = PROJECT.replace("  \"license\": \"CERN-OHL-P-2.0\",\n", "");
    assert_ne!(closed, PROJECT);
    assert!(matches!(Project::read(&closed), Err(ReadError::NoLicense)));
    let other = PROJECT.replace("CERN-OHL-P-2.0", "All rights reserved");
    assert!(matches!(Project::read(&other), Err(ReadError::Invalid(_))));
}

#[test]
fn an_author_may_stay_anonymous() {
    let anonymous = PROJECT.replace("  \"author\": \"3D New Era AI\",\n", "");
    let project = Project::read(&anonymous).unwrap();
    assert_eq!(project.author, None);
    let text = serde_json::to_string(&project).unwrap();
    assert!(!text.contains("author"));
    assert_eq!(Project::read(&text).unwrap(), project);
}

#[test]
fn terminals_read_back_as_written() {
    for name in ["D0", "D13", "A5", "GND", "5V", "a1", "j30", "T+1", "B-30"] {
        assert_eq!(Terminal::parse(name).unwrap().to_string(), name);
    }
    for name in [
        "D54", "A16", "k1", "a0", "a31", "T+0", "a+1", "", "é1", "GND1",
    ] {
        assert_eq!(Terminal::parse(name), None, "{name}");
    }
}

#[test]
fn a_project_let_go_says_so_in_its_file_and_no_other_does() {
    let mut project = Project::read(PROJECT).unwrap();
    assert!(!project.apart);
    assert!(!project.write().unwrap().contains("apart"));
    project.apart = true;
    let text = project.write().unwrap();
    assert!(text.contains("\"apart\": true"), "{text}");
    assert_eq!(Project::read(&text).unwrap(), project);
}
