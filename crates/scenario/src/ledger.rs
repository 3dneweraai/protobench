//! What went on on the bench lately, a millisecond at a time: only of what a
//! scenario asks about.

use std::collections::VecDeque;

use protobench_contracts::Time;
use protobench_project::{Built, Did, Tally, Terminal};

use crate::pattern::Pattern;

/// How far back an average looks, in milliseconds, as a meter does.
pub(crate) const METER: usize = 100;
/// How far back an eye does: what flickers faster looks steady to it.
pub(crate) const EYE: usize = 20;
/// Through a light, in amperes: with more it is lit, and with less it is
/// dark. In between it glows, and is neither.
pub(crate) const LIT: f64 = 3e-4;
pub(crate) const DARK: f64 = 5e-5;
/// How many of the times something came on are kept.
const RISES: usize = 256;
/// How many lines of serial are kept, and how long one gets, in bytes.
const LINES: usize = 4_000;
const LONGEST: usize = 1_024;
/// For how long nothing comes before a line that did not end is read, in
/// milliseconds: a question that waits for an answer never ends its line.
const QUIET: u64 = 20;

/// Everything there was up to the end of a millisecond, added up.
#[derive(Debug, Clone, Default)]
struct Sums {
    seconds: f64,
    amps: f64,
    volts: f64,
    /// How long it was high, for a pin.
    on: f64,
    /// The same of each of its lights.
    ways: Vec<f64>,
}

/// A millisecond in which something came on: the first and the last time, how
/// many, and how long it had been on by the end of it.
#[derive(Debug, Clone, Copy)]
struct Rise {
    first: Time,
    last: Time,
    count: u32,
    on: f64,
}

/// The times something came on.
#[derive(Debug, Clone, Default)]
struct Rises(VecDeque<Rise>);

impl Rises {
    fn add(&mut self, rise: Rise) {
        self.0.push_back(rise);
        if self.0.len() > RISES {
            self.0.pop_front();
        }
    }

    /// How often a second it comes on, and for how much of the time it stays:
    /// by its last whole turns, two of them or a tenth of a second. `None`
    /// when there were none, and once it is late for the next.
    fn pace(&self, now: Time) -> Option<(f64, f64)> {
        let last = self.0.back()?;
        let mut first = last;
        let mut count = 0;
        for rise in self.0.iter().rev() {
            first = rise;
            count += rise.count;
            if count >= 3 && (last.last - rise.first).as_secs_f64() >= 0.1 {
                break;
            }
        }
        let seconds = (last.last - first.first).as_secs_f64();
        if count < 3 || seconds <= 0.0 {
            return None;
        }
        let hertz = f64::from(count - 1) / seconds;
        let since = (now - last.last).as_secs_f64();
        let share = ((last.on - first.on) / seconds).clamp(0.0, 1.0);
        (since * hertz <= 1.5).then_some((hertz, share))
    }
}

/// What is kept of a part, of a pin or of the LED on the board.
#[derive(Debug, Clone)]
pub(crate) struct Track {
    /// The last of them is now, and the first is before anything.
    sums: VecDeque<Sums>,
    /// The last millisecond.
    pub(crate) last: Tally,
    /// The most current since something was last done.
    pub(crate) peak: f64,
    /// The times the voltage went up, for a pin.
    rises: Rises,
    /// The times a light came on, as an eye sees it.
    blinks: Rises,
    is_lit: bool,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            sums: VecDeque::from([Sums::default()]),
            last: Tally::default(),
            peak: 0.0,
            rises: Rises::default(),
            blinks: Rises::default(),
            is_lit: false,
        }
    }
}

impl Track {
    fn end(&self) -> Sums {
        self.sums.back().cloned().unwrap_or_default()
    }

    fn push(&mut self, sums: Sums) {
        self.sums.push_back(sums);
        if self.sums.len() > METER + 1 {
            self.sums.pop_front();
        }
    }

