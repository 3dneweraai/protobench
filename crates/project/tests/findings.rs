//! What is wrong with a circuit is found: each kind of it in the smallest one
//! that has it, and not in the nearest one that is right.

mod table;

use std::collections::BTreeMap;

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{
    Board, Facts, Finding, Kind, PIN_LIMIT, Project, Record, Severity, Terminal, Trouble, build,
    findings,
};
use serde_json::{Value, json};
use table::{RED, high, measures, ohms, output, pulled_up, reads, sts, table};

/// What a run of a program, which then does nothing else, tells of a project.
fn ran(project: &Project, program: &[Vec<u16>], ms: u64) -> Facts {
    let mut program = program.concat();
    // `rjmp .-2`.
    program.push(0xcfff);
    facts(project, &program, ms)
}

fn facts(project: &Project, program: &[u16], ms: u64) -> Facts {
    let mut built = build(project, program).unwrap();
    let mut record = Record::default();
    for _ in 0..ms {
        let until = built.bench.now() + Span::from_ms(1);
        built.run_until(until).unwrap();
        let did = built.did();
        record.note(project, &built, &did);
    }
    record.facts()
}

/// The one thing that is wrong.
fn only(project: &Project, facts: Option<&Facts>) -> Finding {
    let mut found = findings(project, facts);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

/// Nothing at all is wrong.
fn is_right(project: &Project, facts: Option<&Facts>) {
    assert_eq!(findings(project, facts), []);
}

/// A red LED on pin 9 by a resistor.
fn light(resistance: f64) -> Project {
    table(
        &[("R1", ohms(resistance)), ("D1", *RED)],
        &[["D9", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    )
}

#[test]
fn a_leg_on_an_output_of_its_own_part_is_not_loose() {
    let register = |more: &[[&'static str; 2]]| {
        let wires = [
            ["5V", "U1.VCC"],
            ["U1.VCC", "U1.MR"],
            ["GND", "U1.GND"],
            ["U1.GND", "U1.OE"],
            ["D11", "U1.SHCP"],
            ["D12", "U1.STCP"],
        ];
        table(
            &[("U1", Kind::ours("shift_register"))],
            &[&wires, more].concat(),
        )
    };
    // What comes out goes in again, round and round.
    is_right(&register(&[["U1.Q7S", "U1.DS"]]), None);
    // With nothing on it, it is.
    let found = only(&register(&[]), None);
    assert_eq!(found.trouble, Trouble::LooseLegs { legs: 1 << 13 });
}

#[test]
fn five_volts_on_ground_is_a_short_by_the_wires_that_make_it() {
    let project = table(
        &[],
        &[
            ["5V", "B+1"],
            ["GND2", "T-1"],
            ["B+2", "a5"],
            ["b5", "B-1"],
            ["GND", "B-2"],
        ],
    );
    let found = only(&project, None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Short, Severity::Breaks)
    );
    // The one that is on ground too, and has nothing to do with it, is not.
    assert_eq!(found.wires, [0, 2, 3, 4]);
    // What is measured on a bench like that says nothing more.
    assert_eq!(only(&project, Some(&ran(&project, &[], 5))), found);

    is_right(&table(&[], &[["5V", "B+1"], ["GND", "B-1"]]), None);
}

#[test]
fn a_contact_from_five_volts_to_ground_shorts_when_it_closes() {
    let across = [["5V", "S1.1"], ["S1.2", "GND"]];
    let project = table(&[("S1", Kind::ours("button"))], &across);
    let found = only(&project, Some(&ran(&project, &[], 5)));
    assert_eq!(found.trouble, Trouble::ShortsWhenClosed { most: None });
    assert_eq!(
        (found.severity, &found.parts[..]),
        (Severity::Breaks, &[0][..])
    );
    assert_eq!(only(&project, None), found);

    // Closed, it is told once, with what went through it.
    let project = table(&[("S1", Kind::ours("switch").with("closed", 1.0))], &across);
    let found = only(&project, Some(&ran(&project, &[], 5)));
    assert!(matches!(found.trouble, Trouble::ShortsWhenClosed { most: Some(most) } if most > 1.0));

    let to_a_pin = table(
        &[("S1", Kind::ours("button"))],
        &[["D2", "S1.1"], ["S1.2", "GND"]],
    );
    is_right(&to_a_pin, None);
}

#[test]
fn an_led_needs_a_resistor_on_either_side() {
    let bare = table(&[("D1", *RED)], &[["D9", "D1.+"], ["D1.-", "GND"]]);
    let found = only(&bare, None);
    assert_eq!(found.trouble, Trouble::NoResistor { most: None });
    assert_eq!(
        (found.severity, &found.parts[..]),
        (Severity::Breaks, &[0][..])
    );
    assert!(found.at.contains(&Terminal::Digital(9)));
    assert_eq!(found.id(&bare), "no-resistor:D1");
    // What went through it and through the pin is the same thing, told once.
    let found = only(&bare, Some(&ran(&bare, &[high(9)], 20)));
    assert!(matches!(found.trouble, Trouble::NoResistor { most: Some(most) } if most > 0.1));

    is_right(&light(220.0), None);
    let project = light(220.0);
    is_right(&project, Some(&ran(&project, &[high(9)], 20)));
    let after = table(
        &[("D1", *RED), ("R1", ohms(220.0))],
        &[["D9", "D1.+"], ["D1.-", "R1.1"], ["R1.2", "GND"]],
    );
    is_right(&after, None);
}

/// The flasher of the library of the tests, which pushes its OUT so.
#[cfg(not(target_arch = "wasm32"))]
fn flasher(from: &str, pushes: &str) -> Kind {
    use protobench_library::{pack, pack_folder, shelve, unpack};
    use std::collections::BTreeMap;
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/lamps");
    let packed = pack_folder(folder.as_ref()).unwrap();
    let files = unpack(&packed).unwrap().into_iter();
    let mut files: BTreeMap<_, _> = files
        .map(|(at, file)| (at.to_owned(), file.to_vec()))
        .collect();
    let part = files.get_mut("parts/flasher/part.json").unwrap();
    let text = String::from_utf8(part.clone()).unwrap();
    let to = text.replace("\"pushes\": true", &format!("\"pushes\": {pushes}"));
    *part = to.into_bytes();
    let (_, library) = shelve(from, &pack(&files).unwrap()).unwrap();
    let mut parts = library.parts.iter();
    Kind::of(parts.find(|part| part.id.ends_with("flasher")).unwrap())
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn an_led_on_an_output_with_its_own_resistor_needs_no_other() {
    for (from, pushes, is_bare) in [
        ("ada/plain", "true", true),
        ("ada/held", "{\"ohms\": 220}", false),
    ] {
        for led in [["U1.OUT", "D1.+"], ["U1.OUT", "D1.-"]] {
            let other = if led[1] == "D1.+" {
                ["D1.-", "GND"]
            } else {
                ["D1.+", "5V"]
            };
            let project = table(
                &[("U1", flasher(from, pushes)), ("D1", *RED)],
                &[["U1.VCC", "5V"], ["U1.GND", "GND"], led, other],
            );
            let found = findings(&project, None);
            let mut told = found.iter().map(|found| &found.trouble);
            let is_told = told.any(|it| matches!(it, Trouble::NoResistor { .. }));
            assert_eq!(is_told, is_bare, "{pushes}, {found:?}");
        }
    }
}

#[test]
fn a_button_or_a_transistor_on_the_way_of_an_led_is_no_resistor() {
    let button = table(
        &[("S1", Kind::ours("button")), ("D1", *RED)],
        &[["5V", "S1.1"], ["S1.2", "D1.+"], ["D1.-", "GND"]],
    );
    let found = only(&button, None);
    assert_eq!(found.trouble, Trouble::NoResistor { most: None });
    assert_eq!(found.parts, [1]);

    let transistor = |to: [&str; 2]| {
        table(
            &[
                ("D1", *RED),
                ("Q1", Kind::ours("transistor")),
                ("R1", ohms(1e3)),
                ("R2", ohms(220.0)),
            ],
            &[
                to,
                ["R2.2", "D1.+"],
                ["D1.-", "Q1.C"],
                ["Q1.E", "GND"],
                ["D9", "R1.1"],
                ["R1.2", "Q1.B"],
            ],
        )
    };
    is_right(&transistor(["5V", "R2.1"]), None);
    let mut found = findings(&transistor(["5V", "D1.+"]), None);
    found.retain(|finding| finding.severity == Severity::Breaks);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].trouble, Trouble::NoResistor { most: None });
}

#[test]
fn each_color_of_a_light_of_three_needs_its_own() {
    let parts = [("D1", Kind::ours("rgb_led")), ("R1", ohms(220.0))];
    let common = table(
        &parts,
        &[
            ["D9", "D1.R"],
            ["D10", "D1.G"],
            ["D1.-", "R1.1"],
            ["R1.2", "GND"],
        ],
    );
    is_right(&common, None);
    let one = table(
        &parts,
        &[
            ["D9", "D1.R"],
            ["D10", "R1.1"],
            ["R1.2", "D1.G"],
            ["D1.-", "GND"],
        ],
    );
    let found = only(&one, None);
    assert_eq!(found.trouble, Trouble::NoResistor { most: None });
    assert!(found.at.contains(&Terminal::Digital(9)));
    assert!(!found.at.contains(&Terminal::Digital(10)));
}

/// The light of three colors on a module, with a resistor of 220 Ω to each.
fn module_of_three() -> Kind {
    let ours = include_bytes!("../../../library/protobench.library");
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, file) in protobench_library::unpack(ours).unwrap() {
        if path.starts_with("parts/rgb_led/") {
            files.insert(path.to_owned(), file.to_vec());
        }
    }
    let part = files.get_mut("parts/rgb_led/part.json").unwrap();
    let mut told: Value = serde_json::from_slice(part).unwrap();
    for branch in told["branches"].as_array_mut().unwrap() {
        let volts = branch["junction"]["volts"].as_f64().unwrap();
        branch["junction"] = json!({"volts": volts + 0.02 * 220.0, "ohms": 225});
    }
    *part = serde_json::to_vec(&told).unwrap();
    let library = json!({
        "format": 1, "name": ["Modules", "Módulos"], "what": ["One.", "Um."],
        "license": "MIT", "parts": ["rgb_led"],
    });
    files.insert("library.json".into(), serde_json::to_vec(&library).unwrap());
    let packed = protobench_library::pack(&files).unwrap();
    let (_, library) = protobench_library::shelve("bea/modules", &packed).unwrap();
    Kind::of(&library.parts[0])
}

#[test]
fn a_light_with_its_resistor_in_it_needs_no_other() {
    let wires = [
        ["D9", "D1.R"],
        ["D10", "D1.G"],
        ["D11", "D1.B"],
        ["D1.-", "GND"],
    ];
    let module = table(&[("D1", module_of_three())], &wires);
    is_right(&module, None);
    is_right(&module, Some(&ran(&module, &[high(9), high(10)], 20)));
    // The same one with nothing in it is as bare as any.
    let bare = table(&[("D1", Kind::ours("rgb_led"))], &wires);
    let found = only(&bare, None);
    assert_eq!(found.trouble, Trouble::NoResistor { most: None });
}

#[test]
fn an_led_against_the_current_does_not_light() {
    let project = table(
        &[("R1", ohms(220.0)), ("D1", *RED)],
        &[["D9", "R1.1"], ["R1.2", "D1.-"], ["D1.+", "GND"]],
    );
    let found = only(&project, None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Backwards, Severity::Fails)
    );
    assert_eq!(found.parts, [1]);
    // From a pin that takes the current in, it is the right way around.
    let taken_in = table(
        &[("R1", ohms(220.0)), ("D1", *RED)],
        &[["5V", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "D9"]],
    );
    is_right(&taken_in, None);
}

