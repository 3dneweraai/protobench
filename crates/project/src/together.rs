//! Several parts moved at once, and the wires among them.

use crate::{COLUMNS, Kind, Part, Project, Refusal, Terminal, Wire};

/// A project with some of its parts somewhere else.
#[derive(Debug, Clone, PartialEq)]
pub struct Moved {
    /// With all of them there, even where they cannot stay, for it to be
    /// shown.
    pub project: Project,
    /// Why they cannot stay there, if they cannot.
    pub refused: Option<Refusal>,
}

/// Which of these legs a wire that ends there is on: the loose one it is
/// clipped to, or one the breadboard joins it to. A wire in a pin of the board
/// is on the board, whatever else is in it.
fn held_by(legs: &[Terminal], end: Terminal) -> Option<usize> {
    if end.is_on_board() {
        return None;
    }
    legs.iter().position(|leg| leg.is_joined_to(end))
}

/// Adds to what wires are led from and to every hole of a part that goes from
/// `was` to `is`: what is wired to a leg with no name goes along too.
pub(crate) fn lead_from(
    kind: Kind,
    was: &[Terminal],
    is: &[Terminal],
    before: &mut Vec<Terminal>,
    after: &mut Vec<Terminal>,
) {
    before.extend_from_slice(was);
    after.extend_from_slice(is);
    if let (Some(was), Some(is)) = (kind.twins(was), kind.twins(is)) {
        before.extend(was);
        after.extend(is);
    }
}

/// The hole that is as far from `is` as `end` was from `was`, when it is still
/// the same point as `is`.
fn as_before(end: Terminal, was: Terminal, is: Terminal) -> Option<Terminal> {
    let moved = |at: u8, was: u8, is: u8| {
        let at = i16::from(at) + i16::from(is) - i16::from(was);
        u8::try_from(at).ok()
    };
    let there = match (end, was, is) {
        (
            Terminal::Hole { row, .. },
            Terminal::Hole { row: was, .. },
            Terminal::Hole { row: is, column },
        ) => {
            let row = moved(row, was, is).filter(|row| *row < 10)?;
            Terminal::Hole { row, column }
        }
        (
            Terminal::Rail { column, .. },
            Terminal::Rail { column: was, .. },
            Terminal::Rail {
                top,
                plus,
                column: is,
            },
        ) => {
            let column = moved(column, was, is).filter(|c| (1..=COLUMNS).contains(c))?;
            Terminal::Rail { top, plus, column }
        }
        _ => return None,
    };
    there.is_joined_to(is).then_some(there)
}

/// Plugs these wires in a project where the parts they are on have their legs
/// already: each end as far from the leg it was at as before, or in the
/// nearest free hole beside it. They keep the numbers they come with.
pub(crate) fn lead(
    project: &mut Project,
    wires: Vec<(usize, Wire)>,
    before: &[Terminal],
    after: &[Terminal],
) -> (Vec<(usize, Wire)>, Option<Refusal>) {
    let mut refused = None;
    let mut led = Vec::new();
    for (n, mut wire) in wires {
        let follow = |end: Terminal| {
            let leg = held_by(before, end)?;
            let (was, is) = (before[leg], after[leg]);
            if matches!(is, Terminal::Loose(_)) {
                return Some(is);
            }
            let free = |hole: &Terminal| project.allows(&[*hole], None).is_ok();
            let there = as_before(end, was, is).filter(free);
            there.or_else(|| project.beside(is))
        };
        let (from, to) = (follow(wire.from), follow(wire.to));
        // With no hole for it, it is shown at its leg.
        let mut or_leg = |found: Option<Terminal>, end: Terminal| {
            found.unwrap_or_else(|| {
                let leg = held_by(before, end).map_or(end, |leg| after[leg]);
                refused = refused.or(Some(Refusal::NoHole(leg)));
                leg
            })
        };
        let (from, to) = (or_leg(from, wire.from), or_leg(to, wire.to));
        if from.is_joined_to(to) {
            refused = refused.or(Some(Refusal::AlreadyJoined));
        }
        (wire.from, wire.to) = (from, to);
        project.wires.push(wire.clone());
        led.push((n, wire));
    }
    (led, refused)
}

