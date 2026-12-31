//! A project as it is on a table, where a few parts are not what the bench
//! makes of them.

use protobench_project::{COLUMNS, Kind, NetKind, Netlist, Project, Terminal, WIRE_COLORS, Wire};

/// The colors of ground and of the 5 V, which the bench shows them in whatever
/// their wires say.
const BLACK: &str = "#2b2d31";
const RED: &str = "#d83a34";

/// The project as it is built, and the holes that legs with no name take, by
/// part.
pub(crate) fn as_built(project: &Project) -> (Project, Vec<Vec<Terminal>>) {
    let mut table = project.clone();
    // They are of the bench, and clipped to holes that may change.
    table.generators.clear();
    let mut spare = vec![Vec::new(); table.parts.len()];
    for (part, spare) in spare.iter_mut().enumerate() {
        *spare = match table.parts[part].kind {
            Kind::Button => four_legs(&mut table, part),
            Kind::Switch { .. } => three_legs(&mut table, part),
            _ => None,
        }
        .unwrap_or_default();
    }
    lay_beside(&mut table);
    paint(&mut table);
    (table, spare)
}

/// Every hole something is in.
fn taken(project: &Project) -> Vec<Terminal> {
    let wires = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = project.parts.iter().flat_map(|part| part.legs.iter());
    wires.chain(legs.copied()).collect()
}

fn hole(row: u8, column: i16) -> Option<Terminal> {
    let column = u8::try_from(column).ok()?;
    (1..=COLUMNS)
        .contains(&column)
        .then_some(Terminal::Hole { row, column })
}

/// Whether nothing at all is in the five holes this one is of.
fn is_free(taken: &[Terminal], hole: Terminal) -> bool {
    !taken.iter().any(|other| other.is_joined_to(hole))
}

/// Takes the ends of wires that are on the strip of one hole to that of
/// another, each in the row it was in. Nothing changes when a leg of another
/// part is there: it cannot go along.
fn take_along(project: &mut Project, own: usize, from: Terminal, to: Terminal) -> bool {
    let mut others = project.parts.iter().enumerate();
    if others.any(|(n, part)| n != own && part.legs.iter().any(|leg| leg.is_joined_to(from))) {
        return false;
    }
    let Terminal::Hole { column, .. } = to else {
        return false;
    };
    for wire in &mut project.wires {
        for end in [&mut wire.from, &mut wire.to] {
            if let Terminal::Hole { row, .. } = *end
                && end.is_joined_to(from)
            {
                *end = Terminal::Hole { row, column };
            }
        }
    }
    true
}

/// Gives a button the room of its four legs.
///
/// On the bench it is one leg on each side of the gap, in one column. A real
/// one has two contacts of two legs each, and which two are together cannot be
/// seen: legs in one column can be the same contact, pressed or not. Those
/// that are across from each other, corner to corner, never are. So it goes in
/// two columns, and one of its sides moves to the other column with its wires.
/// The two columns have nothing else in them, whichever way the contacts go.
///
/// Answers where the other two legs are, or `None` when there is no room.
fn four_legs(project: &mut Project, part: usize) -> Option<Vec<Terminal>> {
    const APART: i16 = 2;
    let [one, other] = project.parts[part].legs[..] else {
        return None;
    };
    let (Terminal::Hole { row: a, column }, Terminal::Hole { row: b, column: c }) = (one, other)
    else {
        return None;
    };
    if column != c || a.min(b) != 4 || a.max(b) != 5 {
        return None;
    }
    let taken = taken(project);
    for by in [APART, -APART] {
        let there = |row: u8, by: i16| hole(row, i16::from(column) + by);
        let (Some(near), Some(far)) = (there(a, by), there(b, by)) else {
            continue;
        };
        // What it covers between its legs has to be free too.
        let under = [there(a, by / 2), there(b, by / 2)];
        let is_covered = under.iter().flatten().any(|hole| taken.contains(hole));
        if is_covered || !is_free(&taken, near) || !is_free(&taken, far) {
            continue;
        }
        // The second leg moves, or the first when that one is held.
        for (moves, from, to, corner) in [(1, other, far, near), (0, one, near, far)] {
            if take_along(project, part, from, to) {
                project.parts[part].legs[moves] = to;
                return Some(vec![from, corner]);
            }
        }
    }
    None
}

