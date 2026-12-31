//! What a point of the circuit did over simulated time: kept as it moved, and
//! read as a person reads it, by its edges.

use std::collections::VecDeque;

use protobench_contracts::{Time, Volt};
use protobench_core::Moment;

/// How many moves of a voltage are kept, the last ones: two megabytes.
const KEPT: usize = 1 << 17;
/// Of what is older only this is kept, for each millisecond: how low and how
/// high it went.
const COARSE: u64 = 1_000_000_000;
/// A minute of it.
const COARSE_KEPT: usize = 60_000;

/// Up to this a pin of the chip reads low, and from the other high.
const LOW: f32 = 1.5;
const HIGH: f32 = 3.0;
/// What swings by less than this is still.
const SWING: f32 = 0.3;

/// An instant at which a voltage moved, in picoseconds and volts: until it,
/// in a straight line from what the one before left. What floats is NaN.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub(crate) at: u64,
    pub(crate) before: f32,
    pub(crate) after: f32,
}

impl From<&Moment> for Point {
    fn from(moment: &Moment) -> Self {
        #[allow(clippy::cast_possible_truncation)]
        let volts = |v: Option<Volt>| v.map_or(f32::NAN, |v| v.0 as f32);
        Self {
            at: moment.at.as_ps(),
            before: volts(moment.before),
            after: volts(moment.after),
        }
    }
}

/// What a point did lately. However long it runs, it takes no more memory
/// than a few megabytes.
#[derive(Debug, Clone)]
pub(crate) struct Trace {
    points: VecDeque<Point>,
    /// It is known up to here.
    until: u64,
    /// The instant it was last asked at, and what it is at since, also while
    /// nothing is kept.
    clock: u64,
    now: f32,
    /// Whether time went by that was not kept: the next that is starts over.
    lapsed: bool,
    /// How low and how high it went in each millisecond, and the number of
    /// the first of them since power came.
    coarse: VecDeque<(f32, f32)>,
    first: u64,
}

impl Default for Trace {
    fn default() -> Self {
        Self {
            points: VecDeque::new(),
            until: 0,
            clock: 0,
            now: f32::NAN,
            lapsed: false,
            coarse: VecDeque::new(),
            first: 0,
        }
    }
}

impl Trace {
    /// The voltage a move left, in volts.
    pub(crate) fn after(moment: &Moment) -> f32 {
        Point::from(moment).after
    }

    /// It as it was at an instant, to go on from there: `now` is what it is at,
    /// when that is known. Of an instant that is not remembered nothing is.
    pub(crate) fn up_to(&self, at: Time, now: Option<f32>) -> Self {
        let clock = at.as_ps();
        let end = self.points.partition_point(|point| point.at <= clock);
        let mut cut = Self {
            clock,
            until: clock,
            now: now.unwrap_or(f32::NAN),
            lapsed: true,
            ..Self::default()
        };
        if end == 0 || clock > self.until {
            return cut;
        }
        cut.points = self.points.range(..end).copied().collect();
        cut.first = self.first;
        let count = (clock / COARSE + 1).saturating_sub(self.first);
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        cut.coarse = self.coarse.iter().take(count).copied().collect();
        cut.now = now.unwrap_or_else(|| cut.at(clock));
        cut.lapsed = self.lapsed;
        cut
    }

    /// Takes in what a probe saw up to `until`, or only goes by it.
    pub(crate) fn take(&mut self, seen: &[Moment], until: Time, keep: bool) {
        let from = std::mem::replace(&mut self.clock, until.as_ps());
        if !keep {
            self.lapsed = true;
            if let Some(last) = seen.last() {
                self.now = Point::from(last).after;
            }
            return;
        }
        self.until = self.clock;
        if std::mem::take(&mut self.lapsed) {
            self.points.clear();
            self.coarse.clear();
            let now = self.now;
            self.put(Point {
                at: from,
                before: now,
                after: now,
            });
        }
        for moment in seen {
            self.put(moment.into());
        }
        if !self.points.is_empty() {
            self.reach(self.until);
        }
    }

    fn put(&mut self, point: Point) {
        self.reach(point.at);
        if let Some((low, high)) = self.coarse.back_mut() {
            for volts in [point.before, point.after] {
                *low = low.min(volts);
                *high = high.max(volts);
            }
        }
        self.now = point.after;
        self.points.push_back(point);
        if self.points.len() > KEPT {
            self.points.pop_front();
        }
    }