#[test]
fn an_electrolytic_capacitor_against_the_voltage_bursts() {
    // Small, so that filling it is over before anything warms.
    let capacitor = [("C1", Kind::ours("electrolytic").with("farads", 1e-7))];
    let found = only(&table(&capacitor, &[["5V", "C1.-"], ["C1.+", "GND"]]), None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Backwards, Severity::Breaks)
    );
    is_right(&table(&capacitor, &[["5V", "C1.+"], ["C1.-", "GND"]]), None);

    // Between two pins, only a run tells.
    let between = table(&capacitor, &[["D8", "C1.+"], ["D9", "C1.-"]]);
    is_right(&between, None);
    let right = [high(8), output(9)];
    is_right(&between, Some(&ran(&between, &right, 5)));
    let wrong = [output(8), high(9)];
    let found = only(&between, Some(&ran(&between, &wrong, 5)));
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Backwards, Severity::Breaks)
    );
}

#[test]
fn a_diode_in_line_against_the_current_blocks_it_and_one_that_protects_does_not() {
    let in_line = |ends: [&str; 2]| {
        let [to, from] = ends;
        table(
            &[("R1", ohms(1e3)), ("D1", Kind::ours("diode"))],
            &[["5V", "R1.1"], ["R1.2", to], [from, "GND"]],
        )
    };
    let found = only(&in_line(["D1.-", "D1.+"]), None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Backwards, Severity::Fails)
    );
    is_right(&in_line(["D1.+", "D1.-"]), None);

    // Across a motor, for what it gives back when it is turned off.
    let across = table(
        &[
            ("M1", Kind::ours("motor")),
            ("D1", Kind::ours("diode")),
            ("Q1", Kind::ours("transistor")),
            ("R1", ohms(1e3)),
        ],
        &[
            ["5V", "M1.1"],
            ["5V", "D1.-"],
            ["M1.2", "D1.+"],
            ["M1.2", "Q1.C"],
            ["Q1.E", "GND"],
            ["D9", "R1.1"],
            ["R1.2", "Q1.B"],
        ],
    );
    is_right(&across, None);
}

