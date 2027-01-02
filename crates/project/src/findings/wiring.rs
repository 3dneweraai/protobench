//! The circuit as the wiring alone makes it: which legs are joined, and what
//! leads from one point to another.

use crate::{
    Facts, Kind, Project, Terminal,
    build::{Joined, strip},
};
use protobench_contracts::Reads;
pub(crate) use protobench_library::How;

/// A way through a part, from a net to another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Way {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) part: usize,
    /// Its place in [`Kind::branches`].
    pub(crate) branch: usize,
    pub(crate) how: How,
}

/// What a branch of a part is, by its place in [`Kind::branches`]. `None`
/// where nothing goes through: direct current does not go through a capacitor,
/// and what a shift register gives and takes is told by its outputs.
fn how(kind: Kind, branch: usize) -> Option<How> {
    let how = kind.package().branches.get(branch)?.how;
    (!matches!(how, How::Holds | How::Pushes)).then_some(how)
}

/// The legs of a part that push a voltage by themselves.
fn outputs(kind: Kind) -> &'static [usize] {
    &kind.package().outputs
}

/// A project as its wiring makes it, with what is known of its program.
pub(crate) struct Wiring<'a> {
    pub(crate) project: &'a Project,
    pub(crate) facts: Option<&'a Facts>,
    /// The net of each leg of each part.
    pub(crate) legs: Vec<Vec<usize>>,
    pub(crate) five: usize,
    pub(crate) ground: usize,
    /// That of the 3.3 V of the board, when something is joined to it.
    pub(crate) low: Option<usize>,
    /// The pins of the chip something is plugged into, and the net of each.
    pub(crate) pins: Vec<(Terminal, usize)>,
    /// The holes in use of the rails of the breadboard, and the net of each.
    pub(crate) rails: Vec<(Terminal, usize)>,
    /// The holes a wire is plugged into, once for each, and the net of each.
    pub(crate) plugged: Vec<(Terminal, usize)>,
    pub(crate) ways: Vec<Way>,
    /// The legs that push a voltage by themselves: net, part and leg.
    pub(crate) outputs: Vec<(usize, usize, usize)>,
    /// The points the generators that are on drive: net, generator and where.
    pub(crate) generators: Vec<(usize, usize, Terminal)>,
}

impl<'a> Wiring<'a> {
    pub(crate) fn new(project: &'a Project, facts: Option<&'a Facts>) -> Self {
        let mut joined = Joined::default();
        for wire in &project.wires {
            joined.join(wire.from, wire.to);
        }
        for (one, other) in project.joints() {
            joined.join(one, other);
        }
        let mut used: Vec<Terminal> = Vec::new();
        used.extend(project.wires.iter().flat_map(|wire| [wire.from, wire.to]));
        used.extend(project.parts.iter().flat_map(|p| p.legs.iter().copied()));
        let on = project.generators.iter().enumerate();
        let on = on.filter(|(_, generator)| generator.on);
        let on = on.flat_map(|(n, one)| one.ends(project).into_iter().map(move |(_, at)| (n, at)));
        let driven: Vec<(usize, Terminal)> = on.collect();
        used.extend(driven.iter().map(|(_, at)| *at));
        used.extend(project.seats_in_use().map(|(pin, _)| pin));
        used.sort_unstable();
        used.dedup();

        let has_low = used.binary_search(&Terminal::Three).is_ok();
        let low = has_low.then(|| joined.of(Terminal::Three));
        let mut nets = |of: &dyn Fn(Terminal) -> bool| -> Vec<(Terminal, usize)> {
            let found = used.iter().filter(|terminal| of(**terminal));
            found.map(|at| (*at, joined.of(*at))).collect()
        };
        let board = project.board;
        let pins = nets(&|at| board.chip_pin(at).is_some());
        let rails = nets(&|at| matches!(at, Terminal::Rail { .. }));
        let ends = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
        let ends = ends.filter(|at| matches!(at, Terminal::Hole { .. } | Terminal::Rail { .. }));
        let plugged = ends.map(|at| (at, joined.of(at))).collect();
        let legs: Vec<Vec<usize>> = project
            .parts
            .iter()
            .map(|part| part.legs.iter().map(|leg| joined.of(*leg)).collect())
            .collect();

        let driven = driven.into_iter().map(|(n, at)| (joined.of(at), n, at));
        let generators = driven.collect();

        let (mut ways, mut pushed) = (Vec::new(), Vec::new());
        for (n, (part, legs)) in project.parts.iter().zip(&legs).enumerate() {
            for (branch, (from, to)) in part.kind.branches().iter().enumerate() {
                let ends = legs.get(*from).zip(legs.get(*to));
                if let (Some((from, to)), Some(how)) = (ends, how(part.kind, branch)) {
                    ways.push(Way {
                        from: *from,
                        to: *to,
                        part: n,
                        branch,
                        how,
                    });
                }
            }
            let outputs = outputs(part.kind).iter();
            pushed.extend(outputs.filter_map(|leg| Some((*legs.get(*leg)?, n, *leg))));
        }
        Self {
            project,
            facts,
            legs,
            five: joined.of(Terminal::Five),
            ground: joined.of(Terminal::Ground),
            low,
            pins,
            rails,
            plugged,
            ways,
            outputs: pushed,
            generators,
        }
    }