/// Gives a slide switch its three legs, side by side: the one in the middle
/// and the one at an end are what the bench calls its two, and the third is in
/// a column with nothing else in it.
fn three_legs(project: &mut Project, part: usize) -> Option<Vec<Terminal>> {
    let [one, other] = project.parts[part].legs[..] else {
        return None;
    };
    let (Terminal::Hole { row, column: a }, Terminal::Hole { row: r, column: b }) = (one, other)
    else {
        return None;
    };
    let (a, b) = (i16::from(a), i16::from(b));
    if row != r || (a - b).abs() != 2 {
        return None;
    }
    let taken = taken(project);
    let between = hole(row, i16::midpoint(a, b))?;
    if !is_free(&taken, between) {
        return None;
    }
    for (moves, stays, from) in [(1, a, other), (0, b, one)] {
        let gone = if moves == 1 { b } else { a };
        // On the other side of the leg that stays.
        let third = hole(row, stays + (stays - gone) / 2);
        let Some(third) = third.filter(|third| is_free(&taken, *third)) else {
            continue;
        };
        if take_along(project, part, from, between) {
            project.parts[part].legs[moves] = between;
            return Some(vec![third]);
        }
    }
    None
}

/// Puts on the desk what has a cable on the bench, with a wire from each of its
/// legs to the hole it was in.
fn lay_beside(project: &mut Project) {
    let mut colors = Colors::of(project);
    for part in 0..project.parts.len() {
        let (kind, is_loose) = {
            let part = &project.parts[part];
            (part.kind, part.is_loose())
        };
        if is_loose || !kind.takes_a_wire_a_leg() {
            continue;
        }
        let ends = project.loose(kind.legs().len());
        if ends.len() != kind.legs().len() {
            // A file numbered every end there can be: it stays as it was.
            continue;
        }
        let holes = std::mem::replace(&mut project.parts[part].legs, ends.clone());
        for (leg, (hole, end)) in holes.into_iter().zip(ends).enumerate() {
            project.wires.push(Wire {
                from: hole,
                to: end,
                color: colors.of_leg(part, leg).to_owned(),
            });
        }
    }
}

/// The color a new wire has: the one of a wire on the same net, or one of its
/// own.
struct Colors {
    nets: Netlist,
    known: Vec<Option<String>>,
    next: usize,
}

impl Colors {
    fn of(project: &Project) -> Self {
        let nets = Netlist::new(project);
        let mut known = vec![None; nets.nets().len()];
        for wire in &project.wires {
            if let Some(net) = nets.of_terminal(wire.from) {
                known[net].get_or_insert_with(|| wire.color.clone());
            }
        }
        Self {
            nets,
            known,
            next: 0,
        }
    }

    fn of_leg(&mut self, part: usize, leg: usize) -> &str {
        let net = self.nets.of_leg(part, leg);
        let Some(known) = net.and_then(|net| self.known.get_mut(net)) else {
            return WIRE_COLORS[0];
        };
        known.get_or_insert_with(|| {
            let color = WIRE_COLORS[self.next % WIRE_COLORS.len()];
            self.next += 1;
            color.to_owned()
        })
    }
}

/// Says the color of each wire as the bench shows it.
fn paint(project: &mut Project) {
    let netlist = Netlist::new(project);
    for wire in &mut project.wires {
        let net = netlist.of_terminal(wire.from);
        let color = match net.map(|net| netlist.nets()[net].kind) {
            Some(NetKind::Ground) => BLACK,
            Some(NetKind::Supply) => RED,
            _ => continue,
        };
        color.clone_into(&mut wire.color);
    }
}
