//! An Arduino Nano stands on the breadboard, with its pins in the holes: what
//! goes to a pin goes in a hole of the same column.

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{
    Board, Change, FORMAT_OF_BOARDS, Kind, Last, LedColor, Netlist, Paths, Project, ReadError,
    Refusal, Side, Terminal, build, findings,
};

/// The blink of the examples, on a Nano: pin 8 is in `g5`, pin 2 in `g11` and
/// a ground in `g12`.
const BLINK: &str = r##"{
    "format": 3, "name": "Blink", "license": "CERN-OHL-P-2.0", "firmware": "blink.hex",
    "board": "nano",
    "parts": [
        {"id": "R1", "kind": "resistor", "ohms": 220, "legs": ["h5", "h20"]},
        {"id": "D1", "kind": "led", "color": "red", "legs": ["i20", "i21"]},
        {"id": "S1", "kind": "button", "legs": ["e25", "f27"]}
    ],
    "wires": [
        {"from": "j21", "to": "h12", "color": "#2b2d31"},
        {"from": "h11", "to": "a25", "color": "#3f7fd9"},
        {"from": "j27", "to": "i12", "color": "#2b2d31"}
    ]
}"##;
const UNO: &str = include_str!("../../../examples/blink/blink.json");

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

fn nano() -> Board {
    Board::named("nano").unwrap()
}

fn blink() -> Project {
    Project::read(BLINK).unwrap()
}

fn run(project: &Project, ms: u64) -> protobench_project::Built {
    let firmware = include_str!("../../../examples/blink/blink.hex");
    let mut built = build(project, &parse_hex(firmware).unwrap()).unwrap();
    built
        .run_until(built.bench.now() + Span::from_ms(ms))
        .unwrap();
    built
}

#[test]
fn what_is_in_the_column_of_a_pin_is_joined_to_it() {
    let (nano, uno) = (blink(), Project::read(UNO).unwrap());
    // The same program sees the same circuit: the light goes on and off at the
    // same time, with the same current.
    let (mut one, mut other) = (run(&nano, 1), run(&uno, 1));
    let mut was_on = [false; 2];
    for _ in 0..40 {
        for built in [&mut one, &mut other] {
            built
                .run_until(built.bench.now() + Span::from_ms(50))
                .unwrap();
        }
        let (here, there) = (one.current(1), other.current(1));
        assert!((here - there).abs() < 1e-6, "{here} and {there}");
        was_on[usize::from(here > 0.005)] = true;
    }
    assert_eq!(was_on, [true, true]);
    assert_eq!(findings(&nano, None), []);
}

#[test]
fn a_pin_with_nothing_in_its_column_is_in_no_net() {
    let project = blink();
    let netlist = Netlist::new(&project);
    let mut pins: Vec<String> = netlist
        .nets()
        .iter()
        .flat_map(|net| &net.pins)
        .map(ToString::to_string)
        .collect();
    pins.sort_unstable();
    // All the grounds are one pin inside the board.
    assert_eq!(pins, ["D2", "D8", "GND"]);
    let in_use: Vec<_> = project.seats_in_use().map(|(pin, _)| pin).collect();
    assert_eq!(in_use, [at("D8"), at("D2"), at("GND2")]);
    assert_eq!(netlist.of_terminal(at("h5")), netlist.of_terminal(at("D8")));
    let paths = Paths::new(&project);
    assert_eq!(paths.pin(at("a25")), Some(at("D2")));
    assert_eq!(paths.pin(at("i21")), Some(Terminal::Ground));
    // The breadboard is needed, with nothing else on it.
    let bare = Project::empty("Bare", "blink.hex").on(nano());
    assert!(bare.uses_breadboard() && bare.breadboard);
    assert_eq!(bare.seats_in_use().count(), 0);
}

