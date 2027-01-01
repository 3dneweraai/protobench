//! An ESP32-C3 `SuperMini` stands on the breadboard, with a program as the
//! Arduino makes it. What the program is: `crates/engine-esp/programs`.

use protobench_contracts::Span;
use protobench_project::{
    Board, Built, Chip, OnAir, Project, Reads, Record, Served, Terminal, Wireless, air::Went,
    build, findings, program_of_image,
};

/// An LED from pin 3, which is in `g5`, to the ground in `g2`, and a button
/// from pin 10, in `c6`, to the same ground.
const BENCH: &str = include_str!("esp32c3.json");
const PROGRAM: &[u8] = include_bytes!("../../engine-esp/programs/first.bin");

fn supermini() -> Board {
    Board::named("esp32c3_supermini").unwrap()
}

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

fn built() -> (Project, Built) {
    let project = Project::read(BENCH).unwrap();
    let built = build(&project, &program_of_image(PROGRAM)).unwrap();
    (project, built)
}

fn wait(built: &mut Built, ms: u64) {
    let until = built.bench.now() + Span::from_ms(ms);
    built.run_until(until).unwrap();
}

/// The current of the light of the board.
fn own(built: &Built) -> f64 {
    built.bench.part_current(built.board_led).unwrap().0
}

fn said(built: &Built) -> String {
    String::from_utf8(built.serial.take()).unwrap()
}

#[test]
fn each_of_its_pins_is_in_a_hole_as_on_the_real_one() {
    let board = supermini();
    assert_eq!(board.chip(), Chip::Esp32c3);
    // With the USB to the left, the first of each side is at the left.
    for (pin, hole) in [
        ("D5", "c1"),
        ("D21", "c8"),
        ("5V", "g1"),
        ("GND", "g2"),
        ("3V3", "g3"),
        ("D4", "g4"),
        ("D0", "g8"),
    ] {
        assert_eq!(board.seat(at(pin)), Some(at(hole)), "{pin}");
    }
    assert_eq!(board.two_wire(), ["D8", "D9"].map(at));
    assert!(board.measures(at("D4")) && !board.measures(at("D6")));
    assert!(board.is_usb_inside() && board.lights_low());
}

#[test]
fn a_program_of_the_arduino_blinks_on_the_bench_and_talks_by_the_cable() {
    let (project, mut built) = built();
    let led = project
        .parts
        .iter()
        .position(|part| part.id == "D1")
        .unwrap();
    let (mut both, mut edges, mut was) = (0, 0, None);
    for _ in 0..200 {
        wait(&mut built, 10);
        let (light, its) = (built.current(led) > 1e-3, own(&built) > 5e-5);
        // Its own is lit by the pin that is low, and the program has the two
        // pins at the same level.
        both += usize::from(light && its);
        edges += usize::from(was.is_some_and(|was| was != light));
        was = Some(light);
        if edges > 0 {
            assert_ne!(light, its, "at {:?}", built.bench.now());
        }
    }
    assert_eq!(both, 0);
    assert!((3..=5).contains(&edges), "{edges}");
    let said = said(&built);
    // The ROM of the chip says how it starts by the cable too.
    assert!(said.starts_with("ESP-ROM:esp32c3"), "{said:?}");
    assert!(said.ends_with("\r\nhello\r\n"), "{said:?}");
}

#[test]
fn what_is_typed_gets_to_the_program_and_is_answered() {
    let (_, mut built) = built();
    wait(&mut built, 300);
    said(&built);
    built.type_in(b"ping\n");
    wait(&mut built, 20);
    let said = said(&built);
    assert!(said.contains("you said ping"), "{said:?}");
}

#[test]
fn a_press_is_seen_by_the_program() {
    let (project, mut built) = built();
    let button = project
        .parts
        .iter()
        .position(|part| part.id == "S1")
        .unwrap();
    wait(&mut built, 300);
    said(&built);
    built.press(button, true).unwrap();
    wait(&mut built, 30);
    assert!(said(&built).contains("pressed"));
}

#[test]
fn what_was_run_is_run_again_the_same() {
    let (_, mut one) = built();
    one.remember(64 << 20);
    let text = |built: &mut Built| {
        wait(built, 10);
        built.type_in(b"again\n");
        wait(built, 700);
        said(built)
    };
    wait(&mut one, 1_000);
    said(&one);
    let middle = one.bench.now();
    let first = text(&mut one);
    one.seek(middle).unwrap();
    assert_eq!(one.bench.now(), middle);
    one.go_on();
    assert_eq!(text(&mut one), first);
    assert!(first.contains("you said again"), "{first:?}");
}

