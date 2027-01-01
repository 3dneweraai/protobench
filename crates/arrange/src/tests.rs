//! What comes out is the same circuit, all of it, with nothing on top of
//! anything, and takes less than what went in.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    sync::LazyLock,
    thread,
};

use protobench_project::{LedColor, Note, Part, Wave, Wire};

use super::*;

macro_rules! examples {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../../../examples/", $name, "/", $name, ".json")))),*]
    };
}

const EXAMPLES: [(&str, &str); 23] = examples!(
    "alarm",
    "blink",
    "chaser",
    "conveyor",
    "crossing",
    "dimmer",
    "fan",
    "filter",
    "level",
    "loose",
    "melody",
    "nightlight",
    "parking",
    "plotter",
    "rainbow",
    "remote",
    "safe",
    "stored",
    "talk",
    "thermometer",
    "turntable",
    "volume",
    "weather"
);

const WAYS: [Way; 2] = [Way::Breadboard, Way::Direct];

fn example(name: &str) -> Project {
    let (_, text) = EXAMPLES.iter().find(|(own, _)| *own == name).unwrap();
    Project::read(text).unwrap()
}

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

/// That of 220 Ω, as an example has it.
fn resistor() -> Kind {
    let blink = example("blink");
    let mut parts = blink.parts.iter();
    parts.find(|part| part.id == "R1").unwrap().kind
}

