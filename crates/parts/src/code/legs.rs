//! What listens at the legs of a part for its code, and pulls them for it.
//!
//! It is what makes code in an interpreter fast enough: of all that goes on at
//! its legs, a part is called for what it said it hears.

use std::sync::{Arc, Mutex};

use protobench_contracts::{
    Capability, Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, Stop,
    Time, Unfit, Value, Volt,
};
use protobench_library::{Across, Code, Ear, Fed, OnBus, Threshold};

use super::{Guest, Leave, lock, ps};
use crate::{
    Device, I2c,
    pins::{describe, hear},
};

/// A part on an I²C bus, which hears whole bytes.
#[derive(Debug)]
struct Talk {
    guest: Arc<Mutex<Guest>>,
    /// The address its legs give it now, and the one they did as the bus last
    /// started, which is the one it goes by until the next time.
    wired: u8,
    address: u8,
    /// It is awake above this, in volts.
    least: f64,
}

impl Device for Talk {
    fn started(&mut self) {
        self.address = self.wired;
    }

    fn answers(&self, address: u8) -> bool {
        address == self.address
    }

    fn is_listening(&mut self, at: Time, reads: bool) -> Result<bool, EngineError> {
        let mut guest = lock(&self.guest);
        guest.at(at)?;
        let with = (ps(at), i32::from(reads));
        let answers = guest.call(|calls| calls.answers.as_ref(), with)?;
        // One that says nothing of it always answers.
        Ok(answers.is_none_or(|answers| answers != 0))
    }

    fn called(&mut self, at: Time, reads: bool) -> Result<(), EngineError> {
        let mut guest = lock(&self.guest);
        guest.at(at)?;
        let with = (ps(at), i32::from(reads));
        guest.call(|calls| calls.called.as_ref(), with).map(drop)
    }

    fn take(&mut self, at: Time, byte: u8) -> Result<bool, EngineError> {
        let mut guest = lock(&self.guest);
        guest.at(at)?;
        let with = (ps(at), i32::from(byte));
        let taken = guest.call(|calls| calls.take.as_ref(), with)?;
        Ok(taken.is_some_and(|taken| taken != 0))
    }

    fn give(&mut self, at: Time) -> Result<u8, EngineError> {
        let mut guest = lock(&self.guest);
        guest.at(at)?;
        let given = guest.call(|calls| calls.give.as_ref(), ps(at))?;
        // Of what it answers, the lowest byte.
        Ok(given.map_or(0xff, |given| given.to_le_bytes()[0]))
    }

    fn released(&mut self, at: Time) -> Result<(), EngineError> {
        let mut guest = lock(&self.guest);
        guest.at(at)?;
        guest
            .call(|calls| calls.released.as_ref(), ps(at))
            .map(drop)
    }

    fn least(&self) -> f64 {
        self.least
    }

    // That power came or went is told by what listens at all its legs, and
    // what they give its address is asked of them at each change.
    fn reset(&mut self) {}

    // And so is its memory kept, and its address.
    fn snapshot(&self, _: &mut Vec<u8>) -> Result<(), EngineError> {
        Ok(())
    }

    fn rewind(&mut self, _: &mut &[u8]) -> Result<(), EngineError> {
        Ok(())
    }
}

/// The pulses of a burst that is not over.
#[derive(Debug)]
struct Burst {
    leg: usize,
    high: Threshold,
    rests: Span,
    is_high: bool,
    since: Time,
    /// Those not told yet, in picoseconds, and whether some were.
    pulses: Vec<u64>,
    is_open: bool,
}

/// Which legs something holds, for a part that hears it.
#[derive(Debug, Default)]
struct Holds {
    /// The legs it hears that of.
    of: Vec<usize>,
    /// Those that something holds now, and those the part knows of: a mask
    /// each. One that is not fed knows of none.
    now: u64,
    told: u64,
}