#[test]
fn two_outputs_on_one_row_push_against_each_other() {
    let sensor = Kind::ours("motion_sensor").with("moving", 0.0);
    let fed = [
        ["5V", "U1.VCC"],
        ["GND", "U1.GND"],
        ["5V", "U2.VCC"],
        ["GND", "U2.GND"],
    ];
    let on = |ends: &[[&str; 2]]| {
        table(
            &[("U1", sensor), ("U2", sensor)],
            &[&fed[..], ends].concat(),
        )
    };
    let found = only(&on(&[["D2", "U1.OUT"], ["D2", "U2.OUT"]]), None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Fight, Severity::Breaks)
    );
    assert_eq!(found.parts, [0, 1]);
    is_right(&on(&[["D2", "U1.OUT"], ["D3", "U2.OUT"]]), None);

    // Two pins do when the program makes both an output.
    let pins = table(&[], &[["D3", "D4"]]);
    is_right(&pins, None);
    is_right(&pins, Some(&ran(&pins, &[high(3), reads(4)], 5)));
    let found = only(&pins, Some(&ran(&pins, &[high(3), output(4)], 5)));
    assert_eq!(found.trouble, Trouble::Fight);
    assert_eq!(found.at, [Terminal::Digital(3), Terminal::Digital(4)]);
}

#[test]
fn a_motor_a_servo_and_a_relay_are_too_much_for_a_pin() {
    let pin = Terminal::Digital(9);
    let straight = Trouble::DrivenStraight { pin, most: None };
    let motor = table(
        &[("M1", Kind::ours("motor"))],
        &[["D9", "M1.1"], ["M1.2", "GND"]],
    );
    let found = only(&motor, None);
    assert_eq!(
        (found.trouble, found.severity),
        (straight, Severity::Breaks)
    );
    // The pin that burns by it is told with it.
    let found = only(&motor, Some(&ran(&motor, &[high(9)], 10)));
    assert!(
        matches!(found.trouble, Trouble::DrivenStraight { most: Some(most), .. } if most > PIN_LIMIT)
    );

    // Two of them on one pin are two problems, each with its name.
    let motors = table(
        &[("M1", Kind::ours("motor")), ("M2", Kind::ours("motor"))],
        &[
            ["D9", "M1.1"],
            ["M1.2", "GND"],
            ["D9", "M2.1"],
            ["M2.2", "GND"],
        ],
    );
    let found = findings(&motors, None);
    let names: Vec<String> = found.iter().map(|found| found.id(&motors)).collect();
    assert_eq!(names, ["driven-straight:M1", "driven-straight:M2"]);
    assert!(!found[0].is_same(&found[1]));

    let relay = table(
        &[("K1", Kind::ours("relay"))],
        &[["D9", "K1.S1"], ["K1.S2", "GND"]],
    );
    assert_eq!(only(&relay, None).trouble, straight);

    let servo = |supply: &str| {
        table(
            &[("M1", Kind::ours("servo"))],
            &[[supply, "M1.VCC"], ["GND", "M1.GND"], ["D10", "M1.SIG"]],
        )
    };
    assert_eq!(only(&servo("D9"), None).trouble, straight);
    is_right(&servo("5V"), None);
}