/// Said where the log of the CI shows it even when all is well.
fn say(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// How long this thread had a processor, in milliseconds, where that is told:
/// with so many threads at once the clock says little.
fn busy() -> Option<u64> {
    let told = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    let nanoseconds: u64 = told.split_whitespace().next()?.parse().ok()?;
    Some(nanoseconds / 1_000_000)
}

/// Which legs and pins are together, told another way than the crate does: by
/// walking the wires one at a time.
fn groups(project: &Project) -> BTreeSet<BTreeSet<String>> {
    let mut group: BTreeMap<Terminal, usize> = BTreeMap::new();
    let ends = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = project.parts.iter().flat_map(|part| part.legs.clone());
    for (n, end) in ends.chain(legs).enumerate() {
        group.entry(end.strip()).or_insert(n);
    }
    for wire in &project.wires {
        let (from, to) = (group[&wire.from.strip()], group[&wire.to.strip()]);
        for own in group.values_mut().filter(|own| **own == from) {
            *own = to;
        }
    }
    let mut named: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (end, own) in &group {
        if end.is_on_board() {
            named.entry(*own).or_default().insert(end.to_string());
        }
    }
    for part in &project.parts {
        for (n, leg) in part.legs.iter().enumerate() {
            let own = named.entry(group[&leg.strip()]).or_default();
            own.insert(format!("{}.{n}", part.id));
        }
    }
    // A pin with a wire to nowhere is joined to nothing.
    let is_joined = |own: &BTreeSet<String>| own.len() > 1 || own.iter().any(|n| n.contains('.'));
    named.into_values().filter(is_joined).collect()
}

/// Everything that has to be true of an arrangement, whatever the circuit.
fn assert_sound(name: &str, before: &Project, way: Way, arranged: &Arranged) {
    let after = &arranged.project;
    let name = format!("{name} {way:?}");
    // Somebody waits for it. A clock would tell how fast this computer is, so
    // it is steps that are counted.
    let most = match way {
        Way::Breadboard => 160_000,
        Way::Direct => 41_000,
    } * usize::try_from(LOOKS).unwrap();
    let steps = arranged.steps;
    assert!(steps > 0 && steps < most, "{name}: {steps} steps");
    after
        .check()
        .unwrap_or_else(|wrong| panic!("{name}: {wrong}"));
    assert_eq!(groups(before), groups(after), "{name}");
    assert!(is_same_circuit(before, after), "{name}");
    assert_eq!(after.breadboard, way == Way::Breadboard, "{name}");
    let count = |project| findings(project, None).len();
    assert!(count(after) <= count(before), "{name}");

    // One thing in each hole and in each pin, and both ends of every wire where
    // something else is.
    let mut used: Vec<Terminal> = after.parts.iter().flat_map(Part::holes).collect();
    used.extend(after.wires.iter().flat_map(|wire| [wire.from, wire.to]));
    for end in &used {
        if !matches!(end, Terminal::Loose(_)) {
            let there = used.iter().filter(|other| *other == end).count();
            assert_eq!(there, 1, "{name}: {end}");
        }
        if !end.is_on_board() {
            let on = used.iter().filter(|other| other.is_joined_to(*end)).count();
            let is_leg = after.parts.iter().any(|part| part.holes().contains(end));
            assert!(on > 1 || is_leg, "{name}: a wire ends alone in {end}");
        }
    }

    let (was, is) = (without_wires(before), without_wires(after));
    for (n, (part, now)) in before.parts.iter().zip(&after.parts).enumerate() {
        if part.locked {
            assert_eq!((&part.legs, part.turn), (&now.legs, now.turn), "{name}");
            assert_eq!(
                was.stand(n).map(desk::point_of),
                is.stand(n).map(desk::point_of)
            );
        }
        for other in 0..n {
            // Two that are locked may have been in each other before.
            let (a, b) = (is.bodies[n], is.bodies[other]);
            let deep = a.max.min(b.max) - a.min.max(b.min);
            let is_held = part.locked && before.parts[other].locked;
            assert!(
                is_held || deep.x <= 2.0 || deep.z <= 2.0,
                "{name}: {} is in {}",
                part.id,
                before.parts[other].id
            );
        }
    }
    let read = Project::read(&after.write().unwrap()).unwrap();
    assert_eq!(&read, after, "{name}: a file of it is the same");
}

/// A number for a text, that changes with any letter of it.
fn digest(text: &str) -> u32 {
    let mix = |sum: u32, byte: u8| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    text.bytes().fold(0x811c_9dc5, mix)
}

type Example = (&'static str, Way, Project, Arranged, [Measure; 2]);

/// Every example both ways, all at the same time, and once for all the tests.
fn all_examples() -> &'static [Example] {
    static ALL: LazyLock<Vec<Example>> = LazyLock::new(arrange_all);
    &ALL
}

fn arrange_all() -> Vec<Example> {
    thread::scope(|scope| {
        let mut running = Vec::new();
        for (name, text) in EXAMPLES {
            running.push(scope.spawn(move || {
                let project = Project::read(text).unwrap();
                let before = measure(&project, &Scene::new(&project));
                WAYS.map(|way| {
                    let start = busy();
                    let arranged = arrange(&project, way);
                    let took = start.zip(busy()).map(|(start, end)| end - start);
                    let arranged = arranged.unwrap_or_else(|why| panic!("{name} {way:?}: {why:?}"));
                    let steps = arranged.steps;
                    say(&format!(
                        "arrange: {name} {way:?} took {steps} steps and {} ms",
                        took.map_or_else(|| "?".to_owned(), |took| took.to_string())
                    ));
                    assert_sound(name, &project, way, &arranged);
                    let after = measure(&arranged.project, &Scene::new(&arranged.project));
                    (name, way, project.clone(), arranged, [before, after])
                })
            }));
        }
        let done = running.into_iter().flat_map(|one| one.join().unwrap());
        done.collect()
    })
}

/// Those drawn by hand with less to them than comes of arranging them: the
/// motor of this one is right at the legs of its driver that it goes to, with
/// the ends of its coils in the holes beside them and no wire.
const WELL_LAID: [&str; 1] = ["conveyor"];

#[test]
fn every_example_is_the_same_circuit_with_less_to_it() {
    let start = std::time::Instant::now();
    let all = all_examples();
    let told = |of: &Measure| format!("{:>3} {:>4} {:>6}", of.wires, of.crossings, of.length);
    say("arrange: example, way, then wires, crossings and millimeters before and after");
    for (name, way, _, arranged, counts) in all {
        let [before, after] = counts.each_ref().map(told);
        let sum = digest(&arranged.project.write().unwrap());
        say(&format!(
            "arrange: {name:<12} {:<10} {before} -> {after}  {sum:08x}",
            format!("{way:?}")
        ));
    }
    say(&format!("arrange: all examples took {:?}", start.elapsed()));
    for (name, way, project, arranged, [before, after]) in all {
        let is_known = WELL_LAID.contains(name);
        if *way == Way::Breadboard && project.breadboard && !is_known {
            assert!(after < before, "{name}: {before:?} {after:?}");
        }
        for part in &arranged.project.parts {
            // What has something to show does not show its back.
            assert!(
                !part.kind.package().has_front() || part.turn != 2,
                "{name}: {}",
                part.id
            );
            assert!(part.kind != Kind::ours("lcd") || part.turn == 0, "{name}");
            if *way == Way::Breadboard && part.kind == Kind::ours("seven_segment") {
                let is_up = matches!(part.legs[0], Terminal::Hole { row: 3, .. });
                assert!(is_up, "{name}: {}", part.id);
            }
        }
    }
}

/// Those where wires cross more than they did, and it is known: without rows to
/// share there are more of them, or the way there has no room for all to go
/// around. Who asks is told.
const CROSS_MORE: [(&str, Way); 14] = [
    ("alarm", Way::Direct),
    ("chaser", Way::Direct),
    ("conveyor", Way::Breadboard),
    ("conveyor", Way::Direct),
    ("crossing", Way::Direct),
    ("level", Way::Breadboard),
    ("level", Way::Direct),
    ("nightlight", Way::Direct),
    ("parking", Way::Breadboard),
    ("parking", Way::Direct),
    ("plotter", Way::Direct),
    ("remote", Way::Direct),
    ("thermometer", Way::Direct),
    ("turntable", Way::Direct),
];

#[test]
fn wires_cross_no_more_than_they_did_but_where_it_is_known() {
    for (name, way, _, _, [before, after]) in all_examples() {
        let is_known = CROSS_MORE.contains(&(*name, *way));
        let is_more = after.crossings > before.crossings;
        assert!(!is_more || is_known, "{name} {way:?}: {before:?} {after:?}");
        // Nor by far: it was 22 for a row of lights. Two parts on one bus, with
        // no rows to share, cross 10 times.
        let most = 3 * before.crossings + 7;
        assert!(after.crossings <= most, "{name} {way:?}: {after:?}");
    }
}

/// How much of its most covered part is behind another, in thousandths.
fn most_hidden(project: &Project) -> i64 {
    let hidden = hidden(project, &without_wires(project));
    hidden.into_iter().max().unwrap_or(0)
}

#[test]
fn no_part_hides_behind_another() {
    for (name, way, before, arranged, _) in all_examples() {
        let (was, is) = (most_hidden(before), most_hidden(&arranged.project));
        say(&format!("arrange: {name} {way:?} hides {is} and hid {was}"));
        // A full breadboard, with a sensor as tall as four rows: one part was
        // behind another before as well.
        let is_known = (*name, *way) == ("parking", Way::Breadboard);
        assert!(is <= COVERED || is_known, "{name} {way:?}: {is}");
    }
}

#[test]
fn it_looks_again_only_while_wires_cross_more_than_they_did() {
    let looks = |name: &str, way| {
        let mut arranging = Arranging::new(example(name), way);
        while arranging.step().is_none() {}
        arranging.looks
    };
    assert_eq!(looks("blink", Way::Breadboard), 1);
    assert_eq!(looks("thermometer", Way::Direct), LOOKS);
}

#[test]
fn the_one_that_crosses_least_is_taken_and_not_the_first() {
    let project = example("volume");
    let mut arranging = Arranging::new(project.clone(), Way::Breadboard);
    assert!(arranging.step().is_none());
    // The worst comes first, and is drawn first: the person's own, with a
    // crossing, which is as good as any to be passed.
    arranging.waiting.push((0, project.clone()));
    let done = loop {
        if let Some(done) = arranging.step() {
            break done.unwrap().project;
        }
    };
    let crossings = |project: &Project| measure(project, &Scene::new(project)).crossings;
    assert_eq!((crossings(&project), crossings(&done)), (1, 0));
}

#[test]
fn a_second_time_and_a_second_thread_give_the_same() {
    for name in ["dimmer", "loose", "safe"] {
        let project = example(name);
        for way in WAYS {
            let once = arrange(&project, way);
            let twice = thread::scope(|s| s.spawn(|| arrange(&project, way)).join().unwrap());
            assert_eq!(once, twice, "{name} {way:?}");
        }
    }
}

fn kinds() -> Vec<Kind> {
    let (celsius, humidity) = (24.0, 40.0);
    vec![
        Kind::ours("resistor").with("ohms", 4_700.0),
        Kind::ours("led").with_chosen("color", "white"),
        Kind::ours("button"),
        Kind::ours("diode"),
        Kind::ours("switch").with("closed", 1.0),
        Kind::ours("light_sensor").with("light", 0.5),
        Kind::ours("buzzer"),
        Kind::ours("potentiometer")
            .with("ohms", 10e3)
            .with("turn", 0.5),
        Kind::ours("capacitor").with("farads", 100e-9),
        Kind::ours("electrolytic").with("farads", 100e-6),
        Kind::ours("transistor"),
        Kind::ours("temperature_sensor").with("celsius", 25.0),
        Kind::ours("distance_sensor").with("cm", 20.0),
        Kind::ours("motion_sensor").with("moving", 0.0),
        Kind::ours("rgb_led"),
        Kind::ours("seven_segment"),
        Kind::ours("servo"),
        Kind::ours("motor"),
        Kind::ours("relay"),
        Kind::ours("lcd"),
        Kind::ours("shift_register"),
        Kind::ours("oled"),
        Kind::ours("dht11")
            .with("celsius", celsius)
            .with("humidity", humidity),
        Kind::ours("dht22")
            .with("celsius", celsius)
            .with("humidity", humidity),
        Kind::ours("encoder").with("position", 0.0),
        Kind::ours("keypad"),
        Kind::ours("ws2812"),
        Kind::ours("passive_buzzer"),
    ]
}

/// A circuit nobody would make, with anything joined to anything.
fn nonsense(seed: u64, parts: usize) -> Project {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1);
    let mut throw = |sides: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state >> 33).unwrap() % sides
    };
    let mut project = Project::empty("nonsense", "nonsense.hex");
    project.breadboard = throw(2) == 0;
    let kinds = kinds();
    let mut points: Vec<Terminal> = (2..14).map(Terminal::Digital).collect();
    points.extend((0..4).map(Terminal::Analog));
    // A pin takes one wire, and the ground of the board three.
    let mut grounds = vec![at("GND"), at("GND2"), at("GND3")];
    let mut fives = vec![at("5V")];
    let (mut ground, mut five) = (None, None);
    for _ in 0..parts {
        // More of the usual ones than of the others.
        let kind = kinds[if throw(3) == 0 {
            throw(kinds.len())
        } else {
            [0, 0, 0, 1, 1, 2, 8, 10][throw(8)]
        }];
        let legs = project.loose(kind.legs().len());
        let part = project.add_part(kind, legs.clone());
        project.parts[part].turn = u8::try_from(throw(4)).unwrap();
        for leg in legs {
            let to = match throw(20) {
                0..5 => grounds.pop().or(ground),
                5..8 => fives.pop().or(five),
                8 => continue,
                _ => {
                    let n = throw(points.len());
                    let to = points[n];
                    if to.is_on_board() {
                        points.swap_remove(n);
                    }
                    Some(to)
                }
            };
            let Some(to) = to else { continue };
            if to.strip() == Terminal::Ground {
                ground = Some(leg);
            } else if to == Terminal::Five {
                five = Some(leg);
            }
            points.push(leg);
            project.add_wire(leg, to);
        }
    }
    project
}