impl Project {
    /// The wires with both ends on these parts, by index: clipped to their
    /// loose legs, or in holes the breadboard joins to their legs.
    pub fn wires_among(&self, parts: &[usize]) -> Vec<usize> {
        let parts = parts.iter().filter_map(|n| self.parts.get(*n));
        let legs: Vec<Terminal> = parts.flat_map(Part::holes).collect();
        let on = |end: Terminal| held_by(&legs, end).is_some();
        let wires = self.wires.iter().enumerate();
        let among = wires.filter(|(_, wire)| on(wire.from) && on(wire.to));
        among.map(|(n, _)| n).collect()
    }

    /// Puts the legs of several parts somewhere else, all at once. The wires
    /// with both ends on them go along, each end as far from its leg as it
    /// was, or in the nearest free hole beside it. All other wires stay in
    /// their holes, as they do when one part is moved.
    #[must_use]
    pub fn move_together(&self, moves: &[(usize, Vec<Terminal>)]) -> Moved {
        let mut project = self.clone();
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut parts = Vec::new();
        let mut refused = None;
        for (n, legs) in moves {
            let Some(part) = project.parts.get_mut(*n) else {
                continue;
            };
            if part.legs.len() != legs.len() {
                continue;
            }
            let joined = |n: usize| legs[n + 1..].iter().any(|leg| leg.is_joined_to(legs[n]));
            if (0..legs.len()).any(joined) {
                refused = Some(Refusal::AlreadyJoined);
            }
            lead_from(part.kind, &part.legs, legs, &mut before, &mut after);
            part.legs.clone_from(legs);
            parts.push(*n);
        }
        let among = self.wires_among(&parts);
        let goes = |n: usize| among.contains(&n);

        let wires = self.wires.iter().cloned().enumerate();
        let (going, staying): (Vec<_>, Vec<_>) = wires.partition(|(n, _)| goes(*n));
        let stays = self.parts.iter().enumerate();
        let stays = stays.filter(|(n, _)| !parts.contains(n));
        let stays = stays.flat_map(|(_, part)| part.holes());
        let mut stays = stays.chain(staying.iter().flat_map(|(_, w)| [w.from, w.to]));
        let taken = stays.find(|end| !matches!(end, Terminal::Loose(_)) && after.contains(end));
        refused = refused.or(taken.map(Refusal::Taken));

        project.wires = staying.iter().map(|(_, wire)| wire.clone()).collect();
        let mut all: Vec<(usize, Wire)> = staying;
        let (led, no) = lead(&mut project, going, &before, &after);
        refused = refused.or(no);
        all.extend(led);
        // In the order they were in: whoever knows one by its place finds it.
        all.sort_by_key(|(n, _)| *n);
        project.wires = all.into_iter().map(|(_, wire)| wire).collect();
        Moved { project, refused }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, LedColor};

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn legs(names: &[&str]) -> Vec<Terminal> {
        names.iter().map(|name| at(name)).collect()
    }