#[test]
fn a_pin_that_gives_too_much_is_told() {
    let resistor = |value| table(&[("R1", ohms(value))], &[["D9", "R1.1"], ["R1.2", "GND"]]);
    let project = resistor(47.0);
    is_right(&project, None);
    let found = only(&project, Some(&ran(&project, &[high(9)], 5)));
    let pin = Terminal::Digital(9);
    assert!(
        matches!(found.trouble, Trouble::PinOver { pin: over, most } if over == pin && most > 0.05)
    );
    assert_eq!(
        (found.severity, &found.parts[..]),
        (Severity::Breaks, &[0][..])
    );
    let project = resistor(220.0);
    is_right(&project, Some(&ran(&project, &[high(9)], 5)));
}

#[test]
fn pins_that_are_each_right_can_be_too_much_together() {
    let some = |count: usize| {
        let ids: Vec<String> = (0..count).map(|n| format!("R{n}")).collect();
        let parts: Vec<(&str, Kind)> = ids.iter().map(|id| (id.as_str(), ohms(120.0))).collect();
        let ends = |n: usize| (format!("D{}", n + 2), format!("R{n}.1"), format!("R{n}.2"));
        let ends: Vec<_> = (0..count).map(ends).collect();
        let wires = ends
            .iter()
            .flat_map(|(pin, one, other)| [[pin.as_str(), one], [other.as_str(), "GND"]]);
        table(&parts, &wires.collect::<Vec<_>>())
    };
    let program: Vec<Vec<u16>> = (2..9).map(high).collect();
    let project = some(7);
    let found = only(&project, Some(&ran(&project, &program, 5)));
    assert!(matches!(found.trouble, Trouble::ChipOver { most } if most > 0.2));
    assert_eq!((found.severity, found.at.len()), (Severity::Breaks, 7));
    let project = some(4);
    is_right(&project, Some(&ran(&project, &program[..4], 5)));
}

#[test]
fn a_part_past_its_limit_is_told_and_so_is_one_that_shorts_the_supply() {
    let fed = |value| {
        table(
            &[("R1", ohms(value)), ("D1", *RED)],
            &[["5V", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
        )
    };
    let project = fed(47.0);
    is_right(&project, None);
    let found = only(&project, Some(&ran(&project, &[], 5)));
    assert!(matches!(
        found.trouble,
        Trouble::PartOver { most, limit: Some(limit) } if most > limit
    ));
    assert_eq!(
        (found.severity, &found.parts[..]),
        (Severity::Breaks, &[1][..])
    );
    let project = fed(220.0);
    is_right(&project, Some(&ran(&project, &[], 5)));

    let project = table(&[("R1", ohms(1.0))], &[["5V", "R1.1"], ["R1.2", "GND"]]);
    let found = only(&project, Some(&ran(&project, &[], 5)));
    assert!(matches!(
        found.trouble,
        Trouble::PartOver { most, limit: None } if most > 1.0
    ));
}

#[test]
fn a_supply_that_is_asked_for_too_much_is_told() {
    let motors = |ids: &[&'static str]| {
        let parts: Vec<(&str, Kind)> = ids.iter().map(|id| (*id, Kind::ours("motor"))).collect();
        let ends: Vec<_> = ids
            .iter()
            .map(|id| [1, 2].map(|n| format!("{id}.{n}")))
            .collect();
        let wires = ends
            .iter()
            .flat_map(|[one, other]| [["5V", one.as_str()], [other.as_str(), "GND"]]);
        table(&parts, &wires.collect::<Vec<_>>())
    };
    let project = motors(&["M1", "M2", "M3"]);
    is_right(&project, None);
    let found = only(&project, Some(&ran(&project, &[], 20)));
    assert!(matches!(found.trouble, Trouble::Sags { most } if most > 0.5));
    assert_eq!(found.severity, Severity::Fails);
    let project = motors(&["M1"]);
    is_right(&project, Some(&ran(&project, &[], 20)));
}

/// The same circuit on the two boards that are beside the breadboard.
fn on_both(parts: &[(&str, Kind)], wires: &[[&str; 2]]) -> [Project; 2] {
    ["uno", "mega"].map(|id| {
        let mut project = table(parts, wires);
        project.board = Board::named(id).unwrap();
        project
    })
}

#[test]
fn the_3v3_of_a_board_gives_3_volts_and_a_bit_up_to_50_milliamps() {
    for project in on_both(
        &[("R1", ohms(330.0))],
        &[["3V3", "T+1"], ["T+2", "R1.1"], ["R1.2", "GND"]],
    ) {
        is_right(&project, Some(&ran(&project, &[], 20)));
        let mut built = build(&project, &[0xcfff]).unwrap();
        let until = built.bench.now() + Span::from_ms(1);
        built.run_until(until).unwrap();
        let volts = built.current(0).abs() * 330.0;
        assert!((volts - 3.3).abs() < 1e-3, "{volts}");
    }
    // 33 mA each: one is less than there is, and two are more.
    for project in on_both(
        &[("R1", ohms(100.0)), ("R2", ohms(100.0))],
        &[
            ["3V3", "R1.1"],
            ["3V3", "R2.1"],
            ["R1.2", "GND"],
            ["R2.2", "GND"],
        ],
    ) {
        is_right(&project, None);
        let found = only(&project, Some(&ran(&project, &[], 20)));
        assert!(matches!(
            found.trouble,
            Trouble::LowSags { most, limit } if (most - 0.066).abs() < 1e-3 && limit < 0.051
        ));
        assert_eq!((found.severity, found.parts), (Severity::Fails, vec![0, 1]));
        assert_eq!(found.at, [Terminal::Three]);
    }
}

#[test]
fn the_3v3_of_a_board_is_joined_to_neither_ground_nor_5v() {
    for (to, strip) in [(Terminal::Ground, "GND"), (Terminal::Five, "5V")] {
        for project in on_both(&[], &[["3V3", "a5"], ["b5", strip]]) {
            for facts in [None, Some(&ran(&project, &[], 20))] {
                let found = only(&project, facts);
                let told = (found.trouble, found.severity);
                assert_eq!(told, (Trouble::LowShort { to }, Severity::Breaks));
                assert_eq!(found.wires, [0, 1]);
            }
        }
    }
    // A light on it with no resistor is told as one on 5 V is.
    let [project, _] = on_both(&[("D1", *RED)], &[["3V3", "D1.+"], ["D1.-", "GND"]]);
    let found = only(&project, None);
    assert_eq!(found.trouble, Trouble::NoResistor { most: None });
}

#[test]
fn a_leg_joined_to_nothing_is_told_by_which() {
    let project = table(
        &[("R1", ohms(220.0)), ("D1", *RED)],
        &[["D9", "R1.1"], ["R1.2", "D1.+"]],
    );
    let found = only(&project, None);
    assert_eq!(found.trouble, Trouble::LooseLegs { legs: 0b10 });
    assert_eq!(
        (found.severity, &found.parts[..]),
        (Severity::Fails, &[1][..])
    );
    assert_eq!(found.at, project.parts[1].legs[1..]);
    let words = found.words(&project, |english, _| english, |part| &part.id);
    assert_eq!(words.what, "The leg - of D1 is joined to nothing.");

    // One end of a knob is enough, and the third leg of a sensor is nothing.
    let knob = Kind::ours("potentiometer")
        .with("ohms", 10e3)
        .with("turn", 0.5);
    let half = table(&[("R1", knob)], &[["5V", "R1.1"], ["R1.OUT", "A0"]]);
    is_right(&half, None);
    let none = table(&[("R1", knob)], &[["5V", "R1.1"], ["R1.2", "GND"]]);
    assert_eq!(
        only(&none, None).trouble,
        Trouble::LooseLegs { legs: 0b010 }
    );
    let sensor = Kind::ours("dht11")
        .with("celsius", 20.0)
        .with("humidity", 50.0);
    let sensor = table(
        &[("U1", sensor)],
        &[["5V", "U1.VCC"], ["U1.DATA", "D2"], ["U1.GND", "GND"]],
    );
    is_right(&sensor, None);
}

#[test]
fn a_part_with_no_wire_yet_is_only_worth_knowing() {
    let found = only(&table(&[("R1", ohms(220.0))], &[]), None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Unjoined, Severity::Note)
    );
}

#[test]
fn a_part_whose_legs_are_joined_does_nothing() {
    let project = table(&[("R1", ohms(220.0))], &[["A0", "R1.1"], ["A0", "R1.2"]]);
    let found = only(&project, None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Bypassed, Severity::Fails)
    );
    let apart = table(&[("R1", ohms(220.0))], &[["A0", "R1.1"], ["A1", "R1.2"]]);
    is_right(&apart, None);
}

