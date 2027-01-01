//! What was last done to something, before now: the instruction, the write to
//! a variable, the change of a pin. It is not written down as it happens: the
//! run is done again, from one kept state to the next, the last first, with
//! somebody looking. So it costs a run nothing, and anything can be asked
//! about after it happened.

use protobench_contracts::Time;
use protobench_core::{BenchError, Moment};
use protobench_engine_avr::{AnyAvr, Mark, Trail};

use super::{Built, Spot, Tape};
use crate::Terminal;

/// Below this, in volts, a pin is low, and above the other it is high. Between
/// the two it is what it was, as the chip reads it.
const LOW: f64 = 1.5;
const HIGH: f64 = 3.0;

/// What is looked for in what went by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sought {
    /// Something the chip did.
    Chip(Trail<u32>),
    /// Any of these pins, or of any other points, that went high, went low, or
    /// was let go of.
    Pins(Vec<Terminal>),
}

/// What was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The instruction. It is found as it begins, with nothing of it done.
    Chip(Mark<u32>),
    /// The change of a point. It is found as it is done.
    Pin {
        /// Which.
        pin: Terminal,
        /// When.
        at: Time,
        /// Whether it was high; `None` for one that nothing held.
        before: Option<bool>,
        /// Whether it is high from then on.
        after: Option<bool>,
    },
}

impl Found {
    /// When it was.
    pub fn at(&self) -> Time {
        match self {
            Self::Chip(mark) => mark.at,
            Self::Pin { at, .. } => *at,
        }
    }
}

/// A search under way, which goes back piece by piece: a long one is a while,
/// and may be given up at any piece.
#[derive(Debug, Clone)]
pub struct Search {
    sought: Sought,
    /// Where it began.
    from: Time,
    /// How far back it got.
    until: Time,
}

impl Search {
    /// Where it began: [`Built::seek`] there gives it up.
    pub fn from(&self) -> Time {
        self.from
    }
}

/// How a search goes, after one more piece of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// It got back to there and there is more to go.
    Further(Time),
    /// The bench is where it was.
    Found(Found),
    /// There is none in all it remembers. The bench is where the search
    /// began.
    Nowhere,
}

impl Built {
    /// Begins to look for the last of something before now.
    pub fn search(&self, sought: Sought) -> Search {
        let tape = self.tape.as_deref();
        let now = tape.map_or_else(|| self.bench.now(), |tape| self.shown(tape));
        Search {
            sought,
            from: now,
            until: now,
        }
    }

    /// Goes one piece further back with a search. Until it is over, where the
    /// bench is means nothing.
    pub fn look(&mut self, search: &mut Search) -> Result<Look, BenchError> {
        let Some(mut tape) = self.tape.take() else {
            return Ok(Look::Nowhere);
        };
        let kept = tape.kept.partition_point(|kept| kept.at < search.until);
        let Some(from) = kept.checked_sub(1).map(|n| tape.kept[n].at) else {
            self.tape = Some(tape);
            self.seek(search.from)?;
            return Ok(Look::Nowhere);
        };
        let found = self.unstopped(|built| built.piece(&mut tape, from, search))?;
        self.tape = Some(tape);
        search.until = from;
        let Some(found) = found else {
            return Ok(Look::Further(from));
        };
        self.seek(found.at())?;
        Ok(Look::Found(found))
    }

    /// Goes back to the last of something before now, and tells what it was.
    /// With none in all it remembers, it stays where it is.
    pub fn find_back(&mut self, sought: Sought) -> Result<Option<Found>, BenchError> {
        let mut search = self.search(sought);
        loop {
            match self.look(&mut search)? {
                Look::Further(_) => {}
                Look::Found(found) => return Ok(Some(found)),
                Look::Nowhere => return Ok(None),
            }
        }
    }

    /// Does one piece of the run again, from `from` to where the search got,
    /// and answers the last there was in it.
    fn piece(
        &mut self,
        tape: &mut Tape,
        from: Time,
        search: &Search,
    ) -> Result<Option<Found>, BenchError> {
        self.play(tape, from)?;
        let found = match &search.sought {
            Sought::Chip(trail) => {
                self.look_for(Some(trail.clone()));
                let played = self.play_on(tape, search.until);
                let mark = self.avr().and_then(AnyAvr::last_mark);
                self.look_for(None);
                played?;
                mark.map(Found::Chip)
            }
            Sought::Pins(pins) => {
                let watched = pins.iter().map(|pin| (*pin, self.watch(*pin)));
                let watched: Vec<_> = watched
                    .filter_map(|(pin, probe)| Some((pin, probe?)))
                    .collect();
                let played = self.play_on(tape, search.until);
                let mut last: Option<Found> = None;
                for (pin, probe) in watched {
                    let seen = self.bench.seen(probe);
                    self.bench.unwatch(probe);
                    let found = last_change(pin, &seen, search.from);
                    // Of two at once, the first that was asked for.
                    let is_later = |found: &Found| {
                        let last = last.as_ref();
                        last.is_none_or(|last| found.at() > last.at())
                    };
                    if let Some(found) = found.filter(is_later) {
                        last = Some(found);
                    }
                }
                played?;
                last
            }
        };
        // Whoever goes on from here does so from a state that was kept.
        tape.spot = Spot::Inside;
        Ok(found)
    }

    fn look_for(&mut self, trail: Option<Trail<u32>>) {
        if let Some(chip) = self.avr_mut() {
            chip.look_for(trail);
        }
    }
}

/// The last time a point went from one level to another, before `now`.
fn last_change(pin: Terminal, seen: &[Moment], now: Time) -> Option<Found> {
    // What it was before the first of them is not known, nor asked.
    let mut is = None;
    let mut last = None;
    for moment in seen.iter().take_while(|moment| moment.at < now) {
        for volts in [moment.before, moment.after] {
            let level = match volts.map(|volts| volts.0) {
                None => None,
                Some(volts) if volts < LOW => Some(false),
                Some(volts) if volts > HIGH => Some(true),
                // On its way, or left there by what holds it halfway.
                Some(volts) => match is {
                    Some(Some(was)) => Some(was),
                    _ => Some(volts > f64::midpoint(LOW, HIGH)),
                },
            };
            if let Some(before) = is.filter(|was| *was != level) {
                last = Some(Found::Pin {
                    pin,
                    at: moment.at,
                    before,
                    after: level,
                });
            }
            is = Some(level);
        }
    }
    last
}

#[cfg(test)]
mod tests;
