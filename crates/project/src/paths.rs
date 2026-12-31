//! What joins what on the desk, and how current goes around.
//!
//! The bench only knows nets: everything joined is one point. A person sees
//! wires, holes joined under the plastic and parts, and wants to follow the
//! current along them. This keeps that picture.

use std::collections::{HashMap, VecDeque};

use crate::{Part, Project, Terminal, build::strip};

/// Something current goes along, between two terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Along {
    /// A wire of the project, by index.
    Wire(usize),
    /// The metal under the breadboard, from one used hole to the next, or that
    /// of a button, from a leg to the one across the gap from it.
    Strip,
    /// A way through a part of the project, by index.
    Part(usize),
}

/// One stretch between two terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    /// Where it starts.
    pub from: Terminal,
    /// Where it ends.
    pub to: Terminal,
    /// What it is.
    pub along: Along,
    /// Which way through a part it is, in the order of [`Kind::branches`](crate::Kind::branches).
    pub branch: usize,
}

/// The way through a circuit in words: out of a pin, through parts, into
/// another pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The pin of the board it starts at.
    pub from: Terminal,
    /// The parts it goes through, by index.
    pub parts: Vec<usize>,
    /// The pin of the board it ends at.
    pub to: Terminal,
}

/// Every stretch of a project, and what current in each part means for them.
#[derive(Debug, Clone)]
pub struct Paths {
    links: Vec<Link>,
    /// The net of each terminal, counting from 0.
    net: HashMap<Terminal, usize>,
    /// The legs of each part.
    legs: Vec<Vec<Terminal>>,
    /// For each link, how much of the current of each way through a part goes
    /// along it.
    share: Vec<Vec<f64>>,
}

fn on_board(terminal: Terminal) -> bool {
    terminal.is_on_board()
}

fn is_power(terminal: Terminal) -> bool {
    matches!(
        strip(terminal),
        Terminal::Ground | Terminal::Five | Terminal::Three
    )
}

impl Paths {
    /// Finds every stretch of a project.
    pub fn new(project: &Project) -> Self {
        let mut used: Vec<Terminal> = Vec::new();
        used.extend(project.wires.iter().flat_map(|w| [w.from, w.to]));
        used.extend(project.parts.iter().flat_map(Part::holes));
        let seats: Vec<(Terminal, Terminal)> = project.seats_in_use().collect();
        used.extend(seats.iter().flat_map(|(pin, hole)| [*pin, *hole]));
        used.sort_unstable();
        used.dedup();

        let mut links: Vec<Link> = Vec::new();
        for (n, wire) in project.wires.iter().enumerate() {
            links.push(Link {
                from: wire.from,
                to: wire.to,
                along: Along::Wire(n),
                branch: 0,
            });
        }
        // Sorted, so the holes of a strip are in the order they are in.
        let mut last: HashMap<Terminal, Terminal> = HashMap::new();
        for &terminal in &used {
            if let Some(before) = last.insert(strip(terminal), terminal) {
                // Pins the board joins inside are linked too, unseen.
                links.push(Link {
                    from: before,
                    to: terminal,
                    along: Along::Strip,
                    branch: 0,
                });
            }
        }
        // From the pin, so that it is told as what the board joins inside.
        let joints = project.parts.iter().flat_map(Part::joints);
        for (from, to) in joints.chain(seats) {
            links.push(Link {
                from,
                to,
                along: Along::Strip,
                branch: 0,
            });
        }
        let joints = links.len();
        for (n, part) in project.parts.iter().enumerate() {
            for (branch, &(from, to)) in part.kind.branches().iter().enumerate() {
                links.push(Link {
                    from: part.legs[from],
                    to: part.legs[to],
                    along: Along::Part(n),
                    branch,
                });
            }
        }

        let mut net = HashMap::new();
        let mut nets = 0;
        for &terminal in &used {
            if net.contains_key(&terminal) {
                continue;
            }
            let mut queue = vec![terminal];
            while let Some(at) = queue.pop() {
                if net.insert(at, nets).is_some() {
                    continue;
                }
                queue.extend(links[..joints].iter().filter_map(|l| l.other(at)));
            }
            nets += 1;
        }

        let index: HashMap<Terminal, usize> = (0..).zip(&used).map(|(n, t)| (*t, n)).collect();
        // What a net takes in leaves by the board. One with nothing of the
        // board on it takes in nothing, and any point does to measure from.
        let mut fixed = vec![false; used.len()];
        for n in 0..nets {
            let of_net = || used.iter().filter(|t| net[*t] == n);
            let mut anchors: Vec<_> = of_net().filter(|t| on_board(**t)).collect();
            if anchors.is_empty() {
                anchors.extend(of_net().next());
            }
            for anchor in anchors {
                fixed[index[anchor]] = true;
            }
        }
        let share: Vec<Vec<f64>> = (joints..links.len())
            .map(|branch| {
                let Link { from, to, .. } = links[branch];
                let mut into = vec![0.0; used.len()];
                into[index[&from]] -= 1.0;
                into[index[&to]] += 1.0;
                let level = levels(&links[..joints], &index, &fixed, &into);
                let of = |(n, link): (usize, &Link)| match link.along {
                    Along::Part(_) => f64::from(u8::from(n == branch)),
                    _ => level[index[&link.from]] - level[index[&link.to]],
                };
                links.iter().enumerate().map(of).collect()
            })
            .collect();
        let share = (0..links.len())
            .map(|link| share.iter().map(|part| part[link]).collect())
            .collect();
        let legs = project.parts.iter().map(|p| p.legs.clone()).collect();
        Self {
            links,
            net,
            legs,
            share,
        }
    }

