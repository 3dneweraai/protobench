//! What a current or a voltage did over a stretch of time, counted at every
//! change of it: a look every millisecond misses a pulse that is in step with
//! the looks.

use protobench_contracts::{PinId, Span, Time, state};

use crate::{Bench, EngineId, NetId, PartId};

/// Something to keep an eye on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Watched {
    /// The current through a part.
    Part(PartId),
    /// The current out of a pin, or into it.
    Pin(EngineId, PinId),
    /// What a pin gives alone: none while it takes.
    Gives(EngineId, PinId),
    /// What a pin takes alone: none while it gives.
    Takes(EngineId, PinId),
    /// The voltage on a net.
    Net(NetId),
}

/// A watch on the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WatchId(pub(crate) usize);

/// What was counted since the last time it was taken.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tally {
    /// How long it was watched.
    pub span: Span,
    /// The most there was, in amperes or volts, whichever way it went.
    pub most: f64,
    /// All there was, added up over time: amperes or volts times seconds.
    pub sum: f64,
    /// How long there was something: a current, or a high voltage.
    pub on: Span,
    /// How long there was more than the limit.
    pub over: Span,
    /// How long nothing held the voltage.
    pub loose: Span,
    /// How often it came on, and how often it went off.
    pub rises: u32,
    /// See `rises`.
    pub falls: u32,
    /// When it first came on, and when it last did.
    pub first: Option<Time>,
    /// See `first`.
    pub last: Option<Time>,
    /// The shortest and the longest time between two rises.
    pub gaps: Option<(Span, Span)>,
    /// Whether it was on at the end.
    pub is_on: bool,
}

state!(value Tally {
    span, most, sum, on, over, loose, rises, falls, first, last, gaps, is_on,
});

impl Tally {
    /// Adds what came right after.
    pub fn add(&mut self, next: &Self) {
        // The time from the last rise of this one to the first of the next.
        let between = self.last.zip(next.first).map(|(a, b)| (b - a, b - a));
        *self = Self {
            span: plus(self.span, next.span),
            most: self.most.max(next.most),
            sum: self.sum + next.sum,
            on: plus(self.on, next.on),
            over: plus(self.over, next.over),
            loose: plus(self.loose, next.loose),
            rises: self.rises + next.rises,
            falls: self.falls + next.falls,
            first: self.first.or(next.first),
            last: next.last.or(self.last),
            gaps: wider(wider(self.gaps, between), next.gaps),
            is_on: next.is_on,
        };
    }

    /// How often a second it came on, between the first time and the last.
    /// `None` when it did not come on twice.
    pub fn hertz(&self) -> Option<f64> {
        let seconds = (self.last? - self.first?).as_secs_f64();
        (seconds > 0.0).then(|| f64::from(self.rises - 1) / seconds)
    }

    /// Whether it came on at even times, as what a timer makes does.
    pub fn is_even(&self) -> bool {
        self.gaps
            .is_some_and(|(short, long)| long.as_secs_f64() < short.as_secs_f64() * 1.2)
    }
}

fn plus(a: Span, b: Span) -> Span {
    Span::from_ps(a.as_ps() + b.as_ps())
}

fn wider(a: Option<(Span, Span)>, b: Option<(Span, Span)>) -> Option<(Span, Span)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
        (a, b) => a.or(b),
    }
}

/// A current below this is none, in amperes: what leaks.
const LEAKS: f64 = 1e-5;
/// And so is one this much smaller than the most there was, up to a
/// milliampere: a motor that takes four times as much to start is on all the
/// while.
const TRACE: f64 = 0.01;
const TRACE_MOST: f64 = 1e-3;
/// A voltage above this is high: half of the supply of a board of 5 V.
const HIGH: f64 = 2.5;

#[derive(Debug)]
pub(crate) struct Watch {
    /// Their currents are added up.
    pub(crate) what: Vec<Watched>,
    limit: f64,
    /// The most there ever was.
    ever: f64,
    tally: Tally,
    /// How much there is of it, and until when that was counted.
    now: Option<f64>,
    pub(crate) since: Time,
    /// Whether it is to be looked at again, and whether it had something to
    /// add up when it last was.
    pub(crate) is_waking: bool,
    pub(crate) was_adding: bool,
}

state!(struct Watch {
    ever, tally, now, since, is_waking, was_adding,
} leaves { what, limit });

impl Watch {
    pub(crate) fn new(what: Vec<Watched>, limit: f64) -> Self {
        Self {
            what,
            limit,
            ever: 0.0,
            tally: Tally::default(),
            now: None,
            since: Time::ZERO,
            is_waking: false,
            was_adding: false,
        }
    }

    /// How much there is of it on the bench now. `None` when it is a voltage
    /// nothing holds.
    pub(crate) fn read(&self, bench: &Bench) -> Option<f64> {
        let of = |engine, pin| bench.current(engine, pin).map_or(0.0, |i| i.0);
        let mut all = 0.0;
        for what in &self.what {
            all += match *what {
                Watched::Part(part) => bench.part_current(part).map_or(0.0, |i| i.0),
                Watched::Pin(engine, pin) => of(engine, pin),
                Watched::Gives(engine, pin) => of(engine, pin).max(0.0),
                Watched::Takes(engine, pin) => (-of(engine, pin)).max(0.0),
                Watched::Net(net) => bench.voltage(net)?.0,
            };
        }
        Some(all.abs())
    }