    /// Notes each millisecond up to an instant, still as far as it is known.
    fn reach(&mut self, at: u64) {
        let index = at / COARSE;
        if self.coarse.is_empty() {
            self.first = index;
        }
        while self.first + self.coarse.len() as u64 <= index {
            self.coarse.push_back((self.now, self.now));
            if self.coarse.len() > COARSE_KEPT {
                self.coarse.pop_front();
                self.first += 1;
            }
        }
    }

    /// From when to when every move is known.
    pub(crate) fn range(&self) -> Option<(u64, u64)> {
        Some((self.points.front()?.at, self.until))
    }

    /// Every move, the oldest first.
    #[cfg(test)]
    pub(crate) fn points(&self) -> impl Iterator<Item = Point> {
        self.points.iter().copied()
    }

    /// The moves between two instants, with the last one before them and the
    /// first one after.
    pub(crate) fn around(&self, from: u64, to: u64) -> impl Iterator<Item = Point> {
        let start = self.points.partition_point(|p| p.at <= from);
        let end = self.points.partition_point(|p| p.at < to);
        let range = start.saturating_sub(1)..(end + 1).min(self.points.len());
        self.points.range(range).copied()
    }

    /// How low and how high it went in each millisecond from one instant to
    /// another, with where each begins: for what is too old to be known move
    /// by move.
    pub(crate) fn coarse(&self, from: u64, to: u64) -> impl Iterator<Item = (u64, f32, f32)> {
        let place = |at: u64| usize::try_from((at / COARSE).saturating_sub(self.first));
        let count = self.coarse.len();
        let start = place(from).unwrap_or(count).min(count);
        let end = place(to).map_or(count, |end| (end + 1).min(count));
        let all = self.coarse.range(start..end.max(start));
        let first = self.first + start as u64;
        (first..)
            .zip(all)
            .map(|(n, (low, high))| (n * COARSE, *low, *high))
    }

    /// The voltage at an instant that is known. NaN when it floats.
    pub(crate) fn at(&self, at: u64) -> f32 {
        let next = self.points.partition_point(|p| p.at <= at);
        let Some(last) = next.checked_sub(1).map(|n| self.points[n]) else {
            return f32::NAN;
        };
        self.points
            .get(next)
            .map_or(last.after, |next| along(last, *next, at))
    }

    /// The least and the most it was at between two instants, in volts.
    pub(crate) fn swing(&self, from: u64, to: u64) -> Option<(f32, f32)> {
        let ends = [self.at(from), self.at(to)].into_iter();
        let inside = self.around(from, to).filter(|p| p.at > from && p.at < to);
        let all = ends.chain(inside.flat_map(|p| [p.before, p.after]));
        let none = (f32::INFINITY, f32::NEG_INFINITY);
        let (low, high) = all.fold(none, |(low, high), v| (low.min(v), high.max(v)));
        (low <= high).then_some((low, high))
    }

    /// Whether it is a logic level: it goes from low to high at once, and
    /// rests at one voltage on each side.
    pub(crate) fn is_logic(&self) -> bool {
        let mut rests = [(f32::INFINITY, f32::NEG_INFINITY); 2];
        for point in &self.points {
            for volts in [point.before, point.after] {
                let side = match volts {
                    v if v <= LOW => 0,
                    v if v >= HIGH => 1,
                    v if v.is_nan() => continue,
                    _ => return false,
                };
                let (least, most) = &mut rests[side];
                (*least, *most) = (least.min(volts), most.max(volts));
            }
        }
        // What was pulled up by a hair, or down by a load, is still at rest.
        rests.iter().all(|(least, most)| most - least < 0.8)
    }

    /// It as a line that is high or low.
    pub(crate) fn wire(&self) -> Wire {
        let Some((from, until)) = self.range() else {
            return Wire::default();
        };
        let levels = self.swing(from, until);
        let levels = levels.and_then(|(low, high)| Levels::of(low, high));
        let mut finder = Finder::new(levels.unwrap_or(Levels::LOGIC));
        let mut edges = Vec::new();
        for point in &self.points {
            edges.extend(finder.take(*point));
        }
        Wire {
            from,
            until,
            first: match edges.first() {
                Some(edge) => !edge.up,
                None => finder.is_high.unwrap_or(false),
            },
            edges,
        }
    }
}