/// All that listens at the legs of a part, and what pulls them.
#[derive(Debug)]
pub(super) struct Legs {
    descriptor: Descriptor,
    guest: Arc<Mutex<Guest>>,
    fed: Option<Fed>,
    after: Span,
    /// How far from where it should a leg may be, in volts.
    hair: f64,
    levels: Vec<(usize, Threshold)>,
    volts_of: Vec<usize>,
    /// The voltages it hears leave where they are nothing to it, and when one
    /// of its legs last moved, until it is woken for that.
    leaves: Vec<Across>,
    moved: Option<Time>,
    holds: Holds,
    volts: Vec<f64>,
    is_fed: bool,
    /// The legs that are high, of those it hears the level of.
    high: u64,
    /// The legs it hears the step between, how much one is, and the voltage
    /// between them at the last.
    step: Option<([usize; 2], f64)>,
    was: f64,
    burst: Option<Burst>,
    bus: Option<(OnBus, I2c<Talk>)>,
    /// The contacts it closes by itself, and what each resists, as the bench
    /// knows: 0 for one it was never told of.
    closes: Vec<(usize, f64)>,
    /// What each leg does, as the bench knows, and when what it should do last
    /// changed.
    shown: Vec<Drive>,
    changed: Time,
    now: Time,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn span(seconds: f64) -> Span {
    Span::from_ps((seconds * 1e12).round() as u64)
}

/// What the legs of a part do, given what its code says and their voltages.
fn wanted(guest: &Guest, volts: &[f64], is_fed: bool, leg: usize) -> Drive {
    let pull = guest.pulls.get(leg).copied().unwrap_or_default();
    let to = pull.to.and_then(|to| volts.get(to));
    match to {
        // With nothing to feed it, it holds nothing.
        Some(to) if is_fed => Drive::Source {
            voltage: Volt(to + pull.plus),
            resistance: Ohm(pull.ohms),
        },
        _ => Drive::HighZ,
    }
}

/// Whether a leg that does this has to move to do what is wanted of it. One
/// that is off by less than a hair stays: each move solves the circuit.
fn is_off(shown: Drive, wanted: Drive, hair: f64) -> bool {
    match (shown, wanted) {
        (
            Drive::Source {
                voltage: is,
                resistance: by,
            },
            Drive::Source {
                voltage,
                resistance,
            },
        ) if by == resistance && (is.0 - voltage.0).abs() < hair => false,
        _ => shown != wanted,
    }
}

impl Legs {
    pub(super) fn new(guest: Arc<Mutex<Guest>>, code: &'static Code, legs: usize) -> Self {
        let mut descriptor = describe(&lock(&guest).id, &vec![""; legs]);
        for (n, pin) in descriptor.pins.iter_mut().enumerate() {
            pin.name = (n + 1).to_string();
        }
        let mut all = Self {
            descriptor,
            fed: code.fed,
            after: span(code.after),
            hair: code.hair,
            levels: Vec::new(),
            volts_of: Vec::new(),
            leaves: Vec::new(),
            moved: None,
            holds: Holds::default(),
            volts: vec![0.0; legs],
            is_fed: code.fed.is_none(),
            high: 0,
            step: None,
            was: 0.0,
            burst: None,
            bus: None,
            closes: code.at_once.iter().map(|branch| (*branch, 0.0)).collect(),
            shown: vec![Drive::HighZ; legs],
            changed: Time::ZERO,
            now: Time::ZERO,
            guest,
        };
        for ear in &code.hears {
            match *ear {
                Ear::Level { leg, at } => all.levels.push((leg, at)),
                Ear::Step { legs, volts } => all.step = Some((legs, volts)),
                Ear::Volts { leg } => all.volts_of.push(leg),
                Ear::Leaves(across) => all.leaves.push(across),
                Ear::Held { leg } => all.holds.of.push(leg),
                Ear::Pulses { leg, at, rests } => {
                    all.burst = Some(Burst {
                        leg,
                        high: at,
                        rests: span(rests),
                        is_high: false,
                        since: Time::ZERO,
                        pulses: Vec::new(),
                        is_open: false,
                    });
                }
                Ear::I2c(ref bus) => {
                    all.descriptor.capabilities.push(Capability::I2c);
                    let talk = Talk {
                        guest: Arc::clone(&all.guest),
                        wired: bus.address,
                        address: bus.address,
                        least: code.fed.map_or(0.0, |fed| fed.volts),
                    };
                    let name = all.descriptor.name.clone();
                    all.bus = Some((bus.clone(), I2c::new(&name, talk)));
                }
            }
        }
        all
    }