/// Runs many random circuits at the same time, and answers how many could be
/// arranged.
fn many(way: Way, seeds: std::ops::Range<u64>) -> usize {
    let tried: Vec<bool> = thread::scope(|scope| {
        let mut running = Vec::new();
        for seed in seeds {
            running.push(scope.spawn(move || {
                let parts = usize::try_from(seed % 12).unwrap() + 1;
                let mut project = nonsense(seed, parts);
                // Some of them locked where they lie.
                if way == Way::Direct && seed.is_multiple_of(3) {
                    let scene = Scene::new(&project);
                    project.parts[0].stand = scene.stand(0);
                    project.parts[0].locked = true;
                }
                match arrange(&project, way) {
                    Ok(arranged) => {
                        assert_sound(&format!("seed {seed}"), &project, way, &arranged);
                        true
                    }
                    Err(Why::NoRoom { .. } | Why::Held { .. }) => false,
                    Err(why) => panic!("seed {seed} {way:?}: {why:?}"),
                }
            }));
        }
        running.into_iter().map(|one| one.join().unwrap()).collect()
    });
    tried.into_iter().filter(|done| *done).count()
}

#[test]
fn any_circuit_at_all_stays_the_same_circuit_on_a_breadboard() {
    let done = many(Way::Breadboard, 0..36);
    say(&format!(
        "arrange: {done} of 36 random circuits fit a breadboard"
    ));
    assert!(done >= 28, "{done}");
}