/// The voltage between two moves.
fn along(from: Point, to: Point, at: u64) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let part = (at - from.at) as f64 / (to.at - from.at).max(1) as f64;
    #[allow(clippy::cast_possible_truncation)]
    let part = part as f32;
    from.after + (to.before - from.after) * part
}

/// Where low ends and high begins, in volts: in between it stays as it was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Levels {
    low: f32,
    high: f32,
}

impl Levels {
    /// What a pin of the chip goes by.
    pub(crate) const LOGIC: Self = Self {
        low: LOW,
        high: HIGH,
    };

    /// The ones for what goes from `low` to `high`: those of a pin when it
    /// gets to both, and the middle of the way for what swings by less.
    /// `None` for what is still.
    pub(crate) fn of(low: f32, high: f32) -> Option<Self> {
        if low <= LOW && high >= HIGH {
            return Some(Self::LOGIC);
        }
        let swing = high - low;
        let middle = f32::midpoint(low, high);
        (swing >= SWING).then_some(Self {
            low: middle - swing * 0.1,
            high: middle + swing * 0.1,
        })
    }
}

/// An instant at which a line changed level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Edge {
    pub(crate) at: u64,
    pub(crate) up: bool,
}

/// Finds the edges of a voltage as it moves.
#[derive(Debug, Clone)]
pub(crate) struct Finder {
    levels: Levels,
    is_high: Option<bool>,
    last: Option<Point>,
}

impl Finder {
    pub(crate) fn new(levels: Levels) -> Self {
        Self {
            levels,
            is_high: None,
            last: None,
        }
    }

    /// The edges a move brings: on the way there, and at its instant.
    pub(crate) fn take(&mut self, point: Point) -> impl Iterator<Item = Edge> + use<> {
        let last = self.last.replace(point);
        let slid = self.reads(point.before).map(|up| {
            let wall = if up {
                self.levels.high
            } else {
                self.levels.low
            };
            let at = last.map_or(point.at, |last| cross(last, point, wall));
            Edge { at, up }
        });
        let jumped = self.reads(point.after).map(|up| Edge { at: point.at, up });
        slid.into_iter().chain(jumped)
    }

    /// Reads a voltage, and answers the level it changed to.
    fn reads(&mut self, volts: f32) -> Option<bool> {
        let level = if volts >= self.levels.high {
            true
        } else if volts <= self.levels.low {
            false
        } else {
            return None;
        };
        // The first level is no edge.
        let before = self.is_high.replace(level)?;
        (before != level).then_some(level)
    }
}

