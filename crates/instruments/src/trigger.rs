//! What a recording waits for.

use crate::{Decoder, Edge, Item, Level, Line, What};

/// Which way a line goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Way {
    /// It becomes high.
    #[default]
    Up,
    /// It becomes low.
    Down,
    /// It becomes one or the other.
    Either,
}

impl Way {
    fn takes(self, to: Level) -> bool {
        match self {
            Self::Up => to == Level::High,
            Self::Down => to == Level::Low,
            Self::Either => to != Level::Open,
        }
    }
}

/// How long a pulse has to be to be looked for, in picoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Limit {
    /// It ends before this.
    Narrower(u64),
    /// It is still going after this.
    Wider(u64),
}

/// What is waited for. A line is told by its place in the recording.
#[derive(Debug, Clone, PartialEq)]
pub enum Trigger {
    /// A line changes.
    Edge {
        /// Which.
        line: usize,
        /// To what.
        way: Way,
    },
    /// All of these lines are at their level at once.
    Pattern(Vec<(usize, Level)>),
    /// A line is at a level for too short or too long.
    Pulse {
        /// Which.
        line: usize,
        /// At which level; [`Level::Open`] for either of the two.
        level: Level,
        /// For how long.
        limit: Limit,
    },
    /// Something is said on a bus.
    Frame {
        /// How it is read.
        decoder: Decoder,
        /// What has to be said.
        want: Want,
    },
}

/// What has to be said on a bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Want {
    /// Anything: where the first frame begins.
    Any,
    /// A talk with this address of an I²C bus.
    Address(u8),
    /// This byte.
    Value(u16),
    /// Something that is wrong.
    Broken,
}

impl Want {
    fn takes(self, item: &Item) -> bool {
        match self {
            Self::Any => true,
            Self::Address(wanted) => {
                matches!(item.what, What::Address { address, .. } if address == wanted)
            }
            Self::Value(wanted) => match item.what {
                What::Frame { value } => value == wanted,
                What::Data { value, .. } | What::Byte(value) | What::Slots { value, .. } => {
                    u16::from(value) == wanted
                }
                _ => false,
            },
            Self::Broken => item.fault.is_some(),
        }
    }
}

/// What came of looking for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// It was then.
    Found(u64),
    /// It is not in what there is. With more, look from here on.
    From(u64),
}

impl Look {
    /// When it was.
    pub fn found(self) -> Option<u64> {
        match self {
            Self::Found(at) => Some(at),
            Self::From(_) => None,
        }
    }
}

impl Trigger {
    /// Looks for the first time it happens from an instant on. A line that is
    /// not there never does anything.
    pub fn look(&self, lines: &[Line], from: u64) -> Look {
        let found = match self {
            Self::Edge { line, way } => lines.get(*line).and_then(|line| {
                let mut edges = line.edges[line.place(from)..].iter();
                edges.find(|edge| way.takes(edge.to)).map(|edge| edge.at)
            }),
            Self::Pattern(levels) => pattern(lines, levels, from),
            Self::Pulse { line, level, limit } => {
                let line = lines.get(*line);
                line.and_then(|line| pulse(line, *level, *limit, from))
            }
            Self::Frame { decoder, want } => {
                let read = decoder.read(lines, from);
                let mut items = read.items.iter();
                let found = items.find(|item| item.from >= from && want.takes(item));
                // What is not over yet is read again with what comes.
                return found.map_or(Look::From(read.next), |item| Look::Found(item.from));
            }
        };
        let until = lines.iter().map(|line| line.until).max().unwrap_or(from);
        found.map_or(Look::From(until.max(from)), Look::Found)
    }
}

fn pattern(lines: &[Line], levels: &[(usize, Level)], from: u64) -> Option<u64> {
    if levels.is_empty() {
        return None;
    }
    let wanted = levels
        .iter()
        .map(|(n, level)| Some((lines.get(*n)?, *level)));
    let wanted: Vec<(&Line, Level)> = wanted.collect::<Option<_>>()?;
    let is_so = |at: u64| wanted.iter().all(|(line, level)| line.level(at) == *level);
    // It can only come to be when one of them changes to what it has to be.
    let changes = wanted.iter().flat_map(|(line, level)| {
        let after = line.edges[line.place(from)..].iter();
        after
            .filter(move |edge| edge.to == *level)
            .map(|edge| edge.at)
    });
    let mut changes: Vec<u64> = changes.collect();
    changes.sort_unstable();
    changes.dedup();
    let is_known = wanted.iter().all(|(line, _)| line.from <= from);
    let now = is_known.then_some(from);
    now.into_iter().chain(changes).find(|at| is_so(*at))
}

