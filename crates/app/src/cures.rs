//! Changes that surely put right something that is wrong with a circuit: a
//! part the wrong way around, an *LED with no resistor, a button that leaves
//! its pin to chance.
//!
//! Each one is tried on a copy of the project, which is then looked at as any
//! project is. It is offered only when what was wrong is gone and nothing else
//! went wrong: when there is no room, or it is not certain, there is only the
//! advice.

use protobench_project::{
    COLUMNS, Facts, Finding, Kind, Part, Pick, Project, Severity, Terminal, Trouble, Wire, findings,
};
use protobench_view::{Body, Ghost, Scene};

use crate::facing::tied;

/// What holds the current of an *LED back, in ohms.
const SERIES: f64 = 220.0;
/// What holds a pin up, or down, while a button is open, in ohms.
const PULL: f64 = 10_000.0;
/// Under this, in ohms, a resistor alone on 5 V does not keep an *LED within
/// the 30 mA it stands.
const ENOUGH: f64 = 120.0;
/// The colors of the wires of the supply.
const RED: &str = "#d83a34";
const BLACK: &str = "#2b2d31";

/// What is done about something that is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cure {
    /// The part is turned end for end.
    Turn,
    /// A resistor goes in line with an *LED.
    Resist,
    /// Both of them: an *LED that is turned lights, and would burn.
    TurnAndResist,
    /// A resistor from a pin to 5 V.
    PullUp,
    /// A resistor from a pin to ground.
    PullDown,
}

impl Cure {
    /// What the button that does it says.
    pub(crate) fn name(self, pick: Pick) -> &'static str {
        match self {
            Self::Turn => pick("Turn it around", "Virar a peça"),
            Self::Resist => pick("Add a 220 Ω resistor", "Pôr um resistor de 220 Ω"),
            Self::TurnAndResist => pick("Turn it and add 220 Ω", "Virar e pôr 220 Ω"),
            Self::PullUp => pick("Add 10 kΩ to 5V", "Pôr 10 kΩ pro 5V"),
            Self::PullDown => pick("Add 10 kΩ to GND", "Pôr 10 kΩ pro GND"),
        }
    }

    /// What is said once it is done.
    pub(crate) fn done(self, pick: Pick) -> &'static str {
        match self {
            Self::Turn => pick("Turned around.", "Peça virada."),
            Self::Resist => pick(
                "A 220 Ω resistor is in line with it now.",
                "Agora tem um resistor de 220 Ω no caminho.",
            ),
            Self::TurnAndResist => pick(
                "Turned around, with a 220 Ω resistor in line.",
                "Peça virada, com um resistor de 220 Ω no caminho.",
            ),
            Self::PullUp => pick(
                "10 kΩ hold the pin at 5V while it is open.",
                "Agora 10 kΩ seguram o pino no 5V com ele aberto.",
            ),
            Self::PullDown => pick(
                "10 kΩ hold the pin at GND while it is open.",
                "Agora 10 kΩ seguram o pino no GND com ele aberto.",
            ),
        }
    }
}

/// A change that cures a finding.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fix {
    pub(crate) cure: Cure,
    /// The project with it done.
    pub(crate) project: Project,
    /// The part to look at after: the one that was turned, or that was added.
    pub(crate) part: usize,
}

/// The bodies on the breadboard, a board that stands there among them, which
/// nothing new may be put inside of.
pub(crate) fn in_the_way(project: &Project, scene: &Scene) -> Vec<Body> {
    let bodies = project.parts.iter().zip(&scene.bodies);
    let on_it = bodies.filter(|(part, _)| !part.kind.stands_apart() && !part.is_loose());
    let on_it = on_it.map(|(_, body)| *body);
    on_it
        .chain(protobench_view::standing(project.board))
        .collect()
}

