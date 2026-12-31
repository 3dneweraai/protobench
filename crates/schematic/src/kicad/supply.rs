//! A supply of their own for motors and all that takes much, which the
//! regulator of an Uno does not hold for long: a terminal for it, and a jumper
//! that while it is on feeds them from the board, as on the bench.

use protobench_project::{Kind, NetKind, Netlist, Project, Terminal};

/// What stands where the jumper and the terminal go in a project, each with
/// two legs: only how many they are counts, as both have a symbol of their
/// own.
const JUMPER: Kind = Kind::Motor;
const TERMINAL: Kind = Kind::Motor;

/// Whether a part takes from its supply what is better not taken from the
/// board, and by which of its legs.
///
/// It is a fact of a part, and goes to its package with the others: see
/// `docs/part-packages.md`.
fn feeds(kind: Kind) -> &'static [usize] {
    match kind {
        Kind::Motor | Kind::Relay => &[0, 1],
        Kind::Servo => &[1],
        Kind::Ws2812 => &[0],
        _ => &[],
    }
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
        let is_with = |leg: usize| match part.kind {
            Kind::Diode => net(n, 1 - leg).is_some_and(|net| behind.contains(&net)),
            Kind::Electrolytic { .. } => is_of(n, 1 - leg, NetKind::Ground),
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