#[test]
fn a_wire_to_a_pin_goes_in_the_nearest_free_hole_joined_to_it() {
    let mut project = blink();
    assert_eq!(project.plug(at("D5")), Some(at("h8")));
    assert_eq!(project.plug(at("A0")), Some(at("b4")));
    // Two of the three of this ground are taken already.
    assert_eq!(project.plug(at("GND2")), Some(at("j12")));
    project.add_wire(at("j12"), at("B-1"));
    assert_eq!(project.plug(at("GND2")), None);
    assert_eq!(project.plug(at("c20")), Some(at("c20")));
    let uno = Project::read(UNO).unwrap();
    assert_eq!(uno.plug(at("D5")), Some(at("D5")));
}

#[test]
fn nothing_goes_under_the_board_or_on_its_own_holes() {
    let project = blink();
    let under = |name: &str| Err(Refusal::UnderBoard(at(name)));
    assert_eq!(project.allows(&[at("b4"), at("e9")], None), under("e9"));
    assert_eq!(project.allows(&[at("D5"), at("b4")], None), under("D5"));
    // Joined to the reset, which would hold the chip on a table.
    assert_eq!(project.allows(&[at("a13")], None), under("a13"));
    assert_eq!(project.allows(&[at("b4"), at("j9")], None), Ok(()));

    for (from, told) in [
        (
            "D5",
            "D5 of the Arduino Nano is in a hole of the breadboard: what goes to it goes in one joined to it, such as h8",
        ),
        (
            "f8",
            "the Arduino Nano is over f8: h8 is joined to the same pin of it, D5",
        ),
        ("a13", "a pin of it that does nothing on the bench"),
        ("D14", "the Arduino Nano has no pin D14"),
        ("A8", "the Arduino Nano has no pin A8"),
    ] {
        let mut wrong = project.clone();
        wrong.add_wire(at(from), at("a30"));
        let said = wrong.check().unwrap_err();
        assert!(said.contains(told), "{said}");
        assert!(matches!(
            Project::read(&wrong.write().unwrap()),
            Err(ReadError::Invalid(_))
        ));
    }
    let mut wrong = project.clone();
    wrong.breadboard = false;
    assert!(
        wrong
            .check()
            .unwrap_err()
            .contains("stands on the breadboard")
    );
    let mut wrong = project;
    wrong.add_part(Kind::ours("diode"), vec![at("e2"), at("e20")]);
    assert!(
        wrong
            .check()
            .unwrap_err()
            .starts_with("D2: the Arduino Nano is over e2")
    );

    // An Uno has no more pins than it had.
    let mut uno = Project::empty("Uno", "blink.hex");
    uno.add_wire(at("D14"), at("a1"));
    assert!(
        uno.check()
            .unwrap_err()
            .contains("the Arduino Uno has no pin D14")
    );
}

#[test]
fn its_3v3_pin_gives_that_voltage() {
    let mut project = Project::empty("Low", "blink.hex").on(nano());
    let resistor = project.add_part(
        Kind::ours("resistor").with("ohms", 330.0),
        vec![at("b2"), at("b20")],
    );
    project.add_wire(at("a20"), at("b14"));
    let current = run(&project, 1).current(resistor).abs();
    assert!((current - 0.01).abs() < 1e-4, "{current}");
}

#[test]
fn a_file_says_its_board_and_one_of_an_uno_is_as_it_was() {
    let project = blink();
    let text = project.write().unwrap();
    assert!(text.contains("\"board\": \"nano\"") && text.contains("\"format\": 3"));
    assert_eq!(Project::read(&text).unwrap(), project);

    let uno = Project::read(UNO).unwrap();
    assert_eq!(uno.board, Board::default());
    assert!(!uno.write().unwrap().contains("board\":  \"uno"));
    let told: serde_json::Value = serde_json::from_str(&uno.write().unwrap()).unwrap();
    assert!(told.get("board").is_none());
    assert_eq!(told["format"], 1);

    // There and back, it is written as it was.
    let there = Project::empty("A", "a.hex").on(nano());
    assert_eq!(there.format, FORMAT_OF_BOARDS);
    assert_eq!(there.on(Board::default()), Project::empty("A", "a.hex"));

    let said = Project::read(&BLINK.replace("nano", "due"))
        .unwrap_err()
        .to_string();
    assert!(
        said.contains("no board is called \"due\": there are uno, nano"),
        "{said}"
    );
}