/// When a voltage sliding from one move to the next went by `wall`.
fn cross(from: Point, to: Point, wall: f32) -> u64 {
    let way = f64::from(to.before - from.after);
    let part = f64::from(wall - from.after) / way;
    if !part.is_finite() {
        return to.at;
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let passed = ((to.at - from.at) as f64 * part.clamp(0.0, 1.0)) as u64;
    from.at + passed
}

/// How many edges of a line are kept for a bus to be read, at six megabytes.
#[cfg(not(target_arch = "wasm32"))]
const EDGES: usize = 400_000;

/// What a point did since it was last asked, however much that is: counted
/// as it comes, so that nothing is lost of what a [`Trace`] forgets.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub(crate) struct Count {
    finder: Finder,
    pub(crate) tally: Tally,
    /// What it is at, and how low and high it went.
    now: f32,
    low: f32,
    high: f32,
    /// Its edges, when a bus is read off them.
    line: Option<Wire>,
    is_full: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Count {
    pub(crate) fn new(keeps: bool) -> Self {
        Self {
            finder: Finder::new(Levels::LOGIC),
            tally: Tally::default(),
            now: f32::NAN,
            low: f32::INFINITY,
            high: f32::NEG_INFINITY,
            line: keeps.then(Wire::default),
            is_full: false,
        }
    }

    /// One that keeps the same, and counted nothing yet.
    pub(crate) fn afresh(&self) -> Self {
        Self::new(self.line.is_some())
    }

    pub(crate) fn take(&mut self, seen: &[Moment], until: Time) {
        for moment in seen {
            let point = Point::from(moment);
            // Its first level is that of the line from the start.
            let is_first = self.finder.is_high.is_none();
            let edges = self.finder.take(point);
            if let (true, Some(up), Some(line)) = (is_first, self.finder.is_high, &mut self.line) {
                line.first = up;
            }
            for edge in edges {
                self.tally.add(edge);
                let Some(line) = &mut self.line else { continue };
                self.is_full |= line.edges.len() >= EDGES;
                if !self.is_full {
                    line.edges.push(edge);
                }
            }
            self.low = self.low.min(point.before).min(point.after);
            self.high = self.high.max(point.before).max(point.after);
            self.now = point.after;
        }
        if let Some(line) = &mut self.line {
            line.until = match line.edges.last() {
                Some(last) if self.is_full => last.at,
                _ => until.as_ps(),
            };
        }
    }

    /// Counts from here on.
    pub(crate) fn begin(&mut self) {
        self.tally = Tally::default();
        (self.low, self.high) = (f32::INFINITY, f32::NEG_INFINITY);
        self.low = self.low.min(self.now);
        self.high = self.high.max(self.now);
    }

    /// How low and how high it went; `None` when it floats.
    pub(crate) fn swing(&self) -> Option<(f32, f32)> {
        (self.low <= self.high).then_some((self.low, self.high))
    }

    /// The line it is, for a bus.
    pub(crate) fn wire(&self) -> Option<&Wire> {
        self.line.as_ref()
    }

    /// Whether more edges came than are kept.
    pub(crate) fn is_full(&self) -> bool {
        self.is_full
    }

    /// Lets go of the edges before an instant, or of all of them after more
    /// came than are kept: what is left would have a hole in it.
    pub(crate) fn forget(&mut self, before: Option<u64>) {
        let Some(line) = &mut self.line else { return };
        if std::mem::take(&mut self.is_full) {
            line.edges.clear();
            line.from = line.until;
            line.first = self.finder.is_high.unwrap_or(false);
        } else if let Some(before) = before {
            line.first = line.was_high(before);
            line.edges.retain(|edge| edge.at >= before);
            line.from = before;
        }
    }
}

/// A line that is high or low, and when it changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Wire {
    /// It is known from here.
    pub(crate) from: u64,
    /// And up to here.
    pub(crate) until: u64,
    /// Whether it is high at the start.
    pub(crate) first: bool,
    /// The oldest first.
    pub(crate) edges: Vec<Edge>,
}

impl Wire {
    /// Whether it is high at an instant: at that of an edge, what it became.
    pub(crate) fn is_high(&self, at: u64) -> bool {
        let next = self.edges.partition_point(|edge| edge.at <= at);
        next.checked_sub(1)
            .map_or(self.first, |last| self.edges[last].up)
    }

    /// Whether it was high up to an instant.
    pub(crate) fn was_high(&self, at: u64) -> bool {
        let next = self.edges.partition_point(|edge| edge.at < at);
        next.checked_sub(1)
            .map_or(self.first, |last| self.edges[last].up)
    }

    /// The edges from one instant to another.
    pub(crate) fn between(&self, from: u64, to: u64) -> &[Edge] {
        let start = self.edges.partition_point(|edge| edge.at < from);
        let end = self.edges.partition_point(|edge| edge.at <= to);
        &self.edges[start..end.max(start)]
    }

    /// The first edge of a sort from an instant on.
    pub(crate) fn next(&self, up: bool, from: u64) -> Option<u64> {
        let start = self.edges.partition_point(|edge| edge.at < from);
        let next = self.edges[start..].iter().find(|edge| edge.up == up);
        next.map(|edge| edge.at)
    }

    /// The last edge of a sort up to an instant.
    pub(crate) fn last(&self, up: bool, until: u64) -> Option<u64> {
        let end = self.edges.partition_point(|edge| edge.at <= until);
        let last = self.edges[..end].iter().rfind(|edge| edge.up == up);
        last.map(|edge| edge.at)
    }

    /// The edge nearest to an instant.
    pub(crate) fn nearest(&self, at: u64) -> Option<u64> {
        let next = self.edges.partition_point(|edge| edge.at < at);
        let around = self.edges[next.saturating_sub(1)..].iter().take(2);
        around.map(|edge| edge.at).min_by_key(|to| to.abs_diff(at))
    }
}