#[test]
fn any_circuit_at_all_stays_the_same_circuit_on_the_desk() {
    let done = many(Way::Direct, 100..136);
    say(&format!(
        "arrange: {done} of 36 random circuits fit the desk"
    ));
    assert!(done >= 28, "{done}");
}

/// Blink, with a part locked.
fn locked(name: &str, part: &str) -> (Project, usize) {
    let mut project = example(name);
    let n = project.parts.iter().position(|own| own.id == part).unwrap();
    project.parts[n].locked = true;
    (project, n)
}

#[test]
fn a_locked_part_stays_and_the_rest_goes_around_it() {
    let (project, _) = locked("blink", "R1");
    let arranged = arrange(&project, Way::Breadboard).unwrap();
    assert_sound("blink", &project, Way::Breadboard, &arranged);
    assert_eq!(arranged.project.parts[0], project.parts[0]);
    assert!(arranged.project.wires.len() < project.wires.len());

    // One that lies on the desk stays there too, wherever its rest goes.
    let (project, _) = locked("loose", "D1");
    let arranged = arrange(&project, Way::Direct).unwrap();
    assert_sound("loose", &project, Way::Direct, &arranged);
    assert_eq!(arranged.project.parts[1], project.parts[1]);
}

#[test]
fn a_part_locked_in_the_breadboard_holds_it_there() {
    let (project, part) = locked("blink", "S1");
    assert_eq!(arrange(&project, Way::Direct), Err(Why::Held { part }));
}

