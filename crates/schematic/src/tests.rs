//! What is drawn is the circuit, all of it, and nothing covers anything.

use std::collections::{BTreeMap, BTreeSet};

use protobench_project::{Board, Kind, LedColor, Netlist, Project, Terminal};

use super::*;

macro_rules! examples {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../../../examples/", $name, "/", $name, ".json")))),*]
    };
}

pub(crate) const EXAMPLES: [(&str, &str); 23] = examples!(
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

fn example(name: &str) -> Project {
    let (_, text) = EXAMPLES.iter().find(|(own, _)| *own == name).unwrap();
    Project::read(text).unwrap()
}

fn drawn(project: &Project) -> Schematic {
    Schematic::new(project, &Netlist::new(project), &value)
}

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

/// A point of the grid. Every pin, corner and dot is on one.
fn spot(at: Point) -> (i32, i32) {
    let spot = (size::down(at.x + 0.5), size::down(at.y + 0.5));
    let back = size::point(spot);
    assert!((back.x - at.x).abs() < 1e-9 && (back.y - at.y).abs() < 1e-9);
    spot
}

/// The points a wire goes by, one after another.
fn path(wire: &Wire) -> Vec<(i32, i32)> {
    let mut path = vec![spot(wire.points[0])];
    for point in &wire.points[1..] {
        let to = spot(*point);
        let mut from = path[path.len() - 1];
        let step = ((to.0 - from.0).signum(), (to.1 - from.1).signum());
        assert!(step.0 == 0 || step.1 == 0, "a wire goes askew");
        while from != to {
            from = (from.0 + step.0, from.1 + step.1);
            path.push(from);
        }
    }
    path
}

/// What holds what, found by looking at the drawing alone.
#[derive(Default)]
struct Reader {
    names: BTreeMap<String, usize>,
    held: Vec<usize>,
}

impl Reader {
    fn of(&mut self, name: String) -> usize {
        let next = self.held.len();
        let mut at = *self.names.entry(name).or_insert(next);
        if at == next {
            self.held.push(next);
        }
        while self.held[at] != at {
            at = self.held[at];
        }
        at
    }

    fn join(&mut self, one: String, other: String) {
        let (one, other) = (self.of(one), self.of(other));
        self.held[one] = other;
    }
}

/// What a pin is called when a drawing is read: `R1.0`, or `D8`.
fn pin_name(project: &Project, what: What, of: PinOf) -> String {
    match (what, of) {
        (What::Part(part), PinOf::Leg(leg)) => format!("{}.{leg}", project.parts[part].id),
        (_, PinOf::Board(terminal)) => terminal.to_string(),
        (What::Board, PinOf::Leg(_)) => unreachable!("the board has no legs"),
    }
}

/// Reads a drawing as a person does, with no look at the net anything says it
/// is on: wires join where they turn, end on a pin or meet at a dot, and those
/// that cross do not. Two signs with the same name are the same point, and the
/// name of a pin of the board is one.
fn read(project: &Project, drawing: &Schematic) -> BTreeSet<BTreeSet<String>> {
    type Step = ((i32, i32), (i32, i32));
    let mut reader = Reader::default();
    let mut steps: BTreeMap<(i32, i32), BTreeSet<Step>> = BTreeMap::new();
    for wire in &drawing.wires {
        for pair in path(wire).windows(2) {
            let step = (pair[0].min(pair[1]), pair[0].max(pair[1]));
            steps.entry(pair[0]).or_default().insert(step);
            steps.entry(pair[1]).or_default().insert(step);
        }
    }
    let mut pins: BTreeMap<(i32, i32), Vec<String>> = BTreeMap::new();
    for symbol in &drawing.symbols {
        for pin in &symbol.pins {
            let name = pin_name(project, symbol.what, pin.of);
            if let PinOf::Board(_) = pin.of {
                reader.join(name.clone(), format!("name {name}"));
            }
            pins.entry(spot(pin.at)).or_default().push(name);
        }
    }
    let dots: BTreeSet<_> = drawing.dots.iter().map(|dot| spot(dot.at)).collect();
    let called = |step: &Step| format!("step {step:?}");
    for (at, steps) in &steps {
        let own = pins.get(at).map_or(0, Vec::len);
        let steps: Vec<&Step> = steps.iter().collect();
        if dots.contains(at) || steps.len() + own <= 2 {
            for step in &steps[1..] {
                reader.join(called(steps[0]), called(step));
            }
            for pin in pins.get(at).into_iter().flatten() {
                reader.join(called(steps[0]), pin.clone());
            }
        } else {
            assert!(steps.len() == 4 && own == 0, "no dot at {at:?}");
            let is_lying = |step: &&&Step| step.0.1 == step.1.1;
            let lying: Vec<_> = steps.iter().filter(is_lying).collect();
            let other: Vec<_> = steps.iter().filter(|step| !is_lying(step)).collect();
            reader.join(called(lying[0]), called(lying[1]));
            reader.join(called(other[0]), called(other[1]));
        }
    }
    for all in pins.values() {
        for pin in &all[1..] {
            reader.join(all[0].clone(), pin.clone());
        }
    }
    for flag in &drawing.flags {
        let pin = pins[&spot(flag.at)][0].clone();
        match flag.sign {
            Sign::Open => {}
            Sign::Ground => reader.join(pin, "name GND".to_owned()),
            Sign::Supply | Sign::Name => reader.join(pin, format!("name {}", flag.texts[0].text)),
        }
    }
    let mut found: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for pin in pins.into_values().flatten() {
        let net = reader.of(pin.clone());
        found.entry(net).or_default().insert(pin);
    }
    found.into_values().collect()
}

/// The same, from the netlist.
fn joined(project: &Project) -> BTreeSet<BTreeSet<String>> {
    let netlist = Netlist::new(project);
    let net = |net: &protobench_project::Net| {
        let legs = net.legs.iter();
        let legs = legs.map(|(part, leg)| format!("{}.{leg}", project.parts[*part].id));
        legs.chain(net.pins.iter().map(ToString::to_string))
            .collect()
    };
    netlist.nets().iter().map(net).collect()
}

/// Checks all that has to be true of any drawing.
fn is_sound(name: &str, project: &Project) -> Schematic {
    let drawing = drawn(project);
    assert_eq!(read(project, &drawing), joined(project), "{name}");

    // Every part is there once, with all its legs.
    let parts = drawing
        .symbols
        .iter()
        .filter_map(|symbol| match symbol.what {
            What::Part(part) => Some((part, symbol.pins.len())),
            What::Board => None,
        });
    let mut parts: Vec<_> = parts.collect();
    parts.sort_unstable();
    let legs = project.parts.iter().map(|part| part.legs.len());
    assert_eq!(parts, legs.enumerate().collect::<Vec<_>>(), "{name}");

    // Nothing is over anything else.
    let rooms = drawing.symbols.iter().flat_map(|symbol| &symbol.room);
    let rooms: Vec<Area> = rooms
        .chain(drawing.flags.iter().map(|flag| &flag.area))
        .copied()
        .collect();
    for (n, one) in rooms.iter().enumerate() {
        for other in &rooms[..n] {
            let wide = one.to.x.min(other.to.x) - one.from.x.max(other.from.x);
            let high = one.to.y.min(other.to.y) - one.from.y.max(other.from.y);
            assert!(wide < 0.05 || high < 0.05, "{name}: {one:?} on {other:?}");
        }
    }
    // Every word is in the room its symbol or its sign was given.
    let symbols = drawing.symbols.iter().map(|s| (&s.texts, s.area));
    let flags = drawing.flags.iter().map(|flag| (&flag.texts, flag.area));
    for (texts, area) in symbols.chain(flags) {
        for text in texts {
            let wide = width(&text.text, text.size);
            let start = match text.anchor {
                Anchor::Start => text.at.x,
                Anchor::Middle => text.at.x - wide / 2.0,
                Anchor::End => text.at.x - wide,
            };
            let is_in = start > area.from.x - 0.2
                && start + wide < area.to.x + 0.2
                && text.at.y - text.size / 2.0 > area.from.y - 0.2
                && text.at.y + text.size / 2.0 < area.to.y + 0.2;
            assert!(is_in, "{name}: {text:?} is not in {area:?}");
        }
    }
    // No wire goes by a symbol, but to its own pins.
    let pins = drawing.symbols.iter().flat_map(|symbol| &symbol.pins);
    let pins: BTreeSet<_> = pins.map(|pin| (pin.net, spot(pin.at))).collect();
    for wire in &drawing.wires {
        for at in path(wire) {
            let point = size::point(at);
            let is_over = rooms.iter().any(|room| room.contains(point));
            let is_own = pins.contains(&(wire.net, at));
            assert!(!is_over || is_own, "{name}: a wire at {at:?}");
        }
    }
    has_clear_notes(name, &drawing);
    drawing
}

/// Checks that what is measured is written over nothing, and nearer to what
/// it is of than to any other.
fn has_clear_notes(name: &str, drawing: &Schematic) {
    let notes = drawing.notes();
    // Beside the pins there is room inside the board, but not over a name.
    let board = drawing.symbols.iter().find(|s| s.what == What::Board);
    let names = board.into_iter().flat_map(|board| &board.texts);
    let names: Vec<Area> = names
        .map(|text| {
            let wide = width(&text.text, text.size);
            let left = match text.anchor {
                Anchor::Start => text.at.x,
                Anchor::Middle => text.at.x - wide / 2.0,
                Anchor::End => text.at.x - wide,
            };
            let high = text.size / 2.0;
            Area::between(
                Point::new(left, text.at.y - high),
                Point::new(left + wide, text.at.y + high),
            )
        })
        .collect();
    let others = drawing.symbols.iter().filter(|s| s.what != What::Board);
    let rooms = others.flat_map(|symbol| &symbol.room);
    let flags = drawing.flags.iter().map(|flag| &flag.area);
    let own = || notes.nets.iter().chain(&notes.parts).map(|(_, area)| area);
    let rooms: Vec<&Area> = rooms.chain(flags).chain(own()).chain(&names).collect();
    let body = board.and_then(|board| board.room.first());
    for area in own() {
        let over = rooms.iter().filter(|room| area.meets(***room));
        assert_eq!(over.count(), 1, "{name}: {area:?}");
        let is_cut = body.is_some_and(|body| area.meets(*body) && area.with(*body) != *body);
        assert!(!is_cut, "{name}: {area:?} on the edge of the board");
        let is_struck = drawing.wires.iter().any(|wire| {
            let lines = wire.points.array_windows();
            let mut lines = lines.map(|[one, other]| Area::between(*one, *other));
            lines.any(|line| {
                let wide = line.to.x.min(area.to.x) - line.from.x.max(area.from.x);
                let high = line.to.y.min(area.to.y) - line.from.y.max(area.from.y);
                wide >= 0.0 && high >= 0.0
            })
        });
        assert!(!is_struck, "{name}: a wire goes by {area:?}");
    }
    for (net, area) in &notes.nets {
        let middle = Point::new(
            f64::midpoint(area.from.x, area.to.x),
            f64::midpoint(area.from.y, area.to.y),
        );
        assert_eq!(drawing.net_at(middle, 9.0), Some(*net), "{name}");
    }
}

/// A drawing in words: where the pins are, how the wires go.
fn told(project: &Project, drawing: &Schematic) -> Vec<String> {
    let netlist = Netlist::new(project);
    let place = |at: &Point| {
        let (x, y) = spot(*at);
        format!("{x},{y}")
    };
    let mut told = Vec::new();
    for symbol in &drawing.symbols {
        let name = match symbol.what {
            What::Board => "Uno",
            What::Part(part) => &project.parts[part].id,
        };
        let pins = symbol.pins.iter().map(|pin| match pin.of {
            PinOf::Board(terminal) => format!("{terminal} {}", place(&pin.at)),
            PinOf::Leg(_) => place(&pin.at),
        });
        let pins: Vec<String> = pins.collect();
        told.push(format!("{name}: {}", pins.join(" | ")));
    }
    for wire in &drawing.wires {
        let points: Vec<String> = wire.points.iter().map(place).collect();
        let net = &netlist.nets()[wire.net].name;
        told.push(format!("{net} by {}", points.join(" ")));
    }
    let dots = drawing.dots.iter();
    told.extend(dots.map(|dot| format!("dot at {}", place(&dot.at))));
    told
}

#[test]
fn every_example_is_drawn_as_it_is_joined() {
    for (name, text) in EXAMPLES {
        let project = Project::read(text).unwrap();
        let drawing = is_sound(name, &project);
        // None of them is hard enough to need a name in place of a wire, or
        // two wires that cross.
        let named = drawing.flags.iter().filter(|f| f.sign == Sign::Name);
        assert_eq!(named.count(), 0, "{name}");
        assert_eq!(drawing, drawn(&project), "{name}");
    }
}

#[test]
fn there_is_room_for_what_is_measured_in_every_example() {
    let mut without = Vec::new();
    for (name, text) in EXAMPLES {
        let project = Project::read(text).unwrap();
        let drawing = drawn(&project);
        let notes = drawing.notes();
        let netlist = Netlist::new(&project);
        let nets: BTreeSet<usize> = drawing.wires.iter().map(|wire| wire.net).collect();
        for net in nets {
            if notes.nets.iter().all(|(of, _)| *of != net) {
                without.push(format!("{name} {}", netlist.nets()[net].name));
            }
        }
        for (n, part) in project.parts.iter().enumerate() {
            if notes.parts.iter().all(|(of, _)| *of != n) {
                without.push(format!("{name} {}", part.id));
            }
        }
    }
    assert_eq!(without, [""; 0]);
}

#[test]
fn a_light_and_a_button_are_always_drawn_like_this() {
    let project = example("blink");
    let drawing = [
        "Uno: D2 -1,4 | D8 20,4 | GND 9,12",
        "S1: -2,4 | -8,4",
        "R1: 21,4 | 27,4",
        "D1: 28,4 | 34,4",
        "D2 by -2,4 -1,4",
        "D8 by 20,4 21,4",
        "N1 by 27,4 28,4",
    ];
    assert_eq!(told(&project, &drawn(&project)), drawing);
}

#[test]
fn a_knob_a_light_and_a_button_are_always_drawn_like_this() {
    let project = example("dimmer");
    let drawing = [
        "Uno: D2 -1,4 | D9 20,4 | A0 -1,13 | GND 9,18 | 5V 9,-1",
        "S1: -2,4 | -8,4",
        "R1: -5,16 | -2,13 | -5,10",
        "R2: 21,4 | 27,4",
        "D1: 28,4 | 34,4",
        "D2 by -2,4 -1,4",
        "D9 by 20,4 21,4",
        "A0 by -2,13 -1,13",
        "N1 by 27,4 28,4",
    ];
    assert_eq!(told(&project, &drawn(&project)), drawing);
}

#[test]
fn what_is_added_leaves_the_rest_where_it_was() {
    let mut project = example("crossing");
    let pins = |drawing: &Schematic, parts: usize| -> BTreeMap<usize, Vec<Pin>> {
        let symbols = drawing.symbols.iter();
        let symbols = symbols.filter_map(|symbol| match symbol.what {
            What::Part(part) if part < parts => Some((part, symbol.pins.clone())),
            _ => None,
        });
        symbols.collect()
    };
    let many = project.parts.len();
    let before = pins(&drawn(&project), many);
    // A light on the right, and a button on the left.
    let color = LedColor::Blue;
    for (kind, pin) in [
        (Kind::ours("led").with_chosen("color", color.word()), "D12"),
        (Kind::ours("button"), "A2"),
    ] {
        let legs = project.loose(2);
        project.add_wire(at(pin), legs[0]);
        project.add_wire(legs[1], at("GND"));
        project.add_part(kind, legs);
    }
    let after = pins(&is_sound("crossing and more", &project), many);
    let places = |all: BTreeMap<usize, Vec<Pin>>| -> Vec<Vec<Point>> {
        let pins = all.into_values();
        pins.map(|pins| pins.into_iter().map(|pin| pin.at).collect())
            .collect()
    };
    assert_eq!(places(after), places(before));
}

/// One of each kind.
pub(crate) fn kinds() -> Vec<Kind> {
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
            .with("celsius", 24.0)
            .with("humidity", 40.0),
        Kind::ours("dht22")
            .with("celsius", 24.0)
            .with("humidity", 40.0),
        Kind::ours("encoder").with("position", 0.0),
        Kind::ours("keypad"),
        Kind::ours("ws2812"),
        Kind::ours("passive_buzzer"),
    ]
}