#[test]
fn a_button_with_nothing_to_hold_its_pin_is_told_when_the_program_reads_it() {
    let pin = Terminal::Digital(2);
    let to = |power: &str| {
        table(
            &[("S1", Kind::ours("button"))],
            &[["D2", "S1.1"], ["S1.2", power]],
        )
    };
    let project = to("GND");
    is_right(&project, None);
    let found = only(&project, Some(&ran(&project, &[reads(2)], 5)));
    let to_ground = true;
    assert_eq!(found.trouble, Trouble::NoPull { pin, to_ground });
    assert_eq!(found.id(&project), "no-pull:D2");
    assert_eq!(
        (found.severity, &found.parts[..]),
        (Severity::Fails, &[0][..])
    );
    let words = found.words(&project, |english, _| english, |part| &part.id);
    assert!(words.cure.contains("pinMode(2, INPUT_PULLUP)"), "{words:?}");
    is_right(&project, Some(&ran(&project, &[pulled_up(2), reads(2)], 5)));

    let project = to("5V");
    let found = only(&project, Some(&ran(&project, &[reads(2)], 5)));
    let to_ground = false;
    assert_eq!(found.trouble, Trouble::NoPull { pin, to_ground });

    // With a resistor to hold it.
    let held = table(
        &[("S1", Kind::ours("button")), ("R1", ohms(10e3))],
        &[
            ["D2", "S1.1"],
            ["S1.2", "GND"],
            ["5V", "R1.1"],
            ["R1.2", "D2"],
        ],
    );
    is_right(&held, Some(&ran(&held, &[reads(2)], 5)));
}

#[test]
fn a_contact_that_closes_as_the_other_opens_holds_its_pin() {
    let pin = Terminal::Digital(2);
    let wires = [
        ["5V", "K1.S1"],
        ["GND", "K1.S2"],
        ["D2", "K1.COM"],
        ["K1.NC", "GND"],
        ["K1.NO", "5V"],
    ];
    let relay = [("K1", Kind::ours("relay"))];
    let both = table(&relay, &wires);
    is_right(&both, Some(&ran(&both, &[reads(2)], 5)));

    // With one of the two at nothing, it is a contact like any other.
    let one = table(&relay, &wires[..4]);
    let found = only(&one, Some(&ran(&one, &[reads(2)], 5)));
    let to_ground = true;
    assert_eq!(found.trouble, Trouble::NoPull { pin, to_ground });
}

#[test]
fn a_pin_that_is_read_and_goes_nowhere_floats() {
    let to = |far: &str| table(&[("R1", ohms(1e3))], &[["D2", "R1.1"], ["R1.2", far]]);
    let project = to("D3");
    let found = only(&project, Some(&ran(&project, &[reads(2)], 5)));
    let pin = Terminal::Digital(2);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Floating { pin }, Severity::Fails)
    );
    let project = to("GND");
    is_right(&project, Some(&ran(&project, &[reads(2)], 5)));

    // The same of one that is measured.
    let project = table(&[("R1", ohms(1e3))], &[["A0", "R1.1"], ["R1.2", "D3"]]);
    let found = only(&project, Some(&ran(&project, &[measures()], 5)));
    let pin = Terminal::Analog(0);
    assert_eq!(found.trouble, Trouble::Floating { pin });
}