    /// A resistor and an LED with a wire between them, and one to a pin.
    fn two() -> Project {
        let mut project = Project::empty("Two", "blink.hex");
        project.add_part(
            Kind::ours("resistor").with("ohms", 220.0),
            legs(&["c1", "c5"]),
        );
        let color = LedColor::Red;
        project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            legs(&["c8", "c9"]),
        );
        project.add_wire(at("D8"), at("a1"));
        project.add_wire(at("a5"), at("b8"));
        project.add_wire(at("e9"), at("B-9"));
        project
    }

    fn ends(project: &Project) -> Vec<[String; 2]> {
        let wires = project.wires.iter();
        wires
            .map(|w| [w.from.to_string(), w.to.to_string()])
            .collect()
    }

    #[test]
    fn wires_between_the_parts_go_along_and_the_others_stay() {
        let project = two();
        assert_eq!(project.wires_among(&[0, 1]), [1]);
        assert_eq!(project.wires_among(&[0]), [] as [usize; 0]);
        let moves = [(0, legs(&["d11", "d15"])), (1, legs(&["d18", "d19"]))];
        let moved = project.move_together(&moves);
        assert_eq!(moved.refused, None);
        assert_eq!(moved.project.parts[0].legs, moves[0].1);
        assert_eq!(moved.project.parts[1].legs, moves[1].1);
        // Each end as far from its leg as it was, and in the same order.
        let wanted = [["D8", "a1"], ["b15", "c18"], ["e9", "B-9"]];
        assert_eq!(ends(&moved.project), wanted);
        assert_eq!(moved.project.wires[1].color, project.wires[1].color);
        assert_eq!(moved.project.check(), Ok(()));
    }

    #[test]
    fn they_go_where_their_own_legs_were_and_not_where_others_are() {
        let project = two();
        // One to the right: the LED goes where its own second leg was.
        let one = [(0, legs(&["c2", "c6"])), (1, legs(&["c9", "c10"]))];
        assert_eq!(project.move_together(&one).refused, None);
        // Into the hole of a wire that stays.
        let into = [(0, legs(&["a1", "a5"])), (1, legs(&["a8", "a9"]))];
        let moved = project.move_together(&into);
        assert_eq!(moved.refused, Some(Refusal::Taken(at("a1"))));
        // Shown there all the same.
        assert_eq!(moved.project.parts[0].legs, into[0].1);
        // Two legs of one on the same column.
        let joined = project.move_together(&[(0, legs(&["c1", "d1"]))]);
        assert_eq!(joined.refused, Some(Refusal::AlreadyJoined));
    }

    #[test]
    fn a_wire_takes_the_hole_beside_and_is_refused_when_there_is_none() {
        let mut project = two();
        let moves = [(0, legs(&["c11", "c15"])), (1, legs(&["c18", "c19"]))];
        // What is in `a15` is there to stay, and the wire goes beside it.
        project.add_wire(at("D3"), at("a15"));
        let moved = project.move_together(&moves);
        assert_eq!(moved.refused, None);
        assert_eq!(ends(&moved.project)[1], ["b15", "b18"]);
        for (pin, hole) in [("D4", "b15"), ("D5", "d15"), ("D6", "e15")] {
            project.add_wire(at(pin), at(hole));
        }
        let moved = project.move_together(&moves);
        assert_eq!(moved.refused, Some(Refusal::NoHole(at("c15"))));
        // It is shown all the same, and no other takes its place.
        assert_eq!(ends(&moved.project)[1], ["c15", "b18"]);
        assert_eq!(moved.project.wires.len(), project.wires.len());
    }

    #[test]
    fn along_a_rail_a_wire_keeps_its_distance() {
        let mut project = Project::empty("Rail", "blink.hex");
        let color = LedColor::Green;
        project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            legs(&["a4", "B-4"]),
        );
        project.add_part(Kind::ours("diode"), legs(&["c10", "c13"]));
        project.add_wire(at("B-7"), at("a13"));
        project.add_wire(at("GND"), at("B-1"));
        let moves = [(0, legs(&["a6", "B-6"])), (1, legs(&["c12", "c15"]))];
        let moved = project.move_together(&moves);
        assert_eq!(moved.refused, None);
        let wanted = [["B-9", "a15"], ["GND", "B-1"]];
        assert_eq!(ends(&moved.project), wanted);
    }

    #[test]
    fn a_wire_clipped_to_a_loose_leg_stays_on_it() {
        let mut project = two();
        let lying = project.add_part(Kind::ours("buzzer"), project.loose(2));
        let clipped = project.parts[lying].legs[0];
        project.add_wire(clipped, at("d9"));
        assert_eq!(project.wires_among(&[1, lying]), [3]);
        let stays = project.parts[lying].legs.clone();
        let moves = [(1, legs(&["c18", "c19"])), (lying, stays)];
        let moved = project.move_together(&moves);
        assert_eq!(moved.refused, None);
        let wire = &moved.project.wires[3];
        assert_eq!((wire.from, wire.to), (clipped, at("d19")));
    }
}