/// How long some pulses were, in picoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lengths {
    pub(crate) count: u64,
    pub(crate) shortest: u64,
    pub(crate) longest: u64,
    pub(crate) sum: u64,
}

impl Default for Lengths {
    fn default() -> Self {
        Self {
            count: 0,
            shortest: u64::MAX,
            longest: 0,
            sum: 0,
        }
    }
}

impl Lengths {
    fn add(&mut self, length: u64) {
        self.count += 1;
        self.shortest = self.shortest.min(length);
        self.longest = self.longest.max(length);
        self.sum += length;
    }

    /// The average, in seconds.
    pub(crate) fn mean(&self) -> Option<f64> {
        #[allow(clippy::cast_precision_loss)]
        let mean = || self.sum as f64 / self.count as f64 / 1e12;
        (self.count > 0).then(mean)
    }
}

/// What the edges of a line say, counted as they come.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tally {
    pub(crate) rises: u64,
    pub(crate) falls: u64,
    /// The pulses seen from edge to edge.
    pub(crate) high: Lengths,
    pub(crate) low: Lengths,
    /// From one rise to the next.
    pub(crate) turns: Lengths,
    /// How much of those turns it was high for.
    up: u64,
    last: Option<Edge>,
    rose: Option<u64>,
}

impl Tally {
    pub(crate) fn of(edges: &[Edge]) -> Self {
        let mut tally = Self::default();
        for edge in edges {
            tally.add(*edge);
        }
        tally
    }

    pub(crate) fn add(&mut self, edge: Edge) {
        let length = self.last.map(|last| edge.at - last.at);
        self.last = Some(edge);
        if edge.up {
            self.rises += 1;
            if let Some(length) = length {
                self.low.add(length);
            }
            if let Some(rose) = self.rose.replace(edge.at) {
                self.turns.add(edge.at - rose);
                self.up = self.high.sum;
            }
        } else {
            self.falls += 1;
            if let Some(length) = length {
                self.high.add(length);
            }
        }
    }

    /// How many times a second it goes up, by the turns it went through.
    pub(crate) fn hertz(&self) -> Option<f64> {
        self.turns.mean().map(|turn| 1.0 / turn)
    }

    /// How much of its turns it is high for, from 0 to 1.
    pub(crate) fn duty(&self) -> Option<f64> {
        #[allow(clippy::cast_precision_loss)]
        let duty = || self.up as f64 / self.turns.sum as f64;
        (self.turns.count > 0).then(duty)
    }
}

/// How long something took, in seconds, as people write it: `2.04 ms`.
pub(crate) fn seconds(value: f64) -> String {
    crate::text::quantity(value, "s")
}