#[test]
fn two_hands_agree_on_one_board() {
    let base = Project::empty("Two", "blink.hex");
    let ours = base.clone().on(nano());
    let mut theirs = base.clone();
    theirs.notes.clear();
    theirs.name = "Three".into();
    for last in [Last::Ours, Last::Theirs] {
        let merged = Project::merge(&base, &ours, &theirs, last);
        assert_eq!(
            (merged.project.board, &*merged.project.name),
            (nano(), "Three")
        );
        assert_eq!(merged.project.format, FORMAT_OF_BOARDS);
        assert_eq!(merged.lost, Vec::<String>::new());
    }
    // What they put where the board goes now has no place, and is told.
    let color = LedColor::Red;
    theirs.add_part(
        Kind::ours("led").with_chosen("color", color.word()),
        vec![at("e1"), at("e2")],
    );
    let merged = Project::merge(&base, &ours, &theirs, Last::Ours);
    assert_eq!(merged.project.check(), Ok(()));
    assert_eq!(
        (merged.project.parts.len(), merged.lost),
        (0, vec!["D1".to_owned()])
    );
    assert!(base.changes(&ours).boarded && !base.changes(&base).boarded);
}

#[test]
fn a_change_of_board_is_told() {
    let was = Project::empty("One", "blink.hex");
    let change = Change::Board(nano());
    let now = was.clone().on(nano());
    let side = |project| Side {
        project,
        program: &[],
        source: None,
    };
    let story = protobench_project::Story::between(side(&was), side(&now));
    assert!(story.changes.contains(&change));
    assert_eq!(
        change.told(|english, _| english),
        "the board is now Arduino Nano"
    );
    assert_eq!(
        change.told(|_, portuguese| portuguese),
        "a placa agora é Arduino Nano"
    );
}

#[test]
fn the_two_pins_of_a_nano_that_only_measure_do() {
    // Half of the 5 V is at A7, by two equal resistors.
    let circuit = r##"{
        "format": 3, "name": "Half", "license": "CERN-OHL-P-2.0", "firmware": "half.hex",
        "board": "nano",
        "parts": [
            {"id": "R1", "kind": "resistor", "ohms": 10000, "legs": ["b11", "b18"]},
            {"id": "R2", "kind": "resistor", "ohms": 10000, "legs": ["a11", "a20"]}
        ],
        "wires": [
            {"from": "a18", "to": "a12", "color": "#c0392b"},
            {"from": "b20", "to": "b14", "color": "#2b2d31"}
        ]
    }"##;
    let project = Project::read(circuit).unwrap();
    // `analogRead(A7)` again and again: the supply as what it is measured
    // against, the high byte alone, and the input 7.
    let program = [
        0xe607, // ldi r16, 0x67
        0x9300, 0x007c, // sts ADMUX, r16
        0xec02, // ldi r16, 0xc2
        0x9300, 0x007a, // sts ADCSRA, r16
        0xcffc, // rjmp -4, to the second ldi
    ];
    let mut built = build(&project, &program).unwrap();
    let end = built.bench.now() + Span::from_ms(2);
    built.run_until(end).unwrap();
    let chip = built.avr().unwrap();
    let high = chip.data(0x79).unwrap();
    assert!((127..=128).contains(&high), "{high}");
    let measures = |name: &str| chip.pin_use(nano().chip_pin(at(name)).unwrap()).is_measured;
    assert!(measures("A7") && !measures("A6"));
    // An Uno has neither, so nothing of it can be there.
    let uno = Project::read(&circuit.replace("\"b11\"", "\"A7\"").replace("nano", "uno"));
    assert!(matches!(uno, Err(ReadError::Invalid(_))));
}