#[test]
fn nothing_is_found_wrong_with_it() {
    let (project, mut built) = built();
    let mut record = Record::default();
    for _ in 0..3_500 {
        wait(&mut built, 1);
        let did = built.did();
        record.note(&project, &built, &did);
    }
    let facts = record.facts();
    assert!(facts.pin(at("D3")).was_output);
    assert_eq!(facts.pin(at("D10")).reads, Reads::Yes);
    assert_eq!(findings(&project, Some(&facts)), []);
}

#[test]
fn with_no_program_the_chip_says_so_and_does_nothing() {
    let project = Project::read(BENCH).unwrap();
    for program in [&[][..], &[0xcfff]] {
        let mut built = build(&project, program).unwrap();
        wait(&mut built, 1_000);
        assert!(built.current(1) < 1e-6);
        let said = said(&built);
        assert!(said.contains("invalid header"), "{program:x?} {said:.400}");
    }
}

/// The same bench with a program that joins a network, asks a page of it and
/// talks to a broker.
fn joined() -> (Project, Built) {
    let mut project = Project::read(BENCH).unwrap();
    let hello = Served {
        path: "/hello".into(),
        content: "hi from the bench".into(),
        status: 200,
    };
    project.network = Some(Wireless {
        password: Some("a good password".into()),
        pages: vec![hello],
        ..Wireless::default()
    });
    let program = include_bytes!("../../engine-esp/programs/connected.bin");
    let built = build(&project, &program_of_image(program)).unwrap();
    (project, built)
}

fn told(topic: &str, content: &str) -> OnAir {
    OnAir::Publish {
        topic: topic.into(),
        content: content.into(),
        kept: false,
    }
}

#[test]
fn a_program_finds_the_network_of_the_project_and_is_heard_on_it() {
    let (_, mut built) = joined();
    built.remember(64 << 20);
    wait(&mut built, 5_000);
    let first = said(&built);
    // Whatever names the program has, they lead to the server of the bench.
    assert!(first.contains("192.168.1.100"), "{first:?}");
    assert!(first.contains("200 hi from the bench"), "{first:?}");
    let network = built.air().unwrap().network();
    assert_eq!(network.web().requests()[0].path, "/hello");
    let heard = network.broker().messages().iter();
    let heard: Vec<_> = heard
        .map(|one| (&one.topic[..], &one.content[..]))
        .collect();
    assert_eq!(heard, [("board/state", &b"here"[..])]);

    let middle = built.bench.now();
    let go_on = |built: &mut Built| {
        built.set_on_air(told("board/light", "200"));
        // It serves no page.
        let opened = built.set_on_air(OnAir::open("/"));
        wait(built, 200);
        let network = built.air().unwrap().network();
        assert_eq!(network.opened()[0].went, Went::Refused);
        (opened, said(built), built.sum())
    };
    let once = go_on(&mut built);
    assert!(once.1.contains("board/light is 200"), "{once:?}");
    built.seek(middle).unwrap();
    assert!(built.air().unwrap().network().opened().is_empty());
    built.go_on();
    assert_eq!(go_on(&mut built), once, "the same run");
}

#[test]
fn a_run_on_a_network_is_done_again_from_what_was_written_of_it() {
    let (mut project, mut built) = joined();
    built.write_down(&project);
    wait(&mut built, 5_000);
    built.set_on_air(told("board/light", "9"));
    built.set_on_air(OnAir::Switch(false));
    // What the server says later is not what it said at the start.
    project.network.as_mut().unwrap().pages.clear();
    wait(&mut built, 300);
    let (first, replay) = built.replay(&project).unwrap();
    assert_eq!(first.network.as_ref().unwrap().pages.len(), 1);
    let text = replay.write();
    let mut replay = protobench_project::Replay::read(&text, &first).unwrap();
    let program = include_bytes!("../../engine-esp/programs/connected.bin");
    let mut other = build(&first, &program_of_image(program)).unwrap();
    while let Some(act) = replay.next_act() {
        other.act(act).unwrap();
    }
    assert_eq!(other.sum(), replay.sum());
    assert!(!other.air().unwrap().point().is_on());
}