    /// The average of something over the last milliseconds.
    fn mean(&self, ms: usize, of: impl Fn(&Sums) -> f64) -> f64 {
        let end = self.end();
        let first = self.sums.len().saturating_sub(ms.max(1) + 1);
        let Some(start) = self.sums.get(first) else {
            return 0.0;
        };
        let seconds = end.seconds - start.seconds;
        if seconds <= 0.0 {
            return 0.0;
        }
        (of(&end) - of(start)) / seconds
    }

    /// Takes note of whether an eye sees it lit.
    fn look(&mut self, now: Time) {
        let amps = self.mean(EYE, |sums| sums.amps);
        if !self.is_lit && amps > LIT {
            self.is_lit = true;
            self.blinks.add(Rise {
                first: now,
                last: now,
                count: 1,
                on: 0.0,
            });
        } else if amps < DARK {
            self.is_lit = false;
        }
    }

    /// How often a second its light comes on.
    pub(crate) fn blinks(&self, now: Time) -> Option<f64> {
        self.blinks.pace(now).map(|(hertz, _)| hertz)
    }

    /// How often a second its voltage goes up, and for how much of the time
    /// it is high.
    pub(crate) fn pulses(&self, now: Time) -> Option<(f64, f64)> {
        self.rises.pace(now)
    }
}

/// What the board said, line by line.
#[derive(Debug, Clone, Default)]
pub(crate) struct Serial {
    lines: VecDeque<String>,
    /// How many lines are gone from the front.
    gone: usize,
    /// The line that is not over, and for how long nothing came.
    open: Vec<u8>,
    quiet: u64,
    /// Everything before this line was found already.
    pub(crate) found: usize,
}

/// How far a search went: the next line to look at, and how many of the
/// texts were found.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Search {
    pub(crate) next: usize,
    pub(crate) found: usize,
}

impl Serial {
    fn hear(&mut self, said: &[u8]) {
        self.quiet = if said.is_empty() { self.quiet + 1 } else { 0 };
        for byte in said {
            if *byte == b'\n' || self.open.len() >= LONGEST {
                self.close();
            }
            if *byte != b'\n' {
                self.open.push(*byte);
            }
        }
    }

    fn close(&mut self) {
        let line = self.waiting();
        self.open.clear();
        self.lines.push_back(line);
        if self.lines.len() > LINES {
            self.lines.pop_front();
            self.gone += 1;
        }
    }

    /// The line that is not over.
    fn waiting(&self) -> String {
        let line = String::from_utf8_lossy(&self.open);
        line.trim_end_matches('\r').to_owned()
    }

    /// Looks for each text in a line of its own, one after the other, from
    /// where the search is. Answers whether all were found.
    pub(crate) fn seek(&self, texts: &[Pattern], search: &mut Search) -> bool {
        while let Some(text) = texts.get(search.found) {
            let at = search.next.max(self.gone);
            let place = at - self.gone;
            let is_waiting = place == self.lines.len() && !self.open.is_empty();
            let has = if let Some(line) = self.lines.get(place) {
                text.is_in(line)
            } else if is_waiting && self.quiet >= QUIET && text.is_in(&self.waiting()) {
                true
            } else {
                return false;
            };
            search.next = at + 1;
            search.found += usize::from(has);
        }
        true
    }

    /// The last lines, the oldest first.
    pub(crate) fn last(&self, count: usize) -> Vec<String> {
        let open = (!self.open.is_empty()).then(|| self.waiting());
        let mut all: Vec<String> = open.into_iter().collect();
        let left = count.saturating_sub(all.len());
        all.extend(self.lines.iter().rev().take(left).cloned());
        all.reverse();
        all
    }

    /// What came since what was last found: how many lines, and the last.
    pub(crate) fn since(&self) -> (usize, Option<String>) {
        let open = usize::from(!self.open.is_empty());
        let all = self.gone + self.lines.len() + open;
        let count = all.saturating_sub(self.found);
        let last = (count > 0).then(|| self.last(1).pop()).flatten();
        (count, last)
    }
}

