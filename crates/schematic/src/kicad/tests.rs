//! What is written is read again as KiCad reads it, by code that shares none
//! of what wrote it but the reader of lists, and is the same circuit. That
//! KiCad opens it, and finds the same, is for `scripts/kicad-check.sh`.

use std::collections::{BTreeMap, BTreeSet};

use protobench_project::{Kind, LedColor, Terminal};

use super::{
    bare::{self, bare},
    sx::Sx,
    *,
};
use crate::{
    Area, Flag, Sign, Symbol, What, look, size,
    tests::{EXAMPLES, kinds, nonsense, on_a_mega, on_a_nano},
};

/// A pin, by the reference of its symbol and its number.
type Pin = (String, String);
type Nets = BTreeSet<BTreeSet<Pin>>;

fn example(name: &str) -> Project {
    let (_, text) = EXAMPLES.iter().find(|(own, _)| *own == name).unwrap();
    Project::read(text).unwrap()
}

/// One of each kind, joined to nothing.
fn loose() -> Project {
    let mut project = Project::empty("all", "all.hex");
    for kind in kinds() {
        let legs = project.loose(kind.legs().len());
        project.add_part(kind, legs);
    }
    project
}

fn file<'a>(export: &'a Export, end: &str) -> &'a str {
    let file = export.files.iter().find(|file| file.name.ends_with(end));
    &file.unwrap().text
}

/// Where something of a file is, on the grid, which it has to be on.
fn at(of: &Sx) -> Spot {
    let (x, y) = of.pair().unwrap();
    let spot = [x, y].map(|at| library::nearest(at / library::GRID));
    let is_on = |at: f64, spot: i32| (at - f64::from(spot) * library::GRID).abs() < 1e-3;
    assert!(is_on(x, spot[0]) && is_on(y, spot[1]), "{x} {y}");
    (spot[0], spot[1])
}

/// What a file says once it is read.
#[derive(Default)]
struct Read {
    /// Those with more than one pin.
    nets: Nets,
    /// The value and the footprint of each reference.
    parts: BTreeMap<String, [String; 2]>,
}

/// Puts together all that share something.
fn merged(groups: Vec<BTreeSet<String>>) -> Vec<BTreeSet<String>> {
    let mut all: Vec<BTreeSet<String>> = Vec::new();
    for mut group in groups {
        while let Some(n) = all.iter().position(|one| !one.is_disjoint(&group)) {
            group.extend(all.swap_remove(n));
        }
        all.push(group);
    }
    all
}

