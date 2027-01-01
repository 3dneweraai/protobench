//! Transistors that open by the voltage on their gate, on the bench of a
//! project.

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_library::{pack_folder, shelve};
use protobench_project::{
    Built, Check, Deed, Kind, Project, Proof, Record, Terminal, Wish, build, why,
};

/// A load from the 5V to the drain of one of them, and a wire to its gate.
fn project(kind: &str, load: &str, gate: &str) -> Project {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/gates");
    let file = pack_folder(folder.as_ref()).unwrap();
    let (sha256, _) = shelve("ana/gates", &file).unwrap();
    let wires = [["5V", "e5"], ["e10", gate], ["e12", "GND"]];
    let wires = wires
        .map(|[from, to]| format!(r##"{{"from": "{from}", "to": "{to}", "color": "#ff0000"}}"##));
    let text = format!(
        r#"{{"format": 2, "name": "Gates", "license": "MIT", "firmware": "a.hex",
            "libraries": [{{"from": "ana/gates", "commit": "{}", "sha256": "{sha256}"}}],
            "parts": [{{"id": "Q1", "kind": "ana/gates:{kind}", "legs": ["a10", "a11", "a12"]}},
                {{"id": "L1", "kind": {load}, "legs": ["a5", "b11"]}}],
            "wires": [{}]}}"#,
        "1".repeat(40),
        wires.join(", ")
    );
    Project::read(&text).unwrap()
}

/// It after six tenths of a second of the first example, which has its pin 8
/// high then.
fn run(project: &Project) -> (Built, Record) {
    let hex = include_str!("../../../examples/blink/blink.hex");
    let mut built = build(project, &parse_hex(hex).unwrap()).unwrap();
    let mut record = Record::default();
    for _ in 0..60 {
        let until = built.bench.now() + Span::from_ms(10);
        built.run_until(until).unwrap();
        let did = built.did();
        record.note(project, &built, &did);
    }
    (built, record)
}

fn stop(project: &Project, part: usize, deed: Deed) -> Option<(Check, Option<Proof>)> {
    let (built, record) = run(project);
    let (when, wish) = (None, |when| Wish { part, deed, when });
    let answer = why(project, &built, &record, wish(when)).unwrap();
    answer.stop().map(|step| {
        let told = step.words(project, |english, _| english, |part| &part.id);
        assert!(step.check != Check::Opens || told.what.contains("gate"));
        (step.check, step.proof.clone())
    })
}

const LOAD: &str = r#""resistor", "ohms": 100"#;

#[test]
fn a_pin_opens_one_of_logic_level_all_the_way() {
    let (mut built, _) = run(&project("logic", LOAD, "D8"));
    let drain = built.net(Terminal::Hole { row: 0, column: 11 }).unwrap();
    // 0.04 Ω and little more, with 50 mA through them.
    let left = built.bench.voltage(drain).unwrap().0;
    assert!((0.001..0.02).contains(&left), "{left} V");
    let [through, gate, back] = built.currents(0)[..] else {
        panic!("it has three branches")
    };
    assert!((through - 0.05).abs() < 1e-3, "{through} A");
    assert!(gate.abs() < 1e-7 && back.abs() < 1e-7, "{gate} {back}");
    // It goes back in time as all else does.
    let mut kept = Vec::new();
    built.snapshot(&mut kept).unwrap();
    let on = |built: &mut Built| {
        let until = built.bench.now() + Span::from_ms(900);
        built.run_until(until).unwrap();
        (built.did(), built.currents(0))
    };
    let was = on(&mut built);
    built.rewind(&kept).unwrap();
    assert!(on(&mut built) == was);
}

#[test]
fn a_motor_is_followed_through_it_to_the_pin() {
    let turns = |kind, gate| {
        let project = project(kind, r#""motor""#, gate);
        stop(&project, 1, Deed::Turns)
    };
    assert_eq!(turns("logic", "D8"), None);
    // The pin is high, and that is too little for this one.
    let Some((Check::Opens, Some(Proof::Volts(volts)))) = turns("power", "D8") else {
        panic!("{:?}", turns("power", "D8"))
    };
    assert!((4.5..5.1).contains(&volts), "{volts} V");
    // A pin the program never makes an output, and a row with nothing.
    assert_eq!(turns("logic", "D9").unwrap().0, Check::Output);
    assert_eq!(turns("logic", "j29").unwrap().0, Check::Fed);
    assert!(Kind::new("ana/gates:power").is_some());
}
