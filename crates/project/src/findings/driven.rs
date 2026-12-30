//! A generator on a point that something else drives too.

use protobench_engine_avr::Reads;

use super::{Search, Severity, Trouble};
use crate::{PIN_LIMIT, Terminal};

/// What drives a pin of the board or of a part, about: its resistance.
const PIN: f64 = 25.0;
const SUPPLY: f64 = 5.0;

impl Search<'_> {
    /// Generators against pins, parts, the supply and each other.
    pub(super) fn generators(&mut self) {
        let wiring = &self.wiring;
        let project = wiring.project;
        let does = |pin: Terminal| wiring.facts.map(|facts| facts.pin(pin)).unwrap_or_default();
        // One that a program also listens to is let go of in turns.
        let pushes = |pin: &Terminal| does(*pin).is_output && does(*pin).reads != Reads::Yes;
        let mut found = Vec::new();
        for (n, &(net, generator, at)) in wiring.generators.iter().enumerate() {
            let own = wiring.outputs.iter().filter(|(on, ..)| *on == net);
            let own: Vec<(usize, usize)> = own.map(|(_, part, leg)| (*part, *leg)).collect();
            let mut ends: Vec<Terminal> = wiring.pins_on(net).filter(pushes).collect();
            let legs = own.iter();
            ends.extend(
                legs.filter_map(|(part, leg)| project.parts[*part].legs.get(*leg).copied()),
            );
            if net == wiring.five {
                ends.push(Terminal::Five);
            } else if net == wiring.ground {
                ends.push(Terminal::Ground);
            }
            // Of two generators the first tells of both.
            let mut later = wiring.generators[n + 1..].iter();
            let other = later.find(|(on, other, _)| *on == net && *other != generator);
            let other = other.map(|(_, other, _)| *other);
            if ends.is_empty() && other.is_none() {
                continue;
            }
            if ends.is_empty() {
                ends.push(at);
            }
            let most = SUPPLY / (project.generators[generator].ohms + PIN);
            let severity = if most > PIN_LIMIT {
                Severity::Breaks
            } else {
                Severity::Fails
            };
            let mut parts: Vec<usize> = own.into_iter().map(|(part, _)| part).collect();
            parts.dedup();
            let trouble = Trouble::GeneratorFights { generator, other };
            found.push((severity, trouble, parts, ends));
        }
        for (severity, trouble, parts, ends) in found {
            self.add(severity, trouble, parts, ends);
        }
    }
}