/// All that a scenario may be asked about.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ledger {
    /// Milliseconds that went by, and how many had when something was last
    /// done.
    pub(crate) ms: u64,
    done: u64,
    parts: Vec<(usize, Track)>,
    pins: Vec<(Terminal, Track)>,
    /// The LED on the board.
    pub(crate) led: Track,
    pub(crate) serial: Serial,
}

impl Ledger {
    /// Of these parts and these pins.
    pub(crate) fn new(parts: &[usize], pins: &[Terminal]) -> Self {
        Self {
            parts: parts.iter().map(|n| (*n, Track::default())).collect(),
            pins: pins.iter().map(|pin| (*pin, Track::default())).collect(),
            ..Self::default()
        }
    }

    pub(crate) fn part(&self, part: usize) -> Option<&Track> {
        let found = self.parts.iter().find(|(known, _)| *known == part);
        found.map(|(_, track)| track)
    }

    pub(crate) fn pin(&self, pin: Terminal) -> Option<&Track> {
        let found = self.pins.iter().find(|(known, _)| *known == pin);
        found.map(|(_, track)| track)
    }

    /// Something was done: what is measured from here on is measured of what
    /// came of it.
    pub(crate) fn act(&mut self) {
        self.done = self.ms;
        let parts = self.parts.iter_mut().map(|(_, track)| track);
        for track in parts.chain(self.pins.iter_mut().map(|(_, track)| track)) {
            track.peak = 0.0;
        }
    }

    /// How long ago something was last done, in milliseconds.
    pub(crate) fn since_done(&self) -> u64 {
        self.ms - self.done
    }

    /// How many of the last milliseconds an average is over: not those before
    /// something was done.
    fn back(&self, most: usize) -> usize {
        let since = usize::try_from(self.since_done()).unwrap_or(usize::MAX);
        most.min(since)
    }

    /// The current through a track, as a meter shows it, in amperes.
    pub(crate) fn amps(&self, track: &Track) -> f64 {
        track.mean(self.back(METER), |sums| sums.amps)
    }

    /// Its voltage, the same way.
    pub(crate) fn volts(&self, track: &Track) -> f64 {
        track.mean(self.back(METER), |sums| sums.volts)
    }

    /// For how much of the last tenth of a second it was high.
    pub(crate) fn high(&self, track: &Track) -> f64 {
        track.mean(self.back(METER), |sums| sums.on)
    }

    /// The current through a light, as an eye sees it.
    pub(crate) fn light(&self, track: &Track) -> f64 {
        track.mean(self.back(EYE), |sums| sums.amps)
    }

    /// The same of one of the lights of a part.
    pub(crate) fn way(&self, track: &Track, way: usize) -> f64 {
        track.mean(self.back(EYE), |sums| {
            sums.ways.get(way).copied().unwrap_or_default()
        })
    }

