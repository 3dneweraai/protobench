//! The circuit as the wiring alone makes it: which legs are joined, and what
//! leads from one point to another.

use crate::{
    Facts, Kind, Part, Project, Terminal,
    build::{Joined, chip_pin, strip},
};
use protobench_engine_avr::Reads;

/// What a way through a part does to a current.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    /// The same metal.
    Metal,
    /// A contact that opens and closes.
    Contact,
    /// A transistor, from its collector to its emitter: open or closed, and
    /// one way only.
    Channel,
    /// One way only, and as much as there is.
    Diode,
    /// The same, and it burns with it: an LED.
    Light,
    /// Holds it back.
    Resists,
    /// What a module takes for itself. It holds nothing up.
    Supply,
}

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

/// What a branch of a part is, by its place in [`Kind::branches`].
fn how(kind: Kind, branch: usize) -> Option<How> {
    Some(match (kind, branch) {
        (
            Kind::Resistor { .. }
            | Kind::LightSensor { .. }
            | Kind::TemperatureSensor { .. }
            | Kind::Potentiometer { .. }
            | Kind::Buzzer
            | Kind::PassiveBuzzer
            | Kind::Motor,
            _,
        )
        | (Kind::Relay, 0)
        | (Kind::Lcd | Kind::Oled, 1..)
        | (Kind::Encoder { .. }, 0..2) => How::Resists,
        (Kind::SevenSegment, 8) => How::Metal,
        (Kind::Led { .. } | Kind::RgbLed | Kind::SevenSegment, _) => How::Light,
        // The second of a transistor is its base.
        (Kind::Diode, _) | (Kind::Transistor, 1..) => How::Diode,
        (Kind::Transistor, 0) => How::Channel,
        (Kind::Button | Kind::Switch { .. } | Kind::Keypad, _)
        | (Kind::Relay, 1..)
        | (Kind::Encoder { .. }, 2..) => How::Contact,
        // Direct current does not go through a capacitor, and what a shift
        // register gives and takes is told by its outputs.
        (Kind::Capacitor { .. } | Kind::Electrolytic { .. }, _) | (Kind::ShiftRegister, 1..) => {
            return None;
        }
        (
            Kind::DistanceSensor { .. }
            | Kind::MotionSensor { .. }
            | Kind::Servo
            | Kind::Dht11 { .. }
            | Kind::Dht22 { .. }
            | Kind::Ws2812,
            _,
        )
        | (Kind::Lcd | Kind::Oled | Kind::ShiftRegister, 0) => How::Supply,
    })
}

/// The legs of a part that push a voltage by themselves.
fn outputs(kind: Kind) -> &'static [usize] {
    match kind {
        Kind::DistanceSensor { .. } => &[2],
        Kind::MotionSensor { .. } => &[1],
        // Q1 to Q7, Q7S and Q0.
        Kind::ShiftRegister => &[0, 1, 2, 3, 4, 5, 6, 8, 14],
        _ => &[],
    }
}

/// A project as its wiring makes it, with what is known of its program.
pub(crate) struct Wiring<'a> {
    pub(crate) project: &'a Project,
    pub(crate) facts: Option<&'a Facts>,
    /// The net of each leg of each part.
    pub(crate) legs: Vec<Vec<usize>>,
    pub(crate) five: usize,
    pub(crate) ground: usize,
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
        for (leg, twin) in project.parts.iter().flat_map(Part::joints) {
            joined.join(leg, twin);
        }
        let mut used: Vec<Terminal> = Vec::new();
        used.extend(project.wires.iter().flat_map(|wire| [wire.from, wire.to]));
        used.extend(project.parts.iter().flat_map(|p| p.legs.iter().copied()));
        let on = project.generators.iter().enumerate();
        let on = on.filter(|(_, generator)| generator.on);
        let on = on.flat_map(|(n, one)| one.ends(project).into_iter().map(move |(_, at)| (n, at)));
        let driven: Vec<(usize, Terminal)> = on.collect();
        used.extend(driven.iter().map(|(_, at)| *at));
        used.sort_unstable();
        used.dedup();

        let mut nets = |of: &dyn Fn(Terminal) -> bool| -> Vec<(Terminal, usize)> {
            let found = used.iter().filter(|terminal| of(**terminal));
            found.map(|at| (*at, joined.of(*at))).collect()
        };
        let pins = nets(&|at| chip_pin(at).is_some());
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
            pins,
            rails,
            plugged,
            ways,
            outputs: pushed,
            generators,
        }
    }

    pub(crate) fn is_power(&self, net: usize) -> bool {
        net == self.five || net == self.ground
    }

    /// Whether a part or a generator drives the net by itself.
    pub(crate) fn is_driven(&self, net: usize) -> bool {
        self.outputs.iter().any(|(at, ..)| *at == net) || self.has_generator(net)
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
        let parts = self.legs.iter().enumerate();
        let on = parts.filter(|(_, legs)| legs.contains(&net));
        on.map(|(part, _)| part).collect()
    }

    /// Where the wires of a net with no part on it end: the holes of rows with
    /// no other wire to go on by.
    pub(crate) fn dead_ends(&self, net: usize) -> Vec<Terminal> {
        let on = self.plugged.iter().filter(|(_, at)| *at == net);
        let on: Vec<Terminal> = on.map(|(hole, _)| *hole).collect();
        let is_last = |hole: &Terminal| {
            let same = on.iter().filter(|other| strip(**other) == strip(*hole));
            same.count() == 1
        };
        let last: Vec<Terminal> = on.iter().copied().filter(is_last).collect();
        // Wires that go around in a ring have no last hole.
        if last.is_empty() { on } else { last }
    }
}