    pub(crate) fn is_power(&self, net: usize) -> bool {
        net == self.five || net == self.ground || self.low == Some(net)
    }

    /// What the board gives a net, if that is what it is at.
    pub(crate) fn power_at(&self, net: usize) -> Option<Terminal> {
        let all = [
            (Some(self.five), Terminal::Five),
            (Some(self.ground), Terminal::Ground),
            (self.low, Terminal::Three),
        ];
        let found = all.into_iter().find(|(at, _)| *at == Some(net));
        found.map(|(_, power)| power)
    }

    /// Whether one of these is at a voltage of the board above ground.
    pub(crate) fn has_volts(&self, nets: &[usize]) -> bool {
        let is_up = |net: &usize| *net == self.five || self.low == Some(*net);
        nets.iter().any(is_up)
    }

    /// What its 3.3 V is joined straight to, of the ground and the 5 V.
    pub(crate) fn low_to(&self) -> Option<Terminal> {
        let low = self.low?;
        let others = [(self.ground, Terminal::Ground), (self.five, Terminal::Five)];
        let found = others.into_iter().find(|(at, _)| *at == low);
        found.map(|(_, to)| to)
    }

    /// Whether a part or a generator drives the net by itself.
    pub(crate) fn is_driven(&self, net: usize) -> bool {
        self.outputs.iter().any(|(at, ..)| *at == net) || self.has_generator(net)
    }

    /// Whether all there is at the net is what parts give through resistors of
    /// their own.
    pub(crate) fn is_held_back(&self, net: usize) -> bool {
        let parts = &self.project.parts;
        let mut own = self.outputs.iter().filter(|(at, ..)| *at == net).peekable();
        own.peek().is_some()
            && own.all(|(_, part, leg)| {
                let leg = parts[*part].kind.package().legs.get(*leg);
                leg.is_some_and(|leg| leg.pushes.is_held_back())
            })
            && !self.is_power(net)
            && !self.has_generator(net)
            && !self.pins_on(net).any(|pin| self.feeds(pin))
    }

    /// Whether a generator that is on drives the net.
    pub(crate) fn has_generator(&self, net: usize) -> bool {
        self.generators.iter().any(|(at, ..)| *at == net)
    }

    /// Whether another part, a pin or the supply is on the net of a leg. A
    /// rail that nothing feeds is told by itself.
    pub(crate) fn is_joined(&self, part: usize, net: usize) -> bool {
        let mut others = self.legs.iter().enumerate();
        self.is_power(net)
            || self.pins_on(net).next().is_some()
            || self.has_generator(net)
            || self.rails.iter().any(|(_, at)| *at == net)
            || others.any(|(other, legs)| other != part && legs.contains(&net))
            || self.is_told_by_itself(part, net)
    }

    /// Whether an output of a part goes to another of its own legs, as that of
    /// a flip-flop which turns over at each pulse does.
    fn is_told_by_itself(&self, part: usize, net: usize) -> bool {
        let pushes = |&(at, of, _): &(usize, usize, usize)| (at, of) == (net, part);
        let on = self.legs[part].iter().filter(|at| **at == net).count();
        on > 1 && self.outputs.iter().any(pushes)
    }