fn read(text: &str) -> Read {
    let sheet = Sx::read(text).unwrap();
    assert_eq!(sheet.head(), Some("kicad_sch"));
    let mut found = Read::default();

    let mut library: BTreeMap<&str, Vec<(String, Spot, String)>> = BTreeMap::new();
    for symbol in sheet.get("lib_symbols").unwrap().all("symbol") {
        let pins = symbol.all("symbol").flat_map(|unit| unit.all("pin"));
        let pin = |pin: &Sx| {
            let (x, y) = at(pin.get("at").unwrap());
            let number = pin.get("number").unwrap().text(1).unwrap();
            // Up in a library is down in a sheet.
            (number.to_owned(), (x, -y), pin.text(1).unwrap().to_owned())
        };
        library.insert(symbol.text(1).unwrap(), pins.map(pin).collect());
    }

    // What is at each point: pins, and names that are the same anywhere.
    let mut points: BTreeMap<Spot, BTreeSet<String>> = BTreeMap::new();
    let mut roles: BTreeMap<String, String> = BTreeMap::new();
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for id in sheet.within().into_iter().filter_map(|one| one.get("uuid")) {
        assert!(ids.insert(id.text(1).unwrap()), "{id:?} is there twice");
    }
    for symbol in sheet.all("symbol") {
        let id = symbol.get("lib_id").unwrap().text(1).unwrap();
        let place = symbol.get("at").unwrap();
        let property = |name: &str| {
            let own = symbol.all("property").find(|p| p.text(1) == Some(name));
            own.unwrap().text(2).unwrap().to_owned()
        };
        let reference = property("Reference");
        let origin = at(place);
        for (number, own, role) in &library[id] {
            let (mut x, mut y) = *own;
            // To the left, a quarter of a turn at a time, and then mirrored.
            let mut angle = place.number(3).unwrap();
            while angle > 0.0 {
                (x, y) = (y, -x);
                angle -= 90.0;
            }
            if symbol.get("mirror").is_some_and(|m| m.text(1) == Some("y")) {
                x = -x;
            }
            let pin = format!("{reference} {number}");
            roles.insert(pin.clone(), role.clone());
            let here = points.entry((origin.0 + x, origin.1 + y)).or_default();
            here.insert(pin);
            if matches!(id, "power:GND" | "power:+5V" | "power:+3V3") {
                here.insert(format!("name {id}"));
            }
        }
        if !reference.starts_with('#') {
            let own = [property("Value"), property("Footprint")];
            let before = found.parts.insert(reference.clone(), own);
            assert!(before.is_none(), "{reference} is there twice");
        }
    }
    for label in sheet.all("label") {
        let here = points.entry(at(label.get("at").unwrap())).or_default();
        here.insert(format!("name {}", label.text(1).unwrap()));
    }
    let dots: BTreeSet<Spot> = sheet
        .all("junction")
        .map(|dot| at(dot.get("at").unwrap()))
        .collect();
    let open: BTreeSet<Spot> = sheet
        .all("no_connect")
        .map(|one| at(one.get("at").unwrap()))
        .collect();

    let mut wires: Vec<[Spot; 2]> = Vec::new();
    for wire in sheet.all("wire") {
        let ends: Vec<Spot> = wire.get("pts").unwrap().all("xy").map(at).collect();
        wires.push([ends[0], ends[1]]);
    }
    let mut ends: BTreeSet<Spot> = points.keys().copied().collect();
    ends.extend(wires.iter().flatten());
    assert!(ends.is_superset(&dots), "a dot on nothing");
    let called = |at: &Spot| format!("at {at:?}");
    let mut groups: Vec<BTreeSet<String>> = Vec::new();
    for (at, here) in &points {
        groups.push(here.iter().cloned().chain([called(at)]).collect());
    }
    let mut meet: BTreeMap<Spot, usize> = BTreeMap::new();
    for [one, other] in &wires {
        assert!(one.0 == other.0 || one.1 == other.1, "a wire goes askew");
        let (low, high) = (one.min(other), one.max(other));
        // KiCad 8 and 9 join what is at the ends of a wire, and nothing else.
        for end in &ends {
            let is_in = (low.0..=high.0).contains(&end.0) && (low.1..=high.1).contains(&end.1);
            let is_end = end == one || end == other;
            assert!(!is_in || is_end, "{end:?} is in the middle of a wire");
        }
        for end in [one, other] {
            *meet.entry(*end).or_default() += 1;
        }
        groups.push(BTreeSet::from([called(one), called(other)]));
    }
    for (at, count) in meet {
        assert!(count < 3 || dots.contains(&at), "no dot at {at:?}");
    }
    for group in merged(groups) {
        let is_open = open.iter().any(|at| group.contains(&called(at)));
        let pins = group.iter().filter_map(|one| one.split_once(' '));
        let pins = pins.filter(|(of, _)| !matches!(*of, "at" | "name") && !of.starts_with('#'));
        let mut pins: BTreeSet<Pin> = pins.map(|(r, n)| (r.to_owned(), n.to_owned())).collect();
        // Two pins of a symbol that are one over the other are left as one.
        let points = group.iter().filter(|one| one.starts_with("at "));
        let is_left = points.count() == 1 || pins.len() == 1;
        let is_named = group.iter().any(|one| one.starts_with("name "));
        assert!(
            !is_open || (is_left && !is_named),
            "{pins:?} is told to be open"
        );
        // KiCad counts none of those that have nothing inside.
        let before = pins.len();
        pins.retain(|(reference, number)| roles[&format!("{reference} {number}")] != "no_connect");
        let is_never = pins.len() < before;
        if let (1, Some((reference, number))) = (pins.len(), pins.first()) {
            let is_fed = group.iter().any(|one| one.starts_with("name power"));
            assert!(
                is_open || is_never || is_fed,
                "{reference} {number} is left as it is"
            );
        } else if !pins.is_empty() {
            found.nets.insert(pins);
        }
    }
    found
}

