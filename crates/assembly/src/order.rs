//! In what order things go on the table.

use protobench_project::{Kind, NetKind, Netlist, Project, Terminal};

use crate::{Stage, Step, What};

/// The steps of a project that is as it is built.
pub(crate) fn steps(project: &Project) -> Vec<Step> {
    // What stands on the other goes after it.
    let boards = if project.board.is_on_breadboard() {
        vec![What::Breadboard, What::Board]
    } else if project.uses_breadboard() {
        vec![What::Board, What::Breadboard]
    } else {
        vec![What::Board]
    };
    let mut steps: Vec<Step> = boards
        .into_iter()
        .map(|what| Step {
            stage: Stage::Boards,
            what,
        })
        .collect();

    let mut parts: Vec<usize> = (0..project.parts.len()).collect();
    parts.sort_by_key(|n| {
        let part = &project.parts[*n];
        (
            rank(part.kind),
            part.legs.iter().map(|leg| place(*leg)).min(),
            *n,
        )
    });
    steps.extend(parts.into_iter().map(|n| Step {
        stage: Stage::Parts,
        what: What::Part(n),
    }));

    let netlist = Netlist::new(project);
    let stage = |n: usize| {
        let net = netlist.of_terminal(project.wires[n].from);
        match net
            .and_then(|net| netlist.nets().get(net))
            .map(|net| net.kind)
        {
            Some(NetKind::Ground) => Stage::Ground,
            Some(NetKind::Supply) => Stage::Supply,
            _ => Stage::Signals,
        }
    };
    let mut wires: Vec<(Stage, usize)> = (0..project.wires.len()).map(|n| (stage(n), n)).collect();
    wires.sort_by_key(|(stage, n)| {
        let wire = &project.wires[*n];
        let ends = [wire.from, wire.to];
        // What reaches the board comes last of its stage: until the wire of
        // the 5V pin is in, nothing on the breadboard can have power.
        let board = project.board;
        let reaches = |end: &Terminal| end.is_on_board() || board.pin_by(*end).is_some();
        let reaches = ends.iter().any(reaches);
        // The wires of one display are done together.
        let of_part = project.parts.iter().position(|part| {
            part.legs
                .iter()
                .any(|leg| is_loose(*leg) && ends.contains(leg))
        });
        (
            *stage,
            reaches,
            of_part,
            ends.map(place).into_iter().min(),
            *n,
        )
    });
    steps.extend(wires.into_iter().map(|(stage, n)| Step {
        stage,
        what: What::Wire(n),
    }));
    steps.push(Step {
        stage: Stage::Power,
        what: What::Cable,
    });
    steps
}

fn is_loose(leg: Terminal) -> bool {
    matches!(leg, Terminal::Loose(_))
}

/// Where something is, from left to right and then from the front: neighbors
/// go in one after the other.
fn place(at: Terminal) -> (u8, u8) {
    match at {
        Terminal::Hole { row, column } => (column, row),
        Terminal::Rail { column, .. } => (column, 10),
        // The pins, in the order they are numbered.
        Terminal::Digital(n) => (100 + n, 0),
        Terminal::Analog(n) => (180 + n, 0),
        Terminal::Ground | Terminal::GroundAlso(_) => (200, 0),
        Terminal::Five | Terminal::FiveAlso(_) => (201, 0),
        Terminal::Three => (202, 0),
        Terminal::Loose(n) => (203, u8::try_from(n).unwrap_or(u8::MAX)),
    }
}

/// When a part goes in. First what only fits across the gap, which the others
/// are placed around; then from the lowest to the tallest, for a hand to reach
/// the holes; and last what stands beside the breadboard.
fn rank(kind: Kind) -> u8 {
    kind.package().stands.placed
}
