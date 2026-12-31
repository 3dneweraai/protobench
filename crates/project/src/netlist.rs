//! The nets of a project: which legs and pins are joined, and what each of
//! those joints is called.
//!
//! What joins what is what [`Paths`] found, the same that tells a person which
//! wires a current goes along. A schematic, a list of connections and a tool
//! that draws boards all start from here.

use std::collections::{BTreeMap, HashMap};

use crate::{Paths, Project, Terminal};

/// What a net is there for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NetKind {
    /// Joined to `GND`. One that is also joined to `5V`, a short, is this too.
    Ground,
    /// Joined to `5V`, or to `3V3`.
    Supply,
    /// Joins two things or more, and neither is the supply.
    Signal,
    /// Holds a single leg or pin: it is joined to nothing.
    Open,
}

/// All that is joined into one point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    /// What it is called: `GND`, `5V`, the first pin of the board on it, such
    /// as `D8`, or `N1` and on. One with a single leg is called by that leg,
    /// such as `U1.NC`.
    pub name: String,
    /// What it is there for.
    pub kind: NetKind,
    /// The pins of the board on it. The board has `GND` more than once, and it
    /// is here only once.
    pub pins: Vec<Terminal>,
    /// The legs on it, each the index of its part and of the leg in
    /// [`Kind::legs`](crate::Kind::legs).
    pub legs: Vec<(usize, usize)>,
}

/// Every net of a project.
///
/// Those with a pin of the board come first, in the order of the pins, and
/// then the others, in the order the parts are in: a part put down last does
/// not change the name of any net that was there.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Netlist {
    nets: Vec<Net>,
    /// The net of each leg of each part.
    of_leg: Vec<Vec<usize>>,
    of_terminal: HashMap<Terminal, usize>,
}

impl Netlist {
    /// The nets of a project.
    pub fn new(project: &Project) -> Self {
        Self::of(project, &Paths::new(project))
    }

    /// The same, from what joins what in it, for whoever found that already.
    pub fn of(project: &Project, paths: &Paths) -> Self {
        // The pins of the board on each net of `paths` that has any.
        let mut pins: BTreeMap<usize, Vec<Terminal>> = BTreeMap::new();
        for (terminal, net) in paths.nets() {
            if terminal.is_on_board() {
                pins.entry(*net).or_default().push(terminal.strip());
            }
        }
        for all in pins.values_mut() {
            all.sort_unstable();
            all.dedup();
        }
        let mut order: Vec<(Vec<Terminal>, usize)> =
            pins.into_iter().map(|(net, pins)| (pins, net)).collect();
        order.sort_unstable();
        let legs = project.parts.iter().flat_map(|part| &part.legs);
        for net in legs.filter_map(|leg| paths.nets().get(leg)) {
            if !order.iter().any(|(_, other)| other == net) {
                order.push((Vec::new(), *net));
            }
        }

        let index: HashMap<usize, usize> = (0..).zip(&order).map(|(n, o)| (o.1, n)).collect();
        let of = |terminal: &Terminal| index.get(paths.nets().get(terminal)?).copied();
        let net = |(pins, _)| Net {
            name: String::new(),
            kind: NetKind::Signal,
            pins,
            legs: Vec::new(),
        };
        let mut nets: Vec<Net> = order.into_iter().map(net).collect();
        let mut of_leg: Vec<Vec<usize>> = Vec::new();
        for (part, on_table) in project.parts.iter().enumerate() {
            // Every leg is in use, so every one has a net.
            let all: Vec<usize> = on_table.legs.iter().filter_map(of).collect();
            for (leg, net) in all.iter().enumerate() {
                nets[*net].legs.push((part, leg));
            }
            of_leg.push(all);
        }
        let of_terminal = paths.nets().keys();
        let of_terminal = of_terminal.filter_map(|t| Some((t.strip(), of(t)?)));
        let of_terminal = of_terminal.collect();
        name(&mut nets, project);
        Self {
            nets,
            of_leg,
            of_terminal,
        }
    }

    /// Every net.
    pub fn nets(&self) -> &[Net] {
        &self.nets
    }

    /// The net a leg is on, by the index of its part and its own.
    pub fn of_leg(&self, part: usize, leg: usize) -> Option<usize> {
        self.of_leg.get(part)?.get(leg).copied()
    }