/// What surely cures a finding of a project, if anything does. `facts` is what
/// a run told of it, and `bodies` what is in the way on the breadboard.
pub(crate) fn fix(
    project: &Project,
    bodies: &[Body],
    facts: &Facts,
    finding: &Finding,
) -> Option<Fix> {
    // What was measured was of the circuit as it is, not as it will be.
    let facts = facts.of_the_program();
    let is_cured = |changed: &Project| {
        let serious = |finding: &Finding| finding.severity != Severity::Note;
        let before = findings(project, Some(&facts));
        let after = findings(changed, Some(&facts));
        let is_new = |found: &Finding| !before.iter().any(|known| known.is_same(found));
        before.iter().any(|known| known.is_same(finding))
            && !after.iter().any(|found| found.is_same(finding))
            && !after.iter().any(|found| serious(found) && is_new(found))
    };
    let made = |cure, (project, part): (Project, usize)| Fix {
        cure,
        project,
        part,
    };
    let sure = |fix: &Fix| is_cured(&fix.project);
    let part = finding.parts.first().copied();
    match finding.trouble {
        Trouble::Backwards => {
            let part = part?;
            let turned = turned_around(project, part)?;
            let alone = made(Cure::Turn, (turned.clone(), part));
            if sure(&alone) && is_held_back(&turned, &facts, part) {
                return Some(alone);
            }
            let (project, _) = resisted(&turned, bodies, part)?;
            Some(made(Cure::TurnAndResist, (project, part))).filter(sure)
        }
        Trouble::NoResistor { .. } => {
            let resisted = resisted(project, bodies, part?)?;
            Some(made(Cure::Resist, resisted)).filter(sure)
        }
        Trouble::NoPull { pin, to_ground } => {
            let (cure, to) = if to_ground {
                (Cure::PullUp, Terminal::Five)
            } else {
                (Cure::PullDown, Terminal::Ground)
            };
            Some(made(cure, pulled(project, bodies, pin, to)?)).filter(sure)
        }
        _ => None,
    }
}

/// Whether an *LED still has a resistor in line when those too small to be one
/// for it are taken for wires. Any other part has nothing to hold back.
fn is_held_back(project: &Project, facts: &Facts, part: usize) -> bool {
    let what = project.parts.get(part);
    if !what.is_some_and(|part| part.kind.package().is_one_light()) {
        return true;
    }
    let mut made = project.clone();
    for small in &project.parts {
        let is_small = small.kind.resistance().is_some_and(|ohms| ohms < ENOUGH);
        if let (true, [from, to]) = (is_small, &small.legs[..]) {
            made.wires.push(Wire {
                from: *from,
                to: *to,
                color: BLACK.to_owned(),
            });
        }
    }
    !findings(&made, Some(facts))
        .iter()
        .any(|found| match found.trouble {
            Trouble::Short => true,
            Trouble::NoResistor { .. } => found.parts.contains(&part),
            _ => false,
        })
}

/// A part of two legs, end for end: each leg where the other was. One that
/// lies on the desk stays, and its wires change places.
fn turned_around(project: &Project, part: usize) -> Option<Project> {
    let what = project.parts.get(part)?;
    let [first, second] = what.legs[..] else {
        return None;
    };
    if what.locked {
        return None;
    }
    let mut project = project.clone();
    if what.is_loose() {
        for wire in &mut project.wires {
            for end in [&mut wire.from, &mut wire.to] {
                if *end == first {
                    *end = second;
                } else if *end == second {
                    *end = first;
                }
            }
        }
    } else {
        project.parts[part].legs = vec![second, first];
    }
    Some(project)
}

/// Puts a resistor in line with an *LED, between one of its legs and the wires
/// that come to it. Answers which part it is.
fn resisted(project: &Project, bodies: &[Body], part: usize) -> Option<(Project, usize)> {
    let what = project.parts.get(part)?;
    if !what.kind.package().is_one_light() {
        return None;
    }
    let mut legs = what.legs.iter();
    legs.find_map(|leg| match leg {
        Terminal::Hole { .. } => in_line(project, bodies, *leg),
        Terminal::Loose(_) => in_line_on_the_desk(project, *leg),
        _ => None,
    })
}

/// A resistor of so many ohms, which comes with the program.
fn resistor(ohms: f64) -> Option<Kind> {
    Some(Kind::new("resistor")?.with("ohms", ohms))
}

/// The wires that come to the leg go to another column, and the resistor from
/// there to the leg.
fn in_line(project: &Project, bodies: &[Body], leg: Terminal) -> Option<(Project, usize)> {
    let strip = leg.strip();
    let is_on = |at: &Terminal| at.strip() == strip;
    let legs = project.parts.iter().flat_map(Part::holes);
    if legs.filter(|at| is_on(at)).count() != 1 || project.board.pin_by(leg).is_some() {
        // What else is there would be behind the resistor too.
        return None;
    }
    let wires = project.wires.iter().flat_map(|wire| [&wire.from, &wire.to]);
    if wires.filter(|at| is_on(at)).count() == 0 {
        return None;
    }
    let resistor = resistor(SERIES)?;
    spans(resistor, leg).into_iter().find_map(|(near, far)| {
        if !is_free(project, far) {
            return None;
        }
        let mut made = project.clone();
        for n in 0..made.wires.len() {
            let Wire { from, to, .. } = made.wires[n];
            // One hole of the column is for the resistor.
            let place = |at: Terminal, made: &Project| {
                let free = free_hole(made, far, at, &[far]);
                if is_on(&at) { free } else { Some(at) }
            };
            made.wires[n].from = place(from, &made)?;
            made.wires[n].to = place(to, &made)?;
        }
        plugged(made, bodies, resistor, near, far)
    })
}