    /// Takes note of a millisecond that went by.
    pub(crate) fn note(&mut self, built: &Built, did: &Did, said: &[u8]) {
        self.ms += 1;
        self.serial.hear(said);
        let now = built.bench.now();
        for (part, track) in &mut self.parts {
            let Some(did) = did.parts.get(*part) else {
                continue;
            };
            let mut sums = track.end();
            sums.seconds += did.all.span.as_secs_f64();
            sums.amps += did.all.sum;
            sums.volts = built.volt_seconds(*part);
            sums.ways.resize(did.ways.len(), 0.0);
            for (sum, way) in sums.ways.iter_mut().zip(&did.ways) {
                *sum += way.sum;
            }
            track.push(sums);
            track.last = did.all;
            track.peak = track.peak.max(did.all.most);
            track.look(now);
        }
        for (pin, track) in &mut self.pins {
            let Some(did) = did.pins.iter().find(|did| did.pin == *pin) else {
                continue;
            };
            let volts = &did.volts;
            let mut sums = track.end();
            sums.seconds += volts.span.as_secs_f64();
            sums.amps += did.current.sum;
            sums.volts += volts.sum;
            sums.on += volts.on.as_secs_f64();
            let on = sums.on;
            track.push(sums);
            track.last = *volts;
            track.peak = track.peak.max(did.current.most);
            if let (Some(first), Some(last)) = (volts.first, volts.last) {
                track.rises.add(Rise {
                    first,
                    last,
                    count: volts.rises,
                    on,
                });
            }
        }
        let mut sums = self.led.end();
        sums.seconds += did.led.span.as_secs_f64();
        sums.amps += did.led.sum;
        self.led.push(sums);
        self.led.look(now);
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;

    fn at(us: u64) -> Time {
        Time::ZERO + Span::from_us(us)
    }

    /// What rises once every `us` microseconds, high for a quarter of it.
    fn rises(us: u64, until: u64) -> Rises {
        let mut rises = Rises::default();
        for ms in 0..until / 1_000 {
            let (from, to) = (ms * 1_000, (ms + 1) * 1_000);
            let inside: Vec<u64> = (from.div_ceil(us)..to.div_ceil(us)).collect();
            if let (Some(first), Some(last)) = (inside.first(), inside.last()) {
                #[allow(clippy::cast_precision_loss)]
                let on = (to / us * us / 4 + (to % us).min(us / 4)) as f64 / 1e6;
                rises.add(Rise {
                    first: at(first * us),
                    last: at(last * us),
                    count: u32::try_from(inside.len()).unwrap(),
                    on,
                });
            }
        }
        rises
    }

    #[test]
    fn the_pace_of_what_goes_up_and_down_is_told_fast_or_slow() {
        for us in [100, 2_040, 20_000, 500_000] {
            let (hertz, share) = rises(us, 2_000_000).pace(at(2_000_000)).unwrap();
            #[allow(clippy::cast_precision_loss)]
            let goal = 1e6 / us as f64;
            assert!((hertz / goal - 1.0).abs() < 1e-6, "{us}: {hertz}");
            assert!((share - 0.25).abs() < 0.02, "{us}: {share}");
        }
    }

    #[test]
    fn what_stopped_has_no_pace() {
        let rises = rises(100_000, 1_000_000);
        assert!(rises.pace(at(1_000_000)).is_some());
        assert!(rises.pace(at(1_060_000)).is_none());
        assert!(Rises::default().pace(at(0)).is_none());
    }

    #[test]
    fn each_text_is_looked_for_after_the_one_before() {
        let texts =
            |all: &[&str]| -> Vec<Pattern> { all.iter().map(|text| Pattern::read(text)).collect() };
        let mut serial = Serial::default();
        serial.hear(b"one\r\ntwo\none\nthr");
        let mut search = Search::default();
        assert!(serial.seek(&texts(&["one", "two"]), &mut search));
        assert_eq!(search.next, 2);
        // The same line is not found twice.
        let mut again = Search { next: 2, found: 0 };
        assert!(!serial.seek(&texts(&["one", "one"]), &mut again));
        // What is still being said is not read.
        let mut early = Search::default();
        assert!(!serial.seek(&texts(&["thr"]), &mut early));
        serial.hear(b"ee?");
        for _ in 0..QUIET {
            serial.hear(b"");
        }
        // Until nothing more comes: it is waiting for an answer.
        assert!(serial.seek(&texts(&["three"]), &mut early));
        assert_eq!(serial.last(2), ["one", "three?"]);
        // And it is found once, as any other.
        let mut twice = Search::default();
        assert!(!serial.seek(&texts(&["three", "three"]), &mut twice));
    }

    #[test]
    fn a_board_that_never_stops_talking_is_kept_to_a_size() {
        let mut serial = Serial::default();
        serial.hear(&b"x".repeat(LONGEST * 3));
        for n in 0..LINES + 10 {
            serial.hear(format!("{n}\n").as_bytes());
        }
        assert_eq!(serial.lines.len(), LINES);
        let mut search = Search::default();
        let last = [Pattern::read(&(LINES + 9).to_string())];
        assert!(serial.seek(&last, &mut search));
    }
}