    /// The voltage of a leg from that of its ground.
    fn above(&self, leg: usize) -> f64 {
        self.volts[leg] - self.fed.map_or(0.0, |fed| self.volts[fed.against])
    }

    fn supply(&self) -> f64 {
        self.fed.map_or(0.0, |fed| self.above(fed.by))
    }

    /// The legs that are high now.
    fn levels(&self) -> u64 {
        let supply = self.supply();
        let high = self.levels.iter().filter(|(leg, at)| {
            let was = self.high >> leg & 1 == 1;
            at.is_high(self.above(*leg), supply, was)
        });
        high.fold(0, |all, (leg, _)| all | 1 << leg)
    }

    /// Writes where the voltages it hears leave are now.
    fn tell_leaves(&self, guest: &mut Guest) {
        for (leave, across) in guest.leaves.iter_mut().zip(&self.leaves) {
            leave.is = match *across {
                Across::Leg(leg) => self.above(leg),
                Across::Legs([one, other]) => self.volts[one] - self.volts[other],
                Across::Pull(leg) => match self.shown[leg] {
                    Drive::Source { voltage, .. } => voltage.0 - self.volts[leg],
                    Drive::HighZ => 0.0,
                },
            };
        }
    }

    /// Since when a voltage is where it is something to it, if one is. That is
    /// known once all that moves at a time has.
    fn left(&self, guest: &Guest) -> Option<Time> {
        let left = self.is_fed && guest.leaves.iter().any(Leave::is_left);
        self.moved.filter(|_| left)
    }

    /// Whether a contact it closes by itself is not as it says.
    #[allow(clippy::float_cmp)]
    fn is_ajar(&self, guest: &Guest) -> bool {
        let mut closes = self.closes.iter();
        closes.any(|(branch, told)| guest.ohms(*branch) != *told)
    }

    /// Whether what a leg does is not what it should.
    fn is_behind(&self, guest: &Guest) -> bool {
        let shown = self.shown.iter().enumerate();
        guest.is_driving
            && shown.into_iter().any(|(leg, shown)| {
                let wanted = wanted(guest, &self.volts, self.is_fed, leg);
                is_off(*shown, wanted, self.hair)
            })
    }

    /// Takes note of when what its legs should do changes, from `before`.
    fn note(&mut self, before: &[Drive], at: Time) {
        let guest = lock(&self.guest);
        let is_other = |(leg, before): (usize, &Drive)| {
            wanted(&guest, &self.volts, self.is_fed, leg) != *before
        };
        let changed = guest.is_driving && before.iter().enumerate().any(is_other);
        drop(guest);
        if changed {
            self.changed = at;
        }
    }

    /// What its legs should do now, for one whose legs take a while to do it.
    fn wants(&self) -> Vec<Drive> {
        if self.after == Span::from_ps(0) {
            // They move as soon as they should: since when is nothing to ask.
            return Vec::new();
        }
        let guest = lock(&self.guest);
        let want = |leg| wanted(&guest, &self.volts, self.is_fed, leg);
        if guest.is_driving {
            (0..self.volts.len()).map(want).collect()
        } else {
            vec![Drive::HighZ; self.volts.len()]
        }
    }

    /// When the burst that is on is over, if the wire stays as it is.
    fn rests_at(&self) -> Option<Time> {
        let burst = self.burst.as_ref()?;
        let waits = !burst.is_high && (burst.is_open || !burst.pulses.is_empty());
        waits.then(|| burst.since + burst.rests)
    }