/// The nets of a project, by the pins its parts have in KiCad.
fn joined(project: &Project) -> Nets {
    let netlist = Netlist::new(project);
    let names = references(&project.parts);
    let mut nets = Nets::new();
    for net in netlist.nets() {
        let board = net
            .pins
            .iter()
            .flat_map(|t| parts::board_pins(project.board, *t));
        let mut pins: BTreeSet<Pin> = board.map(|pin| ("A1".to_owned(), pin.to_owned())).collect();
        for (part, leg) in &net.legs {
            let entry = parts::of(project.parts[*part].kind, |legs| {
                is_spare(&netlist, *part, legs)
            })
            .unwrap();
            let own = entry.pins[*leg].iter();
            let drawing = entry.drawing().unwrap();
            let has_inside = |number: &&String| {
                let mut pins = drawing.pins.iter();
                pins.any(|pin| pin.number == **number && pin.role != "no_connect")
            };
            let own = own.filter(has_inside);
            pins.extend(own.map(|pin| (names[*part].clone(), pin.clone())));
        }
        if pins.len() > 1 {
            nets.insert(pins);
        }
    }
    // With nothing on it, the 5 V of a Mega is still three pins that are one.
    let five = parts::board_pins(project.board, Terminal::Five);
    if five.len() > 1 && netlist.of_terminal(Terminal::Five).is_none() {
        let pins = five.into_iter();
        nets.insert(pins.map(|pin| ("A1".to_owned(), pin.to_owned())).collect());
    }
    nets
}

/// The nets of the netlist that is written.
fn listed(text: &str) -> Nets {
    let all = Sx::read(text).unwrap();
    let net = |net: &Sx| {
        let of = |node: &Sx, what| node.get(what).unwrap().text(1).unwrap().to_owned();
        net.all("node")
            .map(|node| (of(node, "ref"), of(node, "pin")))
            .collect()
    };
    all.get("nets").unwrap().all("net").map(net).collect()
}

/// Checks all that has to be true of any export.
fn is_sound(name: &str, project: &Project) -> Export {
    let export = export(project).unwrap_or_else(|| panic!("{name} is not written"));
    let found = read(file(&export, ".kicad_sch"));
    let nets = joined(project);
    assert_eq!(found.nets, nets, "{name}");
    assert_eq!(listed(file(&export, ".net")), nets, "{name}");
    assert_eq!(found.parts.len(), project.parts.len() + 1, "{name}");
    is_clear(name, project);
    export
}

/// Checks that nothing is over anything else.
fn is_clear(name: &str, project: &Project) {
    let netlist = Netlist::new(project);
    let kit = Kit::new(project, &netlist, project.parts.len()).unwrap();
    let mut told = project.clone();
    for (part, id) in told.parts.iter_mut().zip(references(&project.parts)) {
        (part.id, part.name) = (id, None);
    }
    let look = Look::Kicad {
        parts: &kit.outlines,
        board: &kit.board.2,
        called: kit.board.0.name,
    };
    let drawing = Schematic::with(&told, &netlist, &parts::value, look);
    // Of the board there is also a room around it all, for its signs.
    let rooms = |symbol: &Symbol| -> Vec<Area> {
        let is_kept = |n: &usize| symbol.what != What::Board || *n != 1;
        let rooms = symbol.room.iter().enumerate();
        let rooms = rooms.filter(|(n, _)| is_kept(n));
        rooms.map(|(_, room)| *room).collect()
    };
    let mut all: Vec<(String, Area)> = Vec::new();
    for symbol in &drawing.symbols {
        for room in rooms(symbol) {
            all.push((format!("{:?}", symbol.what), room));
        }
    }
    // The arrows of a light go a little past its leg, at one side of the line.
    // Only a name that goes up or down from there is where they are.
    let beside = |flag: &Flag, mut room: Area| {
        let face = look::face(flag);
        let is_own = |symbol: &&Symbol| symbol.pins.iter().any(|pin| pin.at == flag.at);
        let own = drawing.symbols.iter().find(is_own);
        let is_of = own.is_some_and(|symbol| rooms(symbol).contains(&room));
        if is_of && (flag.sign != Sign::Name || face.1 == 0) {
            match face {
                (1, _) => room.to.x = room.to.x.min(flag.at.x),
                (-1, _) => room.from.x = room.from.x.max(flag.at.x),
                (_, 1) => room.to.y = room.to.y.min(flag.at.y),
                _ => room.from.y = room.from.y.max(flag.at.y),
            }
        }
        room
    };
    let symbols = all.len();
    for flag in &drawing.flags {
        let mut area = flag.area;
        if let Sign::Ground | Sign::Supply = flag.sign {
            // At first it is only a line, with room at both its sides.
            match look::face(flag) {
                (1, _) => area.from.x += 0.9,
                (-1, _) => area.to.x -= 0.9,
                (_, 1) => area.from.y += 0.9,
                _ => area.to.y -= 0.9,
            }
        }
        all.push((format!("{:?} {:?}", flag.sign, flag.at), area));
    }
    for (n, (one, room)) in all.iter().enumerate() {
        let flag = n.checked_sub(symbols).map(|n| &drawing.flags[n]);
        for (other, under) in &all[..n] {
            let under = flag.map_or(*under, |flag| beside(flag, *under));
            let wide = room.to.x.min(under.to.x) - room.from.x.max(under.from.x);
            let high = room.to.y.min(under.to.y) - room.from.y.max(under.from.y);
            let is_over = one != other && wide > 0.05 && high > 0.05;
            assert!(!is_over, "{name}: {one} {room:?} on {other} {under:?}");
        }
    }
    let pins = drawing.symbols.iter().flat_map(|symbol| &symbol.pins);
    let pins: BTreeSet<_> = pins
        .map(|pin| (size::down(pin.at.x), size::down(pin.at.y)))
        .collect();
    for wire in &drawing.wires {
        for at in &wire.points {
            let is_over = all.iter().any(|(_, room)| {
                room.from.x + 0.01 < at.x
                    && at.x < room.to.x - 0.01
                    && room.from.y + 0.01 < at.y
                    && at.y < room.to.y - 0.01
            });
            let is_own = pins.contains(&(size::down(at.x), size::down(at.y)));
            assert!(!is_over || is_own, "{name}: a wire at {at:?}");
        }
    }
}