    /// The net a terminal is on, or any other joined to it inside the
    /// breadboard. `None` where nothing is plugged in, or only a wire that
    /// goes nowhere.
    pub fn of_terminal(&self, terminal: Terminal) -> Option<usize> {
        self.of_terminal.get(&terminal.strip()).copied()
    }
}

/// Says what each net is, and calls it something.
fn name(nets: &mut [Net], project: &Project) {
    let mut count = 0;
    for net in nets {
        let is_alone = net.pins.len() + net.legs.len() == 1;
        (net.kind, net.name) = if net.pins.contains(&Terminal::Ground) {
            (NetKind::Ground, "GND".to_owned())
        } else if net.pins.contains(&Terminal::Five) {
            (NetKind::Supply, "5V".to_owned())
        } else if net.pins.contains(&Terminal::Three) {
            (NetKind::Supply, "3V3".to_owned())
        } else if let Some(pin) = net.pins.first() {
            let kind = if is_alone {
                NetKind::Open
            } else {
                NetKind::Signal
            };
            (kind, pin.to_string())
        } else if let ([(part, leg)], true) = (&net.legs[..], is_alone) {
            let part = &project.parts[*part];
            let leg = match part.kind.legs().get(*leg) {
                Some(&name) if !name.is_empty() => name.to_owned(),
                _ => (leg + 1).to_string(),
            };
            (NetKind::Open, format!("{}.{leg}", part.id))
        } else {
            count += 1;
            (NetKind::Signal, format!("N{count}"))
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, LedColor};

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    /// Each net as `name: legs`.
    fn told(project: &Project) -> Vec<String> {
        let netlist = Netlist::new(project);
        let leg = |(part, leg): &(usize, usize)| format!("{}.{leg}", project.parts[*part].id);
        let net = |net: &Net| {
            let legs: Vec<String> = net.legs.iter().map(leg).collect();
            format!("{}: {}", net.name, legs.join(" "))
        };
        netlist.nets().iter().map(net).collect()
    }

    #[test]
    fn nets_go_by_the_pin_they_are_on_or_by_a_number() {
        let text = include_str!("../../../examples/blink/blink.json");
        let project = Project::read(text).unwrap();
        assert_eq!(
            told(&project),
            ["D2: S1.0", "D8: R1.0", "GND: D1.1 S1.1", "N1: R1.1 D1.0"]
        );
        let netlist = Netlist::new(&project);
        // By any hole of the strip, and by any ground of the board.
        assert_eq!(netlist.of_terminal(at("GND3")), Some(2));
        assert_eq!(netlist.of_leg(1, 1), Some(2));
        assert_eq!(netlist.of_leg(1, 2), None);
        assert_eq!(netlist.of_leg(9, 0), None);
        assert_eq!(netlist.of_terminal(at("A3")), None);
        assert_eq!(netlist.nets()[2].kind, NetKind::Ground);
        assert_eq!(netlist.nets()[3].kind, NetKind::Signal);
    }

    #[test]
    fn what_is_joined_to_nothing_is_open_and_a_short_is_ground() {
        let mut project = Project::empty("odd", "odd.hex");
        let legs = project.loose(2);
        let color = LedColor::Red;
        project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            legs.clone(),
        );
        // A wire to nowhere, two pins joined, and the supply shorted.
        project.add_wire(at("D4"), at("a9"));
        project.add_wire(at("D6"), at("D5"));
        project.add_wire(at("5V"), at("GND2"));
        project.add_wire(legs[1], at("GND"));
        let netlist = Netlist::new(&project);
        let told: Vec<_> = netlist
            .nets()
            .iter()
            .map(|net| (net.name.as_str(), net.kind, net.pins.len()))
            .collect();
        assert_eq!(
            told,
            [
                ("D4", NetKind::Open, 1),
                ("D5", NetKind::Signal, 2),
                ("GND", NetKind::Ground, 2),
                ("D1.+", NetKind::Open, 0),
            ]
        );
    }

    #[test]
    fn a_part_put_down_last_renames_no_net() {
        for text in [
            include_str!("../../../examples/crossing/crossing.json"),
            include_str!("../../../examples/nightlight/nightlight.json"),
            include_str!("../../../examples/chaser/chaser.json"),
        ] {
            let mut project = Project::read(text).unwrap();
            let before = told(&project);
            let legs = project.loose(2);
            project.add_part(Kind::ours("button"), legs);
            let after = told(&project);
            assert_eq!(after[..before.len()], before);
        }
    }
}