/// The same with the legs loose: the wires go to the resistor, and one more
/// from it to the leg.
fn in_line_on_the_desk(project: &Project, leg: Terminal) -> Option<(Project, usize)> {
    let mut made = project.clone();
    let [near, far] = made.loose(2)[..] else {
        return None;
    };
    let mut color = None;
    for wire in &mut made.wires {
        for end in [&mut wire.from, &mut wire.to] {
            if *end == leg {
                *end = far;
                color = Some(wire.color.clone());
            }
        }
    }
    let part = made.add_part(resistor(SERIES)?, vec![near, far]);
    let (from, to) = (near, leg);
    made.wires.push(Wire {
        from,
        to,
        color: color?,
    });
    Some((made, part))
}

/// Puts a resistor from what is on a pin to the supply. Answers which part it
/// is.
fn pulled(
    project: &Project,
    bodies: &[Body],
    pin: Terminal,
    supply: Terminal,
) -> Option<(Project, usize)> {
    let kind = resistor(PULL)?;
    let color = if supply == Terminal::Five { RED } else { BLACK };
    let joined = tied(project, pin);
    let fed = tied(project, supply);
    let holes = joined.iter().copied();
    let holes: Vec<Terminal> = holes
        .filter(|at| matches!(at, Terminal::Hole { .. }))
        .collect();
    let ways = || holes.iter().flat_map(|hole| spans(kind, *hole));
    // Where the supply is within reach there is nothing else to join.
    let mut straight = ways().filter(|(_, far)| fed.contains(&far.strip()));
    let straight =
        straight.find_map(|(near, far)| plugged(project.clone(), bodies, kind, near, far));
    if straight.is_some() {
        return straight;
    }
    let mut ways = ways().filter(|(_, far)| is_free(project, *far));
    let on_the_board = ways.find_map(|(near, far)| {
        let (mut made, part) = plugged(project.clone(), bodies, kind, near, far)?;
        let from = port(&made, &fed, supply, far)?;
        let to = free_hole(&made, far, far, &[])?;
        let color = color.to_owned();
        made.wires.push(Wire { from, to, color });
        Some((made, part))
    });
    on_the_board.or_else(|| {
        let is_loose = |at: &&Terminal| matches!(at, Terminal::Loose(_));
        let leg = joined.iter().find(is_loose)?;
        let mut made = project.clone();
        let [near, far] = made.loose(2)[..] else {
            return None;
        };
        let from = port(&made, &fed, supply, *leg)?;
        let part = made.add_part(kind, vec![near, far]);
        made.add_wire(*leg, near);
        let color = color.to_owned();
        made.wires.push(Wire {
            from,
            to: far,
            color,
        });
        Some((made, part))
    })
}

/// Plugs a part in two holes, if both are free and no other is in the way.
fn plugged(
    mut project: Project,
    bodies: &[Body],
    kind: Kind,
    near: Terminal,
    far: Terminal,
) -> Option<(Project, usize)> {
    let legs = vec![near, far];
    project.allows(&legs, None).ok()?;
    if Ghost::new(kind, &legs, true, &[]).is_inside(bodies) {
        return None;
    }
    let part = project.add_part(kind, legs);
    Some((project, part))
}

/// Where a part of two legs fits with one of them in the column of a hole:
/// that leg first, and the nearest to the hole first.
fn spans(kind: Kind, hole: Terminal) -> Vec<(Terminal, Terminal)> {
    let Terminal::Hole { row, column } = hole else {
        return Vec::new();
    };
    let first = row / 5 * 5;
    let mut rows: Vec<u8> = (first..first + 5).collect();
    rows.sort_by_key(|other| other.abs_diff(row));
    let mut found = Vec::new();
    for row in rows {
        let ends = |start| match protobench_view::fit(kind, row, start)?[..] {
            [a, b] => Some((a, b)),
            _ => None,
        };
        let Some((_, Terminal::Hole { column: last, .. })) = ends(1) else {
            continue;
        };
        let reach = last - 1;
        found.extend(ends(column));
        let before = column.checked_sub(reach).and_then(ends);
        found.extend(before.map(|(a, b)| (b, a)));
    }
    // Across the gap it takes the least room of all.
    if let Some([back, front]) = protobench_view::fit_across(kind, column).as_deref() {
        let is_behind = back.strip() == hole.strip();
        let (near, far) = if is_behind {
            (*back, *front)
        } else {
            (*front, *back)
        };
        found.push((near, far));
    }
    found
}