    /// Every stretch.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The current along each stretch, from its start to its end, given the
    /// current of every way through every part, in order. Where it could split between two ways, it
    /// does so as if they were alike.
    pub fn flow(&self, branches: &[f64]) -> Vec<f64> {
        let sum = |share: &Vec<f64>| share.iter().zip(branches).map(|(s, i)| s * i).sum();
        self.share.iter().map(sum).collect()
    }

    /// The pin of the board a terminal is joined to by wires alone.
    pub fn pin(&self, terminal: Terminal) -> Option<Terminal> {
        let net = self.net_of(terminal)?;
        let mut pins = self.net.iter().filter(|(t, n)| **n == net && on_board(**t));
        // Power first: a pin tied to ground is at ground.
        let first = pins.by_ref().map(|(t, _)| strip(*t));
        first.min_by_key(|t| (!is_power(*t), *t))
    }

    /// The net of every terminal in use, counting from 0.
    pub(crate) fn nets(&self) -> &HashMap<Terminal, usize> {
        &self.net
    }

    /// The parts with a leg joined to a terminal, in the project's order.
    pub fn parts_at(&self, terminal: Terminal) -> Vec<usize> {
        let Some(net) = self.net_of(terminal) else {
            return Vec::new();
        };
        self.parts_on(net)
    }

    /// The parts with a leg on a net.
    fn parts_on(&self, net: usize) -> Vec<usize> {
        let on = |legs: &&Vec<Terminal>| legs.iter().any(|leg| self.net[leg] == net);
        let parts = self.legs.iter().enumerate();
        parts.filter(|(_, legs)| on(legs)).map(|(n, _)| n).collect()
    }

    /// The net of a terminal, or of the strip it is on.
    fn net_of(&self, terminal: Terminal) -> Option<usize> {
        let same = |t: &&Terminal| strip(**t) == strip(terminal);
        self.net.keys().find(same).map(|t| self.net[t])
    }

    fn has_power(&self, net: usize) -> bool {
        self.net.iter().any(|(t, n)| *n == net && is_power(*t))
    }

    /// The whole circuit something belongs to: which stretches current goes
    /// along on its way through it, from pin to pin.
    ///
    /// Power and ground are shared by everything, so of those only the way
    /// this circuit takes is included.
    pub fn circuit(&self, at: Along, terminal: Option<Terminal>) -> Vec<bool> {
        let mut marked = vec![false; self.links.len()];
        let mut nets: Vec<usize> = Vec::new();
        let mut parts: Vec<usize> = Vec::new();
        match at {
            // One that is not there is on no circuit.
            Along::Part(n) => parts.extend((n < self.legs.len()).then_some(n)),
            _ => nets.extend(terminal.and_then(|t| self.net_of(t))),
        }
        let mut seen: Vec<usize> = nets.clone();
        let mut done = vec![false; self.legs.len()];
        loop {
            if let Some(net) = nets.pop() {
                for (link, marked) in self.links.iter().zip(&mut marked) {
                    let joint = !matches!(link.along, Along::Part(_));
                    *marked |= joint && self.net[&link.from] == net;
                }
                if !self.has_power(net) {
                    parts.extend(self.parts_on(net));
                }
            } else if let Some(part) = parts.pop() {
                if std::mem::replace(&mut done[part], true) {
                    continue;
                }
                for (link, marked) in self.links.iter().zip(&mut marked) {
                    *marked |= link.along == Along::Part(part);
                }
                for &leg in &self.legs[part] {
                    let net = self.net[&leg];
                    if self.has_power(net) {
                        self.to_board(leg, &mut marked);
                    } else if !seen.contains(&net) {
                        seen.push(net);
                        nets.push(net);
                    }
                }
            } else {
                return marked;
            }
        }
    }

