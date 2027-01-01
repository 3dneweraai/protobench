//! Parts whose legs are brought somewhere by what is around them, on the bench
//! of a project.

use protobench_contracts::Span;
use protobench_library::{pack_folder, shelve};
use protobench_project::{Built, Kind, Project, Terminal, build};

/// What is on the breadboard, by the library it comes of: its parts and its
/// wires.
fn built(parts: &str, wires: &str) -> Built {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/amplifiers");
    let file = pack_folder(folder.as_ref()).unwrap();
    let (sha256, _) = shelve("ana/amplifiers", &file).unwrap();
    let wires: Vec<_> = wires
        .split(", ")
        .map(|wire| {
            let (from, to) = wire.split_once(' ').unwrap();
            format!(r##"{{"from": "{from}", "to": "{to}", "color": "#ff0000"}}"##)
        })
        .collect();
    let text = format!(
        r#"{{"format": 2, "name": "Amplifiers", "license": "MIT", "firmware": "a.hex",
            "libraries": [{{"from": "ana/amplifiers", "commit": "{}", "sha256": "{sha256}"}}],
            "parts": [{parts}], "wires": [{}]}}"#,
        "1".repeat(40),
        wires.join(", ")
    );
    // A program that jumps to itself: there is none that these wait for.
    let mut built = build(&Project::read(&text).unwrap(), &[0xcfff]).unwrap();
    wait(&mut built, 1);
    built
}

fn wait(built: &mut Built, ms: u64) {
    let until = built.bench.now() + Span::from_ms(ms);
    built.run_until(until).unwrap();
}

fn volts(built: &Built, column: u8) -> f64 {
    let net = built.net(Terminal::Hole { row: 0, column }).unwrap();
    built.bench.voltage(net).unwrap().0
}

#[track_caller]
fn near(is: f64, told: f64, within: f64) {
    assert!((is - told).abs() <= within, "{is}, and not {told}");
}

/// OUT, −, +, GND and VCC in columns 10 to 14.
const AMPLIFIER: &str = r#"{"id": "U1", "kind": "ana/amplifiers:amplifier", "legs": ["a10", "a11", "a12", "a13", "a14"]}"#;

#[test]
fn an_amplifier_gives_what_its_resistors_say_and_takes_it_from_its_supply() {
    // 3.3 V through 2:1 is 1.1 V, and twice that comes out.
    let parts = format!(
        r#"{AMPLIFIER},
        {{"id": "R1", "kind": "resistor", "ohms": 20000, "legs": ["c5", "c12"]}},
        {{"id": "R2", "kind": "resistor", "ohms": 10000, "legs": ["d12", "d18"]}},
        {{"id": "R3", "kind": "resistor", "ohms": 10000, "legs": ["b10", "b11"]}},
        {{"id": "R4", "kind": "resistor", "ohms": 10000, "legs": ["d11", "c18"]}},
        {{"id": "R5", "kind": "resistor", "ohms": 1000, "legs": ["d10", "c22"]}}"#
    );
    let wires = "5V e14, GND e13, 3V3 a5, GND a18, GND a22";
    let mut built = built(&parts, wires);
    near(volts(&built, 12), 1.1, 2e-3);
    near(volts(&built, 10), 2.2, 5e-3);
    near(volts(&built, 11), volts(&built, 12), 1e-3);
    let [takes, gives, sinks] = built.currents(0)[..] else {
        panic!("it has three branches")
    };
    near(takes, 5e-4, 1e-5);
    // 2.2 mA into the load, and 0.11 mA into what tells it its gain.
    near(gives, 2.2e-3 + 1.1e-4, 1e-5);
    near(sinks, 0.0, 1e-7);
    // It goes back in time as all else does.
    let mut kept = Vec::new();
    built.snapshot(&mut kept).unwrap();
    wait(&mut built, 2);
    let was = volts(&built, 10).to_bits();
    built.rewind(&kept).unwrap();
    wait(&mut built, 2);
    assert_eq!(volts(&built, 10).to_bits(), was);
}

#[test]
fn a_regulator_gives_three_volts_and_three_out_of_five() {
    let parts = r#"{"id": "U1", "kind": "ana/amplifiers:regulator", "legs": ["a10", "a11", "a12"]},
        {"id": "R1", "kind": "resistor", "ohms": 100, "legs": ["c12", "c20"]}"#;
    let built = built(parts, "5V e10, GND e11, GND a20");
    near(volts(&built, 12), 3.3, 5e-3);
    near(built.currents(0)[1], 0.033, 1e-4);
}

#[test]
fn what_is_inside_steers_and_is_seen_from_no_leg() {
    let parts = r#"{"id": "U1", "kind": "ana/amplifiers:halver", "legs": ["a10", "a11", "a12"]},
        {"id": "R1", "kind": "resistor", "ohms": 1000, "legs": ["c11", "c20"]}"#;
    let built = built(parts, "5V e10, GND e12, GND a20");
    let fed = volts(&built, 10);
    // 10 ohms of its own, and a thousand outside.
    near(volts(&built, 11), fed / 2.0 * 1000.0 / 1010.0, 2e-3);
    assert_eq!(built.currents(0).len(), 3);
}

#[test]
fn a_hand_changes_what_a_sensor_gives() {
    let parts = r#"{"id": "U1", "kind": "ana/amplifiers:warmth", "celsius": 25, "legs": ["a10", "a11", "a12"]},
        {"id": "R1", "kind": "resistor", "ohms": 100000, "legs": ["c11", "c20"]}"#;
    let mut built = built(parts, "5V e10, GND e12, GND a20");
    near(volts(&built, 11), 0.25, 1e-4);
    let warm = Kind::new("ana/amplifiers:warmth").unwrap();
    built.set(0, warm.with("celsius", 80.0)).unwrap();
    wait(&mut built, 1);
    near(volts(&built, 11), 0.8, 1e-4);
}