fn pulse(line: &Line, level: Level, limit: Limit, from: u64) -> Option<u64> {
    // The one that is going on at `from` counts too.
    let first = line.place(from).saturating_sub(1);
    let edges = &line.edges[first..];
    let is_one = |edge: &Edge| match level {
        Level::Open => edge.to != Level::Open,
        level => edge.to == level,
    };
    let ends = edges.iter().skip(1).map(|edge| Some(edge.at));
    let pulses = edges.iter().zip(ends.chain([None]));
    let mut pulses = pulses.filter(|(edge, _)| is_one(edge));
    pulses.find_map(|(edge, end)| {
        let at = match limit {
            Limit::Narrower(most) => end.filter(|end| end - edge.at < most)?,
            Limit::Wider(least) => {
                let at = edge.at.saturating_add(least);
                (end.unwrap_or(line.until) > at).then_some(at)?
            }
        };
        (at >= from).then_some(at)
    })
}

#[cfg(test)]
mod tests {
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
        Line::new(0, 1_000, Level::Low, edges)
    }

    /// Every time it happens, looking on after each.
    fn all(trigger: &Trigger, lines: &[Line]) -> Vec<u64> {
        let (mut from, mut found) = (0, Vec::new());
        while let Look::Found(at) = trigger.look(lines, from) {
            found.push(at);
            from = at + 1;
        }
        found
    }

    #[test]
    fn an_edge_is_found_whichever_way_it_goes() {
        let lines = [pulses(&[10, 5, 20, 5])];
        let on = |way| all(&Trigger::Edge { line: 0, way }, &lines);
        assert_eq!(on(Way::Up), [10, 35]);
        assert_eq!(on(Way::Down), [15, 40]);
        assert_eq!(on(Way::Either), [10, 15, 35, 40]);
        // At the very instant it is looked from.
        let up = Trigger::Edge {
            line: 0,
            way: Way::Up,
        };
        assert_eq!(up.look(&lines, 10), Look::Found(10));
        assert_eq!(up.look(&lines, 36), Look::From(1_000));
        // A line that is not there does nothing.
        let none = Trigger::Edge {
            line: 3,
            way: Way::Up,
        };
        assert_eq!(none.look(&lines, 0), Look::From(1_000));
    }

    #[test]
    fn a_pattern_is_all_of_it_at_once() {
        // Up from 10 to 30 and from 50 to 60; up from 25 to 55.
        let lines = [pulses(&[10, 20, 20, 10]), pulses(&[25, 30])];
        let on = |levels: &[(usize, Level)], from| {
            Trigger::Pattern(levels.to_vec()).look(&lines, from).found()
        };
        let both = [(0, Level::High), (1, Level::High)];
        assert_eq!(on(&both, 0), Some(25));
        // It is so already.
        assert_eq!(on(&both, 27), Some(27));
        assert_eq!(on(&both, 31), Some(50));
        assert_eq!(on(&both, 55), None);
        assert_eq!(on(&[(0, Level::Low), (1, Level::High)], 0), Some(30));
        // Of nothing at all, and of a line that is not there.
        assert_eq!(on(&[], 0), None);
        assert_eq!(on(&[(0, Level::High), (7, Level::High)], 0), None);
    }

    #[test]
    fn a_pulse_is_found_by_how_long_it_is() {
        // High for 3, 40 and 3; low for 20 and 20 in between.
        let lines = [pulses(&[10, 3, 20, 40, 20, 3])];
        let on = |level, limit| {
            let trigger = Trigger::Pulse {
                line: 0,
                level,
                limit,
            };
            all(&trigger, &lines)
        };
        // Where it ended, which is when it is known to be short.
        assert_eq!(on(Level::High, Limit::Narrower(4)), [13, 96]);
        assert_eq!(on(Level::High, Limit::Narrower(3)).first(), None);
        // Where it got to be too long.
        assert_eq!(on(Level::High, Limit::Wider(39)), [72]);
        assert_eq!(on(Level::High, Limit::Wider(40)).first(), None);
        assert_eq!(on(Level::Open, Limit::Narrower(21)), [13, 33, 93, 96]);
        // The last one is not over, and is too long by now.
        assert_eq!(on(Level::Low, Limit::Wider(100)), [196]);
    }

    #[test]
    fn what_comes_bit_by_bit_is_found_at_the_same_instant() {
        let whole = pulses(&[10, 3, 20, 40, 20, 3]);
        let triggers = [
            Trigger::Edge {
                line: 0,
                way: Way::Down,
            },
            Trigger::Pattern(vec![(0, Level::High)]),
            Trigger::Pulse {
                line: 0,
                level: Level::High,
                limit: Limit::Wider(5),
            },
            Trigger::Pulse {
                line: 0,
                level: Level::Low,
                limit: Limit::Narrower(21),
            },
        ];
        for trigger in triggers {
            let once = trigger.look(std::slice::from_ref(&whole), 0);
            for step in [1, 7, 30] {
                let (mut from, mut until) = (0, 0);
                let found = loop {
                    until += step;
                    let edges = whole.between(0, until).to_vec();
                    let part = Line::new(0, until, Level::Low, edges);
                    match trigger.look(&[part], from) {
                        Look::From(next) => from = next,
                        found @ Look::Found(_) => break found,
                    }
                };
                assert_eq!(found, once, "{trigger:?} by {step}");
            }
        }
    }
}