#[test]
fn every_kind_of_part_has_a_symbol_joined_or_not() {
    let mut project = Project::empty("all", "all.hex");
    for kind in kinds() {
        let legs = project.loose(kind.legs().len());
        project.add_part(kind, legs);
    }
    is_sound("all of them, loose", &project);
    // Each between the supply and ground, and then from pins of the board.
    for ends in [["5V", "GND"], ["GND", "5V"], ["D3", "A1"], ["GND", "D7"]] {
        for kind in kinds() {
            let mut project = Project::empty("one", "one.hex");
            let legs = project.loose(kind.legs().len());
            for (n, leg) in legs.iter().enumerate() {
                project.add_wire(at(ends[n % 2]), *leg);
            }
            project.add_part(kind, legs);
            is_sound(&format!("{kind:?} on {ends:?}"), &project);
        }
    }
}

/// Numbers with no order to them, the same every time.
struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % sides
    }
}

/// A circuit nobody would make, with anything joined to anything.
pub(crate) fn nonsense(seed: u64, parts: usize) -> Project {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1));
    let mut project = Project::empty("nonsense", "nonsense.hex");
    let kinds = kinds();
    let mut points: Vec<Terminal> = (2..14).map(Terminal::Digital).collect();
    points.extend((0..4).map(Terminal::Analog));
    for _ in 0..parts {
        // More of the usual ones than of the others.
        let kind = kinds[if dice.throw(3) == 0 {
            dice.throw(kinds.len())
        } else {
            [0, 0, 0, 1, 1, 2, 8, 10][dice.throw(8)]
        }];
        let legs = project.loose(kind.legs().len());
        project.add_part(kind, legs.clone());
        if dice.throw(9) == 0 {
            let part = project.parts.last_mut().unwrap();
            part.name = Some("The one at the very end, on the left".to_owned());
        }
        for leg in legs {
            let to = match dice.throw(20) {
                0..4 => Terminal::Ground,
                4..7 => Terminal::Five,
                7 => continue,
                _ => points[dice.throw(points.len())],
            };
            points.push(leg);
            if to != leg {
                project.add_wire(leg, to);
            }
        }
    }
    // Pins of the board joined to each other, or to its supply.
    if dice.throw(4) == 0 {
        project.add_wire(at("D12"), at("D13"));
        project.add_wire(at("A3"), at("GND2"));
        project.add_wire(at("D11"), at("5V"));
    }
    if dice.throw(9) == 0 {
        project.add_wire(at("5V"), at("GND"));
    }
    project
}