#[test]
fn every_example_is_the_same_circuit_in_kicad() {
    for (name, text) in EXAMPLES {
        let project = Project::read(text).unwrap();
        let one = is_sound(name, &project);
        assert_eq!(Some(one), export(&project), "{name}");
    }
}

#[test]
fn every_part_on_the_shelf_has_a_symbol_and_a_footprint_with_all_its_pins() {
    for kind in kinds() {
        for is_spare_free in [true, false] {
            let entry = parts::of(kind, |_| is_spare_free).unwrap();
            let drawing = entry.drawing();
            let drawing = drawing.unwrap_or_else(|| panic!("no {}", entry.name));
            assert_eq!(entry.pins.len(), kind.legs().len(), "{kind:?}");
            // Each pin is one leg, and none is left.
            let ours: Vec<&str> = entry.pins.iter().flatten().map(String::as_str).collect();
            let once: BTreeSet<&str> = ours.iter().copied().collect();
            let all: BTreeSet<&str> = drawing.pins.iter().map(|pin| &pin.number[..]).collect();
            assert_eq!(ours.len(), once.len(), "{kind:?}");
            assert_eq!(once, all, "{kind:?}");
            let (library, name) = entry.footprint.split_once(':').unwrap();
            assert!(!library.is_empty() && !name.is_empty(), "{kind:?}");
            assert!(!drawing.description.is_empty(), "{kind:?}");
        }
    }
}

#[test]
fn every_board_is_one_of_kicad_and_so_is_each_of_its_pins() {
    for (board, name, pins) in [
        ("uno", "Arduino_UNO_R3", 32),
        ("nano", "Arduino_Nano_v3.x", 30),
        ("mega", "Arduino_Mega_2560_R3", 86),
        ("esp32c3_supermini", "ESP32-C3_SuperMini", 16),
    ] {
        let board = Board::named(board).unwrap();
        let entry = parts::board(board).unwrap();
        assert_eq!(entry.name, name);
        let drawing = library::find(entry.library, entry.name).unwrap();
        assert_eq!(drawing.pins.len(), pins, "{name}");
        for (terminal, number) in parts::numbers(board) {
            // The one with that number is the one with that name.
            let own = format!("(number \"{number}\"");
            let mut lines = drawing.text.lines();
            let line = lines.find(|line| line.contains(&own));
            let line = line.unwrap_or_else(|| panic!("{name} has no {number}"));
            let called = line.split('"').nth(1).unwrap();
            let word = match terminal {
                Terminal::Ground | Terminal::GroundAlso(_) => "GND".to_owned(),
                Terminal::Five | Terminal::FiveAlso(_) => "+5V".to_owned(),
                other => other.to_string(),
            };
            let mut words = called.split('/');
            assert!(words.any(|own| own == word), "{number} is {called}");
        }
    }
    assert!(Board::all().all(|board| parts::board(board).is_some()));
}