    /// Tells the pulses there are.
    fn tell(&mut self, at: Time, rests: bool) -> Result<(), EngineError> {
        let Some(burst) = &mut self.burst else {
            return Ok(());
        };
        let told = lock(&self.guest).burst(at, &burst.pulses, rests);
        burst.pulses.clear();
        burst.is_open = !rests;
        told
    }

    /// The leg behind a pin of the bus.
    fn leg_of(&self, pin: PinId) -> PinId {
        match &self.bus {
            Some((bus, _)) if pin == I2c::<Talk>::SDA => {
                PinId(u16::try_from(bus.sda).unwrap_or(u16::MAX))
            }
            _ => pin,
        }
    }

    /// Hears a change on a leg.
    fn hears(&mut self, at: Time, leg: usize) -> Result<(), EngineError> {
        let is_fed = self.fed.is_none_or(|fed| self.supply() > fed.volts);
        let turned = is_fed != std::mem::replace(&mut self.is_fed, is_fed);
        let levels = if is_fed { self.levels() } else { 0 };
        let heard = levels ^ std::mem::replace(&mut self.high, levels);
        if !self.leaves.is_empty() {
            self.moved = Some(at);
        }
        {
            let mut guest = lock(&self.guest);
            guest.volts[..self.volts.len()].copy_from_slice(&self.volts);
            guest.levels = levels;
            self.tell_leaves(&mut guest);
            if turned || (is_fed && heard != 0) {
                guest.at(at)?;
            }
            if turned {
                let with = (ps(at), i32::from(is_fed));
                guest.call(|calls| calls.fed.as_ref(), with)?;
            } else if is_fed && heard != 0 {
                // A mask of 40 legs at most.
                let with = (ps(at), heard.cast_signed());
                guest.call(|calls| calls.heard.as_ref(), with)?;
            }
            // One with no such ear holds none.
            let holds = if is_fed { self.holds.now } else { 0 };
            let changed = holds ^ std::mem::replace(&mut self.holds.told, holds);
            for leg in self.holds.of.iter().filter(|_| is_fed && changed != 0) {
                if changed >> leg & 1 == 1 {
                    guest.at(at)?;
                    let is_held = i32::from(holds >> leg & 1 == 1);
                    let with = (ps(at), i32::try_from(*leg).unwrap_or(-1), is_held);
                    guest.call(|calls| calls.held.as_ref(), with)?;
                }
            }
            if is_fed && self.volts_of.contains(&leg) {
                guest.at(at)?;
                let with = (ps(at), i32::try_from(leg).unwrap_or(-1));
                guest.call(|calls| calls.moved.as_ref(), with)?;
            }
            if let Some(([one, other], least)) = self.step {
                let across = self.volts[one] - self.volts[other];
                if (across - self.was).abs() >= least {
                    self.was = across;
                    guest.at(at)?;
                    guest.call(|calls| calls.stepped.as_ref(), (ps(at), across))?;
                }
            }
        }
        self.pulse(at)?;
        let half = self.supply() / 2.0;
        let ground = self.fed.map_or(0.0, |fed| self.volts[fed.against]);
        if let Some((bus, talk)) = &mut self.bus {
            if !bus.adds.is_empty() {
                let is_high = |leg: usize| self.volts[leg] - ground > half;
                talk.device_mut().wired = bus.address_with(is_high);
            }
            let fed = self.fed.map(|fed| (fed.by, fed.against));
            let pin = match leg {
                leg if leg == bus.sda => Some(I2c::<Talk>::SDA),
                leg if leg == bus.scl => Some(I2c::<Talk>::SCL),
                leg => fed.and_then(|(by, against)| {
                    let ground = (leg == against).then_some(I2c::<Talk>::GND);
                    ground.or((leg == by).then_some(I2c::<Talk>::VCC))
                }),
            };
            if let Some(pin) = pin {
                let voltage = Some(Volt(self.volts[leg]));
                talk.apply(at, Input::Pin { pin, voltage })?;
            }
        }
        Ok(())
    }

