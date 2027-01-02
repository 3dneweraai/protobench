//! What each part and each pin did over a while, with every pulse in it.

use std::collections::HashMap;

use protobench_contracts::PinId;
use protobench_core::{Bench, EngineId, NetId, PartId, Tally, WatchId, Watched};
use protobench_library::{Branch, Element};

use crate::{Built, Kind, Terminal, build::pin_of};

/// What a pin of the chip takes, in amperes.
pub const PIN_LIMIT: f64 = 0.040;
/// The most volts a pin of the chip stands, fed with 5 V.
pub const PIN_VOLTS: f64 = 5.5;
/// What all the pins of the chip together give, or take, at most, in amperes.
pub const CHIP_LIMIT: f64 = 0.200;
/// The most the board gives all there is on the bench, from a USB port, in
/// amperes: more than that through one part is a short circuit by another
/// name, a button from 5 V to ground or a resistor of an ohm.
pub const SUPPLY_LIMIT: f64 = 0.5;

/// The watches on a project: every part, every way through one that may burn,
/// every pin of the chip something is plugged into.
#[derive(Debug, Default)]
pub(crate) struct Heeds {
    parts: Vec<(WatchId, Vec<WatchId>)>,
    pins: Vec<(Terminal, WatchId, WatchId)>,
    led: Option<WatchId>,
}

/// What a part did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartDid {
    /// The current it took, all its lights together: over its limit, or that
    /// of the board, for as long as it says.
    pub all: Tally,
    /// Each way through it that has a limit.
    pub ways: Vec<Tally>,
}

/// What a pin of the chip did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinDid {
    /// Which.
    pub pin: Terminal,
    /// The current it gave or took, over what a pin takes for as long as it
    /// says.
    pub current: Tally,
    /// Its voltage: on is high.
    pub volts: Tally,
}

/// What went on on the bench over a while.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Did {
    /// Each part, in the order of the project.
    pub parts: Vec<PartDid>,
    /// Each pin of the chip something is plugged into.
    pub pins: Vec<PinDid>,
    /// The LED soldered to the board.
    pub led: Tally,
}

impl Did {
    /// Adds what came right after.
    pub fn add(&mut self, next: &Self) {
        if self.parts.is_empty() && self.pins.is_empty() {
            *self = next.clone();
            return;
        }
        for (part, next) in self.parts.iter_mut().zip(&next.parts) {
            part.all.add(&next.all);
            for (way, next) in part.ways.iter_mut().zip(&next.ways) {
                way.add(next);
            }
        }
        for (pin, next) in self.pins.iter_mut().zip(&next.pins) {
            pin.current.add(&next.current);
            pin.volts.add(&next.volts);
        }
        self.led.add(&next.led);
    }
}

impl Heeds {
    /// Watches the chip, its pins and the LED on its board.
    pub(crate) fn of_chip(
        bench: &mut Bench,
        chip: EngineId,
        pins: &[(Terminal, PinId)],
        nets: &HashMap<Terminal, NetId>,
        led: PartId,
    ) -> Self {
        let mut watch = |what, limit| bench.watch(vec![what], limit);
        let pins = pins.iter().map(|&(terminal, pin)| {
            let current = watch(Watched::Pin(chip, pin), PIN_LIMIT);
            (
                terminal,
                current,
                watch(Watched::Net(nets[&terminal]), f64::INFINITY),
            )
        });
        let pins = pins.collect();
        Self {
            parts: Vec::new(),
            pins,
            led: Some(watch(Watched::Part(led), f64::INFINITY)),
        }
    }

    /// Watches a part, with these branches and what drives its legs. Where it
    /// has no limit of its own, it takes too much when it takes more than what
    /// feeds it `gives`.
    pub(crate) fn part(
        &mut self,
        bench: &mut Bench,
        kind: Kind,
        branches: &[PartId],
        engine: Option<EngineId>,
        gives: f64,
    ) {
        let is_pushed = |way: &Branch| way.is == Element::Pushes;
        let limit = kind.limit().unwrap_or(gives);
        let all = bench.watch(taken(kind, branches, engine), limit);
        let one = |what| bench.watch(vec![what], limit);
        let package = kind.package();
        let is_coded = engine.is_some() && package.branches.iter().any(is_pushed);
        // Its lights, or the first way through it: but what its code pulls is
        // told by what its legs give, in the order of that and each once.
        let count = if is_coded { 0 } else { kind.lights().max(1) };
        let mut ways: Vec<Watched> = Vec::new();
        if let Some(engine) = engine.filter(|_| is_coded) {
            let given = package.ways(is_pushed).into_iter().map(|(_, to)| to);
            let given = given.filter(|leg| package.legs[*leg].pushes);
            ways.extend(given.map(|leg| Watched::Pin(engine, pin_of(leg))));
        }
        // And each side of a leg that is steered.
        let laid = package.branches.iter().filter(|way| way.is.is_laid());
        let each = laid.zip(branches).enumerate();
        let each = each.filter(|(n, (way, _))| *n < count || way.is.is_steered());
        ways.extend(each.map(|(_, (_, part))| Watched::Part(*part)));
        if package.is_store() {
            // The rush that fills it is over before anything warms.
            ways.clear();
        }
        let ways = ways.into_iter().map(one).collect();
        self.parts.push((all, ways));
    }
}

/// The ways that add up to the current of a part, the same ones as in
/// [`Built::current`]: one that its code pushes is no piece of the circuit, and
/// its current is that of a pin.
fn taken(kind: Kind, branches: &[PartId], engine: Option<EngineId>) -> Vec<Watched> {
    let package = kind.package();
    let mut on_bench = branches.iter();
    let ways = package.branches.iter().zip(&package.ends);
    let ways = ways.map(|(branch, &(from, to))| match branch.is {
        // Nobody counts it over time.
        Element::Base => None,
        Element::Pushes if package.legs[to].pushes => Some(Watched::Gives(engine?, pin_of(to))),
        Element::Pushes => Some(Watched::Takes(engine?, pin_of(from))),
        _ => on_bench.next().map(|part| Watched::Part(*part)),
    });
    ways.take(kind.taking()).flatten().collect()
}

impl Built {
    /// What went on on the bench since the last time this was asked, which
    /// begins to count again.
    pub(crate) fn count(&mut self) -> Did {
        let bench = &mut self.bench;
        let mut take = |watch: &WatchId| bench.take(*watch).unwrap_or_default();
        let heeds = &self.heeds;
        let part = |(all, ways): &(WatchId, Vec<WatchId>)| PartDid {
            all: take(all),
            ways: ways.iter().map(&mut take).collect(),
        };
        let parts = heeds.parts.iter().map(part).collect();
        let pin = |(pin, current, volts): &(Terminal, WatchId, WatchId)| PinDid {
            pin: *pin,
            current: take(current),
            volts: take(volts),
        };
        let did = Did {
            parts,
            pins: heeds.pins.iter().map(pin).collect(),
            led: heeds.led.as_ref().map(take).unwrap_or_default(),
        };
        self.warm(&did);
        did
    }
}