/// Whether nothing at all is on the column of a hole.
fn is_free(project: &Project, hole: Terminal) -> bool {
    let wires = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = project.parts.iter().flat_map(Part::holes);
    let strip = hole.strip();
    project.board.pin_by(hole).is_none() && !wires.chain(legs).any(|at| at.strip() == strip)
}

/// A free hole of the same column, or of the same rail, as `of`: the nearest
/// to being beside `like`, and none of `but`.
fn free_hole(
    project: &Project,
    of: Terminal,
    like: Terminal,
    but: &[Terminal],
) -> Option<Terminal> {
    let mut all: Vec<Terminal> = match of {
        Terminal::Hole { row, column } => {
            let first = row / 5 * 5;
            let rows = first..first + 5;
            rows.map(|row| Terminal::Hole { row, column }).collect()
        }
        Terminal::Rail { top, plus, .. } => {
            let columns = 1..=COLUMNS;
            let at = |column| Terminal::Rail { top, plus, column };
            columns.map(at).collect()
        }
        _ => return None,
    };
    let to = protobench_view::place(like);
    let far = |at: &Terminal| protobench_view::place(*at).distance(to);
    all.sort_by(|a, b| far(a).total_cmp(&far(b)));
    all.into_iter()
        .find(|at| !but.contains(at) && project.allows(&[*at], None).is_ok())
}