/// A frequency, with a digit more than other quantities, since it is known
/// that well: `490.2 Hz`.
pub(crate) fn hertz(value: f64) -> String {
    let prefixes = [(1.0, ""), (1e3, "k"), (1e6, "M")];
    let fits = prefixes
        .into_iter()
        .find(|(scale, _)| value / scale < 999.95);
    let (scale, prefix) = fits.unwrap_or((1e6, "M"));
    let shown = value / scale;
    let digits = match shown {
        s if s < 9.9995 => 3,
        s if s < 99.995 => 2,
        _ => 1,
    };
    format!("{shown:.digits$} {prefix}Hz")
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;

    const US: u64 = 1_000_000;

    fn moment(at: u64, before: f64, after: f64) -> Moment {
        Moment {
            at: Time::ZERO + Span::from_ps(at),
            before: Some(Volt(before)),
            after: Some(Volt(after)),
        }
    }

    fn upto(at: u64) -> Time {
        Time::ZERO + Span::from_ps(at)
    }

    /// A square wave of 5 V: `high` µs up out of every `turn`.
    fn square(turns: u64, high: u64, turn: u64) -> Vec<Moment> {
        let mut all = vec![moment(0, 0.0, 0.0)];
        for n in 0..turns {
            all.push(moment((n * turn + 1) * US, 0.0, 5.0));
            all.push(moment((n * turn + 1 + high) * US, 5.0, 0.0));
        }
        all
    }

    #[test]
    fn a_square_wave_reads_as_what_it_is() {
        let mut trace = Trace::default();
        trace.take(&square(10, 3, 12), upto(130 * US), true);
        assert!(trace.is_logic());
        let wire = trace.wire();
        assert_eq!(wire.edges.len(), 20);
        assert!(!wire.first && wire.is_high(2 * US) && !wire.is_high(5 * US));
        // At the instant of an edge it is what it became, and was the other.
        assert!(wire.is_high(US) && !wire.was_high(US));
        let tally = Tally::of(&wire.edges);
        assert_eq!((tally.rises, tally.falls), (10, 10));
        assert!((tally.hertz().unwrap() - 1e6 / 12.0).abs() < 1e-6);
        assert!((tally.duty().unwrap() - 0.25).abs() < 1e-9);
        assert_eq!((tally.high.shortest, tally.high.longest), (3 * US, 3 * US));
        assert_eq!(tally.turns.shortest, tally.turns.longest);
        assert_eq!(trace.swing(0, 130 * US), Some((0.0, 5.0)));
        assert_eq!(wire.next(true, 2 * US), Some(13 * US));
        assert_eq!(wire.nearest(15 * US), Some(16 * US));
        // One edge has no frequency yet, and nothing is made up for it.
        assert_eq!(Tally::of(&wire.edges[..2]).hertz(), None);
        assert_eq!(Tally::default().duty(), None);
    }

    #[test]
    fn a_slope_crosses_its_level_on_the_way() {
        let mut trace = Trace::default();
        let rise = [moment(0, 0.0, 0.0), moment(100 * US, 5.0, 5.0)];
        trace.take(&rise, upto(200 * US), true);
        assert!(!trace.is_logic() || trace.points().count() == 2);
        assert!((trace.at(50 * US) - 2.5).abs() < 1e-6);
        assert!((trace.at(150 * US) - 5.0).abs() < 1e-6);
        // 3 V of 5 is six tenths of the way.
        let edges = trace.wire().edges;
        let crossed = Edge {
            at: 60 * US,
            up: true,
        };
        assert_eq!(edges, [crossed]);
    }

    #[test]
    fn what_swings_by_less_than_a_logic_level_has_its_edges_too() {
        let mut trace = Trace::default();
        let small: Vec<Moment> = (0..10)
            .map(|n| {
                let (from, to) = if n % 2 == 0 { (0.0, 1.8) } else { (1.8, 0.0) };
                moment((n + 1) * US, from, to)
            })
            .collect();
        trace.take(&small, upto(12 * US), true);
        assert_eq!(trace.wire().edges.len(), 10);
        // And what only trembles has none.
        let mut trace = Trace::default();
        let hum = [moment(0, 5.0, 5.0), moment(US, 5.0, 4.9)];
        trace.take(&hum, upto(2 * US), true);
        let wire = trace.wire();
        assert!(wire.edges.is_empty() && wire.first);
    }

    #[test]
    fn it_takes_no_more_memory_however_long_it_runs() {
        let mut trace = Trace::default();
        let turns = 100_000;
        trace.take(&square(turns, 3, 12), upto(turns * 12 * US), true);
        assert_eq!(trace.points().count(), KEPT);
        let (from, until) = trace.range().unwrap();
        assert!(from > 0 && until == turns * 12 * US);
        // What went is still known by how low and how high it was.
        let old: Vec<_> = trace.coarse(0, from).collect();
        assert_eq!(old.len() as u64, from / COARSE + 1);
        assert!(old.iter().all(|(_, low, high)| (*low, *high) == (0.0, 5.0)));
        assert_eq!(old[1].0, COARSE);
        // A minute later that is gone as well.
        trace.take(&[], upto(COARSE * 70_000), true);
        assert_eq!(trace.coarse.len(), COARSE_KEPT);
    }

    #[test]
    fn what_was_held_stays_until_it_goes_on() {
        let mut trace = Trace::default();
        trace.take(&square(3, 3, 12), upto(40 * US), true);
        let kept: Vec<Point> = trace.points().collect();
        trace.take(&[moment(50 * US, 0.0, 5.0)], upto(60 * US), false);
        assert_eq!(trace.points().collect::<Vec<_>>(), kept);
        // It goes on from what it is at by then, and not from what was held.
        trace.take(&[moment(70 * US, 5.0, 0.0)], upto(80 * US), true);
        assert_eq!(trace.range(), Some((60 * US, 80 * US)));
        assert!((trace.at(65 * US) - 5.0).abs() < 1e-6);
        assert_eq!(trace.wire().edges.len(), 1);
    }
}
