//! A line that is low or high, and when it changed.

use protobench_core::Moment;

/// Up to this voltage a pin of the chip reads low, and from the other high.
/// In between, it goes on reading what it was.
const LOW: f64 = 1.5;
const HIGH: f64 = 3.0;

/// What a line is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Level {
    /// Nothing holds it, or it was at neither level yet.
    #[default]
    Open,
    /// What a pin reads as 0.
    Low,
    /// What a pin reads as 1.
    High,
}

impl Level {
    /// The level of a bit.
    pub fn of(high: bool) -> Self {
        if high { Self::High } else { Self::Low }
    }
}

/// An instant at which a line changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    /// When, in picoseconds since power came.
    pub at: u64,
    /// What it became.
    pub to: Level,
}

/// A line, from one instant to another. All instants are in picoseconds since
/// power came.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub(crate) from: u64,
    pub(crate) until: u64,
    pub(crate) first: Level,
    pub(crate) edges: Vec<Edge>,
}

impl Line {
    /// A line that was at `first` from an instant on, and changed at `edges`,
    /// the oldest first.
    pub fn new(from: u64, until: u64, first: Level, edges: Vec<Edge>) -> Self {
        Self {
            from,
            until,
            first,
            edges,
        }
    }

    /// It is known from here.
    pub fn from(&self) -> u64 {
        self.from
    }

    /// And up to here.
    pub fn until(&self) -> u64 {
        self.until
    }

    /// What it was at to begin with.
    pub fn first(&self) -> Level {
        self.first
    }

    /// Every change, the oldest first.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Where the changes from an instant on begin.
    pub(crate) fn place(&self, at: u64) -> usize {
        self.edges.partition_point(|edge| edge.at < at)
    }

    /// What it is at: at the instant of an edge, what it became.
    pub fn level(&self, at: u64) -> Level {
        let next = self.edges.partition_point(|edge| edge.at <= at);
        next.checked_sub(1)
            .map_or(self.first, |last| self.edges[last].to)
    }

    /// The changes from one instant to another, both included.
    pub fn between(&self, from: u64, to: u64) -> &[Edge] {
        let end = self.edges.partition_point(|edge| edge.at <= to);
        &self.edges[self.place(from).min(end)..end]
    }

    /// The change nearest to an instant.
    pub fn nearest(&self, at: u64) -> Option<u64> {
        let next = self.place(at);
        let around = self.edges[next.saturating_sub(1)..].iter().take(2);
        around.map(|edge| edge.at).min_by_key(|to| to.abs_diff(at))
    }

    /// What there is to tell of it between two instants, in either order.
    pub fn measure(&self, one: u64, other: u64) -> Measure {
        let (from, to) = (one.min(other), one.max(other));
        let mut told = Measure {
            span: to - from,
            ..Measure::default()
        };
        let (mut at, mut level) = (from, self.level(from));
        let mut rose = None;
        for edge in self.between(from.saturating_add(1), to) {
            told.count(level, edge.at - at);
            match edge.to {
                Level::High => {
                    told.rises += 1;
                    told.turns = rose.map_or((0, 0), |first| (told.rises - 1, edge.at - first));
                    rose = rose.or(Some(edge.at));
                }
                Level::Low => told.falls += 1,
                Level::Open => {}
            }
            (at, level) = (edge.at, edge.to);
        }
        told.count(level, to - at);
        told
    }

    /// Lets go of what was before an instant.
    pub(crate) fn forget(&mut self, before: u64) {
        if before <= self.from {
            return;
        }
        let gone = self.edges.partition_point(|edge| edge.at <= before);
        self.first = self.level(before);
        self.edges.drain(..gone);
        self.from = before;
        self.until = self.until.max(before);
    }
}

/// What a line did between two instants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Measure {
    /// How far apart they are, in picoseconds.
    pub span: u64,
    /// How often it went up.
    pub rises: u64,
    /// How often it went down.
    pub falls: u64,
    /// How long it was high, in picoseconds.
    pub high: u64,
    /// How long nothing held it.
    pub open: u64,
    /// How many turns it made, from one rise to the next, and how long all of
    /// them took.
    turns: (u64, u64),
}

impl Measure {
    fn count(&mut self, level: Level, span: u64) {
        match level {
            Level::High => self.high += span,
            Level::Open => self.open += span,
            Level::Low => {}
        }
    }

    /// How many times a second something that long would come around: what a
    /// person wants of two cursors on the ends of a turn.
    #[allow(clippy::cast_precision_loss)]
    pub fn inverse(&self) -> Option<f64> {
        (self.span > 0).then_some(1e12 / self.span as f64)
    }

    /// How many times a second it went up, by the turns that were whole.
    #[allow(clippy::cast_precision_loss)]
    pub fn hertz(&self) -> Option<f64> {
        let (count, span) = self.turns;
        (count > 0).then_some(count as f64 * 1e12 / span as f64)
    }

    /// How much of the time it was high, from 0 to 1.
    #[allow(clippy::cast_precision_loss)]
    pub fn duty(&self) -> Option<f64> {
        (self.span > 0).then_some(self.high as f64 / self.span as f64)
    }
}

/// Reads the voltage of a point as a pin of the chip does.
#[derive(Debug, Clone, Default)]
pub(crate) struct Reader {
    level: Level,
    /// Where the voltage was left, and when.
    last: Option<(u64, f64)>,
}

impl Reader {
    /// One that goes on from a level.
    pub(crate) fn at(level: Level) -> Self {
        Self { level, last: None }
    }