#[test]
fn a_part_locked_where_the_breadboard_goes_is_told() {
    let (project, part) = locked("loose", "D1");
    // It lies where the breadboard would be, and cannot stay.
    assert_eq!(arrange(&project, Way::Breadboard), Err(Why::Held { part }));
}

#[test]
fn a_button_stands_on_its_four_legs_and_has_their_rows_to_itself() {
    // One of an older project, with both legs in one column, and enough
    // around it for something to be tempted by the rows it takes.
    let mut project = Project::empty("button", "button.hex");
    project.add_part(Kind::ours("button"), vec![at("e20"), at("f20")]);
    project.add_part(
        Kind::ours("resistor").with("ohms", 1e4),
        vec![at("b20"), at("b24")],
    );
    project.add_part(
        Kind::ours("resistor").with("ohms", 1e3),
        vec![at("h20"), at("h24")],
    );
    for (from, to) in [("D2", "a20"), ("5V", "a24"), ("GND", "j24"), ("D3", "j20")] {
        project.add_wire(at(from), at(to));
    }
    let arranged = arrange(&project, Way::Breadboard).unwrap();
    assert_sound("button", &project, Way::Breadboard, &arranged);
    let mut after = arranged.project;
    let button = &after.parts[0];
    let twins = button.kind.twins(&button.legs).expect("four legs");
    let others = after.parts[1..].iter().flat_map(Part::holes);
    let wires = after.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    for end in others.chain(wires) {
        assert!(!twins.iter().any(|twin| twin.is_joined_to(end)), "{end}");
    }

    // And everything goes around one that stays.
    after.parts[0].locked = true;
    let again = arrange(&after, Way::Breadboard).unwrap();
    assert_sound("locked button", &after, Way::Breadboard, &again);
    assert_eq!(again.project.parts[0], after.parts[0]);
}

#[test]
fn a_part_locked_in_the_way_is_named() {
    // Three chips fit side by side, and not with a button among them.
    let mut project = Project::empty("full", "full.hex");
    for _ in 0..3 {
        let legs = project.loose(16);
        project.add_part(Kind::ours("shift_register"), legs);
    }
    let button = project.add_part(Kind::ours("button"), vec![at("e15"), at("f15")]);
    project.parts[button].locked = true;
    let why = arrange(&project, Way::Breadboard);
    assert_eq!(why, Err(Why::Held { part: button }));
}

#[test]
fn what_does_not_fit_is_refused_and_a_part_is_named() {
    let mut project = Project::empty("full", "full.hex");
    for _ in 0..4 {
        let legs = project.loose(16);
        project.add_part(Kind::ours("shift_register"), legs);
    }
    let why = arrange(&project, Way::Breadboard).unwrap_err();
    assert!(matches!(why, Why::NoRoom { part: Some(_) }), "{why:?}");

    let mut project = Project::empty("full", "full.hex");
    for _ in 0..12 {
        let legs = project.loose(8);
        project.add_part(Kind::ours("keypad"), legs);
    }
    let why = arrange(&project, Way::Direct).unwrap_err();
    assert!(matches!(why, Why::NoRoom { part: Some(_) }), "{why:?}");
}

#[test]
fn far_too_many_parts_are_refused_before_looking() {
    let mut project = Project::empty("full", "full.hex");
    for _ in 0..1_000 {
        let legs = project.loose(2);
        project.add_part(Kind::ours("resistor").with("ohms", 220.0), legs);
    }
    let refused = |way, part| {
        let part = Some(part);
        assert_eq!(arrange(&project, way), Err(Why::NoRoom { part }));
    };
    // Two legs each, for 420 holes.
    refused(Way::Breadboard, 210);
    refused(Way::Direct, 150);
}

#[test]
fn an_empty_bench_and_a_broken_project_are_told() {
    let mut project = Project::empty("none", "none.hex");
    for way in WAYS {
        assert_eq!(arrange(&project, way), Err(Why::Empty));
    }
    project.add_part(Kind::ours("button"), vec![at("e4")]);
    for way in WAYS {
        let why = arrange(&project, way).unwrap_err();
        assert!(matches!(&why, Why::Broken(what) if what.contains("legs")));
    }
}

