mod rewind;

use std::{any::Any, fmt};

use protobench_contracts::{
    Ampere, Change, Circuit, Coulomb, Drive, Element, ElementId, Engine, EngineError, FieldModel,
    Input, Joule, Netlist, NodeId, Ohm, Output, PinId, PortId, Span, Stop, Time, TransistorModel,
    Unfit, Volt, Watt,
};

use crate::{
    Moment, ProbeId, Resistive,
    probe::{Point, Probe},
    watch::{Tally, Watch, WatchId, Watched},
};

/// Rounds allowed at one instant before the bench calls it a loop. Two parts
/// wired to flip each other with no delay would otherwise never end.
const MAX_ROUNDS_PER_INSTANT: u32 = 10_000;

/// An engine on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EngineId(usize);

/// A net on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetId(pub(crate) usize);

/// A two-terminal part on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartId(pub(crate) usize);

/// What went through a two-terminal part since the start.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Usage {
    /// Charge from its first terminal to the second. Over a stretch of time, it
    /// gives the average current, which is what an eye sees of a dimmed LED.
    pub charge: Coulomb,
    /// Energy it took in.
    pub energy: Joule,
    /// The voltage across it, added up over time, in volts times seconds. Over
    /// a stretch of time, it gives the average voltage, which is what a meter
    /// shows of one that flickers.
    pub volt_seconds: f64,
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
    /// An engine got to where a debugger asked it to stop, which is now.
    /// Nothing is wrong: the next run goes on from here.
    Paused,
    /// That engine, net or pin does not exist.
    UnknownPin,
    /// The pin is already on a net.
    AlreadyConnected,
    /// What the bench was to go back to is not a state of it. It is fit for
    /// nothing now but another one.
    Unfit,
}

impl fmt::Display for BenchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine { engine, error } => write!(f, "{engine}: {error}"),
            Self::Contract { engine, rule } => write!(f, "{engine} broke the contract: {rule}"),
            Self::Loop { at } => write!(f, "endless reaction at {} ps", at.as_ps()),
            Self::Circuit(error) => write!(f, "circuit: {error}"),
            Self::Paused => f.write_str("stopped where it was asked to"),
            Self::UnknownPin => f.write_str("no such engine, net or pin"),
            Self::AlreadyConnected => f.write_str("the pin is already on a net"),
            Self::Unfit => write!(f, "{Unfit}"),
        }
    }
}

impl std::error::Error for BenchError {}

struct Slot {
    engine: Box<dyn Engine>,
    /// Its pins among all of them: the first, and how many.
    first: usize,
    count: usize,
    /// When it may next do something, unless it did or heard something since
    /// it was asked.
    next: Option<Time>,
    is_stale: bool,
    /// The parts it opens and closes, by the number it knows each by.
    lent: Vec<(u16, PartId)>,
}

#[derive(Clone)]
struct Pin {
    slot: usize,
    drive: Drive,
    /// Its node in the circuit: its net's, or one of its own.
    net: Option<usize>,
    node: NodeId,
    port: PortId,
    /// The last voltage the engine heard.
    told: Option<Volt>,
    current: Ampere,
    /// What it pushes out and what it turns into heat, now.
    delivers: Watt,
    dissipates: Watt,
    energy: PinEnergy,
}

impl Pin {
    fn of(slot: usize) -> Self {
        Self {
            slot,
            drive: Drive::HighZ,
            net: None,
            node: NodeId(0),
            port: PortId(0),
            told: None,
            current: Ampere(0.0),
            delivers: Watt(0.0),
            dissipates: Watt(0.0),
            energy: PinEnergy::default(),
        }
    }
}

struct Part {
    element: Element,
    across: Volt,
    current: Ampere,
    base: Ampere,
    takes: Watt,
    usage: Usage,
    is_open: bool,
}

/// What is on one piece of the circuit, which nothing on another moves.
#[derive(Default)]
struct Piece {
    /// In their order on the bench, which is the order they are told in.
    pins: Vec<usize>,
    parts: Vec<usize>,
    /// What keeps an eye on something in it.
    watches: Vec<usize>,
    /// Whether anything in it adds up as time goes by. A pin on a wire that
    /// goes nowhere has no current.
    is_live: bool,
}