#[test]
fn a_circuit_on_a_nano_is_the_same_in_kicad() {
    for seed in 0..60 {
        let project = nonsense(seed, 1 + usize::try_from(seed).unwrap() % 24);
        is_sound(&format!("nonsense {seed} on a Nano"), &on_a_nano(project));
    }
    let export = export(&on_a_nano(nonsense(7, 5))).unwrap();
    let found = read(file(&export, ".kicad_sch"));
    let board = ["Arduino_Nano_v3.x", "Module:Arduino_Nano"].map(ToOwned::to_owned);
    assert_eq!(found.parts["A1"], board);
}

#[test]
fn a_circuit_on_a_mega_is_the_same_in_kicad() {
    for seed in 0..60 {
        let project = nonsense(seed, 1 + usize::try_from(seed).unwrap() % 24);
        is_sound(&format!("nonsense {seed} on a Mega"), &on_a_mega(project));
    }
    let export = export(&on_a_mega(nonsense(7, 5))).unwrap();
    let found = read(file(&export, ".kicad_sch"));
    let footprint = "Protobench:Arduino_Mega_2560_R3_Shield";
    let board = ["Arduino_Mega_2560_R3", footprint].map(ToOwned::to_owned);
    assert_eq!(found.parts["A1"], board);
    // Each pad is under the pin of the board with its number.
    let text = file(&export, "Arduino_Mega_2560_R3_Shield.kicad_mod");
    for (terminal, number) in parts::numbers(Board::named("mega").unwrap()) {
        let pin = Board::named("mega").unwrap();
        let [x, y] = pin.package().pin(&terminal.to_string()).unwrap().at;
        let mm = |mils: u16, from: f64| (f64::from(mils) - from) * 0.0254;
        let (right, down) = (mm(x, 1100.0), -mm(y, 100.0));
        let own = format!("(pad \"{number}\" ");
        let pad = text.lines().find(|line| line.contains(&own)).unwrap();
        let at = pad.split("(at ").nth(1).unwrap().split(')').next().unwrap();
        let at: Vec<f64> = at.split(' ').map(|n| n.parse().unwrap()).collect();
        let off = (at[0] - right).abs().max((at[1] - down).abs());
        assert!(off < 0.01, "{terminal}: {pad}");
    }
}

#[test]
fn every_kind_of_part_is_written_joined_or_not() {
    is_sound("all of them, loose", &loose());
    for ends in [["5V", "GND"], ["GND", "5V"], ["D3", "A1"], ["GND", "D7"]] {
        for kind in kinds() {
            let mut project = Project::empty("one", "one.hex");
            let legs = project.loose(kind.legs().len());
            for (n, leg) in legs.iter().enumerate() {
                project.add_wire(Terminal::parse(ends[n % 2]).unwrap(), *leg);
            }
            project.add_part(kind, legs);
            is_sound(&format!("{kind:?} on {ends:?}"), &project);
        }
    }
}

#[test]
fn a_keypad_wired_backwards_has_every_name_straight_out_of_its_pin() {
    let mut project = Project::empty("one", "one.hex");
    let legs = project.loose(Kind::ours("keypad").legs().len());
    for (pin, leg) in (2..10).rev().zip(&legs) {
        project.add_wire(Terminal::Digital(pin), *leg);
    }
    project.add_part(Kind::ours("keypad"), legs);
    let export = is_sound("a keypad", &project);
    let sheet = Sx::read(file(&export, ".kicad_sch")).unwrap();
    let rows = |wire: &Sx| -> BTreeSet<i32> {
        let points = wire.get("pts").unwrap();
        points.all("xy").map(|point| at(point).1).collect()
    };
    assert!(sheet.all("wire").all(|wire| rows(wire).len() == 1));
}

#[test]
fn any_circuit_at_all_is_the_same_in_kicad() {
    for seed in 0..120 {
        let project = nonsense(seed, 1 + usize::try_from(seed).unwrap() % 24);
        is_sound(&format!("nonsense {seed}"), &project);
    }
}

