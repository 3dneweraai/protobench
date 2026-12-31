//! What a hand gets wrong with a breadboard, one thing at a time.

use protobench_project::{COLUMNS, Kind, Netlist, Part, Project, Terminal};

/// One thing that is not on the table as it is in the project. Parts and wires
/// are told by their index there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Fault {
    /// A part is the wrong way round.
    Backwards {
        /// Which.
        part: usize,
    },
    /// A leg is in another place.
    Leg {
        /// The part it is of.
        part: usize,
        /// Which of its legs.
        leg: usize,
        /// Where it is.
        to: Terminal,
    },
    /// A wire is not there, or does not touch.
    NoWire {
        /// Which.
        wire: usize,
    },
    /// An end of a wire is in another place.
    End {
        /// Which wire.
        wire: usize,
        /// Whether it is the end it is told to go to, and not the one it comes
        /// from.
        is_to: bool,
        /// Where it is.
        to: Terminal,
    },
    /// A part is not there, does not touch, or is burnt.
    Missing {
        /// Which.
        part: usize,
    },
    /// Two rows, or two pins, are joined that should not be.
    Bridge {
        /// One of them.
        one: Terminal,
        /// The other.
        other: Terminal,
    },
}

impl Fault {
    /// The part it is about, if it is about one.
    pub fn part(&self) -> Option<usize> {
        match *self {
            Self::Backwards { part } | Self::Leg { part, .. } | Self::Missing { part } => {
                Some(part)
            }
            _ => None,
        }
    }

    /// The wire it is about, if it is about one.
    pub fn wire(&self) -> Option<usize> {
        match *self {
            Self::NoWire { wire } | Self::End { wire, .. } => Some(wire),
            _ => None,
        }
    }

    /// How soon a person is told to look at it, of those that would look the
    /// same: what happens most often, and is quickest to see, first.
    pub(crate) fn rank(&self) -> u8 {
        match self {
            Self::Backwards { .. } => 0,
            Self::Leg { .. } => 1,
            Self::NoWire { .. } => 2,
            Self::End { .. } => 3,
            Self::Missing { .. } => 4,
            Self::Bridge { .. } => 5,
        }
    }

    /// The points of the project it changes something at.
    pub(crate) fn at(&self, project: &Project) -> Vec<Terminal> {
        let legs = |part: usize| project.parts.get(part).map(|part| part.legs.clone());
        let wire = |wire: usize| project.wires.get(wire);
        match *self {
            Self::Backwards { part } | Self::Missing { part } => legs(part).unwrap_or_default(),
            Self::Leg { part, leg, to } => {
                let from = legs(part).and_then(|legs| legs.get(leg).copied());
                from.into_iter().chain([to]).collect()
            }
            Self::NoWire { wire: n } => wire(n).map_or_else(Vec::new, |w| vec![w.from, w.to]),
            Self::End { wire: n, to, .. } => {
                wire(n).map_or_else(Vec::new, |w| vec![w.from, w.to, to])
            }
            Self::Bridge { one, other } => vec![one, other],
        }
    }

    fn put(self, project: &mut Project) {
        match self {
            Self::Backwards { part } => {
                if let Some(part) = project.parts.get_mut(part) {
                    part.legs.reverse();
                }
            }
            Self::Leg { part, leg, to } => {
                let part = project.parts.get_mut(part);
                if let Some(at) = part.and_then(|part| part.legs.get_mut(leg)) {
                    *at = to;
                }
            }
            Self::End { wire, is_to, to } => {
                if let Some(wire) = project.wires.get_mut(wire) {
                    *(if is_to { &mut wire.to } else { &mut wire.from }) = to;
                }
            }
            Self::Missing { part } => {
                let count = project.parts.get(part).map_or(0, |part| part.legs.len());
                let nowhere = project.loose(count);
                if let Some(part) = project.parts.get_mut(part) {
                    part.legs = nowhere;
                }
            }
            Self::Bridge { one, other } => {
                project.add_wire(one, other);
            }
            // Taken away last, so that the others keep their place.
            Self::NoWire { .. } => {}
        }
    }
}