    /// Marks the shortest way from a terminal to a power pin.
    fn to_board(&self, from: Terminal, marked: &mut [bool]) {
        let mut came: HashMap<Terminal, usize> = HashMap::new();
        let mut queue = VecDeque::from([from]);
        while let Some(at) = queue.pop_front() {
            if is_power(at) {
                let mut at = at;
                while at != from {
                    let link = came[&at];
                    marked[link] = true;
                    at = self.links[link].other(at).unwrap_or(from);
                }
                return;
            }
            for (n, link) in self.links.iter().enumerate() {
                let joint = !matches!(link.along, Along::Part(_));
                if let Some(next) = link.other(at).filter(|_| joint)
                    && next != from
                    && !came.contains_key(&next)
                {
                    came.insert(next, n);
                    queue.push_back(next);
                }
            }
        }
    }

    /// The marked stretches in words. `None` when they do not go from one pin
    /// to another.
    pub fn route(&self, marked: &[bool]) -> Option<Route> {
        let used = self.links.iter().zip(marked).filter(|(_, on)| **on);
        let mut pins: Vec<Terminal> = used
            .clone()
            .flat_map(|(l, _)| [l.from, l.to])
            .filter(|t| on_board(*t))
            .collect();
        pins.sort_unstable();
        pins.dedup();
        // A signal comes first, ground last.
        let from = pins.iter().copied().find(|t| !is_power(*t));
        let from = from.or_else(|| pins.iter().copied().find(|t| *t == Terminal::Five))?;
        let start = self.net[&from];
        let mut came: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut queue = VecDeque::from([start]);
        while let Some(net) = queue.pop_front() {
            let end = pins.iter().find(|t| **t != from && self.net[*t] == net);
            if let Some(end) = end.filter(|_| net != start) {
                let mut parts = Vec::new();
                let mut at = net;
                while at != start {
                    let (before, part) = came[&at];
                    parts.push(part);
                    at = before;
                }
                parts.reverse();
                return Some(Route {
                    from,
                    parts,
                    to: *end,
                });
            }
            for (link, _) in used.clone() {
                let Along::Part(part) = link.along else {
                    continue;
                };
                let (a, b) = (self.net[&link.from], self.net[&link.to]);
                for (here, there) in [(a, b), (b, a)] {
                    if here == net && there != start && !came.contains_key(&there) {
                        came.insert(there, (net, part));
                        queue.push_back(there);
                    }
                }
            }
        }
        None
    }
}

impl Link {
    /// Whether it joins two pins of the board inside it, where nobody sees.
    pub fn is_inside_board(&self) -> bool {
        self.along == Along::Strip && on_board(self.from)
    }

    fn other(&self, end: Terminal) -> Option<Terminal> {
        if self.from == end {
            Some(self.to)
        } else if self.to == end {
            Some(self.from)
        } else {
            None
        }
    }
}