#[test]
fn pins_that_only_a_row_of_holes_joins_are_told() {
    let mut project = Project::empty("pins", "pins.hex");
    project.add_part(Kind::ours("button"), vec![at("e20"), at("f20")]);
    for (pin, hole) in [("D3", "a4"), ("D5", "b4"), ("D7", "c4")] {
        project.add_wire(at(pin), at(hole));
    }
    let pins = vec![at("D3"), at("D5"), at("D7")];
    for way in WAYS {
        let pins = pins.clone();
        assert_eq!(arrange(&project, way), Err(Why::Pins { pins }));
    }
    // Two of them are one wire, with no row at all.
    project.wires.pop();
    for way in WAYS {
        let arranged = arrange(&project, way).unwrap();
        assert_sound("pins", &project, way, &arranged);
        assert_eq!(arranged.project.wires.len(), 1);
    }
}

#[test]
fn what_is_in_the_pins_of_the_board_stays_there() {
    let mut project = Project::empty("pins", "pins.hex");
    let color = LedColor::Green;
    project.add_part(
        Kind::ours("led").with_chosen("color", color.word()),
        vec![at("D13"), at("GND3")],
    );
    project.add_part(Kind::ours("button"), vec![at("e20"), at("f20")]);
    project.add_wire(at("D2"), at("a20"));
    project.add_wire(at("j20"), at("GND"));
    for way in WAYS {
        let arranged = arrange(&project, way).unwrap();
        assert_sound("pins", &project, way, &arranged);
        assert_eq!(arranged.project.parts[0], project.parts[0]);
        assert_eq!(arranged.project.wires.len(), 2);
    }
}

#[test]
fn a_wire_to_nowhere_is_not_kept() {
    let mut project = example("blink");
    project.add_wire(at("D5"), at("a27"));
    project.add_wire(at("b27"), at("b29"));
    let plain = arrange(&example("blink"), Way::Breadboard).unwrap();
    let arranged = arrange(&project, Way::Breadboard).unwrap();
    assert_eq!(arranged.project, plain.project);
}

#[test]
fn power_goes_by_the_rails_and_every_net_has_its_color() {
    for way in WAYS {
        let project = example("chaser");
        let arranged = arrange(&project, way).unwrap();
        let after = &arranged.project;
        let netlist = Netlist::new(after);
        let mut colors: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
        for Wire { from, color, .. } in &after.wires {
            let net = netlist.of_terminal(*from).unwrap();
            colors.entry(net).or_default().insert(color.as_str());
        }
        for (net, colors) in &colors {
            assert_eq!(colors.len(), 1, "a net has one color");
            let color = colors.iter().next().copied().unwrap();
            match netlist.nets()[*net].kind {
                NetKind::Ground => assert_eq!(color, BLACK),
                NetKind::Supply => assert_eq!(color, RED),
                _ => assert!(WIRE_COLORS.contains(&color)),
            }
        }
        if way == Way::Breadboard {
            let ends = after.wires.iter().flat_map(|wire| [wire.from, wire.to]);
            let legs = after.parts.iter().flat_map(|part| part.legs.clone());
            let rails = |at: &Terminal| matches!(at, Terminal::Rail { plus: false, .. });
            assert!(ends.chain(legs).filter(rails).count() > 2);
        }
    }
}

#[test]
fn another_circuit_is_not_taken_for_the_same() {
    let project = example("blink");
    let is_other = |change: &dyn Fn(&mut Project)| {
        let mut other = project.clone();
        change(&mut other);
        assert!(!is_same_circuit(&project, &other));
    };
    is_other(&|other| other.wires[0].from = at("D9"));
    is_other(&|other| drop(other.wires.pop()));
    is_other(&|other| other.parts[1].legs.reverse());
    is_other(&|other| other.parts[0].kind = Kind::ours("resistor").with("ohms", 330.0));
    is_other(&|other| other.parts[0].name = Some("Mine".to_owned()));
    is_other(&|other| other.firmware = "other.hex".to_owned());
    is_other(&|other| other.parts.swap(0, 1));
    let mut moved = project.clone();
    moved.parts[2].legs = vec![at("e22"), at("f22")];
    moved.wires[1].to = at("b22");
    moved.wires[4].from = at("h22");
    assert!(is_same_circuit(&project, &moved));
}