#[test]
fn a_part_on_a_pin_the_program_never_touches_is_told_once_it_had_the_time() {
    let project = light(220.0);
    is_right(&project, Some(&ran(&project, &[], 100)));
    let found = only(&project, Some(&ran(&project, &[], 3_100)));
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Untouched, Severity::Fails)
    );
    assert_eq!(found.at, [Terminal::Digital(9)]);
    is_right(&project, Some(&ran(&project, &[output(9)], 3_100)));
}

#[test]
fn a_pin_the_program_uses_with_nothing_on_it_is_worth_knowing() {
    let empty = table(&[], &[]);
    let found = only(&empty, Some(&ran(&empty, &[high(9), reads(2)], 5)));
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::NothingOn, Severity::Note)
    );
    assert_eq!(found.at, [Terminal::Digital(2), Terminal::Digital(9)]);
    // The board has an LED of its own on pin 13.
    is_right(&empty, Some(&ran(&empty, &[high(13)], 5)));
    // The two-wire interface is turned on: it has two pins.
    let found = only(&empty, Some(&ran(&empty, &[sts(0xbc, 0x04)], 5)));
    assert_eq!(found.at, [Terminal::Analog(4), Terminal::Analog(5)]);
}

/// A keypad in the breadboard, and the pin each of its legs goes to by a wire:
/// as the showcase is, once it was put in order.
const KEYS: [u16; 8] = [2, 3, 4, 5, 7, 8, 10, 11];

fn keypad() -> Project {
    let ends: Vec<[String; 2]> = (10..)
        .zip(KEYS)
        .map(|(at, pin)| [format!("D{pin}"), format!("j{at}")])
        .collect();
    let wires: Vec<[&str; 2]> = ends
        .iter()
        .map(|[pin, hole]| [&pin[..], &hole[..]])
        .collect();
    let mut project = table(&[("KP1", Kind::ours("keypad"))], &wires);
    project.move_part(
        0,
        (10..18)
            .map(|column| Terminal::Hole { row: 7, column })
            .collect(),
    );
    project.check().unwrap();
    project
}

#[test]
fn the_wires_of_a_part_that_is_gone_end_where_there_is_nothing() {
    let looks = KEYS.map(pulled_up).into_iter().chain(KEYS.map(reads));
    let looks: Vec<Vec<u16>> = looks.collect();
    let mut project = keypad();
    is_right(&project, Some(&ran(&project, &looks, 5)));
    // Whatever it is called, and held where it is.
    project.parts[0].name = Some("Play here".to_owned());
    project.parts[0].locked = true;
    is_right(&project, Some(&ran(&project, &looks, 5)));

    project.remove_part(0);
    assert_eq!(project.wires.len(), 8);
    let found = only(&project, Some(&ran(&project, &looks, 5)));
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::WireToNothing, Severity::Note)
    );
    // Each pin, and where its wire ends.
    let at: Vec<String> = found.at.iter().map(ToString::to_string).collect();
    assert_eq!(
        at.join(" "),
        "D2 j10 D3 j11 D4 j12 D5 j13 D7 j14 D8 j15 D10 j16 D11 j17"
    );
    let words = found.words(&project, |_, portuguese| portuguese, |part| &part.id);
    assert_eq!(
        words.what,
        "Os fios dos pinos D2, D3, D4, D5, D7, D8, D10 e D11 terminam onde não tem mais nada."
    );
    assert!(
        words.why.contains("chega: D2 em j10, D3 em j11, "),
        "{}",
        words.why
    );
    assert!(words.why.contains(" e D11 em j17."), "{}", words.why);
}

#[test]
fn a_wire_is_followed_to_its_last_hole_and_to_any_part_there() {
    let told = |wires: &[[&str; 2]]| {
        let project = table(&[], wires);
        let found = findings(&project, Some(&ran(&project, &[high(9), high(13)], 5)));
        let found = found.into_iter().map(|found| {
            let at: Vec<String> = found.at.iter().map(ToString::to_string).collect();
            format!("{} {}", found.trouble.tag(), at.join(" "))
        });
        found.collect::<Vec<String>>()
    };
    // From row to row, over a rail, and in a ring.
    assert_eq!(
        told(&[["D9", "a5"], ["e5", "f5"]]),
        ["wire-to-nothing D9 f5"]
    );
    assert_eq!(
        told(&[["D9", "T+3"], ["T+9", "j2"]]),
        ["wire-to-nothing D9 j2"]
    );
    assert_eq!(told(&[["D9", "T+3"]]), ["wire-to-nothing D9 T+3"]);
    let ring = [["D9", "a5"], ["b5", "a6"], ["b6", "c5"]];
    assert_eq!(told(&ring), ["wire-to-nothing D9 a5 b5 a6 b6 c5"]);
    // The light of the board is on pin 13, and a wire from it is for more.
    assert_eq!(
        told(&[["D13", "a5"]]),
        ["nothing-on D9", "wire-to-nothing D13 a5"]
    );

    // A part across the gap, by a wire from half to half, and one on a rail.
    let mut project = table(
        &[("R1", ohms(1e3))],
        &[["D9", "a5"], ["e5", "f5"], ["GND", "B-1"]],
    );
    let legs = ["j5", "B-9"].map(|at| Terminal::parse(at).unwrap());
    project.move_part(0, legs.to_vec());
    is_right(&project, Some(&ran(&project, &[high(9)], 5)));
}

