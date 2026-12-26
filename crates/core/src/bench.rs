use std::fmt;

use protobench_contracts::{
    Ampere, Change, Circuit, Coulomb, Drive, Element, ElementId, Engine, EngineError, Input, Joule,
    Netlist, NodeId, Ohm, Output, PinId, PortId, Stop, Time, Volt,
};

use crate::Resistive;

/// Rounds allowed at one instant before the bench calls it a loop. Two parts
/// wired to flip each other with no delay would otherwise never end.
const MAX_ROUNDS_PER_INSTANT: u32 = 10_000;

/// An engine on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EngineId(usize);

/// A net on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetId(usize);

/// A two-terminal part on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartId(usize);

/// What went through a two-terminal part since the start.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Usage {
    /// Charge from its first terminal to the second. Over a stretch of time, it
    /// gives the average current, which is what an eye sees of a dimmed LED.
    pub charge: Coulomb,
    /// Energy it took in.
    pub energy: Joule,
}

/// Energy at one pin since the start.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PinEnergy {
    /// Pushed out into the net; negative when the pin took it in.
    pub delivered: Joule,
    /// Turned into heat in the pin's own resistance.
    pub dissipated: Joule,
}

/// Why a run stopped.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum BenchError {
    /// An engine could not go on.
    Engine {
        /// Its name.
        engine: String,
        /// What it said.
        error: EngineError,
    },
    /// An engine broke the contract.
    Contract {
        /// Its name.
        engine: String,
        /// The rule.
        rule: &'static str,
    },
    /// Zero-delay reactions kept triggering each other.
    Loop {
        /// The instant that never ended.
        at: Time,
    },
    /// The circuit could not be solved.
    Circuit(EngineError),
    /// That engine, net or pin does not exist.
    UnknownPin,
    /// The pin is already on a net.
    AlreadyConnected,
}

impl fmt::Display for BenchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine { engine, error } => write!(f, "{engine}: {error}"),
            Self::Contract { engine, rule } => write!(f, "{engine} broke the contract: {rule}"),
            Self::Loop { at } => write!(f, "endless reaction at {} ps", at.as_ps()),
            Self::Circuit(error) => write!(f, "circuit: {error}"),
            Self::UnknownPin => f.write_str("no such engine, net or pin"),
            Self::AlreadyConnected => f.write_str("the pin is already on a net"),
        }
    }
}

impl std::error::Error for BenchError {}

struct Slot {
    engine: Box<dyn Engine>,
    pins: Vec<Pin>,
}

#[derive(Clone)]
struct Pin {
    drive: Drive,
    /// Its node in the circuit: its net's, or one of its own.
    net: Option<usize>,
    node: NodeId,
    port: PortId,
    /// The last voltage the engine heard.
    told: Option<Volt>,
    voltage: Option<Volt>,
    current: Ampere,
    energy: PinEnergy,
}

impl Default for Pin {
    fn default() -> Self {
        Self {
            drive: Drive::HighZ,
            net: None,
            node: NodeId(0),
            port: PortId(0),
            told: None,
            voltage: None,
            current: Ampere(0.0),
            energy: PinEnergy::default(),
        }
    }
}

struct Part {
    element: Element,
    across: Volt,
    current: Ampere,
    usage: Usage,
}

/// Engines and two-terminal parts wired together, sharing one simulated time.
pub struct Bench {
    slots: Vec<Slot>,
    nets: Vec<String>,
    parts: Vec<Part>,
    circuit: Box<dyn Circuit>,
    /// Whether the circuit has what is on the bench.
    wired: bool,
    now: Time,
    /// Energy is counted up to here.
    metered: Time,
}

impl fmt::Debug for Bench {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bench")
            .field("now", &self.now)
            .field("engines", &self.slots.len())
            .field("nets", &self.nets)
            .field("parts", &self.parts.len())
            .finish_non_exhaustive()
    }
}

impl Default for Bench {
    fn default() -> Self {
        Self::with_circuit(Box::new(Resistive::new()))
    }
}

impl Bench {
    /// An empty bench, at [`Time::ZERO`], with the built-in solver.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty bench with another solver.
    pub fn with_circuit(circuit: Box<dyn Circuit>) -> Self {
        Self {
            slots: Vec::new(),
            nets: Vec::new(),
            parts: Vec::new(),
            circuit,
            wired: false,
            now: Time::ZERO,
            metered: Time::ZERO,
        }
    }

