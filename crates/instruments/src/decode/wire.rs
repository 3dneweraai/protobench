//! A line as whoever listens to it hears it: high or low, and never neither.

use crate::{Level, Line};

/// A line that is high or low. While nothing holds it, it is what it was
/// last, and before anything did, what it first became.
#[derive(Debug, Clone, Default)]
pub(super) struct Wire {
    /// What is known begins after this.
    pub(super) from: u64,
    pub(super) until: u64,
    /// Whether it is high by then.
    pub(super) first: bool,
    /// When it changed, and whether it went up.
    pub(super) edges: Vec<(u64, bool)>,
}

impl Wire {
    /// A line, from an instant on. A change at that very instant already was.
    pub(super) fn of(line: &Line, from: u64) -> Self {
        let from = from.max(line.from());
        let start = line.edges().partition_point(|edge| edge.at <= from);
        let (old, new) = line.edges().split_at(start);
        let old = old.iter().rev().map(|edge| edge.to).chain([line.first()]);
        let mut held = old.filter(|level| *level != Level::Open);
        let new = new.iter().filter(|edge| edge.to != Level::Open);
        let new = new.map(|edge| (edge.at, edge.to == Level::High));
        let first = held.next().map(|level| level == Level::High);
        let first = first.or_else(|| new.clone().next().map(|(_, high)| high));
        let first = first.unwrap_or(false);
        let mut last = first;
        let mut edges = Vec::new();
        for (at, high) in new {
            if std::mem::replace(&mut last, high) != high {
                edges.push((at, high));
            }
        }
        Self {
            from,
            until: line.until(),
            first,
            edges,
        }
    }

    /// Whether it is high at an instant: at that of a change, what it became.
    pub(super) fn is_high(&self, at: u64) -> bool {
        self.before(self.edges.partition_point(|edge| edge.0 <= at))
    }

    /// Whether it was high up to an instant.
    pub(super) fn was_high(&self, at: u64) -> bool {
        self.before(self.edges.partition_point(|edge| edge.0 < at))
    }

    /// Whether it is high before one of its changes.
    fn before(&self, edge: usize) -> bool {
        edge.checked_sub(1)
            .map_or(self.first, |last| self.edges[last].1)
    }

    /// The first change of a sort from an instant on.
    pub(super) fn next(&self, up: bool, from: u64) -> Option<u64> {
        let start = self.edges.partition_point(|edge| edge.0 < from);
        let next = self.edges[start..].iter().find(|edge| edge.1 == up);
        next.map(|edge| edge.0)
    }

    /// Whether it changed after an instant and up to another.
    pub(super) fn moved(&self, after: u64, to: u64) -> bool {
        let start = self.edges.partition_point(|edge| edge.0 <= after);
        self.edges.get(start).is_some_and(|edge| edge.0 <= to)
    }

    /// Each time it went one way: when, and when it came back, if it did.
    pub(super) fn pulses(&self, up: bool) -> impl Iterator<Item = (u64, Option<u64>)> {
        let next = self.edges.iter().skip(1).map(|edge| Some(edge.0));
        let all = self.edges.iter().zip(next.chain([None]));
        all.filter(move |(edge, _)| edge.1 == up)
            .map(|(edge, end)| (edge.0, end))
    }
}
