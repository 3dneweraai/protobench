//! What a point of the bench is and what it is joined to, in words: a hole, a
//! pin of the board, a leg of a part.

use protobench_project::{Netlist, Part, Project, Terminal};

use crate::{
    explain::pin_name,
    sim::Sim,
    text::{short, tr},
};

/// How many letters of the name of a part are said along with a leg.
const LETTERS: usize = 18;
/// How many of what a point is joined to are named. More are counted.
const NAMED: usize = 3;

/// A leg of a part, such as `R1 leg 2`, `D1 +` or `U1 SHCP`.
pub(crate) fn leg_name(part: &Part, leg: usize) -> String {
    let called = short(part.called(), LETTERS);
    match part.kind.legs().get(leg) {
        Some(&"-") => format!("{called} −"),
        Some(&name) if !name.is_empty() => format!("{called} {name}"),
        _ => format!("{called} {} {}", tr("leg", "perna"), leg + 1),
    }
}

/// The leg that is right there, by the index of its part and its own.
fn leg_at(at: Terminal, parts: &[Part]) -> Option<(usize, usize)> {
    let mut parts = parts.iter().enumerate();
    parts.find_map(|(n, part)| Some((n, part.feet().find(|(_, hole)| *hole == at)?.0)))
}

/// What a point is, by itself.
fn called(at: Terminal, parts: &[Part]) -> String {
    let leg = leg_at(at, parts).and_then(|(n, leg)| Some(leg_name(parts.get(n)?, leg)));
    let place = match at {
        Terminal::Ground
        | Terminal::GroundAlso(_)
        | Terminal::Five
        | Terminal::FiveAlso(_)
        | Terminal::Three => pin_name(at),
        Terminal::Hole { .. } => format!("{} {at}", tr("Hole", "Furo")),
        Terminal::Rail { plus: true, .. } => {
            format!("{} {at}", tr("Red line", "Linha vermelha"))
        }
        Terminal::Rail { plus: false, .. } => {
            format!("{} {at}", tr("Blue line", "Linha azul"))
        }
        // It is nowhere but at the end of its leg.
        Terminal::Loose(_) => return leg.unwrap_or_default(),
        _ => format!("{} {at}", tr("Pin", "Pino")),
    };
    match leg {
        Some(leg) => format!("{place}, {leg}"),
        None => place,
    }
}

/// All that a point is joined to, by wires and inside the breadboard: the pins
/// of the board first, and not the point itself.
fn joined(at: Terminal, sim: &Sim) -> Vec<String> {
    let parts = &sim.opened.project.parts;
    let netlist = Netlist::of(&sim.opened.project, &sim.paths);
    let net = netlist.of_terminal(at);
    let Some(net) = net.and_then(|net| netlist.nets().get(net)) else {
        // Nothing but the pin of a board that stands there, maybe.
        let pin = sim.opened.project.board.pin_by(at);
        return pin.map(pin_name).into_iter().collect();
    };
    let pins = net.pins.iter().filter(|pin| **pin != at.strip());
    let own = leg_at(at, parts);
    let legs = net.legs.iter().filter(|leg| Some(**leg) != own);
    let legs = legs.filter_map(|(n, leg)| Some(leg_name(parts.get(*n)?, *leg)));
    pins.map(|pin| pin_name(*pin)).chain(legs).collect()
}

/// Names as they are said one after another: `D8, R1 leg 1 and D1 +`.
fn listed(names: &[String]) -> String {
    let and = tr("and", "e");
    let more = names.len().saturating_sub(NAMED);
    match names {
        [] => String::new(),
        [one] => one.clone(),
        // One more is as long as its name.
        _ if more > 1 => format!(
            "{} {and} {more} {}",
            names[..NAMED].join(", "),
            tr("more", "outros")
        ),
        [first @ .., last] => format!("{} {and} {last}", first.join(", ")),
    }
}

/// What a wire that goes in there is joined to, in the few words that fit
/// beside the pointer: the pin, the legs on its column, or only the hole.
pub(crate) fn near(at: Terminal, project: &Project) -> String {
    if at.is_on_board() {
        return pin_name(at);
    }
    if let Some(pin) = project.board.pin_by(at) {
        return pin_name(pin);
    }
    let legs = project.parts.iter().flat_map(|part| {
        let there = part.feet().filter(|(_, hole)| hole.is_joined_to(at));
        there.map(|(n, _)| leg_name(part, n))
    });
    let legs: Vec<String> = legs.collect();
    if legs.is_empty() {
        at.to_string()
    } else {
        listed(&legs)
    }
}