    /// The bench's current instant.
    pub fn now(&self) -> Time {
        self.now
    }

    /// Puts an engine on the bench. Order matters only to settle ties: at the
    /// same instant, the engine added first goes first.
    pub fn add(&mut self, engine: impl Engine + 'static) -> EngineId {
        let pins = vec![Pin::default(); engine.descriptor().pins.len()];
        self.slots.push(Slot {
            engine: Box::new(engine),
            pins,
        });
        self.wired = false;
        EngineId(self.slots.len() - 1)
    }

    /// Adds a net.
    pub fn net(&mut self, name: impl Into<String>) -> NetId {
        self.nets.push(name.into());
        self.wired = false;
        NetId(self.nets.len() - 1)
    }

    /// Wires a pin to a net. Voltages follow on the next run.
    pub fn connect(&mut self, net: NetId, engine: EngineId, pin: PinId) -> Result<(), BenchError> {
        if net.0 >= self.nets.len() {
            return Err(BenchError::UnknownPin);
        }
        let slot = self.slots.get_mut(engine.0);
        let pin = slot
            .and_then(|s| s.pins.get_mut(usize::from(pin.0)))
            .ok_or(BenchError::UnknownPin)?;
        if pin.net.is_some() {
            return Err(BenchError::AlreadyConnected);
        }
        pin.net = Some(net.0);
        self.wired = false;
        Ok(())
    }

    /// Puts a two-terminal part between two nets. The nodes in `element` are
    /// ignored: `from` takes its first terminal and `to` the second.
    pub fn part(&mut self, element: Element, from: NetId, to: NetId) -> Result<PartId, BenchError> {
        if from.0.max(to.0) >= self.nets.len() {
            return Err(BenchError::UnknownPin);
        }
        self.parts.push(Part {
            element: between(element, node(from.0), node(to.0)),
            across: Volt(0.0),
            current: Ampere(0.0),
            usage: Usage::default(),
        });
        self.wired = false;
        Ok(PartId(self.parts.len() - 1))
    }

    /// Changes a resistor now: a finger on a button, a knob turned.
    pub fn set_resistance(&mut self, part: PartId, to: Ohm) -> Result<(), BenchError> {
        let element = &mut self
            .parts
            .get_mut(part.0)
            .ok_or(BenchError::UnknownPin)?
            .element;
        let Element::Resistor { resistance, .. } = element else {
            return Err(BenchError::UnknownPin);
        };
        *resistance = to;
        if !self.wired {
            return Ok(());
        }
        self.meter();
        let change = Change::Resistance {
            element: element_id(part.0),
            resistance: to,
        };
        self.circuit.change(change).map_err(BenchError::Circuit)?;
        self.settle()
    }

    /// The voltage on a net now; `None` when it floats, or before the first run.
    pub fn voltage(&self, net: NetId) -> Option<Volt> {
        if !self.wired || net.0 >= self.nets.len() {
            return None;
        }
        self.circuit.voltage(node(net.0))
    }

    /// The name a net was given.
    pub fn net_name(&self, net: NetId) -> Option<&str> {
        self.nets.get(net.0).map(String::as_str)
    }

    /// The current a pin pushes into its net now.
    pub fn current(&self, engine: EngineId, pin: PinId) -> Option<Ampere> {
        self.pin(engine, pin).map(|p| p.current)
    }

    /// The energy at a pin, up to now.
    pub fn energy(&self, engine: EngineId, pin: PinId) -> Option<PinEnergy> {
        self.pin(engine, pin).map(|p| p.energy)
    }

    /// The current through a part now, from its first terminal to the second.
    pub fn part_current(&self, part: PartId) -> Option<Ampere> {
        self.parts.get(part.0).map(|p| p.current)
    }

    /// The voltage across a part now, from its first terminal to the second.
    pub fn part_voltage(&self, part: PartId) -> Option<Volt> {
        self.parts.get(part.0).map(|p| p.across)
    }

    /// What went through a part, up to now.
    pub fn usage(&self, part: PartId) -> Option<Usage> {
        self.parts.get(part.0).map(|p| p.usage)
    }

    fn pin(&self, engine: EngineId, pin: PinId) -> Option<&Pin> {
        self.slots.get(engine.0)?.pins.get(usize::from(pin.0))
    }