#[test]
fn the_total_is_what_adding_everything_up_again_gives() {
    let project = example("parking");
    let scene = Scene::new(&project);
    let netlist = Netlist::new(&project);
    let stays = vec![false; project.parts.len()];
    let joints = joints(&project, project.board, &netlist, &scene, &stays).unwrap();
    let job = Job {
        project: &project,
        board: project.board,
        scene: &scene,
        netlist,
        way: Way::Breadboard,
        look: 0,
        steps: Cell::new(0),
    };
    let mut board = Board::new(job.pieces(&joints, &stays), joints, project.board);
    let mut dice = search::Dice::new(0);
    let (mut taken, mut undone) = (0, 0);
    for _ in 0..4_000 {
        let piece = dice.throw(board.pieces.len());
        let choice = dice.throw(board.pieces[piece].choices.len());
        let before = board.total;
        let there = board.at.clone();
        let Some(change) = board.attempt(&[(piece, choice)], || i64::MAX) else {
            assert_eq!((board.total, &board.at), (before, &there));
            continue;
        };
        assert_eq!(board.total, before + change);
        // With a limit it is the same, or nothing at all.
        board.undo();
        assert_eq!(board.attempt(&[(piece, choice)], || change - 1), None);
        assert_eq!((board.total, &board.at), (before, &there));
        let again = board.attempt(&[(piece, choice)], || change);
        assert_eq!(again, Some(change));
        if dice.throw(2) == 0 {
            board.undo();
            assert_eq!(board.total, before);
            undone += 1;
        } else {
            taken += 1;
        }
        if (taken + undone) % 20 == 0 {
            let kept = board.total;
            board.all();
            assert_eq!(board.total, kept, "after {taken} moves and {undone} undone");
        }
    }
    assert!(taken > 50 && undone > 50, "{taken} {undone}");
}

#[test]
fn a_generator_goes_along_with_what_it_is_clipped_to() {
    let mut project = example("dimmer");
    let leg = |project: &Project, part: usize| project.parts[part].legs[0];
    let square = Wave::Square {
        hertz: 50.0,
        duty: 0.5,
    };
    let nothing = Terminal::Loose(u16::MAX);
    let (first, last) = (0, project.parts.len() - 1);
    for to in [leg(&project, first), leg(&project, last), at("D2"), nothing] {
        project.add_generator(square.clone(), vec![Some(to)]);
    }
    for way in WAYS {
        let after = arrange(&project, way).unwrap().project;
        assert!(is_same_circuit(&project, &after), "{way:?}");
        let to: Vec<Option<Terminal>> = after.generators.iter().map(|one| one.to[0]).collect();
        let on = [
            Some(leg(&after, first)),
            Some(leg(&after, last)),
            Some(at("D2")),
            None,
        ];
        assert_eq!(to, on, "{way:?}");
        // On another leg it would be another circuit.
        let mut other = after.clone();
        other.generators[0].to[0] = Some(leg(&after, last));
        assert!(!is_same_circuit(&project, &other), "{way:?}");
    }
}

#[test]
fn a_note_goes_on_pointing_at_the_same_leg() {
    let mut project = example("dimmer");
    let leg = |project: &Project, part: usize| project.parts[part].legs[0];
    let nothing = Terminal::Loose(u16::MAX);
    let last = project.parts.len() - 1;
    for to in [
        Some(leg(&project, last)),
        Some(at("D2")),
        Some(nothing),
        None,
    ] {
        project.notes.push(Note {
            text: "Look here".to_owned(),
            at: Some([10.0, 20.0]),
            to,
            ..Note::default()
        });
    }
    for way in WAYS {
        let after = arrange(&project, way).unwrap().project;
        assert_ne!(leg(&after, last), leg(&project, last), "{way:?}");
        let to: Vec<Option<Terminal>> = after.notes.iter().map(|note| note.to).collect();
        assert_eq!(to, [Some(leg(&after, last)), Some(at("D2")), None, None]);
        // Nothing else of a note changes.
        let told = |project: &Project| {
            let notes = project.notes.iter();
            notes
                .map(|note| (note.text.clone(), note.at))
                .collect::<Vec<_>>()
        };
        assert_eq!(told(&after), told(&project), "{way:?}");
    }
}

fn nano() -> protobench_project::Board {
    protobench_project::Board::named("nano").unwrap()
}