    /// The changes a move of the voltage brings: on the way there, and at its
    /// instant.
    pub(crate) fn take(&mut self, moment: &Moment, mut put: impl FnMut(Edge)) {
        let at = moment.at.as_ps();
        if let Some(volts) = moment.before.map(|v| v.0)
            && let Some(to) = self.reads(volts)
        {
            let wall = if to == Level::High { HIGH } else { LOW };
            let at = self.last.map_or(at, |last| cross(last, (at, volts), wall));
            put(Edge { at, to });
        }
        let after = moment.after.map(|v| v.0);
        let to = match after {
            Some(volts) => self.reads(volts),
            None => (self.level != Level::Open).then_some(Level::Open),
        };
        if let Some(to) = to {
            self.level = to;
            put(Edge { at, to });
        }
        self.last = after.map(|volts| (at, volts));
    }

    /// The level it changes to at a voltage.
    fn reads(&mut self, volts: f64) -> Option<Level> {
        let level = if volts >= HIGH {
            Level::High
        } else if volts <= LOW {
            Level::Low
        } else {
            return None;
        };
        (std::mem::replace(&mut self.level, level) != level).then_some(level)
    }
}

/// When a voltage on its way from one place to another went by `wall`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn cross((from, left): (u64, f64), (to, got): (u64, f64), wall: f64) -> u64 {
    let part = (wall - left) / (got - left);
    if !part.is_finite() {
        return to;
    }
    from + ((to - from) as f64 * part.clamp(0.0, 1.0)) as u64
}

#[cfg(test)]
mod tests {
    use protobench_contracts::{Time, Volt};

    use super::*;

    /// A line that is at each level for so long, from low.
    fn pulses(lengths: &[u64]) -> Line {
        let (mut at, mut high, mut edges) = (0, false, Vec::new());
        for length in lengths {
            at += length;
            high = !high;
            let to = Level::of(high);
            edges.push(Edge { at, to });
        }
        Line::new(0, at + 100, Level::Low, edges)
    }

    fn read(moves: &[(u64, Option<f64>, Option<f64>)]) -> Vec<Edge> {
        let (mut reader, mut edges) = (Reader::default(), Vec::new());
        for &(at, before, after) in moves {
            let moment = Moment {
                at: Time::from_ps(at),
                before: before.map(Volt),
                after: after.map(Volt),
            };
            reader.take(&moment, |edge| edges.push(edge));
        }
        edges
    }

    #[test]
    fn a_voltage_is_read_as_a_pin_reads_it() {
        let edges = read(&[
            (0, None, None),
            (10, None, Some(0.0)),
            // In between it is what it was.
            (20, Some(0.0), Some(2.2)),
            (30, Some(2.2), Some(5.0)),
            (40, Some(5.0), Some(2.0)),
            (50, Some(2.0), None),
            (60, None, Some(5.0)),
        ]);
        let at = |at, to| Edge { at, to };
        let expected = [
            at(10, Level::Low),
            at(30, Level::High),
            at(50, Level::Open),
            at(60, Level::High),
        ];
        assert_eq!(edges, expected);
    }

    #[test]
    fn a_slope_changes_level_on_the_way_and_not_at_its_end() {
        let edges = read(&[(0, None, Some(0.0)), (100, Some(5.0), Some(5.0))]);
        // 3 V of 5 is six tenths of the way.
        let up = Edge {
            at: 60,
            to: Level::High,
        };
        assert_eq!(edges[1..], [up]);
        let edges = read(&[(0, None, Some(5.0)), (100, Some(0.0), Some(0.0))]);
        assert_eq!((edges[1].at, edges[1].to), (70, Level::Low));
    }

    #[test]
    fn a_line_tells_what_it_is_at_and_what_is_near() {
        let line = pulses(&[10, 5, 20]);
        assert_eq!(line.level(9), Level::Low);
        assert_eq!(line.level(10), Level::High);
        assert_eq!(line.level(15), Level::Low);
        assert_eq!(line.nearest(0), Some(10));
        assert_eq!(line.nearest(13), Some(15));
        assert_eq!(line.nearest(9_999), Some(35));
        assert_eq!(Line::default().nearest(3), None);
        assert_eq!(line.between(10, 15).len(), 2);
        assert_eq!(line.between(11, 14).len(), 0);
        // The wrong way around there is nothing, and it does not fall over.
        assert_eq!(line.between(30, 11).len(), 0);
    }

    #[test]
    fn two_cursors_measure_what_is_between_them() {
        // Up for 3 of every 12.
        let line = pulses(&[9, 3, 9, 3, 9, 3, 9, 3]);
        let told = line.measure(9, 45);
        assert_eq!((told.span, told.rises, told.falls), (36, 3, 3));
        assert_eq!(told.duty(), Some(0.25));
        assert_eq!(told.inverse(), Some(1e12 / 36.0));
        assert_eq!(told.hertz(), Some(1e12 / 12.0));
        // Whichever is put down first.
        assert_eq!(line.measure(45, 9), told);
        // One on the other measures nothing, and says nothing of it.
        let none = line.measure(9, 9);
        assert_eq!((none.duty(), none.inverse()), (None, None));
        // One turn that is not whole has no frequency.
        assert_eq!(line.measure(0, 13).hertz(), None);
    }

    #[test]
    fn what_is_let_go_of_leaves_the_level_it_was_at() {
        let mut line = pulses(&[10, 5, 20]);
        line.forget(12);
        assert_eq!((line.from(), line.first()), (12, Level::High));
        assert_eq!(line.edges().len(), 2);
        assert_eq!(line.level(12), Level::High);
        // What is older already went.
        line.forget(5);
        assert_eq!(line.from(), 12);
        line.forget(35);
        assert_eq!((line.first(), line.edges().len()), (Level::High, 0));
    }
}