    /// Runs everything until `deadline`, inclusive.
    pub fn run_until(&mut self, deadline: Time) -> Result<(), BenchError> {
        if !self.wired {
            self.wire()?;
        }
        let mut out = Vec::new();
        let mut rounds = 0;
        let mut instant = self.now;
        loop {
            let turn = self.turn(deadline);
            if self.circuit.is_moving() {
                // The circuit goes first, up to the first event of any engine.
                let until = turn.map_or(deadline, |(_, at, _)| at);
                if self.circuit.now() < until {
                    let stop = self.circuit.advance(until).map_err(BenchError::Circuit)?;
                    self.now = self.circuit.now();
                    self.meter();
                    self.tell_all()?;
                    if stop == Stop::Output {
                        continue;
                    }
                }
            }
            let Some((index, _, limit)) = turn else {
                break;
            };
            // A moving circuit cannot be left behind by an engine that runs on.
            let limit = if self.circuit.is_moving() {
                self.now
                    .max(self.slots[index].engine.next_event().unwrap_or(limit))
            } else {
                limit
            };
            out.clear();
            let stop = self.slots[index].engine.advance(limit, &mut out);
            let stop = stop.map_err(|error| self.failed(index, error))?;
            let at = self.slots[index].engine.now();
            if at > limit || at < self.now {
                return Err(self.broke(index, "advance stays between now and the deadline"));
            }
            if (stop == Stop::Output) == out.is_empty() {
                return Err(self.broke(index, "Stop::Output comes with output, and only then"));
            }
            if at > instant {
                (instant, rounds) = (at, 0);
            }
            rounds += 1;
            if rounds > MAX_ROUNDS_PER_INSTANT {
                return Err(BenchError::Loop { at });
            }
            if stop == Stop::Output {
                self.now = at;
                self.deliver(index, &out)?;
            }
        }
        self.now = self.now.max(deadline);
        self.meter();
        Ok(())
    }

    /// Who goes next, when, and how far: the engine with the earliest event, up
    /// to the earliest event of any other. Nobody can be surprised by something
    /// that happened in its past.
    fn turn(&self, deadline: Time) -> Option<(usize, Time, Time)> {
        let (mut first, mut limit) = (None::<(usize, Time)>, deadline);
        for (index, slot) in self.slots.iter().enumerate() {
            let Some(at) = slot.engine.next_event().filter(|at| *at <= deadline) else {
                continue;
            };
            match first {
                Some((_, best)) if at >= best => limit = limit.min(at),
                Some((_, best)) => {
                    limit = limit.min(best);
                    first = Some((index, at));
                }
                None => first = Some((index, at)),
            }
        }
        first.map(|(index, at)| (index, at, limit))
    }

    /// Hands the circuit what is on the bench now.
    fn wire(&mut self) -> Result<(), BenchError> {
        let mut netlist = Netlist {
            nodes: count(self.nets.len()),
            elements: self.parts.iter().map(|p| p.element).collect(),
            ports: Vec::new(),
        };
        for pin in self.slots.iter_mut().flat_map(|s| &mut s.pins) {
            // Wired to nothing, a pin still reads what it drives.
            pin.node = pin.net.map_or_else(
                || {
                    netlist.nodes += 1;
                    NodeId(netlist.nodes - 1)
                },
                node,
            );
            pin.port = PortId(count(netlist.ports.len()));
            netlist.ports.push(pin.node);
        }
        let loaded = self.circuit.load(self.now, &netlist);
        loaded.map_err(BenchError::Circuit)?;
        for pin in self.slots.iter().flat_map(|s| &s.pins) {
            let change = Change::Drive {
                port: pin.port,
                drive: pin.drive,
            };
            self.circuit.change(change).map_err(BenchError::Circuit)?;
        }
        self.wired = true;
        self.settle()
    }

    fn deliver(&mut self, index: usize, out: &[Output]) -> Result<(), BenchError> {
        self.meter();
        // Every pin first, then the circuit: the pins of a port change together.
        for output in out {
            let Output::Drive { pin, drive } = *output else {
                return Err(self.broke(index, "an output this bench does not know"));
            };
            if !drive.is_valid() {
                return Err(self.broke(index, "a source needs a positive, finite resistance"));
            }
            let Some(pin) = self.slots[index].pins.get_mut(usize::from(pin.0)) else {
                return Err(self.broke(index, "output only on declared pins"));
            };
            pin.drive = drive;
            let change = Change::Drive {
                port: pin.port,
                drive,
            };
            self.circuit.change(change).map_err(BenchError::Circuit)?;
        }
        self.settle()
    }