    /// Hears the wire of the pulses.
    fn pulse(&mut self, at: Time) -> Result<(), EngineError> {
        let Some(burst) = &self.burst else {
            return Ok(());
        };
        if !self.is_fed {
            if let Some(burst) = &mut self.burst {
                burst.pulses.clear();
                (burst.is_high, burst.is_open, burst.since) = (false, false, at);
            }
            return Ok(());
        }
        let high = burst
            .high
            .is_high(self.above(burst.leg), self.supply(), burst.is_high);
        if high == burst.is_high {
            return Ok(());
        }
        let long = (at - burst.since).as_ps();
        if let Some(burst) = &mut self.burst {
            (burst.is_high, burst.since) = (high, at);
            if high {
                return Ok(());
            }
            burst.pulses.push(long);
            if burst.pulses.len() < lock(&self.guest).pulses().1 {
                return Ok(());
            }
        }
        // There is no room for more.
        self.tell(at, false)
    }
}

impl Engine for Legs {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        let guest = lock(&self.guest);
        let pulls = self.is_behind(&guest).then(|| self.changed + self.after);
        let wakes = guest.wakes;
        let left = self.left(&guest);
        let now = self.now.max(guest.reached);
        let ajar = self.is_ajar(&guest).then_some(now);
        drop(guest);
        let bus = self.bus.as_ref().and_then(|(_, talk)| talk.next_event());
        let all = [ajar, pulls, wakes, left, bus, self.rests_at()];
        all.into_iter().flatten().min().map(|at| at.max(now))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while let Some(at) = self.next_event().filter(|at| *at <= deadline) {
            self.now = at;
            if let Some((_, talk)) = &mut self.bus
                && talk.next_event().is_some_and(|moves| moves <= at)
            {
                let first = out.len();
                talk.advance(at, out)?;
                for one in &mut out[first..] {
                    if let Output::Drive { pin, .. } = one {
                        *pin = self.leg_of(*pin);
                    }
                }
                if out.len() > first {
                    return Ok(Stop::Output);
                }
                continue;
            }
            let mut guest = lock(&self.guest);
            if self.is_ajar(&guest) {
                for (branch, told) in &mut self.closes {
                    let ohms = guest.ohms(*branch);
                    // The same number, to the last bit, is nothing to tell.
                    #[allow(clippy::float_cmp)]
                    if ohms != std::mem::replace(told, ohms) {
                        out.push(Output::Resists {
                            branch: u16::try_from(*branch).unwrap_or(u16::MAX),
                            resistance: Ohm(ohms),
                        });
                    }
                }
                return Ok(Stop::Output);
            }
            if self.left(&guest).is_some() {
                drop(guest);
                self.moved = None;
                let before = self.wants();
                lock(&self.guest).wake(at)?;
                self.note(&before, at);
                continue;
            }
            if self.is_behind(&guest) && self.changed + self.after <= at {
                for (leg, shown) in self.shown.iter_mut().enumerate() {
                    let drive = wanted(&guest, &self.volts, self.is_fed, leg);
                    if is_off(*shown, drive, self.hair) {
                        *shown = drive;
                        let pin = PinId(u16::try_from(leg).unwrap_or(u16::MAX));
                        out.push(Output::Drive { pin, drive });
                    }
                }
                // What its legs make of that is still to come.
                self.moved = None;
                self.tell_leaves(&mut guest);
                return Ok(Stop::Output);
            }
            drop(guest);
            let before = self.wants();
            if self.rests_at().is_some_and(|rests| rests <= at) {
                self.tell(at, true)?;
            } else {
                lock(&self.guest).wake(at)?;
            }
            self.note(&before, at);
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        if self.rests_at().is_some_and(|rests| rests <= at) {
            self.tell(at, true)?;
        }
        self.now = at;
        let before = self.wants();
        let leg = hear(&mut self.volts, input)?;
        if self.holds.of.contains(&leg) {
            let is_held = matches!(
                input,
                Input::Pin {
                    voltage: Some(_),
                    ..
                }
            );
            self.holds.now = self.holds.now & !(1 << leg) | u64::from(is_held) << leg;
        }
        self.hears(at, leg)?;
        self.note(&before, at);
        Ok(())
    }

