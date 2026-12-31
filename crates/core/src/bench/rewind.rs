//! The state of a whole bench at an instant, as bytes, and the way back to it.

use protobench_contracts::{Element, State, Time, Unfit, Value, state};

use super::{Bench, BenchError, Part, Piece, Pin, PinEnergy, Usage};

state!(value PinEnergy { delivered, dissipated });
state!(value Usage { charge, energy, volt_seconds });
state!(struct Pin {
    drive, told, current, delivers, dissipates, energy,
} leaves { slot, net, node, port });
state!(struct Piece { is_live } leaves { pins, parts, watches });

/// What a bench has, and all of its own but the engines and the circuit.
struct Head {
    /// Engines, pins, nets, parts and watches.
    counts: [usize; 5],
    wired: bool,
    all: bool,
    now: Time,
    metered: Time,
    events: u64,
}
state!(value Head { counts, wired, all, now, metered, events });

impl From<Unfit> for BenchError {
    fn from(_: Unfit) -> Self {
        Self::Unfit
    }
}

impl State for Part {
    fn save(&self, to: &mut Vec<u8>) {
        let Self {
            element,
            across,
            current,
            base,
            takes,
            usage,
            is_open,
        } = self;
        // Of what it is, only this changes.
        if let Element::Resistor { resistance, .. } = element {
            resistance.save(to);
        }
        (*across, *current).save(to);
        (*base, *takes, *usage).save(to);
        is_open.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        if let Element::Resistor { resistance, .. } = &mut self.element {
            resistance.restore(from)?;
        }
        (self.across, self.current) = Value::from_state(from)?;
        (self.base, self.takes, self.usage) = Value::from_state(from)?;
        self.is_open.restore(from)
    }
}

/// Which of them are so.
fn places(all: impl Iterator<Item = bool>) -> Vec<usize> {
    let all = all.enumerate();
    all.filter_map(|(n, is_so)| is_so.then_some(n)).collect()
}

impl Bench {
    fn head(&self) -> Head {
        Head {
            counts: [
                self.slots.len(),
                self.pins.len(),
                self.nets.len(),
                self.parts.len(),
                self.watches.len(),
            ],
            wired: self.wired,
            all: self.all,
            now: self.now,
            metered: self.metered,
            events: self.events,
        }
    }

    /// Appends the state of everything on the bench now: all that decides what
    /// it does from here on, and all that was added up. Taken between two
    /// runs. The same state gives the same bytes, wherever it runs.
    ///
    /// The points being watched are not in it: they are of who looks.
    pub fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), BenchError> {
        let Self {
            slots,
            pins,
            nets: _,
            parts,
            circuit,
            wired,
            pieces,
            // Of a piece that is live, and of a watch that wakes or adds.
            live: _,
            waking: _,
            adding: _,
            // Nothing is under way between two runs.
            touched: _,
            order: _,
            out: _,
            // In the head.
            all: _,
            now: _,
            metered: _,
            events: _,
            watches,
            // Of who looks.
            probes: _,
            rewound: _,
        } = self;
        self.head().save(to);
        for (index, slot) in slots.iter().enumerate() {
            let taken = slot.engine.snapshot(to);
            taken.map_err(|error| self.failed(index, error))?;
        }
        State::save(&pins[..], to);
        State::save(&parts[..], to);
        State::save(&watches[..], to);
        // Before the first run the circuit has nothing in it yet.
        if *wired {
            State::save(&pieces[..], to);
            circuit.snapshot(to).map_err(BenchError::Circuit)?;
        }
        Ok(())
    }

    /// Goes to a state [`Bench::snapshot`] gave, of this bench or of one
    /// built the same way, before or after now, and takes it off the front
    /// of `from`. From there, the same runs with the same inputs in between
    /// do the same, to the last bit.
    ///
    /// Who watches a point starts again there: what was seen and not taken
    /// is of another time.
    pub fn rewind(&mut self, from: &mut &[u8]) -> Result<(), BenchError> {
        let head = Head::from_state(from)?;
        if head.counts != self.head().counts {
            return Err(BenchError::Unfit);
        }
        if head.wired && !self.wired {
            self.wire()?;
        }
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            slot.is_stale = true;
            let gone = slot.engine.rewind(from);
            gone.map_err(|error| self.failed(index, error))?;
        }
        State::restore(&mut self.pins[..], from)?;
        State::restore(&mut self.parts[..], from)?;
        State::restore(&mut self.watches[..], from)?;
        // Not wired then, it is wired again on the next run, from nothing.
        self.wired = head.wired;
        if head.wired {
            State::restore(&mut self.pieces[..], from)?;
            self.circuit.rewind(from).map_err(BenchError::Circuit)?;
        }
        (self.all, self.now, self.metered, self.events) =
            (head.all, head.now, head.metered, head.events);
        self.rewound = (self.rewound.0 + 1, head.now);
        self.touched.clear();
        self.live = places(self.pieces.iter().map(|piece| piece.is_live));
        self.waking = places(self.watches.iter().map(|watch| watch.is_waking));
        self.adding = places(self.watches.iter().map(|watch| watch.was_adding));
        for probe in self.probes.iter_mut().flatten() {
            probe.forget();
            if head.wired {
                let volts = probe.node.and_then(|node| self.circuit.voltage(node));
                probe.jump(self.now, volts);
            }
        }
        Ok(())
    }
}