    /// From `at` on there is that much of it, for a while.
    pub(crate) fn turn(&mut self, now: Option<f64>, at: Time) {
        self.spend(at);
        self.now = now;
        let Some(now) = now else {
            // Nothing holds it: it is as it was.
            return;
        };
        self.ever = self.ever.max(now);
        let tally = &mut self.tally;
        tally.most = tally.most.max(now);
        let is_on = if matches!(self.what[..], [Watched::Net(_)]) {
            now > HIGH
        } else {
            now > (self.ever * TRACE).clamp(LEAKS, TRACE_MOST)
        };
        match (tally.is_on, is_on) {
            (false, true) => {
                if let Some(last) = tally.last {
                    tally.gaps = wider(tally.gaps, Some((at - last, at - last)));
                }
                tally.rises += 1;
                tally.first = tally.first.or(Some(at));
                tally.last = Some(at);
            }
            (true, false) => tally.falls += 1,
            _ => {}
        }
        tally.is_on = is_on;
    }

    /// Whether there is anything to add up as time goes by.
    pub(crate) fn is_adding(&self) -> bool {
        self.now.is_some_and(|now| now != 0.0)
    }

    /// Adds up what there was of it for so many seconds.
    #[inline]
    pub(crate) fn add(&mut self, seconds: f64) {
        self.tally.sum += self.now.unwrap_or(0.0) * seconds;
    }

    /// Counts how long there was as much as there is, up to `until`.
    pub(crate) fn spend(&mut self, until: Time) {
        let span = until - self.since;
        self.since = until;
        let tally = &mut self.tally;
        tally.span = plus(tally.span, span);
        let Some(now) = self.now else {
            tally.loose = plus(tally.loose, span);
            return;
        };
        if tally.is_on {
            tally.on = plus(tally.on, span);
        }
        if now > self.limit {
            tally.over = plus(tally.over, span);
        }
    }

    /// What was counted, and starts again.
    pub(crate) fn take(&mut self) -> Tally {
        let is_on = self.tally.is_on;
        let fresh = Tally {
            is_on,
            ..Tally::default()
        };
        std::mem::replace(&mut self.tally, fresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts 1 ms after another, a tenth at a time: so much of it in each.
    fn counted(watch: &mut Watch, from: u64, all: &[Option<f64>]) {
        for (n, now) in (from..).zip(all) {
            let at = Time::ZERO + Span::from_us(n * 100);
            watch.turn(*now, at);
            watch.add(1e-4);
            watch.spend(at + Span::from_us(100));
        }
    }

    #[test]
    fn a_pulse_is_counted_however_short_beside_the_looks_at_it() {
        let mut watch = Watch::new(vec![Watched::Part(PartId(0))], 0.03);
        let mut whole = Tally::default();
        // On for 0.2 ms in each of 10 ms, and looked at once in each.
        for ms in 0..10 {
            let mut all = [Some(0.0); 10];
            all[3..5].fill(Some(0.1));
            counted(&mut watch, ms * 10, &all);
            whole.add(&watch.take());
        }
        assert_eq!((whole.rises, whole.falls), (10, 10));
        assert_eq!(whole.on, Span::from_ms(2));
        assert_eq!(whole.over, Span::from_ms(2));
        assert!((whole.most - 0.1).abs() < 1e-12);
        assert!((whole.sum - 0.1 * 2e-3).abs() < 1e-12);
        assert!((whole.hertz().unwrap() - 1000.0).abs() < 1e-6);
        assert!(whole.is_even() && !whole.is_on);
        // Taken, it starts again.
        assert_eq!(watch.take(), Tally::default());
    }

    #[test]
    fn what_starts_with_a_rush_is_on_all_the_while() {
        let mut watch = Watch::new(vec![Watched::Part(PartId(0))], 0.5);
        counted(
            &mut watch,
            0,
            &[Some(0.25), Some(0.07), Some(0.07), Some(5e-4)],
        );
        let did = watch.take();
        assert_eq!((did.on, did.falls), (Span::from_us(300), 1));
        // What leaks is off, however little there is of anything else.
        counted(&mut watch, 4, &[Some(5e-6)]);
        assert_eq!(watch.take().on, Span::from_ps(0));
    }

    #[test]
    fn a_voltage_nothing_holds_is_neither_high_nor_low() {
        let mut watch = Watch::new(vec![Watched::Net(NetId(0))], f64::INFINITY);
        counted(
            &mut watch,
            0,
            &[Some(5.0), None, None, Some(5.0), Some(1.0)],
        );
        let did = watch.take();
        assert_eq!((did.rises, did.falls), (1, 1));
        assert_eq!(did.loose, Span::from_us(200));
        assert_eq!(did.on, Span::from_us(200));
    }
}