/// The same circuit on a Nano, each wire to the board in a hole beside the pin
/// it goes to. Some of those to 5 V go to the 3.3 V, which an Uno here has not.
pub(crate) fn on_a_nano(mut project: Project) -> Project {
    project.board = Board::named("nano").unwrap();
    let empty = Project::empty("Nano", "nano.hex").on(project.board);
    let mut fives = 0;
    for wire in &mut project.wires {
        for end in [&mut wire.from, &mut wire.to] {
            if *end == Terminal::Five {
                fives += 1;
                if fives % 3 == 0 {
                    *end = Terminal::Three;
                }
            }
            if end.is_on_board() {
                *end = empty.plug(end.strip()).unwrap();
            }
        }
    }
    project
}

/// The same circuit on a Mega, in pins that only it has, and in the `5V` and the
/// `GND` of its long header.
pub(crate) fn on_a_mega(mut project: Project) -> Project {
    project.board = Board::named("mega").unwrap();
    let mut n = 0;
    for wire in &mut project.wires {
        for end in [&mut wire.from, &mut wire.to] {
            n += 1;
            *end = match *end {
                Terminal::Digital(pin) if n % 2 == 0 => Terminal::Digital(pin + 40),
                Terminal::Analog(pin) if n % 2 == 0 => Terminal::Analog(pin + 8),
                Terminal::Five if n % 3 == 0 => Terminal::FiveAlso(2),
                Terminal::Ground if n % 3 == 0 => Terminal::GroundAlso(4),
                end => end,
            };
        }
    }
    project
}