/// Where a wire can be plugged for the supply: the nearest free hole that has
/// it, or else a pin of the board, or a loose leg.
fn port(project: &Project, fed: &[Terminal], supply: Terminal, to: Terminal) -> Option<Terminal> {
    let place = protobench_view::place(to);
    let holes = fed.iter().filter_map(|at| free_hole(project, *at, to, &[]));
    let far = |at: &Terminal| protobench_view::place(*at).distance(place);
    let near = holes.min_by(|a, b| far(a).total_cmp(&far(b)));
    let pins: &[Terminal] = if supply == Terminal::Five {
        &[Terminal::Five]
    } else {
        &[
            Terminal::Ground,
            Terminal::GroundAlso(2),
            Terminal::GroundAlso(3),
        ]
    };
    let mut pins = pins.iter().copied();
    near.or_else(|| pins.find(|pin| project.allows(&[*pin], None).is_ok()))
        .or_else(|| {
            let mut fed = fed.iter().copied();
            fed.find(|at| matches!(at, Terminal::Loose(_)))
        })
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;
    use protobench_project::Record;

    use super::*;
    use crate::{Opened, sim::Sim};

    static LED: std::sync::LazyLock<Kind> =
        std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn bench(parts: &[(Kind, &[&str])], wires: &[[&str; 2]]) -> Project {
        let mut project = Project::empty("Test", "test.hex");
        for (kind, legs) in parts {
            project.add_part(*kind, legs.iter().map(|leg| at(leg)).collect());
        }
        for [from, to] in wires {
            project.add_wire(at(from), at(to));
        }
        project.check().unwrap();
        project
    }

    /// The fix of the only thing that matters in a project.
    fn fixed(project: &Project) -> Option<Fix> {
        let facts = Record::default().facts();
        let found = findings(project, Some(&facts));
        let serious = |finding: &&Finding| finding.severity != Severity::Note;
        let found: Vec<&Finding> = found.iter().filter(serious).collect();
        let [finding] = found[..] else {
            panic!("{found:?}");
        };
        let bodies = in_the_way(project, &Scene::new(project));
        fix(project, &bodies, &facts, finding)
    }

    /// Whether everything is right after, and the project can be written, read
    /// and drawn, with no part inside another.
    fn is_sound(fix: &Fix) {
        let project = &fix.project;
        assert_eq!(project.check(), Ok(()));
        assert_eq!(&Project::read(&project.write().unwrap()).unwrap(), project);
        let found = findings(project, None);
        assert!(
            found.iter().all(|f| f.severity == Severity::Note),
            "{found:?}"
        );
    }

    /// What goes through a part, with a program that does nothing.
    fn current(project: &Project, part: usize) -> f64 {
        let mut built = protobench_project::build(project, &[0xCFFF]).unwrap();
        let end = built.bench.now() + Span::from_ms(2);
        built.run_until(end).unwrap();
        built.current(part).abs()
    }

    #[test]
    fn an_led_with_no_resistor_gets_one_in_line() {
        let bare = bench(&[(*LED, &["c10", "c11"])], &[["5V", "a10"], ["GND", "a11"]]);
        assert!(current(&bare, 0) > 0.03);
        let fix = fixed(&bare).unwrap();
        assert_eq!((fix.cure, fix.part), (Cure::Resist, 1));
        is_sound(&fix);
        let through = current(&fix.project, 0);
        assert!((0.005..0.02).contains(&through), "{through}");
        // The *LED is where it was, and no wire came or went.
        assert_eq!(fix.project.parts[0], bare.parts[0]);
        assert_eq!(fix.project.wires.len(), bare.wires.len());
    }

    #[test]
    fn it_goes_on_the_side_where_nothing_else_is() {
        // What is beside the + of the *LED would be behind the resistor too.
        let bare = bench(
            &[
                (*LED, &["c10", "c11"]),
                (Kind::ours("resistor").with("ohms", 1e3), &["e10", "e14"]),
            ],
            &[["5V", "a10"], ["GND", "a11"], ["GND2", "a14"]],
        );
        let fix = fixed(&bare).unwrap();
        is_sound(&fix);
        let strip = at("a11").strip();
        let legs = &fix.project.parts[fix.part].legs;
        assert!(legs.iter().any(|leg| leg.strip() == strip), "{legs:?}");
    }

    #[test]
    fn with_no_room_for_it_there_is_only_the_advice() {
        let mut bare = bench(&[(*LED, &["c10", "c11"])], &[["5V", "a10"], ["GND", "a11"]]);
        // Something on every other column of the breadboard.
        for column in 1..=COLUMNS {
            for row in [4, 5] {
                let hole = Terminal::Hole { row, column };
                if is_free(&bare, hole) {
                    bare.wires.push(Wire {
                        from: hole,
                        to: at("GND3"),
                        color: BLACK.to_owned(),
                    });
                }
            }
        }
        let facts = Record::default().facts();
        let found = findings(&bare, Some(&facts));
        let is_bare = |f: &&Finding| matches!(f.trouble, Trouble::NoResistor { .. });
        let finding = found.iter().find(is_bare).unwrap();
        assert_eq!(fix(&bare, &[], &facts, finding), None);
    }

    #[test]
    fn what_is_the_wrong_way_around_is_turned() {
        let ohms = Kind::ours("resistor").with("ohms", 220.0);
        let wrong = bench(
            &[(*LED, &["c11", "c10"]), (ohms, &["d11", "d15"])],
            &[["5V", "a10"], ["GND", "a15"]],
        );
        assert!(current(&wrong, 0) < 1e-4);
        let fix = fixed(&wrong).unwrap();
        assert_eq!((fix.cure, fix.part), (Cure::Turn, 0));
        is_sound(&fix);
        assert_eq!(fix.project.parts[0].legs, [at("c10"), at("c11")]);
        assert!(current(&fix.project, 0) > 0.005);

        let electrolytic = Kind::ours("electrolytic").with("farads", 1e-5);
        let wrong = bench(
            &[(electrolytic, &["c11", "c10"])],
            &[["5V", "a10"], ["GND", "a11"]],
        );
        let fix = fixed(&wrong).unwrap();
        assert_eq!(fix.cure, Cure::Turn);
        is_sound(&fix);
    }

    #[test]
    fn an_led_that_would_burn_once_it_is_turned_gets_a_resistor_too() {
        let wrong = bench(&[(*LED, &["c11", "c10"])], &[["5V", "a10"], ["GND", "a11"]]);
        let fix = fixed(&wrong).unwrap();
        assert_eq!((fix.cure, fix.part), (Cure::TurnAndResist, 0));
        is_sound(&fix);
        let through = current(&fix.project, 0);
        assert!((0.005..0.02).contains(&through), "{through}");
    }

    #[test]
    fn a_resistor_too_small_for_an_led_is_as_none_when_it_is_turned() {
        for (small, cure) in [(1.0, Cure::TurnAndResist), (150.0, Cure::Turn)] {
            let ohms = Kind::ours("resistor").with("ohms", small);
            let wrong = bench(
                &[(*LED, &["c11", "c10"]), (ohms, &["d11", "d15"])],
                &[["5V", "a10"], ["GND", "a15"]],
            );
            let fix = fixed(&wrong).unwrap();
            assert_eq!((fix.cure, fix.part), (cure, 0), "{small}");
            is_sound(&fix);
            let through = current(&fix.project, 0);
            assert!((0.005..0.03).contains(&through), "{small}: {through}");
        }
    }

    #[test]
    fn a_locked_part_is_not_turned() {
        let mut wrong = bench(&[(*LED, &["c11", "c10"])], &[["5V", "a10"], ["GND", "a11"]]);
        wrong.parts[0].locked = true;
        assert_eq!(fixed(&wrong), None);
    }

    #[test]
    fn it_is_done_on_the_desk_with_no_breadboard_too() {
        let mut bare = bench(&[(*LED, &["~1", "~2"])], &[["5V", "~1"], ["GND", "~2"]]);
        bare.breadboard = false;
        let fix = fixed(&bare).unwrap();
        assert_eq!(fix.cure, Cure::Resist);
        is_sound(&fix);
        let mut wrong = bench(&[(*LED, &["~1", "~2"])], &[["GND", "~1"], ["5V", "~2"]]);
        wrong.breadboard = false;
        let fix = fixed(&wrong).unwrap();
        assert_eq!(fix.cure, Cure::TurnAndResist);
        is_sound(&fix);
        let through = current(&fix.project, 0);
        assert!((0.005..0.02).contains(&through), "{through}");
    }

    #[test]
    fn a_button_gets_what_holds_its_pin_while_it_is_open() {
        // Skips by bit 2 of port D, for ever: it reads D2.
        let program = vec![0x9b4a, 0xcffe, 0xcffd];
        for (power, cure) in [("GND", Cure::PullUp), ("5V", Cure::PullDown)] {
            let project = bench(
                &[(Kind::ours("button"), &["e10", "f12"])],
                &[["D2", "a10"], [power, "j12"]],
            );
            let program = program.clone();
            let mut sim = Sim::new(Opened { project, program }).unwrap();
            sim.run_for(Span::from_ms(5));
            let is_it = |f: &&Finding| matches!(f.trouble, Trouble::NoPull { .. });
            let finding = sim.findings().iter().find(is_it).unwrap();
            let project = &sim.opened.project;
            let bodies = in_the_way(project, &sim.scene);
            let fix = fix(project, &bodies, sim.facts(), finding).unwrap();
            assert_eq!(fix.cure, cure);
            assert_eq!(
                fix.project.parts[fix.part].kind,
                Kind::ours("resistor").with("ohms", PULL)
            );
            is_sound(&fix);
            // And the run, which is what tells of it, finds nothing after.
            let project = fix.project;
            let program = sim.opened.program.clone();
            let mut sim = Sim::new(Opened { project, program }).unwrap();
            sim.run_for(Span::from_ms(5));
            assert!(!sim.findings().iter().any(|f| is_it(&f)));
        }
    }

    #[test]
    fn a_pull_goes_beside_the_pins_of_a_nano_and_not_under_it() {
        let nano = protobench_project::Board::named("nano").unwrap();
        let mut project = Project::empty("Test", "test.hex").on(nano);
        // A button from pin 2, in `g11`, to 5 V.
        project.add_part(Kind::ours("button"), vec![at("e25"), at("f27")]);
        project.add_wire(at("h11"), at("a25"));
        project.add_wire(at("j27"), at("a12"));
        project.check().unwrap();
        let bodies = in_the_way(&project, &Scene::new(&project));
        // Nothing but the button and the board is there.
        assert_eq!(bodies.len(), 2);
        let made = pulled(&project, &bodies, at("D2"), Terminal::Ground);
        let (made, part) = made.unwrap();
        made.check().unwrap();
        let netlist = protobench_project::Netlist::new(&made);
        let pins = |leg: usize| {
            let net = netlist.of_leg(part, leg).unwrap();
            netlist.nets()[net].pins.clone()
        };
        assert!(pins(0).contains(&at("D2")), "{:?}", pins(0));
        assert!(pins(1).contains(&Terminal::Ground), "{:?}", pins(1));

        // A leg in the column of a pin has nothing that can go between them.
        let mut lit = Project::empty("Test", "test.hex").on(nano);
        lit.add_part(*LED, vec![at("h8"), at("h9")]);
        assert_eq!(in_line(&lit, &[], at("h8")), None);
    }
}
