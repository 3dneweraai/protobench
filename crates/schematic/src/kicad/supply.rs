//! A supply of their own for motors and all that takes much, which the
//! regulator of an Uno does not hold for long: a terminal for it, and a jumper
//! that while it is on feeds them from the board, as on the bench.

use protobench_library::How;
use protobench_project::{Kind, NetKind, Netlist, Project, Terminal};

/// What stands where the jumper and the terminal go in a project, each with
/// two legs: only how many they are counts, as both have a symbol of their
/// own.
const JUMPER: Kind = Kind::Motor;
const TERMINAL: Kind = Kind::Motor;

/// The legs by which a part takes from its supply what is better not taken
/// from the board: those that are too much for a pin of it, and what feeds a
/// module that takes much for itself.
fn feeds(kind: Kind) -> Vec<usize> {
    let package = kind.package();
    let settings = kind.settings();
    let mut legs = package.heavy.clone();
    for (branch, (from, _)) in package.branches.iter().zip(&package.ends) {
        let is_much = branch.how == How::Supply && branch.strong.holds(&settings);
        if is_much && !legs.contains(from) {
            legs.push(*from);
        }
    }
    legs
}

/// What is between the two legs of a part that has no more than two.
fn between(kind: Kind) -> Option<How> {
    let package = kind.package();
    let first = package.branches.first()?;
    (package.legs.len() == 2).then_some(first.how)
}

/// The project with that jumper and that terminal as the last two of its
/// parts, in this order. `None` for one with nothing that needs them.
pub(super) fn apart(project: &Project) -> Option<Project> {
    let netlist = Netlist::new(project);
    let net = |part: usize, leg: usize| netlist.of_leg(part, leg);
    let kind = |net: usize| netlist.nets().get(net).map(|net| net.kind);
    let is_of = |part: usize, leg: usize, own: NetKind| net(part, leg).and_then(kind) == Some(own);
    let is_fed = |part: usize, leg: usize| is_of(part, leg, NetKind::Supply);

    let mut legs: Vec<(usize, usize)> = Vec::new();
    // The nets at the other side of what they feed.
    let mut behind: Vec<usize> = Vec::new();
    for (n, part) in project.parts.iter().enumerate() {
        let own = feeds(part.kind);
        legs.extend(
            own.iter()
                .map(|leg| (n, *leg))
                .filter(|(n, leg)| is_fed(*n, *leg)),
        );
        if own.iter().any(|leg| is_fed(n, *leg)) {
            behind.extend(own.iter().filter_map(|leg| net(n, *leg)));
        }
    }
    if legs.is_empty() {
        return None;
    }
    behind.retain(|net| kind(*net) == Some(NetKind::Signal));
    for (n, part) in project.parts.iter().enumerate() {
        // The diode across a coil goes with it, and so does what holds its
        // supply up.
        let is_with = |leg: usize| match between(part.kind) {
            Some(How::Diode) => net(n, 1 - leg).is_some_and(|net| behind.contains(&net)),
            Some(How::Holds) => is_of(n, 1 - leg, NetKind::Ground),
            _ => false,
        };
        legs.extend(
            (0..2)
                .filter(|leg| is_with(*leg) && is_fed(n, *leg))
                .map(|leg| (n, leg)),
        );
    }

    let mut project = project.clone();
    let mut put = |kind: Kind, letters: &str| {
        let loose = project.loose(2);
        let part = project.add_part(kind, loose.clone());
        let names = (1..).map(|n| format!("{letters}{n}"));
        let mut names = names.filter(|name| project.parts.iter().all(|part| part.id != *name));
        let name = names.next();
        if let (Some(part), Some(name)) = (project.parts.get_mut(part), name) {
            part.id = name;
        }
        loose
    };
    let jumper = put(JUMPER, "JP");
    let terminal = put(TERMINAL, "J");
    let ([five, fed], [own, ground]) = (jumper.as_slice(), terminal.as_slice()) else {
        return None;
    };
    project.add_wire(Terminal::Five, *five);
    project.add_wire(*fed, *own);
    project.add_wire(*ground, Terminal::Ground);
    for (part, leg) in legs {
        // The leg comes out of where it was, and all else that was there stays.
        let loose = project.loose(1).first().copied()?;
        *project.parts.get_mut(part)?.legs.get_mut(leg)? = loose;
        project.add_wire(loose, *fed);
    }
    Some(project)
}