    /// Solves the circuit after a change and tells the pins it moved.
    fn settle(&mut self) -> Result<(), BenchError> {
        self.circuit.settle().map_err(BenchError::Circuit)?;
        self.measure();
        self.tell_all()
    }

    /// Counts the energy since the last change. A circuit at rest kept its
    /// currents until now; a moving one is taken as a straight line between.
    fn meter(&mut self) {
        let span = self.now - self.metered;
        self.metered = self.now;
        let moving = self.circuit.is_moving();
        if !moving && self.circuit.now() < self.now {
            self.circuit.skip(self.now);
        }
        if span.as_ps() == 0 {
            return;
        }
        let half = if moving { 0.5 } else { 1.0 };
        self.count(span, half);
        if moving {
            self.measure();
            self.count(span, half);
        }
    }

    fn count(&mut self, span: protobench_contracts::Span, share: f64) {
        for pin in self.slots.iter_mut().flat_map(|s| &mut s.pins) {
            let (Drive::Source { resistance, .. }, Some(voltage)) = (pin.drive, pin.voltage) else {
                continue;
            };
            let drop = pin.current * resistance;
            let energy = &mut pin.energy;
            energy.delivered = energy.delivered + voltage * pin.current * span * share;
            energy.dissipated = energy.dissipated + drop * pin.current * span * share;
        }
        for part in &mut self.parts {
            let usage = &mut part.usage;
            usage.charge = usage.charge + part.current * span * share;
            usage.energy = usage.energy + part.across * part.current * span * share;
        }
    }

    /// Reads every current off the circuit.
    fn measure(&mut self) {
        for pin in self.slots.iter_mut().flat_map(|s| &mut s.pins) {
            pin.current = self.circuit.port_current(pin.port);
            pin.voltage = self.circuit.voltage(pin.node);
        }
        for (index, part) in self.parts.iter_mut().enumerate() {
            let (a, b) = part.element.nodes();
            part.current = self.circuit.current(element_id(index));
            part.across = match (self.circuit.voltage(a), self.circuit.voltage(b)) {
                (Some(a), Some(b)) => a - b,
                _ => Volt(0.0),
            };
        }
    }

    fn tell_all(&mut self) -> Result<(), BenchError> {
        for index in 0..self.slots.len() {
            for pin in 0..self.slots[index].pins.len() {
                let slot = &mut self.slots[index];
                let voltage = self.circuit.voltage(slot.pins[pin].node);
                if voltage == slot.pins[pin].told {
                    continue;
                }
                slot.pins[pin].told = voltage;
                let pin = PinId(u16::try_from(pin).map_err(|_| BenchError::UnknownPin)?);
                let taken = slot.engine.apply(self.now, Input::Pin { pin, voltage });
                taken.map_err(|error| self.failed(index, error))?;
            }
        }
        Ok(())
    }

    fn name(&self, index: usize) -> String {
        self.slots[index].engine.descriptor().name.clone()
    }

    fn failed(&self, index: usize, error: EngineError) -> BenchError {
        BenchError::Engine {
            engine: self.name(index),
            error,
        }
    }

    fn broke(&self, index: usize, rule: &'static str) -> BenchError {
        BenchError::Contract {
            engine: self.name(index),
            rule,
        }
    }
}

fn count(n: usize) -> u32 {
    // Four billion nodes do not fit in memory.
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn node(net: usize) -> NodeId {
    NodeId(count(net))
}

fn element_id(part: usize) -> ElementId {
    ElementId(count(part))
}

fn between(element: Element, from: NodeId, to: NodeId) -> Element {
    match element {
        Element::Resistor { resistance, .. } => Element::Resistor {
            a: from,
            b: to,
            resistance,
        },
        Element::Capacitor { capacitance, .. } => Element::Capacitor {
            a: from,
            b: to,
            capacitance,
        },
        Element::Diode { model, .. } => Element::Diode {
            anode: from,
            cathode: to,
            model,
        },
        other => other,
    }
}