#[test]
fn a_circuit_on_a_mega_is_drawn_as_it_is_joined() {
    for seed in 0..60 {
        let parts = 1 + usize::try_from(seed).unwrap() % 24;
        let project = on_a_mega(nonsense(seed, parts));
        project.check().unwrap();
        is_sound(&format!("nonsense {seed} on a Mega"), &project);
    }
}

#[test]
fn a_circuit_on_a_nano_is_drawn_as_it_is_joined() {
    for seed in 0..60 {
        let parts = 1 + usize::try_from(seed).unwrap() % 24;
        let project = on_a_nano(nonsense(seed, parts));
        project.check().unwrap();
        is_sound(&format!("nonsense {seed} on a Nano"), &project);
    }
    // It says which board it is.
    let title = |project: &Project| -> Vec<String> {
        let drawing = drawn(project);
        let board = drawing.symbols.iter().find(|s| s.what == What::Board);
        let texts = board.unwrap().texts.iter();
        texts.take(2).map(|text| text.text.clone()).collect()
    };
    assert_eq!(title(&example("blink")), ["Arduino", "Uno"]);
    assert_eq!(title(&on_a_nano(nonsense(7, 5))), ["Arduino", "Nano"]);
}

#[test]
fn any_circuit_at_all_is_drawn_as_it_is_joined() {
    let mut named = 0;
    for seed in 0..160 {
        let parts = 1 + usize::try_from(seed).unwrap() % 24;
        let project = nonsense(seed, parts);
        project.check().unwrap();
        let drawing = is_sound(&format!("nonsense {seed}"), &project);
        let names = drawing.flags.iter().filter(|f| f.sign == Sign::Name);
        named += usize::from(names.count() > 0);
    }
    // Some of them have a wire that would be too long, and are told by name.
    assert!(named > 5, "{named}");
}