/// The names of the examples that fit beside a Nano, each the same circuit on
/// it, and again the same back on an Uno.
#[test]
fn an_example_goes_on_a_nano_and_back() {
    let there_and_back = |name: &str| {
        let before = example(name);
        let on_it = match change_board(&before, nano()) {
            Ok(on_it) => on_it.project,
            Err(Why::NoRoom { .. }) => return None,
            Err(why) => panic!("{name}: {why:?}"),
        };
        assert_eq!(on_it.board, nano());
        on_it
            .check()
            .unwrap_or_else(|wrong| panic!("{name}: {wrong}"));
        // Nothing under it or on its pins, and one thing in each hole.
        for (n, part) in on_it.parts.iter().enumerate() {
            assert_eq!(
                on_it.takes(part.kind, &part.legs, Some(n)),
                Ok(()),
                "{name}"
            );
        }
        let mut ends: Vec<Terminal> = on_it.parts.iter().flat_map(Part::holes).collect();
        ends.extend(on_it.wires.iter().flat_map(|wire| [wire.from, wire.to]));
        let all = ends.len();
        ends.sort_unstable();
        ends.dedup();
        assert_eq!(ends.len(), all, "{name}");
        // It can be put in order again where it is, and goes back.
        let again = arrange(&on_it, Way::Breadboard).unwrap().project;
        assert!(is_same_circuit(&on_it, &again), "{name}");
        assert_eq!(arrange(&on_it, Way::Direct), Err(Why::Stands));
        let back = change_board(&again, before.board).unwrap().project;
        let mut was = before.clone();
        (was.format, was.breadboard) = (back.format, back.breadboard);
        assert!(is_same_circuit(&was, &back), "{name}");
        let wires = |project: &Project| project.wires.len();
        say(&format!(
            "{name} on a Nano: {} wires, {} on an Uno",
            wires(&on_it),
            wires(&back)
        ));
        Some(name.to_owned())
    };
    let fit: Vec<String> = thread::scope(|scope| {
        let all = EXAMPLES.map(|(name, _)| scope.spawn(move || there_and_back(name)));
        let all = all.into_iter().filter_map(|one| one.join().unwrap());
        all.collect()
    });
    say(&format!("on a Nano: {}", fit.join(" ")));
    for name in [
        "blink", "dimmer", "filter", "melody", "rainbow", "stored", "talk",
    ] {
        assert!(fit.iter().any(|one| one == name), "{name}: only {fit:?}");
    }
}

#[test]
fn a_display_goes_to_where_a_mega_has_its_bus_and_comes_back() {
    let uno = protobench_project::Board::default();
    let mega = protobench_project::Board::named("mega").unwrap();
    let (_, text) = EXAMPLES.iter().find(|(n, _)| *n == "thermometer").unwrap();
    let was = Project::read(text).unwrap();
    let on_it = change_board(&was, mega).unwrap().project;
    let bus = |project: &Project| {
        let [data, clock] = project.board.two_wire();
        project.on_i2c(data, clock).len()
    };
    assert_eq!((on_it.board, bus(&was), bus(&on_it)), (mega, 1, 1));
    assert!(on_it.check().is_ok());
    let back = change_board(&on_it, uno).unwrap().project;
    let was = Project {
        format: back.format,
        ..was
    };
    assert!(is_same_circuit(&was, &back));
}

#[test]
fn a_leg_goes_in_the_column_of_its_pin_with_no_wire() {
    let mut project = Project::empty("one", "one.hex").on(nano());
    // From pin 5, in `g8`, to the ground in `g12`, by three wires and a row.
    project.add_part(resistor(), vec![at("b20"), at("b24")]);
    project.add_wire(at("h8"), at("a20"));
    project.add_wire(at("a24"), at("a26"));
    project.add_wire(at("c26"), at("h12"));
    let after = arrange(&project, Way::Breadboard).unwrap().project;
    assert_eq!(after.wires, []);
    let pins = after.parts[0].legs.iter().map(|leg| nano().pin_by(*leg));
    let pins: Vec<_> = pins.map(|pin| pin.unwrap().strip().to_string()).collect();
    assert_eq!(pins, ["D5", "GND"]);
}

#[test]
fn what_another_board_has_no_place_for_is_told() {
    let nano = nano();
    let uno = protobench_project::Board::default();
    let empty = Project::empty("none", "none.hex");
    let there = change_board(&empty, nano).unwrap().project;
    assert_eq!(there, empty.clone().on(nano));
    assert_eq!(change_board(&there, uno).unwrap().project, empty);

    // A pin it has not.
    let mut low = there;
    low.add_part(resistor(), vec![at("b2"), at("b20")]);
    let pin = Terminal::Three;
    assert_eq!(change_board(&low, uno), Err(Why::NoPin { pin }));

    // A locked part where it goes, and one that is not in its way.
    let mut held = empty;
    held.add_part(resistor(), vec![at("c2"), at("c6")]);
    held.parts[0].locked = true;
    assert_eq!(change_board(&held, nano), Err(Why::Held { part: 0 }));
    held.parts[0].legs = vec![at("c20"), at("c24")];
    held.add_wire(at("D9"), at("a20"));
    held.add_wire(at("a24"), at("GND2"));
    let after = change_board(&held, nano).unwrap().project;
    assert_eq!(after.parts, held.parts);
    assert_eq!(after.wires.len(), 2);
}