#[test]
fn a_display_goes_on_the_two_pins_of_its_bus() {
    let on = |kind: Kind, data: &str, clock: &str| {
        table(
            &[("U1", kind)],
            &[
                ["GND", "U1.GND"],
                ["5V", "U1.VCC"],
                [data, "U1.SDA"],
                [clock, "U1.SCL"],
            ],
        )
    };
    for kind in ["lcd", "oled", "ds1307", "ds3231", "mpu6050"].map(Kind::ours) {
        is_right(&on(kind, "A4", "A5"), None);
        let found = only(&on(kind, "A5", "A4"), None);
        let is_swapped = true;
        assert_eq!(
            (found.trouble, found.severity),
            (Trouble::OffBus { is_swapped }, Severity::Fails)
        );
        let project = on(kind, "D2", "D3");
        let is_swapped = false;
        assert_eq!(only(&project, None).trouble, Trouble::OffBus { is_swapped });
        // Unless the program makes a bus of its own there.
        let own = [output(2), output(3)];
        is_right(&project, Some(&ran(&project, &own, 5)));
    }
}

#[test]
fn a_rail_that_nothing_feeds_is_told() {
    let on = |wires: &[[&str; 2]]| {
        let around = [["B+1", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "B-1"]];
        let parts = [("R1", ohms(220.0)), ("D1", *RED)];
        table(&parts, &[&around[..], wires].concat())
    };
    let found = only(&on(&[["GND", "B-5"]]), None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::UnfedRail { plus: true }, Severity::Fails)
    );
    assert_eq!(found.parts, [0]);
    // The rails of the other side are others.
    let found = only(&on(&[["5V", "B+5"], ["GND", "T-5"]]), None);
    assert_eq!(found.trouble, Trouble::UnfedRail { plus: false });
    assert_eq!(found.parts, [1]);
    is_right(&on(&[["5V", "B+5"], ["GND", "B-5"]]), None);
}

#[test]
fn all_that_is_wrong_is_told_and_the_worst_of_it_first() {
    let project = table(
        &[
            ("R1", ohms(220.0)),
            ("D1", *RED),
            ("D2", *RED),
            ("R2", ohms(220.0)),
        ],
        &[
            ["D9", "R1.1"],
            ["R1.2", "D1.-"],
            ["D1.+", "GND"],
            ["D10", "D2.+"],
            ["D2.-", "GND"],
        ],
    );
    let found = findings(&project, None);
    let told: Vec<_> = found.iter().map(|f| (f.severity, f.parts[0])).collect();
    assert_eq!(
        told,
        [
            (Severity::Breaks, 2),
            (Severity::Fails, 1),
            (Severity::Note, 3)
        ]
    );
}

macro_rules! examples {
    ($($project:literal $program:literal),* $(,)?) => {
        [$((
            $project,
            include_str!(concat!("../../../examples/", $project, "/", $project, ".json")),
            include_str!(concat!("../../../examples/", $program, "/", $program, ".hex")),
        )),*]
    };
}

#[test]
fn nothing_serious_is_wrong_with_any_example() {
    let examples = examples![
        "alarm" "alarm",
        "blink" "blink",
        "chaser" "chaser",
        "conveyor" "conveyor",
        "crossing" "crossing",
        "dimmer" "dimmer",
        "fan" "fan",
        "filter" "filter",
        "level" "level",
        "loose" "blink",
        "melody" "melody",
        "nightlight" "nightlight",
        "parking" "parking",
        "plotter" "plotter",
        "rainbow" "rainbow",
        "safe" "safe",
        "stored" "blink",
        "talk" "talk",
        "thermometer" "thermometer",
        "turntable" "turntable",
        "volume" "volume",
        "weather" "weather",
    ];
    let serious = |(name, project, hex): (&'static str, &str, &str)| {
        let project = Project::read(project).unwrap();
        let program = parse_hex(hex).unwrap();
        // Past the time a program is given to get to its pins.
        let run = facts(&project, &program, 3_100);
        let found = [None, Some(&run)].map(|facts| findings(&project, facts));
        let found = found.into_iter().flatten();
        let serious = found.filter(|finding| finding.severity != Severity::Note);
        serious.map(|finding| (name, finding)).collect::<Vec<_>>()
    };
    // None has to do with another: side by side they take as long as the
    // slowest of them.
    let wrong: Vec<_> = std::thread::scope(|scope| {
        let runs = examples.map(|example| scope.spawn(move || serious(example)));
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .collect()
    });
    assert_eq!(wrong, []);
}

/// A supply of so many volts, and what is between it and the rest.
fn fed(volts: f64, more: &[(&str, Kind)], wires: &[[&str; 2]]) -> Project {
    let supply = [("PS1", Kind::ours("supply").with("volts", volts))];
    table(&[&supply, more].concat(), wires)
}

#[test]
fn a_supply_feeds_what_takes_its_volts_and_shares_its_ground() {
    let motor = [("M1", Kind::ours("motor"))];
    let on = |ground: &[[&str; 2]]| {
        let around = [["PS1.+", "M1.1"], ["PS1.-", "M1.2"]];
        fed(12.0, &motor, &[&around[..], ground].concat())
    };
    let project = on(&[["PS1.-", "GND"]]);
    is_right(&project, Some(&ran(&project, &[], 50)));
    // With the two grounds apart it gives nothing.
    let project = on(&[]);
    for facts in [None, Some(&ran(&project, &[], 50))] {
        let found = only(&project, facts);
        assert_eq!(
            (found.trouble, found.severity),
            (Trouble::NoCommonGround, Severity::Fails)
        );
        assert_eq!(found.id(&project), "no-common-ground:PS1");
    }
}