#[test]
fn a_netlist_of_something_else_gives_an_empty_drawing() {
    let mut project = example("blink");
    let netlist = Netlist::new(&project);
    project.parts[1].kind = Kind::ours("relay");
    let drawing = Schematic::new(&project, &netlist, &value);
    assert_eq!(drawing, Schematic::default());
    // With nothing on the desk there is still the board.
    let empty = drawn(&Project::empty("empty", "empty.hex"));
    assert_eq!(empty.symbols.len(), 1);
    assert_eq!(empty.symbols[0].what, What::Board);
}

#[test]
fn what_is_under_a_point_is_found() {
    let project = example("blink");
    let drawing = drawn(&project);
    let netlist = Netlist::new(&project);
    let symbol = drawing.symbols.iter().find(|s| s.what == What::Part(0));
    let pins = &symbol.unwrap().pins;
    let middle = Point::new(f64::midpoint(pins[0].at.x, pins[1].at.x), pins[0].at.y);
    assert_eq!(drawing.symbol_at(middle).unwrap().what, What::Part(0));
    assert_eq!(drawing.net_at(pins[0].at, 0.5), netlist.of_leg(0, 0));
    assert_eq!(drawing.net_at(pins[1].at, 0.5), netlist.of_leg(0, 1));
    let away = Point::new(drawing.area.to.x + 9.0, drawing.area.to.y + 9.0);
    assert!(drawing.symbol_at(away).is_none());
    assert_eq!(drawing.net_at(away, 0.5), None);
}

#[test]
fn a_picture_of_it_has_every_name_and_nothing_a_person_wrote_breaks_it() {
    let mut project = example("fan");
    project.parts[0].name = Some("Speed <&> \"heat\"".to_owned());
    let svg = drawn(&project).svg();
    assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>\n"));
    assert!(svg.contains(">Speed &lt;&amp;&gt; \"heat\"<"), "{svg}");
    for part in &project.parts[1..] {
        assert!(svg.contains(&format!(">{}<", part.id)), "{}", part.id);
    }
    assert!(!svg.contains("NaN") && !svg.contains("inf"));
}