/// How high each terminal stands when `into` flows in and every joint lets
/// current through alike: it flows downhill from one to the next.
fn levels(
    joints: &[Link],
    index: &HashMap<Terminal, usize>,
    fixed: &[bool],
    into: &[f64],
) -> Vec<f64> {
    let count = into.len();
    let mut rows: Vec<Vec<f64>> = (0..count)
        .map(|n| {
            let mut row = vec![0.0; count + 1];
            row[count] = into[n];
            row
        })
        .collect();
    for link in joints {
        let (a, b) = (index[&link.from], index[&link.to]);
        if a != b {
            rows[a][a] += 1.0;
            rows[b][b] += 1.0;
            rows[a][b] -= 1.0;
            rows[b][a] -= 1.0;
        }
    }
    for (n, row) in rows.iter_mut().enumerate() {
        if fixed[n] {
            row.fill(0.0);
            row[n] = 1.0;
        }
    }
    // Every row leans on its own diagonal, so no need to look for a pivot.
    for n in 0..count {
        let pivot = rows[n].clone();
        if pivot[n].abs() < 1e-12 {
            continue;
        }
        for (other, row) in rows.iter_mut().enumerate() {
            let times = row[n] / pivot[n];
            if other != n && times != 0.0 {
                for (value, of_pivot) in row.iter_mut().zip(&pivot) {
                    *value -= times * of_pivot;
                }
            }
        }
    }
    let level = |(n, row): (usize, &Vec<f64>)| {
        let own = row[n];
        if own.abs() < 1e-12 {
            0.0
        } else {
            row[count] / own
        }
    };
    rows.iter().enumerate().map(level).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blink() -> Project {
        Project::read(include_str!("../../../examples/blink/blink.json")).unwrap()
    }

    fn wires(paths: &Paths, marked: &[bool]) -> Vec<usize> {
        let on = paths.links().iter().zip(marked).filter(|(_, on)| **on);
        let mut wires: Vec<usize> = on
            .filter_map(|(link, _)| match link.along {
                Along::Wire(n) => Some(n),
                _ => None,
            })
            .collect();
        wires.sort_unstable();
        wires
    }

    #[test]
    fn current_goes_all_the_way_around() {
        let paths = Paths::new(&blink());
        // 10 mA through the resistor and the LED, 0.1 mA through the button.
        let flow = paths.flow(&[0.010, 0.010, 0.0001]);
        let wire = |n: usize| {
            let at = paths.links().iter().position(|l| l.along == Along::Wire(n));
            flow[at.unwrap()]
        };
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} and not {b}");
        near(wire(0), 0.010); // D8 to the resistor
        near(wire(1), 0.0001); // D2 to the button
        near(wire(3), 0.010); // the LED to the rail
        near(wire(5), 0.0001); // from one rail to the other
        near(wire(2), -0.0101); // GND to the rail: all of it, back to the board
    }

    #[test]
    fn a_circuit_goes_from_pin_to_pin_and_leaves_the_others_out() {
        let paths = Paths::new(&blink());
        let hole = |name| Terminal::parse(name).unwrap();
        for (at, terminal) in [
            (Along::Part(1), None),
            (Along::Part(0), None),
            (Along::Wire(0), Some(hole("D8"))),
            (Along::Strip, Some(hole("b8"))),
        ] {
            let marked = paths.circuit(at, terminal);
            assert_eq!(wires(&paths, &marked), [0, 2, 3]);
            let route = paths.route(&marked).unwrap();
            assert_eq!(route.from, hole("D8"));
            assert_eq!(route.parts, [0, 1]);
            assert_eq!(route.to, Terminal::Ground);
        }
        let marked = paths.circuit(Along::Part(2), None);
        assert_eq!(wires(&paths, &marked), [1, 2, 4, 5]);
        assert_eq!(paths.route(&marked).unwrap().parts, [2]);
    }

    #[test]
    fn a_part_that_is_not_there_is_on_no_circuit() {
        let empty = Paths::new(&Project::empty("Empty", "blink.hex"));
        assert_eq!(empty.circuit(Along::Part(0), None), [] as [bool; 0]);
        let paths = Paths::new(&blink());
        let marked = paths.circuit(Along::Part(3), None);
        assert!(marked.iter().all(|on| !on));
        assert_eq!(paths.route(&marked), None);
    }

    #[test]
    fn ground_by_itself_is_only_what_is_joined_to_it() {
        let paths = Paths::new(&blink());
        let marked = paths.circuit(Along::Wire(2), Some(Terminal::Ground));
        assert_eq!(wires(&paths, &marked), [2, 3, 4, 5]);
        assert_eq!(paths.route(&marked), None);
        assert_eq!(
            paths.pin(Terminal::parse("T-7").unwrap()),
            Some(Terminal::Ground)
        );
        assert_eq!(paths.pin(Terminal::parse("a1").unwrap()), None);
        assert_eq!(paths.parts_at(Terminal::parse("D8").unwrap()), [0]);
    }
}