    fn reset(&mut self) {
        let legs = self.volts.len();
        self.volts.fill(0.0);
        self.is_fed = self.fed.is_none();
        (self.high, self.was, self.moved) = (0, 0.0, None);
        (self.holds.now, self.holds.told) = (0, 0);
        if let Some(burst) = &mut self.burst {
            burst.pulses.clear();
            (burst.is_high, burst.is_open, burst.since) = (false, false, Time::ZERO);
        }
        if let Some((_, talk)) = &mut self.bus {
            talk.reset();
        }
        self.closes.iter_mut().for_each(|(_, told)| *told = 0.0);
        self.shown = vec![Drive::HighZ; legs];
        (self.changed, self.now) = (Time::ZERO, Time::ZERO);
        let mut guest = lock(&self.guest);
        guest.volts.fill(0.0);
        guest.levels = 0;
        self.tell_leaves(&mut guest);
        // It started once: it does again.
        let _ = guest.restart();
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        self.volts.to_state(to);
        self.is_fed.to_state(to);
        self.high.to_state(to);
        self.was.to_state(to);
        if let Some(burst) = &self.burst {
            burst.is_high.to_state(to);
            burst.since.to_state(to);
            burst.pulses.to_state(to);
            burst.is_open.to_state(to);
        }
        if let Some((_, talk)) = &self.bus {
            talk.snapshot(to)?;
        }
        // The state of one that does not hear it is what it always was.
        if !self.holds.of.is_empty() {
            self.holds.now.to_state(to);
            self.holds.told.to_state(to);
        }
        if !self.leaves.is_empty() {
            self.moved.to_state(to);
        }
        for (_, told) in &self.closes {
            told.to_state(to);
        }
        if let Some((_, talk)) = self.bus.as_ref().filter(|(bus, _)| !bus.adds.is_empty()) {
            talk.device().wired.to_state(to);
            talk.device().address.to_state(to);
        }
        self.shown.to_state(to);
        self.changed.to_state(to);
        self.now.to_state(to);
        Ok(())
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        let legs = self.volts.len();
        self.volts = Value::from_state(from)?;
        self.is_fed = Value::from_state(from)?;
        self.high = Value::from_state(from)?;
        self.was = Value::from_state(from)?;
        if let Some(burst) = &mut self.burst {
            burst.is_high = Value::from_state(from)?;
            burst.since = Value::from_state(from)?;
            burst.pulses = Value::from_state(from)?;
            burst.is_open = Value::from_state(from)?;
        }
        if let Some((_, talk)) = &mut self.bus {
            talk.rewind(from)?;
        }
        if !self.holds.of.is_empty() {
            self.holds.now = Value::from_state(from)?;
            self.holds.told = Value::from_state(from)?;
        }
        if !self.leaves.is_empty() {
            self.moved = Value::from_state(from)?;
        }
        for (_, told) in &mut self.closes {
            *told = Value::from_state(from)?;
        }
        if let Some((_, talk)) = self.bus.as_mut().filter(|(bus, _)| !bus.adds.is_empty()) {
            talk.device_mut().wired = Value::from_state(from)?;
            talk.device_mut().address = Value::from_state(from)?;
        }
        self.shown = Value::from_state(from)?;
        self.changed = Value::from_state(from)?;
        self.now = Value::from_state(from)?;
        if self.volts.len() != legs || self.shown.len() != legs {
            return Err(Unfit.into());
        }
        // The memory of its code is kept by whoever has the part.
        let mut guest = lock(&self.guest);
        guest.volts[..legs].copy_from_slice(&self.volts);
        guest.levels = self.high;
        guest.reached = self.now;
        self.tell_leaves(&mut guest);
        Ok(())
    }
}
