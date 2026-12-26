use std::fmt;

use protobench_contracts::{
    Ampere, Drive, Engine, EngineError, Input, Joule, Output, PinId, Stop, Time, Volt,
};

use crate::solve;

/// Rounds allowed at one instant before the bench calls it a loop. Two parts
/// wired to flip each other with no delay would otherwise never end.
const MAX_ROUNDS_PER_INSTANT: u32 = 10_000;

/// An engine on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EngineId(usize);

/// A net on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetId(usize);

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

#[derive(Default, Clone)]
struct Pin {
    drive: Drive,
    net: Option<usize>,
    current: Ampere,
    energy: PinEnergy,
}

struct Net {
    name: String,
    pins: Vec<(usize, usize)>,
    voltage: Option<Volt>,
    /// Energy is counted up to here.
    since: Time,
}

/// Engines wired together, sharing one simulated time.
#[derive(Default)]
pub struct Bench {
    slots: Vec<Slot>,
    nets: Vec<Net>,
    now: Time,
}

impl fmt::Debug for Bench {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bench")
            .field("now", &self.now)
            .field("engines", &self.slots.len())
            .field("nets", &self.nets.len())
            .finish()
    }
}

impl Bench {
    /// An empty bench, at [`Time::ZERO`].
    pub fn new() -> Self {
        Self::default()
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
        EngineId(self.slots.len() - 1)
    }

    /// Adds a net.
    pub fn net(&mut self, name: impl Into<String>) -> NetId {
        self.nets.push(Net {
            name: name.into(),
            pins: Vec::new(),
            voltage: None,
            since: self.now,
        });
        NetId(self.nets.len() - 1)
    }

    /// Wires a pin to a net.
    pub fn connect(&mut self, net: NetId, engine: EngineId, pin: PinId) -> Result<(), BenchError> {
        let index = usize::from(pin.0);
        if net.0 >= self.nets.len() {
            return Err(BenchError::UnknownPin);
        }
        let slot = self.slots.get_mut(engine.0);
        let pin = slot
            .and_then(|s| s.pins.get_mut(index))
            .ok_or(BenchError::UnknownPin)?;
        if pin.net.is_some() {
            return Err(BenchError::AlreadyConnected);
        }
        pin.net = Some(net.0);
        self.nets[net.0].pins.push((engine.0, index));
        let before = self.nets[net.0].voltage;
        self.settle(net.0)?;
        // Nothing moved for the others, but this pin has never heard of it.
        if before.is_some() && before == self.nets[net.0].voltage {
            self.tell(engine.0, index, before)?;
        }
        Ok(())
    }

    /// The voltage on a net now; `None` when it floats.
    pub fn voltage(&self, net: NetId) -> Option<Volt> {
        self.nets.get(net.0).and_then(|n| n.voltage)
    }

    /// The name a net was given.
    pub fn net_name(&self, net: NetId) -> Option<&str> {
        self.nets.get(net.0).map(|n| n.name.as_str())
    }

    /// The current a pin pushes into its net now.
    pub fn current(&self, engine: EngineId, pin: PinId) -> Option<Ampere> {
        self.pin(engine, pin).map(|p| p.current)
    }

    /// The energy at a pin, up to now.
    pub fn energy(&self, engine: EngineId, pin: PinId) -> Option<PinEnergy> {
        self.pin(engine, pin).map(|p| p.energy)
    }

    fn pin(&self, engine: EngineId, pin: PinId) -> Option<&Pin> {
        self.slots.get(engine.0)?.pins.get(usize::from(pin.0))
    }

    /// Runs everything until `deadline`, inclusive.
    pub fn run_until(&mut self, deadline: Time) -> Result<(), BenchError> {
        let mut out = Vec::new();
        let mut rounds = 0;
        let mut instant = self.now;
        while let Some((index, limit)) = self.turn(deadline) {
            out.clear();
            let slot = &mut self.slots[index];
            let stop = slot.engine.advance(limit, &mut out);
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
        for net in 0..self.nets.len() {
            self.meter(net);
        }
        Ok(())
    }

    /// Who goes next, and how far: the engine with the earliest event, up to
    /// the earliest event of any other. Nobody can be surprised by something
    /// that happened in its past.
    fn turn(&self, deadline: Time) -> Option<(usize, Time)> {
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
        first.map(|(index, _)| (index, limit))
    }

    fn deliver(&mut self, index: usize, out: &[Output]) -> Result<(), BenchError> {
        // Every pin first, then the nets: the pins of a port change together.
        let mut touched = Vec::new();
        let mut loose = Vec::new();
        for output in out {
            let Output::Drive { pin, drive } = *output else {
                return Err(self.broke(index, "an output this bench does not know"));
            };
            if !drive.is_valid() {
                return Err(self.broke(index, "a source needs a positive, finite resistance"));
            }
            let pin = usize::from(pin.0);
            if pin >= self.slots[index].pins.len() {
                return Err(self.broke(index, "output only on declared pins"));
            }
            if let Some(net) = self.slots[index].pins[pin].net {
                self.meter(net);
                if !touched.contains(&net) {
                    touched.push(net);
                }
            } else {
                // Wired to nothing, a pin still reads what it drives.
                loose.push((pin, solve(&[drive]).voltage));
            }
            self.slots[index].pins[pin].drive = drive;
        }
        for (pin, voltage) in loose {
            self.tell(index, pin, voltage)?;
        }
        touched.into_iter().try_for_each(|net| self.settle(net))
    }

    /// Counts the energy since the last change, while the old currents hold.
    fn meter(&mut self, net: usize) {
        let net = &mut self.nets[net];
        let span = self.now - net.since;
        net.since = self.now;
        let Some(voltage) = net.voltage else { return };
        for &(slot, pin) in &net.pins {
            let pin = &mut self.slots[slot].pins[pin];
            if let Drive::Source { resistance, .. } = pin.drive {
                let drop = pin.current * resistance;
                pin.energy.delivered = pin.energy.delivered + voltage * pin.current * span;
                pin.energy.dissipated = pin.energy.dissipated + drop * pin.current * span;
            }
        }
    }

    /// Solves a net again and tells its pins if the voltage moved.
    fn settle(&mut self, net: usize) -> Result<(), BenchError> {
        self.meter(net);
        let pins = self.nets[net].pins.clone();
        let drives: Vec<_> = pins
            .iter()
            .map(|&(s, p)| self.slots[s].pins[p].drive)
            .collect();
        let solved = solve(&drives);
        for (&(slot, pin), current) in pins.iter().zip(solved.currents) {
            self.slots[slot].pins[pin].current = current;
        }
        if solved.voltage == self.nets[net].voltage {
            return Ok(());
        }
        self.nets[net].voltage = solved.voltage;
        pins.into_iter()
            .try_for_each(|(slot, pin)| self.tell(slot, pin, solved.voltage))
    }

    fn tell(&mut self, slot: usize, pin: usize, voltage: Option<Volt>) -> Result<(), BenchError> {
        let pin = PinId(u16::try_from(pin).map_err(|_| BenchError::UnknownPin)?);
        let input = Input::Pin { pin, voltage };
        let taken = self.slots[slot].engine.apply(self.now, input);
        taken.map_err(|error| self.failed(slot, error))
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