#[test]
fn parts_are_called_as_they_are_here_where_kicad_can() {
    let mut project = example("blink");
    let sheet = |project: &Project| export(project).unwrap();
    let before = read(file(&sheet(&project), ".kicad_sch"));
    for part in &project.parts {
        assert!(before.parts.contains_key(&part.id), "{}", part.id);
    }
    let resistor = "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal";
    assert_eq!(before.parts["R1"], ["220".to_owned(), resistor.to_owned()]);
    // One with a name of its own, and those KiCad would not take.
    project.parts[0].id = "the first".to_owned();
    project.parts[1].id = "A1".to_owned();
    project.parts[2].id = "R1".to_owned();
    project.parts[2].name = Some("A \"light\" ${HOME}\\".to_owned());
    let names = references(&project.parts);
    assert_eq!(names[2], "R1");
    let once: BTreeSet<&String> = names.iter().collect();
    assert_eq!(once.len(), names.len());
    assert!(names.iter().all(|name| is_reference(name) && name != "A1"));
    let text = sheet(&project);
    let text = file(&text, ".kicad_sch");
    assert!(text.contains(r#""A \"light\" $(HOME}\\""#), "{text}");
    is_sound("names", &project);
}

#[test]
fn values_are_written_as_people_do_in_kicad() {
    let color = LedColor::Red;
    for (kind, text) in [
        (Kind::ours("resistor").with("ohms", 220.0), "220"),
        (Kind::ours("resistor").with("ohms", 4_700.0), "4.7k"),
        (Kind::ours("resistor").with("ohms", 1e6), "1M"),
        (Kind::ours("capacitor").with("farads", 100e-9), "100nF"),
        (Kind::ours("electrolytic").with("farads", 470e-6), "470uF"),
        (Kind::ours("led").with_chosen("color", color.word()), "red"),
        (Kind::ours("button"), ""),
    ] {
        assert_eq!(parts::value(kind), text);
    }
    for kind in kinds() {
        assert!(parts::value(kind).is_ascii(), "{kind:?}");
    }
}

#[test]
fn a_board_made_before_still_knows_its_parts() {
    // KiCad tells a part by its number, which another part does not change.
    let id = |project: &Project| {
        let export = export(project).unwrap();
        let sheet = Sx::read(file(&export, ".kicad_sch")).unwrap();
        let own = sheet.all("symbol").find(|symbol| {
            let mut properties = symbol.all("property");
            properties.any(|p| p.text(1) == Some("Reference") && p.text(2) == Some("R1"))
        });
        let id = own.unwrap().get("uuid").unwrap().text(1).unwrap();
        (id.to_owned(), sheet.get("uuid").unwrap().clone())
    };
    let mut project = example("blink");
    let before = id(&project);
    let legs = project.loose(2);
    project.add_wire(Terminal::Digital(9), legs[0]);
    project.add_part(Kind::ours("motor"), legs);
    assert_eq!(id(&project), before);
}

#[test]
fn the_list_of_what_to_buy_is_the_one_of_the_project() {
    let project = example("dimmer");
    let export = export(&project).unwrap();
    let bill = file(&export, ".csv");
    let mut lines = bill.lines();
    let head = "Reference,Quantity,Value,Description,Symbol,Footprint";
    assert_eq!(lines.next(), Some(head));
    assert!(lines.next().unwrap().starts_with("\"A1\",\"1\","), "{bill}");
    let count = |line: &str| -> usize {
        let cell = line.split("\",\"").nth(1).unwrap();
        cell.parse().unwrap()
    };
    assert_eq!(lines.map(count).sum::<usize>(), project.parts.len());
    assert!(!bill.contains("readboard") && !bill.contains("umper"));
}

#[test]
fn its_own_symbols_go_with_the_projects_that_use_them() {
    let names = |project: &Project| -> Vec<String> {
        let export = export(project).unwrap();
        export.files.into_iter().map(|file| file.name).collect()
    };
    let has = |project: &str, file: &str| names(&example(project)).iter().any(|n| n == file);
    // The one the board has, as a shield, is of ours in every project.
    assert!(has("blink", "fp-lib-table"));
    let shield = "protobench.pretty/Arduino_UNO_R3_Shield.kicad_mod";
    assert!(has("blink", shield));
    assert!(!has("blink", "sym-lib-table"));
    assert!(has("parking", "sym-lib-table"));
    assert!(has(
        "parking",
        "protobench.pretty/HC-SR04_Upright.kicad_mod"
    ));
    // KiCad has the footprint of a whole Nano, and looks for no folder of ours
    // that would not be there.
    let mut project = on_a_nano(loose());
    assert!(names(&project).iter().any(|name| name == "fp-lib-table"));
    assert!(!names(&project).iter().any(|name| name == shield));
    project.parts.retain(|part| part.kind.is("led"));
    assert!(!names(&project).iter().any(|name| name == "fp-lib-table"));
}

#[test]
fn every_part_on_the_shelf_has_its_footprint_here() {
    let mut project = loose();
    // One with a motor that is fed has the jumper and the terminal too.
    let motor = project
        .parts
        .iter()
        .find(|part| part.kind == Kind::ours("motor"));
    let leg = motor.unwrap().legs[0];
    project.add_wire(leg, Terminal::Five);
    let circuit = circuit(&project).unwrap();
    let names: Vec<&str> = circuit.pieces.iter().map(|p| &p.reference[..]).collect();
    assert_eq!(names[names.len() - 2..], ["JP1", "J1"]);
    for piece in &circuit.pieces {
        let text = piece.pattern;
        let text = text.unwrap_or_else(|| panic!("{}", piece.footprint));
        let read = Sx::read(text).unwrap();
        let pads: BTreeSet<&str> = read.all("pad").filter_map(|pad| pad.text(1)).collect();
        for pad in &piece.pads {
            let is_there = pads.contains(&pad.number[..]);
            assert!(is_there, "{} has no {}", piece.footprint, pad.number);
        }
    }
}

/// The nets of the pads of a board, by name.
fn padded(circuit: &Circuit) -> BTreeMap<String, BTreeSet<Pin>> {
    let mut nets: BTreeMap<String, BTreeSet<Pin>> = BTreeMap::new();
    for piece in &circuit.pieces {
        for pad in &piece.pads {
            let pin = (piece.reference.clone(), pad.number.clone());
            nets.entry(pad.net.clone()).or_default().insert(pin);
        }
    }
    nets
}

#[test]
fn a_board_has_the_nets_of_its_schematic() {
    for (name, text) in EXAMPLES {
        let circuit = circuit(&Project::read(text).unwrap()).unwrap();
        let nets = padded(&circuit);
        let shared: Nets = nets.values().filter(|net| net.len() > 1).cloned().collect();
        let found = read(file(&circuit.export, ".kicad_sch"));
        assert_eq!(shared, found.nets, "{name}");
        for (net, pins) in &nets {
            let is_alone = net.starts_with("unconnected-(");
            assert_eq!(is_alone, pins.len() == 1, "{name}: {net}");
        }
    }
}

#[test]
fn with_its_jumper_on_a_board_is_the_bench() {
    let mut apart = 0;
    for (name, text) in EXAMPLES {
        let project = Project::read(text).unwrap();
        let circuit = circuit(&project).unwrap();
        let mut nets: Vec<BTreeSet<Pin>> = padded(&circuit).into_values().collect();
        let on = |n: &str| ("JP1".to_owned(), n.to_owned());
        if let Some(n) = nets.iter().position(|net| net.contains(&on("1"))) {
            apart += 1;
            let fed = nets.swap_remove(n);
            assert!(fed.contains(&("A1".to_owned(), "5".to_owned())), "{name}");
            let own = nets.iter_mut().find(|net| net.contains(&on("2"))).unwrap();
            // Without the jumper nothing of the board is on that side.
            assert!(own.iter().all(|(part, _)| part != "A1"), "{name}");
            own.extend(fed);
        }
        let is_kept = |(part, _): &Pin| part != "JP1" && part != "J1";
        let nets = nets
            .into_iter()
            .map(|net| net.into_iter().filter(is_kept).collect());
        let nets: Nets = nets.filter(|net: &BTreeSet<Pin>| net.len() > 1).collect();
        assert_eq!(nets, joined(&project), "{name}");
    }
    assert!(apart >= 3, "only {apart} have a supply of their own");
}

#[test]
fn a_project_is_called_what_any_system_takes() {
    for (name, own) in [
        ("Night light", "Night-light"),
        ("../../etc/passwd", "etc-passwd"),
        ("Luz: \"noite\"?", "Luz-noite"),
        ("Semáforo e ação", "Semaforo-e-acao"),
        ("灯 1", "1"),
        ("…", "project"),
    ] {
        assert_eq!(file_name(name), own);
    }
    assert_eq!(export(&Project::empty("empty", "empty.hex")), None);
}

/// Writes them all where KiCad will open them: `scripts/kicad-check.sh`.
#[test]
#[ignore = "writes what KiCad is asked to open, in the folder `KICAD_OUT`"]
fn everything_is_written_for_kicad_to_open() {
    let Some(out) = std::env::var_os("KICAD_OUT") else {
        return;
    };
    let write = |group: &str, name: &str, project: &Project| {
        let export = export(project).unwrap();
        let folder = std::path::Path::new(&out).join(group).join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("all.zip"), export.zip().unwrap()).unwrap();
        for file in export.files {
            let path = folder.join(file.name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file.text).unwrap();
        }
    };
    for (name, text) in EXAMPLES {
        let project = Project::read(text).unwrap();
        write("clean", name, &project);
        // And with a symbol and a footprint made for every part.
        write("clean", &format!("{name}-bare"), &bare(&project));
    }
    write("clean", "all-loose-bare", &bare(&loose()));
    write("clean", "all-loose", &loose());
    for seed in 0..40 {
        let project = nonsense(seed, 1 + usize::try_from(seed).unwrap() % 24);
        write("any", &format!("nonsense-{seed}"), &project);
    }
}

#[test]
fn a_part_nobody_drew_for_kicad_is_the_same_circuit_there() {
    for (name, text) in EXAMPLES {
        let project = bare(&Project::read(text).unwrap());
        let one = is_sound(name, &project);
        assert_eq!(Some(one), export(&project), "{name}");
    }
    is_sound("all of them, loose", &bare(&loose()));
    for ends in [["5V", "GND"], ["GND", "5V"], ["D3", "A1"], ["GND", "D7"]] {
        for kind in bare::all() {
            let mut project = Project::empty("one", "one.hex");
            let legs = project.loose(kind.legs().len());
            for (n, leg) in legs.iter().enumerate() {
                project.add_wire(Terminal::parse(ends[n % 2]).unwrap(), *leg);
            }
            project.add_part(kind, legs);
            is_sound(&format!("{kind:?} on {ends:?}"), &project);
        }
    }
    for seed in 0..60 {
        let project = nonsense(seed, 1 + usize::try_from(seed).unwrap() % 24);
        is_sound(&format!("nonsense {seed}"), &bare(&project));
    }
}

/// The pads of a footprint: the number of each, and where it is.
fn pads(text: &str) -> Vec<(String, (f64, f64))> {
    let read = Sx::read(text).unwrap();
    read.all("pad")
        .map(|pad| {
            let at = pad.get("at").unwrap().pair().unwrap();
            (pad.text(1).unwrap().to_owned(), at)
        })
        .collect()
}

/// The holes that are made for a part are those of the footprint KiCad has for
/// it, which may lie another way.
#[test]
fn the_holes_of_a_part_are_where_kicad_has_them() {
    for id in [
        "distance_sensor",
        "a4988",
        "shift_register",
        "dht11",
        "capacitor",
        "resistor",
        "oled",
        "ds3231",
    ] {
        let kind = Kind::ours(id);
        let entry = parts::of(kind, |_| false).unwrap();
        let real = pads(entry.pads.unwrap());
        let named = format!("ada/parts:{id}");
        let bare = bare::all().find(|bare| bare.package().id == named);
        let made = pads(&made::footprint(bare.unwrap(), "x", "", entry.pins));
        assert_eq!(made.len(), real.len(), "{id}");
        let far = |all: &[(String, (f64, f64))], one: &str, other: &str| {
            let at = |number: &str| all.iter().find(|(own, _)| own == number).unwrap().1;
            let ((a, b), (c, d)) = (at(one), at(other));
            (a - c).hypot(b - d)
        };
        for (one, _) in &made {
            for (other, _) in &made {
                let [here, there] = [&made, &real].map(|all| far(all, one, other));
                // A capacitor of KiCad is a hair narrower than two holes.
                assert!((here - there).abs() < 0.1, "{id}: {one} to {other}");
            }
        }
    }
}

#[test]
fn what_was_made_goes_with_the_project() {
    let project = bare(&example("parking"));
    let export = export(&project).unwrap();
    let symbols = file(&export, "protobench.kicad_sym");
    let read = Sx::read(symbols).unwrap();
    let names: BTreeSet<&str> = read.all("symbol").filter_map(|one| one.text(1)).collect();
    for id in ["distance_sensor", "buzzer", "resistor", "seven_segment"] {
        let name = format!("ada_parts_{id}");
        assert!(names.contains(&name[..]), "{name}");
        let footprint = file(&export, &format!("protobench.pretty/{name}.kicad_mod"));
        assert_eq!(Sx::read(footprint).unwrap().text(1), Some(&name[..]));
    }
    // Ours are as they were.
    let ours = super::export(&example("parking")).unwrap();
    assert_eq!(file(&ours, "protobench.kicad_sym"), library::PROTOBENCH);
}