/// The project as it would be with all of `faults`. `None` when it could not
/// be on a table: a leg in the row of another of the same part.
pub(crate) fn with(project: &Project, faults: &[Fault]) -> Option<Project> {
    let mut all = project.clone();
    for fault in faults {
        fault.put(&mut all);
    }
    let mut gone: Vec<usize> = faults
        .iter()
        .filter_map(|fault| match fault {
            Fault::NoWire { wire } => Some(*wire),
            _ => None,
        })
        .collect();
    gone.sort_unstable();
    gone.dedup();
    for wire in gone.into_iter().rev().filter(|n| *n < project.wires.len()) {
        all.wires.remove(wire);
    }
    all.check().is_ok().then_some(all)
}

/// Whether it has two legs that are not the same, and goes in either way.
fn has_sides(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Led { .. } | Kind::Diode | Kind::Transistor | Kind::RgbLed
    )
}

/// The places beside one, where what should be in it goes by mistake.
fn beside(at: Terminal) -> Vec<Terminal> {
    let next = |n: u8, from: u8, to: u8| {
        let both = [n.checked_sub(1), n.checked_add(1)];
        both.into_iter()
            .flatten()
            .filter(move |n| (from..=to).contains(n))
    };
    match at {
        Terminal::Digital(n) => next(n, 2, 13).map(Terminal::Digital).collect(),
        Terminal::Analog(n) => next(n, 0, 5).map(Terminal::Analog).collect(),
        Terminal::Ground | Terminal::GroundAlso(_) => vec![Terminal::Five],
        Terminal::Five => vec![Terminal::Ground],
        Terminal::Three => vec![Terminal::Five],
        Terminal::Hole { row, column } => next(column, 1, COLUMNS)
            .map(|column| Terminal::Hole { row, column })
            .collect(),
        Terminal::Rail { top, plus, column } => vec![Terminal::Rail {
            top,
            plus: !plus,
            column,
        }],
        Terminal::Loose(_) => Vec::new(),
    }
}

/// Every single thing that may be wrong with a project on a table.
pub(crate) fn all(project: &Project) -> Vec<Fault> {
    let mut all = Vec::new();
    for (part, on_table) in project.parts.iter().enumerate() {
        if has_sides(on_table.kind) {
            all.push(Fault::Backwards { part });
        }
        for (leg, at) in on_table.legs.iter().enumerate() {
            all.extend(
                beside(*at)
                    .into_iter()
                    .map(|to| Fault::Leg { part, leg, to }),
            );
        }
        // On the desk it is joined by its wires, which are told of.
        if !on_table.is_loose() {
            all.push(Fault::Missing { part });
        }
    }
    for (wire, on_table) in project.wires.iter().enumerate() {
        all.push(Fault::NoWire { wire });
        for (is_to, at) in [(false, on_table.from), (true, on_table.to)] {
            all.extend(
                beside(at)
                    .into_iter()
                    .map(|to| Fault::End { wire, is_to, to }),
            );
        }
    }
    all.extend(bridges(project));
    all
}

/// The rows and the pins in use that are side by side, and not joined.
fn bridges(project: &Project) -> Vec<Fault> {
    let netlist = Netlist::new(project);
    let ends = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = project.parts.iter().flat_map(Part::holes);
    let mut used: Vec<Terminal> = ends.chain(legs).map(Terminal::strip).collect();
    used.sort_unstable();
    used.dedup();
    let next = |at: &Terminal| match *at {
        Terminal::Digital(n) => Some(Terminal::Digital(n + 1)),
        Terminal::Analog(n) => Some(Terminal::Analog(n + 1)),
        Terminal::Hole { row, column } => Some(Terminal::Hole {
            row,
            column: column + 1,
        }),
        _ => None,
    };
    let sides = used.iter().filter_map(|one| Some((*one, next(one)?)));
    let sides = sides.filter(|(_, other)| used.contains(other));
    sides
        .filter(|(one, other)| netlist.of_terminal(*one) != netlist.of_terminal(*other))
        .map(|(one, other)| Fault::Bridge { one, other })
        .collect()
}