#[test]
fn more_volts_than_a_pin_or_a_module_stands_burn_it() {
    let ground = ["PS1.-", "GND"];
    let on = |volts| fed(volts, &[], &[ground, ["PS1.+", "D4"]]);
    let project = on(12.0);
    let found = only(&project, Some(&ran(&project, &[], 5)));
    assert_eq!(found.severity, Severity::Breaks);
    assert!(
        matches!(found.trouble, Trouble::TooManyVolts { most, .. } if (most - 12.0).abs() < 0.1)
    );
    assert_eq!(found.at, [Terminal::Digital(4)]);
    // As many as the board has do nothing to it.
    let project = on(5.0);
    is_right(&project, Some(&ran(&project, &[], 5)));

    let feeds = |kind, volts| {
        let wires = [
            ground,
            ["PS1.+", "U1.VCC"],
            ["U1.GND", "GND"],
            ["U1.OUT", "D7"],
        ];
        fed(volts, &[("U1", kind)], &wires)
    };
    // The motion sensor has a regulator of its own, and the servo has not.
    let project = feeds(Kind::ours("motion_sensor"), 12.0);
    is_right(&project, Some(&ran(&project, &[reads(7)], 5)));
    let wires = [
        ground,
        ["PS1.+", "M1.VCC"],
        ["M1.GND", "GND"],
        ["M1.SIG", "D9"],
    ];
    let project = fed(12.0, &[("M1", Kind::ours("servo"))], &wires);
    let found = only(&project, Some(&ran(&project, &[output(9)], 5)));
    assert!(matches!(found.trouble, Trouble::TooManyVolts { .. }));
    assert_eq!(found.parts, [1]);
}

#[test]
fn a_supply_on_the_five_volts_of_the_board_pushes_against_it() {
    let project = fed(12.0, &[], &[["PS1.-", "GND"], ["PS1.+", "5V"]]);
    let found = only(&project, None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::Fight, Severity::Breaks)
    );
}

#[test]
fn a_supply_that_gives_too_much_is_told_and_the_rush_of_a_capacitor_is_not() {
    let across = |kind: Kind| {
        let legs = if kind.is("resistor") {
            ["X1.1", "X1.2"]
        } else {
            ["X1.+", "X1.-"]
        };
        let wires = [["PS1.-", "GND"], ["PS1.+", legs[0]], ["GND", legs[1]]];
        fed(12.0, &[("X1", kind)], &wires)
    };
    let project = across(Kind::ours("electrolytic").with("farads", 1e-3));
    is_right(&project, Some(&ran(&project, &[], 50)));
    let project = across(ohms(3.0));
    let found = findings(&project, Some(&ran(&project, &[], 50)));
    let supply = found.iter().find(|one| one.parts == [0]).unwrap();
    assert!(matches!(
        supply.trouble,
        Trouble::PartOver { most, limit: Some(limit) } if most > 3.0 && limit < 2.1
    ));
}

/// A motor of four wires on its driver, wired as it should be but for what is
/// in the place of some of the wires.
fn driven(instead: &[([&str; 2], Option<[&str; 2]>)]) -> Project {
    let parts = [
        ("PS1", Kind::ours("supply")),
        ("U1", Kind::ours("a4988")),
        ("M1", Kind::ours("nema17")),
    ];
    let mut wires: Vec<[&str; 2]> = vec![
        ["PS1.-", "GND"],
        ["PS1.+", "U1.VMOT"],
        ["5V", "U1.VDD"],
        ["GND", "U1.GND"],
        ["U1.RESET", "U1.SLEEP"],
        ["D3", "U1.STEP"],
        ["D4", "U1.DIR"],
        ["U1.1A", "M1.A+"],
        ["U1.1B", "M1.A-"],
        ["U1.2A", "M1.B+"],
        ["U1.2B", "M1.B-"],
    ];
    for (was, is) in instead {
        let at = wires.iter().position(|wire| wire == was).unwrap();
        match is {
            Some(is) => wires[at] = *is,
            None => drop(wires.remove(at)),
        }
    }
    table(&parts, &wires)
}

#[test]
fn a_motor_of_four_wires_is_right_on_its_driver_with_reset_on_sleep() {
    let project = driven(&[]);
    let steps = [output(3), output(4), high(4), high(3)];
    is_right(&project, Some(&ran(&project, &steps, 50)));
    // Joined to nothing at all, RESET is as good as low.
    let found = only(&driven(&[(["U1.RESET", "U1.SLEEP"], None)]), None);
    assert_eq!(found.trouble, Trouble::LooseLegs { legs: 1 << 4 });
    assert_eq!(found.severity, Severity::Fails);
}

#[test]
fn coils_mixed_up_on_their_driver_are_told_and_turned_around_are_not() {
    let turned = driven(&[
        (["U1.1A", "M1.A+"], Some(["U1.1A", "M1.A-"])),
        (["U1.1B", "M1.A-"], Some(["U1.1B", "M1.A+"])),
    ]);
    is_right(&turned, None);
    let project = driven(&[
        (["U1.1B", "M1.A-"], Some(["U1.1B", "M1.B+"])),
        (["U1.2A", "M1.B+"], Some(["U1.2A", "M1.A-"])),
    ]);
    let found = only(&project, None);
    assert_eq!(
        (found.trouble, found.severity),
        (Trouble::CrossedCoils, Severity::Fails)
    );
    assert_eq!(found.parts, [2, 1]);
    assert_eq!(found.id(&project), "crossed-coils:M1+U1");
}

#[test]
fn a_motor_of_four_wires_with_no_driver_is_told() {
    let parts = [("M1", Kind::ours("nema17"))];
    let wires = [
        ["D8", "M1.A+"],
        ["D9", "M1.A-"],
        ["D10", "M1.B+"],
        ["D11", "M1.B-"],
    ];
    let found = findings(&table(&parts, &wires), None);
    let is_it = |f: &Finding| matches!(f.trouble, Trouble::DrivenStraight { .. });
    assert!(found.iter().any(is_it), "{found:?}");
}