    /// The pins of the chip on a net.
    pub(crate) fn pins_on(&self, net: usize) -> impl Iterator<Item = Terminal> {
        let on = self.pins.iter().filter(move |(_, at)| *at == net);
        on.map(|(pin, _)| *pin)
    }

    /// Whether a pin is one the program feeds something from, as far as is
    /// known: with no run to tell, that is what digital pins are for.
    pub(crate) fn feeds(&self, pin: Terminal) -> bool {
        let is_digital = matches!(pin, Terminal::Digital(_));
        self.facts.map_or(is_digital, |facts| {
            let does = facts.pin(pin);
            let listens = does.reads == Reads::Yes || does.is_measured;
            does.was_output || is_digital && !listens
        })
    }

    /// Whether a net is at a voltage of its own, or a pin feeds it: what is
    /// beyond it is another circuit.
    pub(crate) fn is_end(&self, net: usize) -> bool {
        self.is_power(net) || self.is_driven(net) || self.pins_on(net).any(|pin| self.feeds(pin))
    }

    /// The nets that can be reached from one, itself among them, along the
    /// ways that `passes` lets through, told whether it is from the start of
    /// the way to its end. Those that `ends` are not gone through.
    pub(crate) fn reach(
        &self,
        from: usize,
        ends: impl Fn(usize) -> bool,
        passes: impl Fn(&Way, bool) -> bool,
    ) -> Vec<usize> {
        let mut seen = vec![from];
        let mut next = 0;
        while let Some(net) = seen.get(next).copied() {
            next += 1;
            if ends(net) {
                continue;
            }
            for way in &self.ways {
                let (to, along) = if way.from == net {
                    (way.to, true)
                } else if way.to == net {
                    (way.from, false)
                } else {
                    continue;
                };
                if passes(way, along) && !seen.contains(&to) {
                    seen.push(to);
                }
            }
        }
        seen
    }

    /// The parts with a leg on a net, each once.
    pub(crate) fn parts_on(&self, net: usize) -> Vec<usize> {
        self.parts_with(|at| at == net)
    }

    /// The parts that are fed by a supply of their own, and not by the board,
    /// each with the most that supply gives, in amperes.
    pub(crate) fn fed_apart(&self) -> Vec<(usize, f64)> {
        let mut found = Vec::new();
        for (supply, part) in self.project.parts.iter().enumerate() {
            let Some((plus, _)) = part.kind.package().feeds() else {
                continue;
            };
            let passes = |way: &Way, _| way.part != supply;
            let is_end = |net| self.is_power(net) || self.pins_on(net).next().is_some();
            let mut nets = self.reach(self.legs[supply][plus], is_end, passes);
            nets.retain(|net| !is_end(*net));
            let fed = self.parts_with(|at| nets.contains(&at));
            let gives = part.kind.limit().unwrap_or(f64::INFINITY);
            found.extend(fed.into_iter().map(|part| (part, gives)));
        }
        found
    }

    fn parts_with(&self, is_it: impl Fn(usize) -> bool) -> Vec<usize> {
        let parts = self.legs.iter().enumerate();
        let on = parts.filter(|(_, legs)| legs.iter().any(|net| is_it(*net)));
        on.map(|(part, _)| part).collect()
    }

    /// Where the wires of a net with no part on it end: the holes of rows with
    /// no other wire to go on by.
    pub(crate) fn dead_ends(&self, net: usize) -> Vec<Terminal> {
        let on = self.plugged.iter().filter(|(_, at)| *at == net);
        let on: Vec<Terminal> = on.map(|(hole, _)| *hole).collect();
        let is_last = |hole: &Terminal| {
            if self.project.board.pin_by(*hole).is_some() {
                return false;
            }
            let same = on.iter().filter(|other| strip(**other) == strip(*hole));
            same.count() == 1
        };
        let last: Vec<Terminal> = on.iter().copied().filter(is_last).collect();
        // Wires that go around in a ring have no last hole.
        if last.is_empty() { on } else { last }
    }
}
