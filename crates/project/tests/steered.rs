//! Parts whose legs are brought somewhere by what is around them, on the bench
//! of a project.

use protobench_contracts::Span;
use protobench_library::{pack_folder, shelve};
use protobench_project::{Built, Project, Record, Terminal, Trouble, build, findings};

/// What is on the breadboard, by the library it comes of: its parts and its
/// wires.
fn project(parts: &str, wires: &str) -> Project {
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
    Project::read(&text).unwrap()
}

fn built(parts: &str, wires: &str) -> Built {
    // A program that jumps to itself: there is none that these wait for.
    let mut built = build(&project(parts, wires), &[0xcfff]).unwrap();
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
    // 5 V through 4:1 is 1 V, and twice that comes out.
    let parts = format!(
        r#"{AMPLIFIER},
        {{"id": "R1", "kind": "resistor", "ohms": 40000, "legs": ["c5", "c12"]}},
        {{"id": "R2", "kind": "resistor", "ohms": 10000, "legs": ["d12", "d18"]}},
        {{"id": "R3", "kind": "resistor", "ohms": 10000, "legs": ["b10", "b11"]}},
        {{"id": "R4", "kind": "resistor", "ohms": 10000, "legs": ["d11", "c18"]}},
        {{"id": "R5", "kind": "resistor", "ohms": 1000, "legs": ["d10", "c22"]}}"#
    );
    let wires = "5V e14, GND e13, 5V a5, GND a18, GND a22";
    let mut built = built(&parts, wires);
    near(volts(&built, 12), 1.0, 2e-3);
    near(volts(&built, 10), 2.0, 5e-3);
    near(volts(&built, 11), volts(&built, 12), 1e-3);
    let [takes, gives, sinks] = built.currents(0)[..] else {
        panic!("it has three branches")
    };
    near(takes, 5e-4, 1e-5);
    // 2 mA into the load, and 0.1 mA into what tells it its gain.
    near(gives, 2e-3 + 1e-4, 1e-5);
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
fn a_program_hears_a_point_inside_and_pulls_another() {
    // OUT follows a point that only its program pulls, by another that is at
    // half of IN.
    let out = |above: u32, below: u32| {
        let parts = format!(
            r#"{{"id": "U1", "kind": "ana/amplifiers:chooser", "legs": ["a10", "a11", "a12", "a13"]}},
            {{"id": "R1", "kind": "resistor", "ohms": {above}, "legs": ["c5", "c11"]}},
            {{"id": "R2", "kind": "resistor", "ohms": {below}, "legs": ["d11", "c18"]}},
            {{"id": "R3", "kind": "resistor", "ohms": 1000, "legs": ["c12", "c22"]}}"#
        );
        let built = built(&parts, "5V e10, GND e13, 5V a5, GND a18, GND a22");
        (volts(&built, 12), volts(&built, 10))
    };
    let (high, fed) = out(2000, 3000);
    near(high, fed * 1000.0 / 1010.0, 5e-3);
    near(out(3000, 2000).0, 0.0, 5e-3);
}

#[test]
fn a_hand_changes_what_a_sensor_gives() {
    let parts = r#"{"id": "U1", "kind": "ana/amplifiers:warmth", "celsius": 25, "legs": ["a10", "a11", "a12"]},
        {"id": "R1", "kind": "resistor", "ohms": 100000, "legs": ["c11", "c20"]}"#;
    let wires = "5V e10, GND e12, GND a20";
    let warm = project(parts, wires).parts[0].kind;
    let mut built = built(parts, wires);
    near(volts(&built, 11), 0.25, 1e-4);
    built.set(0, warm.with("celsius", 80.0)).unwrap();
    wait(&mut built, 1);
    near(volts(&built, 11), 0.8, 1e-4);
}

#[test]
fn a_regulator_that_holds_back_too_much_is_too_hot() {
    let hot = |ohms: f64| {
        let parts = format!(
            r#"{{"id": "PS1", "kind": "supply", "volts": 12, "legs": ["~1", "~2"]}},
            {{"id": "U1", "kind": "ana/amplifiers:regulator", "legs": ["a10", "a11", "a12"]}},
            {{"id": "R1", "kind": "resistor", "ohms": {ohms}, "legs": ["c12", "c20"]}}"#
        );
        let project = project(&parts, "~1 e10, ~2 GND, GND e11, GND a20");
        let mut built = build(&project, &[0xcfff]).unwrap();
        let mut record = Record::default();
        let mut found = Vec::new();
        for _ in 0..250 {
            wait(&mut built, 10);
            let did = built.did();
            record.note(&project, &built, &did);
            let all = findings(&project, Some(&record.facts()));
            found.push(all.iter().find_map(|found| match found.trouble {
                Trouble::TooHot { most, limit } => Some((most, limit)),
                _ => None,
            }));
        }
        found
    };
    // 8.7 V by 33 mA, and a little for itself: 0.3 W, as warm as a hand.
    assert!(hot(100.0).iter().all(Option::is_none));
    // By 330 mA they are 2.9 W. It takes a while to get so hot.
    let all = hot(10.0);
    assert!(all[..10].iter().all(Option::is_none), "{all:?}");
    let (most, limit) = all.last().unwrap().unwrap();
    near(most, 2.89, 0.05);
    near(limit, 1.5, 1e-9);
}