/// Engines and two-terminal parts wired together, sharing one simulated time.
pub struct Bench {
    slots: Vec<Slot>,
    pins: Vec<Pin>,
    nets: Vec<String>,
    parts: Vec<Part>,
    circuit: Box<dyn Circuit>,
    /// Whether the circuit has what is on the bench.
    wired: bool,
    pieces: Vec<Piece>,
    /// The pieces that are live.
    live: Vec<usize>,
    /// The pieces something was changed in, to look at again; or all of them,
    /// when the circuit moved by itself.
    touched: Vec<usize>,
    all: bool,
    /// Room for the pins to tell, and for what an engine puts out.
    order: Vec<usize>,
    out: Vec<Output>,
    now: Time,
    /// Energy is counted up to here.
    metered: Time,
    events: u64,
    watches: Vec<Watch>,
    /// The points being watched. One let go of leaves its place to the next.
    probes: Vec<Option<Probe>>,
    /// How many times it went to another instant, and which was the last.
    rewound: (u64, Time),
    /// Those to look again, and those with something to add up as time goes by.
    waking: Vec<usize>,
    adding: Vec<usize>,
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
            pins: Vec::new(),
            nets: Vec::new(),
            parts: Vec::new(),
            circuit,
            wired: false,
            pieces: Vec::new(),
            live: Vec::new(),
            touched: Vec::new(),
            all: true,
            order: Vec::new(),
            out: Vec::new(),
            now: Time::ZERO,
            metered: Time::ZERO,
            events: 0,
            watches: Vec::new(),
            probes: Vec::new(),
            rewound: (0, Time::ZERO),
            waking: Vec::new(),
            adding: Vec::new(),
        }
    }

    /// The bench's current instant.
    pub fn now(&self) -> Time {
        self.now
    }

    /// Whether what is on it was joined, which its first run does.
    pub fn is_wired(&self) -> bool {
        self.wired
    }

    /// How many times it went to another instant with [`Bench::rewind`], and to
    /// which the last time. Who writes down what it does tells by it that what
    /// comes next does not follow what came before.
    pub fn rewound(&self) -> (u64, Time) {
        self.rewound
    }

    /// How many times something changed on the wires since the start, by an
    /// engine or in the circuit: what a run costs goes by it.
    pub fn events(&self) -> u64 {
        self.events
    }

    /// Puts an engine on the bench. Order matters only to settle ties: at the
    /// same instant, the engine added first goes first.
    pub fn add(&mut self, engine: impl Engine + 'static) -> EngineId {
        self.add_boxed(Box::new(engine))
    }

    /// The same, for one whose kind is not known here.
    pub fn add_boxed(&mut self, engine: Box<dyn Engine>) -> EngineId {
        let (first, count) = (self.pins.len(), engine.descriptor().pins.len());
        self.pins.resize(first + count, Pin::of(self.slots.len()));
        self.slots.push(Slot {
            engine,
            first,
            count,
            next: None,
            is_stale: true,
            lent: Vec::new(),
        });
        self.wired = false;
        EngineId(self.slots.len() - 1)
    }

    /// An engine of the bench, to look inside it. `None` when it is not one
    /// of that type.
    pub fn engine<T: Engine>(&self, engine: EngineId) -> Option<&T> {
        let engine: &dyn Any = &*self.slots.get(engine.0)?.engine;
        engine.downcast_ref()
    }

    /// The same, to tell it something no pin carries, such as where a
    /// debugger wants it to stop. It must not move its time or its pins.
    pub fn engine_mut<T: Engine>(&mut self, engine: EngineId) -> Option<&mut T> {
        let engine: &mut dyn Any = &mut *self.slots.get_mut(engine.0)?.engine;
        engine.downcast_mut()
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
        let at = self.place(engine, pin).ok_or(BenchError::UnknownPin)?;
        let pin = &mut self.pins[at];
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
            base: Ampere(0.0),
            takes: Watt(0.0),
            usage: Usage::default(),
            is_open: false,
        });
        self.wired = false;
        Ok(PartId(self.parts.len() - 1))
    }

    /// Puts a transistor between three nets: collector, base and emitter. Its
    /// current and voltage are those from collector to emitter.
    pub fn transistor(
        &mut self,
        model: TransistorModel,
        [collector, base, emitter]: [NetId; 3],
    ) -> Result<PartId, BenchError> {
        if base.0 >= self.nets.len() {
            return Err(BenchError::UnknownPin);
        }
        let element = Element::Transistor {
            collector: NodeId(0),
            base: node(base.0),
            emitter: NodeId(0),
            model,
        };
        self.part(element, collector, emitter)
    }

    /// Puts a field-effect transistor between three nets: drain, gate and
    /// source. Its current and voltage are those from drain to source.
    pub fn field(
        &mut self,
        model: FieldModel,
        [drain, gate, source]: [NetId; 3],
    ) -> Result<PartId, BenchError> {
        if gate.0 >= self.nets.len() {
            return Err(BenchError::UnknownPin);
        }
        let element = Element::Field {
            drain: NodeId(0),
            gate: node(gate.0),
            source: NodeId(0),
            model,
        };
        self.part(element, drain, source)
    }

    /// The node a net is, for what joins more than two: see [`Bench::whole`].
    pub fn node(&self, net: NetId) -> Result<NodeId, BenchError> {
        let is_known = net.0 < self.nets.len();
        is_known.then(|| node(net.0)).ok_or(BenchError::UnknownPin)
    }

    /// Puts a part that says its own nodes, each as [`Bench::node`] tells it.
    pub fn whole(&mut self, element: Element) -> Result<PartId, BenchError> {
        let (from, to) = element.nodes();
        let highest = element.others().chain([from, to]).map(|node| node.0).max();
        if highest.is_none_or(|highest| highest as usize >= self.nets.len()) {
            return Err(BenchError::UnknownPin);
        }
        self.part(element, NetId(from.0 as usize), NetId(to.0 as usize))
    }

    /// What a part is to the circuit, for another that is told by it.
    pub fn element(&self, part: PartId) -> ElementId {
        element_id(part.0)
    }

    /// Changes what is added to what steers a leg, now: how warm a sensor is.
    pub fn set_aim(&mut self, part: PartId, to: Volt) -> Result<(), BenchError> {
        let known = self.parts.get_mut(part.0).ok_or(BenchError::UnknownPin)?;
        let Element::Steered { steering, .. } = &mut known.element else {
            return Err(BenchError::UnknownPin);
        };
        steering.volts = to;
        if !self.wired {
            return Ok(());
        }
        self.meter()?;
        let change = Change::Aim {
            element: element_id(part.0),
            volts: to,
        };
        self.circuit.change(change).map_err(BenchError::Circuit)?;
        self.touch(self.parts[part.0].element.nodes().0);
        self.settle()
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
        self.meter()?;
        let change = Change::Resistance {
            element: element_id(part.0),
            resistance: to,
        };
        self.circuit.change(change).map_err(BenchError::Circuit)?;
        self.touch(self.parts[part.0].element.nodes().0);
        self.settle()
    }

    /// Lends a resistor to an engine, which says how much it resists by this
    /// number: a contact that a chip closes by itself.
    pub fn lend(&mut self, engine: EngineId, branch: u16, part: PartId) -> Result<(), BenchError> {
        let element = self.parts.get(part.0).map(|part| &part.element);
        if !matches!(element, Some(Element::Resistor { .. })) {
            return Err(BenchError::UnknownPin);
        }
        let slot = self.slots.get_mut(engine.0);
        slot.ok_or(BenchError::UnknownPin)?
            .lent
            .push((branch, part));
        Ok(())
    }

    /// Opens a part now, as one that burned: nothing goes through it. Or makes
    /// it whole again.
    pub fn set_open(&mut self, part: PartId, is_open: bool) -> Result<(), BenchError> {
        let known = self.parts.get_mut(part.0).ok_or(BenchError::UnknownPin)?;
        known.is_open = is_open;
        if !self.wired {
            return Ok(());
        }
        self.meter()?;
        let change = Change::Open {
            element: element_id(part.0),
            is_open,
        };
        self.circuit.change(change).map_err(BenchError::Circuit)?;
        self.touch(self.parts[part.0].element.nodes().0);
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

    /// The current into the base of a transistor now; 0 in any other part.
    pub fn base_current(&self, part: PartId) -> Option<Ampere> {
        self.parts.get(part.0).map(|p| p.base)
    }

    /// The voltage across a part now, from its first terminal to the second.
    pub fn part_voltage(&self, part: PartId) -> Option<Volt> {
        self.parts.get(part.0).map(|p| p.across)
    }

    /// What went through a part, up to now.
    pub fn usage(&self, part: PartId) -> Option<Usage> {
        self.parts.get(part.0).map(|p| p.usage)
    }

    /// Keeps an eye on something, or on several currents added up, from now
    /// on. `limit` is what it should not go over, in amperes or volts.
    pub fn watch(&mut self, what: Vec<Watched>, limit: f64) -> WatchId {
        let id = self.watches.len();
        let mut watch = Watch::new(what, limit);
        watch.since = self.metered;
        self.watches.push(watch);
        if self.wired {
            self.place_watch(id);
        }
        self.wake(id);
        WatchId(id)
    }

    /// What a watch counted since the last time it was taken.
    pub fn take(&mut self, watch: WatchId) -> Option<Tally> {
        let taken = self.watches.get_mut(watch.0)?;
        taken.spend(self.metered);
        let tally = taken.take();
        // The most there is starts again from what there is.
        self.wake(watch.0);
        Some(tally)
    }

    /// Has a watch looked at again before it next counts.
    fn wake(&mut self, watch: usize) {
        if !std::mem::replace(&mut self.watches[watch].is_waking, true) {
            self.waking.push(watch);
        }
    }

    fn wake_all(&mut self) {
        for watch in 0..self.watches.len() {
            self.wake(watch);
        }
    }

    /// Has the pieces a watch looks at wake it when something in them changes.
    fn place_watch(&mut self, id: usize) {
        for what in &self.watches[id].what {
            let node = match *what {
                Watched::Part(part) => self.parts.get(part.0).map(|p| p.element.nodes().0),
                Watched::Pin(engine, pin)
                | Watched::Gives(engine, pin)
                | Watched::Takes(engine, pin) => self.pin(engine, pin).map(|p| p.node),
                Watched::Net(net) => (net.0 < self.nets.len()).then(|| node(net.0)),
            };
            let Some(node) = node else { continue };
            // Where there is no piece, there is nothing that could change.
            let Some(piece) = self.pieces.get_mut(self.circuit.piece(node) as usize) else {
                continue;
            };
            if !piece.watches.contains(&id) {
                piece.watches.push(id);
            }
        }
    }

    /// Has the watches count a stretch of time that ended `before` now. Only
    /// those something changed for look at it again. One that sees nothing
    /// has nothing to add up, and counts how long that was when it is over.
    fn heed(&mut self, span: Span, before: Span) {
        let from = Time::from_ps(self.now.as_ps() - before.as_ps() - span.as_ps());
        while let Some(id) = self.waking.pop() {
            let now = self.watches[id].read(self);
            let watch = &mut self.watches[id];
            watch.is_waking = false;
            watch.turn(now, from);
            let is_adding = watch.is_adding();
            if is_adding != std::mem::replace(&mut watch.was_adding, is_adding) {
                if is_adding {
                    self.adding.push(id);
                } else {
                    self.adding.retain(|adding| *adding != id);
                }
            }
        }
        let seconds = span.as_secs_f64();
        for id in &self.adding {
            self.watches[*id].add(seconds);
        }
    }

    /// Where a pin of an engine is among all of them.
    fn place(&self, engine: EngineId, pin: PinId) -> Option<usize> {
        let (slot, pin) = (self.slots.get(engine.0)?, usize::from(pin.0));
        (pin < slot.count).then_some(slot.first + pin)
    }

    /// Watches a net from now on: every move of its voltage is written down
    /// at its instant, for [`Bench::seen`] to give. It changes nothing in the
    /// circuit.
    pub fn watch_net(&mut self, net: NetId) -> Result<ProbeId, BenchError> {
        if net.0 >= self.nets.len() {
            return Err(BenchError::UnknownPin);
        }
        Ok(self.probe(Point::Net(net)))
    }

    /// Watches a pin, whether it is wired to something or not.
    pub fn watch_pin(&mut self, engine: EngineId, pin: PinId) -> Result<ProbeId, BenchError> {
        self.pin(engine, pin).ok_or(BenchError::UnknownPin)?;
        Ok(self.probe(Point::Pin(engine, pin)))
    }

    fn probe(&mut self, point: Point) -> ProbeId {
        let mut probe = Probe::new(point);
        if self.wired {
            probe.node = self.node_of(point);
            let now = probe.node.and_then(|node| self.circuit.voltage(node));
            probe.jump(self.now, now);
        }
        let free = self.probes.iter().position(Option::is_none);
        let place = free.unwrap_or_else(|| {
            self.probes.push(None);
            self.probes.len() - 1
        });
        self.probes[place] = Some(probe);
        ProbeId(place)
    }

    /// Stops watching a point.
    pub fn unwatch(&mut self, probe: ProbeId) {
        if let Some(place) = self.probes.get_mut(probe.0) {
            *place = None;
        }
    }

    /// Takes what a probe saw since this was last asked, the oldest first. It
    /// is kept until it is taken, however much there is: ask often.
    pub fn seen(&mut self, probe: ProbeId) -> Vec<Moment> {
        let probe = self.probes.get_mut(probe.0).and_then(Option::as_mut);
        probe.map_or_else(Vec::new, Probe::take)
    }

    fn node_of(&self, point: Point) -> Option<NodeId> {
        match point {
            Point::Net(net) => Some(node(net.0)),
            Point::Pin(engine, pin) => self.pin(engine, pin).map(|pin| pin.node),
        }
    }

    fn pin(&self, engine: EngineId, pin: PinId) -> Option<&Pin> {
        self.place(engine, pin).map(|at| &self.pins[at])
    }

    /// Runs everything until `deadline`, inclusive.
    ///
    /// An engine that was told to stop somewhere before ends it there, with
    /// [`BenchError::Paused`]. All the others then got as far, as if that
    /// instant had been the deadline: what comes after is the same as after
    /// a run until then.
    pub fn run_until(&mut self, deadline: Time) -> Result<(), BenchError> {
        let (mut deadline, mut is_paused) = (deadline, false);
        if !self.wired {
            self.wire()?;
        }
        // Between two runs, whoever holds a handle to a part may have set it.
        for slot in &mut self.slots {
            slot.is_stale = true;
        }
        let mut rounds = 0;
        let mut instant = self.now;
        loop {
            let turn = self.turn(deadline);
            let moves = self.circuit.next_event().filter(|at| *at <= deadline);
            if let Some(at) = moves
                && turn.is_none_or(|(_, first, _)| at <= first)
            {
                self.now = at;
                if at > instant {
                    (instant, rounds) = (at, 0);
                }
                rounds += 1;
                if rounds > MAX_ROUNDS_PER_INSTANT {
                    return Err(BenchError::Loop { at });
                }
                self.events += 1;
                self.meter()?;
                self.tell_all()?;
                continue;
            }
            let Some((index, _, limit)) = turn else {
                // The run may end between two moves of the circuit. The pins
                // hear how far it got, however short the runs are, and may
                // have something to do about it.
                self.now = self.now.max(deadline);
                let moved = self.metered < self.now && self.circuit.next_event().is_some();
                self.meter()?;
                if !moved {
                    return if is_paused {
                        Err(BenchError::Paused)
                    } else {
                        Ok(())
                    };
                }
                self.tell_all()?;
                continue;
            };
            let limit = moves.map_or(limit, |at| limit.min(at));
            self.out.clear();
            let slot = &mut self.slots[index];
            slot.is_stale = true;
            let stop = slot.engine.advance(limit, &mut self.out);
            let at = slot.engine.now();
            let stop = match stop {
                Ok(stop) => stop,
                Err(EngineError::Paused) => {
                    // It goes no further, and the rest gets there too.
                    deadline = self.now.max(at.min(limit));
                    is_paused = true;
                    continue;
                }
                Err(error) => return Err(self.failed(index, error)),
            };
            if at > limit || at < self.now {
                return Err(self.broke(index, "advance stays between now and the deadline"));
            }
            if (stop == Stop::Output) == self.out.is_empty() {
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
                self.events += 1;
                self.deliver(index)?;
            }
        }
    }

    /// Who goes next, when, and how far: the engine with the earliest event, up
    /// to the earliest event of any other. Nobody can be surprised by something
    /// that happened in its past.
    fn turn(&mut self, deadline: Time) -> Option<(usize, Time, Time)> {
        let (mut first, mut limit) = (None::<(usize, Time)>, deadline);
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if std::mem::take(&mut slot.is_stale) {
                slot.next = slot.engine.next_event();
            }
            let Some(at) = slot.next.filter(|at| *at <= deadline) else {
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
        for pin in &mut self.pins {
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
        for pin in &self.pins {
            let change = Change::Drive {
                port: pin.port,
                drive: pin.drive,
            };
            self.circuit.change(change).map_err(BenchError::Circuit)?;
        }
        for (index, _) in self.parts.iter().enumerate().filter(|(_, p)| p.is_open) {
            let change = Change::Open {
                element: element_id(index),
                is_open: true,
            };
            self.circuit.change(change).map_err(BenchError::Circuit)?;
        }
        self.wired = true;
        for place in 0..self.probes.len() {
            let point = self.probes[place].as_ref().map(|probe| probe.point);
            let node = point.and_then(|point| self.node_of(point));
            if let Some(probe) = &mut self.probes[place] {
                probe.node = node;
            }
        }
        self.pieces.clear();
        let mut piece_of = |node| {
            let index = self.circuit.piece(node) as usize;
            if index >= self.pieces.len() {
                self.pieces.resize_with(index + 1, Piece::default);
            }
            index
        };
        let pins: Vec<_> = self.pins.iter().map(|p| piece_of(p.node)).collect();
        let parts = self.parts.iter().map(|p| piece_of(p.element.nodes().0));
        let parts: Vec<_> = parts.collect();
        for (index, piece) in pins.into_iter().enumerate() {
            self.pieces[piece].pins.push(index);
        }
        for (index, piece) in parts.into_iter().enumerate() {
            self.pieces[piece].parts.push(index);
        }
        for watch in 0..self.watches.len() {
            self.place_watch(watch);
        }
        self.wake_all();
        self.live.clear();
        self.all = true;
        self.settle()
    }

    /// Takes note that something changed at `node`.
    fn touch(&mut self, node: NodeId) {
        let piece = self.circuit.piece(node) as usize;
        if !self.touched.contains(&piece) {
            self.touched.push(piece);
        }
    }

    /// Puts what an engine just put out on its pins.
    fn deliver(&mut self, index: usize) -> Result<(), BenchError> {
        self.meter()?;
        // Every pin first, then the circuit: the pins of a port change together.
        for at in 0..self.out.len() {
            let (pin, drive) = match self.out[at] {
                Output::Drive { pin, drive } => (pin, drive),
                Output::Resists { branch, resistance } => {
                    self.change(index, branch, resistance)?;
                    continue;
                }
                _ => return Err(self.broke(index, "an output this bench does not know")),
            };
            if !drive.is_valid() {
                return Err(self.broke(index, "a source needs a positive, finite resistance"));
            }
            let Some(place) = self.place(EngineId(index), pin) else {
                return Err(self.broke(index, "output only on declared pins"));
            };
            let pin = &mut self.pins[place];
            pin.drive = drive;
            let (node, port) = (pin.node, pin.port);
            let change = Change::Drive { port, drive };
            self.circuit.change(change).map_err(BenchError::Circuit)?;
            self.touch(node);
        }
        self.settle()
    }

    /// Changes a part that an engine was lent, for the circuit to be solved.
    fn change(&mut self, index: usize, branch: u16, to: Ohm) -> Result<(), BenchError> {
        let lent = self.slots[index].lent.iter();
        let part = lent.copied().find(|(known, _)| *known == branch);
        let Some((_, part)) = part else {
            return Err(self.broke(index, "it changes only what it was lent"));
        };
        if to.0.is_nan() || to.0 <= 0.0 {
            return Err(self.broke(index, "a contact needs a positive resistance"));
        }
        if let Element::Resistor { resistance, .. } = &mut self.parts[part.0].element {
            *resistance = to;
        }
        let change = Change::Resistance {
            element: element_id(part.0),
            resistance: to,
        };
        self.circuit.change(change).map_err(BenchError::Circuit)?;
        self.touch(self.parts[part.0].element.nodes().0);
        Ok(())
    }

    /// Solves the circuit after a change and tells the pins it moved.
    fn settle(&mut self) -> Result<(), BenchError> {
        self.circuit.settle().map_err(BenchError::Circuit)?;
        for probe in self.probes.iter_mut().flatten() {
            let now = probe.node.and_then(|node| self.circuit.voltage(node));
            probe.jump(self.now, now);
        }
        if self.all {
            self.measure_all();
            return self.tell_all();
        }
        let touched = std::mem::take(&mut self.touched);
        let mut order = std::mem::take(&mut self.order);
        order.clear();
        for &piece in &touched {
            self.measure(piece);
            order.extend_from_slice(&self.pieces[piece].pins);
        }
        if touched.len() > 1 {
            order.sort_unstable();
        }
        let told = order.iter().try_for_each(|pin| self.tell(*pin));
        (self.touched, self.order) = (touched, order);
        self.touched.clear();
        told
    }

    /// Brings the circuit to now and counts the energy since the last time. At
    /// rest the currents held until now; on the move they went, near enough,
    /// in a straight line.
    fn meter(&mut self) -> Result<(), BenchError> {
        let span = self.now - self.metered;
        if span.as_ps() == 0 {
            return Ok(());
        }
        let from = std::mem::replace(&mut self.metered, self.now);
        let moving = self.circuit.next_event().is_some();
        self.circuit
            .advance(self.now)
            .map_err(BenchError::Circuit)?;
        if moving {
            let half = Span::from_ps(span.as_ps() / 2);
            let rest = Span::from_ps(span.as_ps() - half.as_ps());
            self.count(span, 0.5);
            // The voltages of the nets are already those of now.
            self.wake_all();
            self.heed(half, rest);
            self.measure_all();
            self.count(span, 0.5);
            self.heed(rest, Span::from_ps(0));
            for probe in self.probes.iter_mut().flatten() {
                let now = probe.node.and_then(|node| self.circuit.voltage(node));
                probe.slide(from, self.now, now);
            }
            // The pins have not heard of it yet.
            self.all = true;
        } else {
            self.count(span, 1.0);
            self.heed(span, Span::from_ps(0));
        }
        Ok(())
    }

    fn count(&mut self, span: Span, share: f64) {
        let seconds = span.as_secs_f64();
        for piece in &self.live {
            let piece = &self.pieces[*piece];
            for &pin in &piece.pins {
                let pin = &mut self.pins[pin];
                let energy = &mut pin.energy;
                energy.delivered.0 += pin.delivers.0 * seconds * share;
                energy.dissipated.0 += pin.dissipates.0 * seconds * share;
            }
            for &part in &piece.parts {
                let part = &mut self.parts[part];
                let usage = &mut part.usage;
                usage.charge.0 += part.current.0 * seconds * share;
                usage.energy.0 += part.takes.0 * seconds * share;
                usage.volt_seconds += part.across.0 * seconds * share;
            }
        }
    }

    fn measure_all(&mut self) {
        for piece in 0..self.pieces.len() {
            self.measure(piece);
        }
    }

    /// Reads the currents of a piece off the circuit.
    fn measure(&mut self, index: usize) {
        let piece = &mut self.pieces[index];
        let mut is_live = false;
        for &pin in &piece.pins {
            let pin = &mut self.pins[pin];
            pin.current = self.circuit.port_current(pin.port);
            (pin.delivers, pin.dissipates) = match (pin.drive, self.circuit.voltage(pin.node)) {
                (Drive::Source { resistance, .. }, Some(voltage)) => {
                    let drop = pin.current * resistance;
                    (voltage * pin.current, drop * pin.current)
                }
                _ => (Watt(0.0), Watt(0.0)),
            };
            is_live |= pin.delivers.0 != 0.0 || pin.dissipates.0 != 0.0;
        }
        for &index in &piece.parts {
            let part = &mut self.parts[index];
            let (a, b) = part.element.nodes();
            part.current = self.circuit.current(element_id(index));
            part.base = self.circuit.base_current(element_id(index));
            part.across = match (self.circuit.voltage(a), self.circuit.voltage(b)) {
                (Some(a), Some(b)) => a - b,
                _ => Volt(0.0),
            };
            part.takes = part.across * part.current;
            is_live |= part.current.0 != 0.0 || part.across.0 != 0.0;
        }
        if is_live != std::mem::replace(&mut piece.is_live, is_live) {
            if is_live {
                self.live.push(index);
            } else {
                self.live.retain(|live| *live != index);
            }
        }
        for at in 0..self.pieces[index].watches.len() {
            self.wake(self.pieces[index].watches[at]);
        }
    }

    fn tell_all(&mut self) -> Result<(), BenchError> {
        self.all = false;
        self.touched.clear();
        (0..self.pins.len()).try_for_each(|pin| self.tell(pin))
    }

    /// Tells a pin its voltage, if it is another.
    fn tell(&mut self, at: usize) -> Result<(), BenchError> {
        let pin = &mut self.pins[at];
        let voltage = self.circuit.voltage(pin.node);
        if voltage == pin.told {
            return Ok(());
        }
        pin.told = voltage;
        let index = pin.slot;
        let slot = &mut self.slots[index];
        let pin = PinId(u16::try_from(at - slot.first).map_err(|_| BenchError::UnknownPin)?);
        slot.is_stale = true;
        let taken = slot.engine.apply(self.now, Input::Pin { pin, voltage });
        taken.map_err(|error| self.failed(index, error))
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
        Element::Coil {
            inductance, series, ..
        } => Element::Coil {
            a: from,
            b: to,
            inductance,
            series,
        },
        Element::Diode { model, .. } => Element::Diode {
            anode: from,
            cathode: to,
            model,
        },
        Element::Transistor { base, model, .. } => Element::Transistor {
            collector: from,
            base,
            emitter: to,
            model,
        },
        Element::Field { gate, model, .. } => Element::Field {
            drain: from,
            gate,
            source: to,
            model,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::{Descriptor, Farad, Fidelity, PinInfo};

    use super::*;

    /// Holds one pin at a voltage from the start, and remembers on the other
    /// all it was told, and when.
    struct Probe {
        descriptor: Descriptor,
        volts: Volt,
        now: Time,
        is_on: bool,
        heard: std::sync::Arc<std::sync::Mutex<Vec<(Time, f64)>>>,
    }

    impl Probe {
        const OUT: PinId = PinId(0);
        const EAR: PinId = PinId(1);

        fn new(volts: f64) -> Self {
            let pin = |name: &str| PinInfo { name: name.into() };
            Self {
                descriptor: Descriptor {
                    name: "probe".into(),
                    fidelity: Fidelity::Behaviour,
                    capabilities: Vec::new(),
                    pins: vec![pin("OUT"), pin("EAR")],
                },
                volts: Volt(volts),
                now: Time::ZERO,
                is_on: false,
                heard: std::sync::Arc::default(),
            }
        }
    }

    impl Engine for Probe {
        fn descriptor(&self) -> &Descriptor {
            &self.descriptor
        }

        fn now(&self) -> Time {
            self.now
        }

        fn next_event(&self) -> Option<Time> {
            (!self.is_on).then_some(self.now)
        }

        fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
            if self.is_on {
                self.now = deadline;
                return Ok(Stop::Deadline);
            }
            self.is_on = true;
            out.push(Output::Drive {
                pin: Self::OUT,
                drive: Drive::Source {
                    voltage: self.volts,
                    resistance: Ohm(25.0),
                },
            });
            Ok(Stop::Output)
        }

        fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
            self.now = at;
            if let Input::Pin {
                pin: Self::EAR,
                voltage: Some(volts),
            } = input
            {
                self.heard.lock().unwrap().push((at, volts.0));
            }
            Ok(())
        }

        fn reset(&mut self) {
            (self.now, self.is_on) = (Time::ZERO, false);
        }
    }

    /// 5 V through 10 kΩ into a capacitor, run in slices: what the pin on it
    /// was told.
    fn charged(farads: f64, slice: Span, until: Span) -> Vec<(Time, f64)> {
        let mut bench = Bench::new();
        let probe = Probe::new(5.0);
        let heard = probe.heard.clone();
        let ground = Probe::new(0.0);
        let (probe, ground) = (bench.add(probe), bench.add(ground));
        let [top, middle, low] = ["top", "middle", "low"].map(|name| bench.net(name));
        bench.connect(top, probe, Probe::OUT).unwrap();
        bench.connect(middle, probe, Probe::EAR).unwrap();
        bench.connect(low, ground, Probe::OUT).unwrap();
        let (a, b) = (NodeId(0), NodeId(0));
        let resistance = Ohm(9_950.0);
        bench
            .part(Element::Resistor { a, b, resistance }, top, middle)
            .unwrap();
        let capacitance = Farad(farads);
        bench
            .part(Element::Capacitor { a, b, capacitance }, middle, low)
            .unwrap();
        let end = Time::ZERO + until;
        while bench.now() < end {
            bench.run_until((bench.now() + slice).min(end)).unwrap();
        }
        // The ground comes a moment after the rest: both at time zero.
        let mut heard = heard.lock().unwrap().clone();
        heard.retain(|(at, _)| *at > Time::ZERO);
        heard
    }

    #[test]
    fn a_pin_hears_a_slow_voltage_move_however_short_the_runs() {
        let paper = |at: Time| 5.0 * (1.0 - libm::exp(-(at - Time::ZERO).as_secs_f64() / 0.1));
        for slice in [Span::from_us(250), Span::from_ms(1), Span::from_ms(300)] {
            let heard = charged(1e-5, slice, Span::from_ms(300));
            assert!(heard.len() > 20, "{} at {slice:?}", heard.len());
            let mut last = 0.0;
            for (at, volts) in heard {
                // The ground gives a little too: 12.5 mV at the start.
                assert!((volts - paper(at)).abs() < 0.02, "{volts} V at {at:?}");
                // It never moves far without a word.
                assert!(volts - last < 0.15, "from {last} V to {volts} V");
                last = volts;
            }
            assert!((last - paper(Time::ZERO + Span::from_ms(300))).abs() < 0.15);
        }
    }

    /// Closes the part it was lent as number 7 after a microsecond, and says
    /// what it resists.
    struct Hand(Probe, f64);

    impl Engine for Hand {
        fn descriptor(&self) -> &Descriptor {
            self.0.descriptor()
        }

        fn now(&self) -> Time {
            self.0.now
        }

        fn next_event(&self) -> Option<Time> {
            let at = Time::ZERO + Span::from_us(1);
            (!self.0.is_on).then_some(at)
        }

        fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
            let Some(at) = self.next_event().filter(|at| *at <= deadline) else {
                self.0.now = deadline;
                return Ok(Stop::Deadline);
            };
            (self.0.now, self.0.is_on) = (at, true);
            out.push(Output::Resists {
                branch: 7,
                resistance: Ohm(self.1),
            });
            Ok(Stop::Output)
        }

        fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
            self.0.apply(at, input)
        }

        fn reset(&mut self) {
            self.0.reset();
        }
    }

    #[test]
    fn a_part_that_is_lent_changes_when_who_has_it_says() {
        let closes = |number, ohms| {
            let mut bench = Bench::new();
            let (top, ground) = (bench.add(Probe::new(5.0)), bench.add(Probe::new(0.0)));
            let hand = Hand(Probe::new(0.0), ohms);
            let heard = hand.0.heard.clone();
            let hand = bench.add(hand);
            let [high, middle, low] = ["high", "middle", "low"].map(|name| bench.net(name));
            bench.connect(high, top, Probe::OUT).unwrap();
            bench.connect(low, ground, Probe::OUT).unwrap();
            bench.connect(middle, hand, Probe::EAR).unwrap();
            let (a, b) = (NodeId(0), NodeId(0));
            let [contact, load] = [1e9, 950.0].map(|ohms| {
                let resistance = Ohm(ohms);
                Element::Resistor { a, b, resistance }
            });
            let contact = bench.part(contact, high, middle).unwrap();
            bench.part(load, middle, low).unwrap();
            bench.lend(hand, number, contact).unwrap();
            bench.run_until(Time::ZERO + Span::from_us(5))?;
            let heard = heard.lock().unwrap().clone();
            Ok::<_, BenchError>(heard)
        };
        let heard = closes(7, 1_000.0).unwrap();
        // 5 V over 25 + 1000 + 950 + 25 Ω, at that very moment.
        let (at, volts) = heard[heard.len() - 1];
        assert_eq!(at, Time::ZERO + Span::from_us(1));
        assert!((volts - 2.4375).abs() < 1e-3, "{volts}");
        for (number, ohms) in [(6, 1_000.0), (7, 0.0), (7, f64::NAN), (7, -1.0)] {
            assert!(closes(number, ohms).is_err(), "{number} {ohms}");
        }
    }
}