/// What a point is and what it is joined to, in a line: `Hole a12, joined to
/// R1 leg 2 and D1 +`.
pub(crate) fn told(at: Terminal, sim: &Sim) -> String {
    let what = called(at, &sim.opened.project.parts);
    let names = joined(at, sim);
    if names.is_empty() {
        return format!("{what}, {}", tr("joined to nothing", "sem ligação"));
    }
    let to = tr("joined to", "ligado a");
    format!("{what}, {to} {}", listed(&names))
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Theme, vec2};
    use egui_kittest::kittest::Queryable;
    use protobench_view::Thing;

    use super::*;
    use crate::{
        Opened,
        app::tests::{at as place, picture, window},
        choose::tests::{PHONE, tap},
    };

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn blink() -> Sim {
        Sim::new(Opened::blink().unwrap()).unwrap()
    }

    #[test]
    fn a_point_says_what_it_is_and_what_it_is_joined_to() {
        let sim = blink();
        let said = |name| told(at(name), &sim);
        let (leg, to) = (tr("leg", "perna"), tr("joined to", "ligado a"));
        let (hole, and) = (tr("Hole", "Furo"), tr("and", "e"));
        // The column of the resistor and the LED, at a hole with nothing in it.
        assert_eq!(
            said("a12"),
            format!("{hole} a12, {to} R1 {leg} 2 {and} D1 +")
        );
        let pin = tr("Pin", "Pino");
        assert_eq!(said("D8"), format!("{pin} D8, {to} R1 {leg} 1"));
        let nothing = tr("joined to nothing", "sem ligação");
        assert_eq!(said("a1"), format!("{hole} a1, {nothing}"));
        assert_eq!(said("D3"), format!("{pin} D3, {nothing}"));
        // Any ground is the ground.
        assert_eq!(said("GND"), said("GND3"));
        assert!(said("GND").contains("D1 −"));
    }

    #[test]
    fn the_hole_of_a_leg_says_the_leg_and_not_twice() {
        let sim = blink();
        let light = &sim.opened.project.parts[1];
        let said = told(light.legs[0], &sim);
        assert_eq!(said.matches("D1 +").count(), 1, "{said}");
        assert!(said.contains(&light.legs[0].to_string()), "{said}");
    }

    #[test]
    fn a_wire_is_told_the_leg_it_goes_to_and_not_the_hole() {
        let project = Opened::blink().unwrap().project;
        let leg = tr("leg", "perna");
        assert_eq!(near(at("a8"), &project), format!("R1 {leg} 1"));
        let both = format!("R1 {leg} 2 {} D1 +", tr("and", "e"));
        assert_eq!(near(at("e12"), &project), both);
        assert_eq!(near(at("j8"), &project), "j8");
        // The four legs of the button are two points.
        for (holes, said) in [(["b20", "j20"], 1), (["b22", "j22"], 2)] {
            for hole in holes {
                assert_eq!(near(at(hole), &project), format!("S1 {leg} {said}"));
            }
        }
        assert_eq!(near(at("D13"), &project), "D13");
        assert_eq!(near(at("5V"), &project), "5V");
        assert_eq!(near(at("GND2"), &project), "GND");
    }

    #[test]
    fn a_loose_leg_goes_by_its_part() {
        let mut opened = Opened::blink().unwrap();
        let legs = opened.project.loose(2);
        let n = opened.project.add_part(
            protobench_project::Kind::ours("resistor").with("ohms", 330.0),
            legs.clone(),
        );
        opened.project.parts[n].name = Some("Pull-up of the button".to_owned());
        opened.project.add_wire(legs[1], at("5V"));
        let sim = Sim::new(opened).unwrap();
        let (leg, to) = (tr("leg", "perna"), tr("joined to", "ligado a"));
        let nothing = tr("joined to nothing", "sem ligação");
        let called = short("Pull-up of the button", LETTERS);
        assert_eq!(told(legs[0], &sim), format!("{called} {leg} 1, {nothing}"));
        assert_eq!(told(legs[1], &sim), format!("{called} {leg} 2, {to} 5V"));
        assert_eq!(told(at("5V"), &sim), format!("5V, {to} {called} {leg} 2"));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_point_under_the_pointer_or_touched_says_it_all() {
        // In the column of a leg of the button, with nothing before it.
        let hole = Thing::Hole(at("i20"));
        for (size, theme, light) in [
            (vec2(1360.0, 860.0), Theme::Dark, "night"),
            (vec2(1000.0, 700.0), Theme::Light, "day"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(6);
            for (name, thing) in [("i20", hole), ("D13", Thing::Pin(at("D13")))] {
                let there = place(&harness, name, size);
                harness.hover_at(there);
                harness.run_steps(3);
                assert_eq!(harness.state().pointed, Some(thing));
                let name = format!("point-{name}-{light}-{}.png", size.x);
                picture(&mut harness, &name);
            }
        }
        let mut harness = window(PHONE, Theme::Dark);
        harness.run_steps(6);
        let there = place(&harness, "i20", PHONE);
        tap(&mut harness, there);
        assert_eq!(harness.state().asked, Some(hole));
        let said = told(at("i20"), &harness.state().sim);
        assert!(harness.query_by_label(&said).is_some(), "{said}");
        picture(&mut harness, "point-i20-night-390.png");
    }

    #[test]
    fn many_are_counted() {
        let names = |count: usize| -> Vec<String> { (1..=count).map(|n| n.to_string()).collect() };
        let and = tr("and", "e");
        assert_eq!(listed(&names(1)), "1");
        assert_eq!(listed(&names(4)), format!("1, 2, 3 {and} 4"));
        let more = tr("more", "outros");
        assert_eq!(listed(&names(9)), format!("1, 2, 3 {and} 6 {more}"));
    }

    #[test]
    fn a_hole_beside_a_nano_is_told_by_its_pin() {
        let sim = crate::explain::tests::on_a_nano();
        let project = &sim.opened.project;
        let beside = |pin| project.plug(at(pin)).unwrap();
        // One with nothing on it, and one with the resistor.
        assert_eq!(near(beside("D9"), project), "D9");
        let told_there = told(beside("D9"), &sim);
        assert!(told_there.ends_with(" D9"), "{told_there}");
        let told_there = told(beside("D8"), &sim);
        assert!(
            told_there.contains("D8") && told_there.contains("R1"),
            "{told_there}"
        );
    }
}
