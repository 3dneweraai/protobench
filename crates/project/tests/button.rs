//! A push button stands on the breadboard as a real one does: four legs in two
//! columns, those across the gap from each other always joined. And one of an
//! older project, with two legs in one column, works as it always did.

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{
    Along, Kind, NetKind, Netlist, Paths, Project, Refusal, Terminal, Trouble, build, findings,
};

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

/// A button with its legs there, a wire from pin 2 and another to ground.
fn wired(legs: [&str; 2], pin: &str, ground: &str) -> Project {
    let mut project = Project::empty("Button", "blink.hex");
    project.add_part(Kind::ours("button"), legs.map(at).to_vec());
    project.add_wire(at("D2"), at(pin));
    project.add_wire(at(ground), at("GND"));
    project.check().unwrap();
    project
}

/// The volts on pin 2, that the program pulls up: with the button let go, with
/// it held, and let go again.
fn volts(project: &Project) -> [f64; 3] {
    let firmware = include_str!("../../../examples/blink/blink.hex");
    let mut built = build(project, &parse_hex(firmware).unwrap()).unwrap();
    [false, true, false].map(|is_held| {
        built.press(0, is_held).unwrap();
        let until = built.bench.now() + Span::from_ms(5);
        built.run_until(until).unwrap();
        let pin = built.net(Terminal::Digital(2)).unwrap();
        built.bench.voltage(pin).unwrap().0
    })
}

fn works(project: &Project) -> bool {
    let [before, held, after] = volts(project);
    before > 4.9 && held < 0.01 && after > 4.9
}

#[test]
fn it_works_by_either_leg_of_each_contact() {
    for legs in [["e10", "f12"], ["f12", "e10"], ["e12", "f10"]] {
        for (pin, ground) in [
            ("a10", "j12"),
            ("j10", "a12"),
            ("a10", "a12"),
            ("j10", "j12"),
        ] {
            let project = wired(legs, pin, ground);
            assert!(works(&project), "{legs:?}, {pin} to {ground}");
            assert_eq!(findings(&project, None), []);
        }
    }
}

#[test]
fn legs_across_the_gap_are_one_contact_and_make_it_always_pressed() {
    let project = wired(["e10", "f12"], "a10", "j10");
    assert!(volts(&project).iter().all(|volts| *volts < 0.01));
    let netlist = Netlist::new(&project);
    assert_eq!(
        netlist.of_terminal(at("D2")),
        netlist.of_terminal(at("GND"))
    );
    let told = findings(&project, None);
    assert!(!told.is_empty(), "{told:?}");
}

#[test]
fn one_with_two_legs_in_a_column_is_as_it_was() {
    let project = wired(["e10", "f10"], "a10", "j10");
    assert_eq!(project.parts[0].holes(), [at("e10"), at("f10")]);
    assert!(works(&project));
    assert_eq!(findings(&project, None), []);
    let text = project.write().unwrap();
    assert_eq!(Project::read(&text).unwrap(), project);
}

#[test]
fn what_flows_goes_by_the_metal_between_two_legs() {
    let project = wired(["e10", "f12"], "j10", "j12");
    let paths = Paths::new(&project);
    let flow = paths.flow(&[0.02]);
    let ends = |from: &str, to: &str| {
        let is_it = |link: &protobench_project::Link| {
            link.along == Along::Strip && link.from == at(from) && link.to == at(to)
        };
        paths.links().iter().position(is_it).unwrap()
    };
    // In by the leg in f10, which the file does not name, and over to e10.
    assert!((flow[ends("e10", "f10")] + 0.02).abs() < 1e-9);
    // Out by f12 itself: the one in e12 has nothing on it.
    assert!(flow[ends("f12", "e12")].abs() < 1e-9);
}

#[test]
fn a_leg_with_no_name_takes_its_hole_and_joins_what_is_beside_it() {
    let mut project = wired(["e10", "f12"], "a10", "a12");
    for taken in ["e10", "f10", "e12", "f12"] {
        let refused = Err(Refusal::Taken(at(taken)));
        assert_eq!(project.allows(&[at(taken)], None), refused);
    }
    // Nor does a button go where one of them would be in a hole that is taken.
    project.add_wire(at("D5"), at("f20"));
    let legs = ["e20", "f22"].map(at);
    let refused = Err(Refusal::Taken(at("f20")));
    assert_eq!(project.allows(&legs, None), Ok(()));
    assert_eq!(project.takes(Kind::ours("button"), &legs, None), refused);
    // A resistor beside one of them is on the pin.
    project.add_part(
        Kind::ours("resistor").with("ohms", 1e3),
        ["g10", "g14"].map(at).to_vec(),
    );
    let netlist = Netlist::new(&project);
    assert_eq!(netlist.of_leg(1, 0), netlist.of_terminal(at("D2")));
    assert_eq!(
        netlist.nets()[netlist.of_leg(1, 0).unwrap()].kind,
        NetKind::Signal
    );
}

#[test]
fn wires_on_every_leg_go_along_with_it() {
    let mut project = Project::empty("Two", "blink.hex");
    project.add_part(Kind::ours("button"), ["e10", "f12"].map(at).to_vec());
    project.add_part(Kind::ours("button"), ["e20", "f22"].map(at).to_vec());
    // Between two legs with no name.
    project.add_wire(at("j10"), at("a22"));
    let to = |legs: [&str; 2]| legs.map(at).to_vec();
    let moved = project.move_together(&[(0, to(["e11", "f13"])), (1, to(["e21", "f23"]))]);
    assert_eq!(moved.refused, None);
    let wire = &moved.project.wires[0];
    assert_eq!([wire.from, wire.to], [at("j11"), at("a23")]);

    let copied = project.copied(&[0, 1], |_| None).unwrap();
    let pasted = project.paste(&copied, &[to(["e3", "f5"]), to(["e25", "f27"])]);
    assert_eq!(pasted.refused, None);
    let wire = &pasted.project.wires[1];
    assert_eq!([wire.from, wire.to], [at("j3"), at("a27")]);
    // Over another one, by a leg with no name alone.
    let pasted = project.paste(&copied, &[to(["e8", "f10"]), to(["e25", "f27"])]);
    assert!(matches!(pasted.refused, Some(Refusal::Taken(_))));
}

#[test]
fn a_button_wired_as_one_contact_is_told_of() {
    let told = findings(&wired(["e10", "f12"], "a10", "j10"), None);
    let troubles: Vec<Trouble> = told.into_iter().map(|found| found.trouble).collect();
    assert_eq!(troubles, [Trouble::LooseLegs { legs: 0b10 }]);
}
