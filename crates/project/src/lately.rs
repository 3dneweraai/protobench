//! The last seconds of a run, kept in short pieces: what each part and each
//! pin did, and what a person held meanwhile.

use std::collections::VecDeque;

use protobench_contracts::Span;
use protobench_core::Tally;

use crate::{Built, Did, Terminal};

/// How much is kept, and how long a piece of it is, in simulated seconds.
pub(crate) const BACK: Span = Span::from_ms(10_000);
const PIECE: f64 = 0.2;
/// A piece ends when something is pressed or let go. No more than this many
/// are kept, however fast that goes.
const PIECES: usize = 400;

/// The lowest and the highest there was of something.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Range {
    pub(crate) low: f64,
    pub(crate) high: f64,
}

/// Of nothing: any value is lower than its lowest, and higher than its
/// highest.
impl Default for Range {
    fn default() -> Self {
        Self {
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
        }
    }
}

impl Range {
    fn take(&mut self, value: f64) {
        self.join(Self {
            low: value,
            high: value,
        });
    }

    fn join(&mut self, other: Self) {
        self.low = self.low.min(other.low);
        self.high = self.high.max(other.high);
    }
}

/// What was seen of a part at the end of each step.
#[derive(Debug, Clone, Default)]
struct Seen {
    /// The voltage across its first way, and that of each leg.
    across: Range,
    legs: Vec<Range>,
    /// The most that went into the base of a transistor.
    base: f64,
}

impl Seen {
    fn note(&mut self, built: &Built, part: usize) {
        self.across.take(built.voltage(part));
        self.legs.resize(built.leg_count(part), Range::default());
        for (leg, range) in self.legs.iter_mut().enumerate() {
            if let Some(volts) = built.leg_voltage(part, leg) {
                range.take(volts);
            }
        }
        self.base = self.base.max(built.base(part));
    }

    fn join(&mut self, next: &Self) {
        self.across.join(next.across);
        let count = self.legs.len().max(next.legs.len());
        self.legs.resize(count, Range::default());
        for (range, next) in self.legs.iter_mut().zip(&next.legs) {
            range.join(*next);
        }
        self.base = self.base.max(next.base);
    }
}

/// A stretch in which nothing was pressed or let go.
#[derive(Debug, Clone, Default)]
struct Piece {
    seconds: f64,
    did: Did,
    parts: Vec<Seen>,
    /// Which parts were closed: a button held, a relay pulled.
    closed: Vec<bool>,
}

fn closed(built: &Built) -> impl Iterator<Item = bool> {
    (0..built.part_count()).map(|part| built.is_closed(part))
}

/// The last seconds of a run.
#[derive(Debug, Clone, Default)]
pub(crate) struct History {
    /// Until when it was kept, in simulated seconds.
    until: f64,
    pieces: VecDeque<Piece>,
}

impl History {
    /// One that begins at an instant, in simulated seconds.
    pub(crate) fn since(from: f64) -> Self {
        Self {
            until: from,
            pieces: VecDeque::new(),
        }
    }

    /// Takes note of a step that ended `now`, with what was counted in it.
    pub(crate) fn note(&mut self, built: &Built, did: &Did, now: f64) {
        let seconds = now - self.until;
        self.until = now;
        let goes_on = self.pieces.back().is_some_and(|piece| {
            piece.seconds < PIECE && piece.closed.iter().copied().eq(closed(built))
        });
        if !goes_on {
            self.pieces.push_back(Piece {
                parts: vec![Seen::default(); built.part_count()],
                closed: closed(built).collect(),
                ..Piece::default()
            });
            self.trim();
        }
        let Some(piece) = self.pieces.back_mut() else {
            return;
        };
        piece.seconds += seconds;
        piece.did.add(did);
        for (part, seen) in piece.parts.iter_mut().enumerate() {
            seen.note(built, part);
        }
    }

    /// What there was of it up to an instant, in simulated seconds. Of a piece
    /// that went past it nothing is known.
    pub(crate) fn up_to(&self, now: f64) -> Self {
        let mut cut = self.clone();
        while cut.until > now + 1e-9
            && let Some(gone) = cut.pieces.pop_back()
        {
            cut.until -= gone.seconds;
        }
        cut.until = now;
        cut
    }

    /// Lets go of what is too old.
    fn trim(&mut self) {
        let mut kept: f64 = self.pieces.iter().map(|piece| piece.seconds).sum();
        while kept > BACK.as_secs_f64() || self.pieces.len() > PIECES {
            let Some(gone) = self.pieces.pop_front() else {
                return;
            };
            kept -= gone.seconds;
        }
    }

    /// All of it.
    pub(crate) fn lately(&self) -> Lately {
        self.of(|_| true)
    }

    /// While a part was closed, or while it was not.
    pub(crate) fn while_closed(&self, part: usize, closed: bool) -> Lately {
        self.of(|piece| piece.closed.get(part) == Some(&closed))
    }

    fn of(&self, counts: impl Fn(&Piece) -> bool) -> Lately {
        let mut all = Lately::default();
        for piece in self.pieces.iter().filter(|piece| counts(piece)) {
            all.seconds += piece.seconds;
            all.did.add(&piece.did);
            all.parts.resize(piece.parts.len(), Seen::default());
            for (seen, next) in all.parts.iter_mut().zip(&piece.parts) {
                seen.join(next);
            }
        }
        all
    }

    /// Whether a part was closed at any time, and whether it was open.
    pub(crate) fn was_closed(&self, part: usize, closed: bool) -> bool {
        let mut pieces = self.pieces.iter();
        pieces.any(|piece| piece.closed.get(part) == Some(&closed))
    }

    /// Whether what goes through a way of a part changes each time another
    /// closes, and stays so when that one opens: a light that a button turns
    /// on, and then off. One that changes by itself does it more often.
    pub(crate) fn switches(&self, part: usize, way: usize, by: usize) -> bool {
        let is_closed = |piece: &Piece| piece.closed.get(by) == Some(&true);
        let next = self.pieces.iter().skip(1).map(Some).chain([None]);
        // How it was right before each closing, and how it is now.
        let rests = self
            .pieces
            .iter()
            .zip(next)
            .filter(|(piece, next)| !is_closed(piece) && next.is_none_or(is_closed));
        let rests: Vec<f64> = rests
            .map(|(piece, _)| share(&way_of(&piece.did, part, way)))
            .collect();
        let all = self.lately().way(part, way);
        let changes = usize::try_from(all.rises + all.falls).unwrap_or(usize::MAX);
        let has_switched = |two: &[f64]| (two[0] - two[1]).abs() > 0.5;
        changes <= 2 * rests.len() && rests.windows(2).any(has_switched)
    }

    /// How many times what goes through a way of a part went from more than
    /// halfway to less, or back, from piece to piece: what the eye sees of a
    /// light that is dimmed by going on and off very fast.
    pub(crate) fn swings(&self, part: usize, way: usize) -> usize {
        let whole = self.pieces.iter().filter(|p| p.seconds > PIECE / 2.0);
        let of = |piece: &Piece| way_of(&piece.did, part, way).sum / piece.seconds;
        let all: Vec<f64> = whole.map(of).collect();
        let most = all.iter().copied().fold(0.0, f64::max);
        let least = all.iter().copied().fold(f64::INFINITY, f64::min);
        if most < 2.0 * least + 1e-4 {
            return 0;
        }
        let middle = f64::midpoint(most, least);
        let changes = all.windows(2);
        changes
            .filter(|two| (two[0] > middle) != (two[1] > middle))
            .count()
    }
}

/// What one way of a part did, or all of it when its ways are not counted.
fn way_of(did: &Did, part: usize, way: usize) -> Tally {
    let part = did.parts.get(part);
    part.map(|did| did.ways.get(way).copied().unwrap_or(did.all))
        .unwrap_or_default()
}

/// What went on over some of the last seconds.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lately {
    pub(crate) seconds: f64,
    did: Did,
    parts: Vec<Seen>,
}

impl Lately {
    /// The current of one way through a part.
    pub(crate) fn way(&self, part: usize, way: usize) -> Tally {
        way_of(&self.did, part, way)
    }

    /// The voltage of a pin of the board that something is plugged into.
    pub(crate) fn pin(&self, pin: Terminal) -> Tally {
        let found = self.did.pins.iter().find(|did| did.pin == pin);
        found.map(|did| did.volts).unwrap_or_default()
    }

    /// The voltage across the first way of a part.
    pub(crate) fn across(&self, part: usize) -> Range {
        self.parts.get(part).map(|p| p.across).unwrap_or_default()
    }

    /// The voltage of a leg.
    pub(crate) fn leg(&self, part: usize, leg: usize) -> Range {
        let legs = self.parts.get(part).map(|seen| &seen.legs);
        let range = legs.and_then(|legs| legs.get(leg));
        range.copied().unwrap_or_default()
    }

    /// The most that went into the base of a transistor.
    pub(crate) fn base(&self, part: usize) -> f64 {
        self.parts.get(part).map_or(0.0, |seen| seen.base)
    }
}

/// How much of the time there was something, from 0 to 1.
pub(crate) fn share(tally: &Tally) -> f64 {
    let span = tally.span.as_secs_f64();
    if span > 0.0 {
        tally.on.as_secs_f64() / span
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;
    use crate::PartDid;

    /// A history with one light and one button, by what each piece of it was:
    /// for how many milliseconds, whether the button was held, for how many of
    /// them the light was on, and how often it came on.
    fn history(pieces: &[(u32, bool, u32, u32)]) -> History {
        let piece = |&(ms, held, on, rises): &(u32, bool, u32, u32)| {
            let all = Tally {
                span: Span::from_ms(ms.into()),
                on: Span::from_ms(on.into()),
                sum: f64::from(on) * 1e-5,
                most: 0.01,
                rises,
                falls: rises,
                ..Tally::default()
            };
            let light = PartDid {
                all,
                ways: vec![all],
            };
            Piece {
                seconds: f64::from(ms) / 1e3,
                did: Did {
                    parts: vec![light, PartDid::default()],
                    ..Did::default()
                },
                parts: vec![Seen::default(); 2],
                closed: vec![false, held],
            }
        };
        History {
            until: 0.0,
            pieces: pieces.iter().map(piece).collect(),
        }
    }

    #[test]
    fn what_was_held_tells_the_pieces_apart() {
        let kept = history(&[
            (200, false, 0, 0),
            (100, true, 100, 1),
            (200, false, 100, 0),
        ]);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(kept.lately().seconds, 0.5));
        assert!(near(kept.while_closed(1, true).seconds, 0.1));
        assert!(near(share(&kept.while_closed(1, true).way(0, 0)), 1.0));
        assert!(near(share(&kept.while_closed(1, false).way(0, 0)), 0.25));
        assert!(kept.was_closed(1, true) && kept.was_closed(1, false));
        assert!(!kept.was_closed(0, true));
        // Of what is not there, nothing.
        assert_eq!(kept.lately().way(7, 0), Tally::default());
        assert!(near(share(&Tally::default()), 0.0));
        assert!(!kept.was_closed(7, false));
    }

    #[test]
    fn no_more_than_the_last_seconds_is_kept() {
        let mut kept = history(&[(200, false, 0, 0); 60]);
        kept.trim();
        assert!(kept.lately().seconds < BACK.as_secs_f64() + 1e-6 && kept.pieces.len() >= 49);
        // Nor more pieces than so many, when something is pressed very fast.
        let mut kept = history(&[(1, false, 0, 0); PIECES + 9]);
        kept.trim();
        assert_eq!(kept.pieces.len(), PIECES);
    }

    #[test]
    fn a_light_that_breathes_swings_and_one_that_is_steady_does_not() {
        let (dim, bright) = ((200, false, 20, 98), (200, false, 180, 98));
        assert_eq!(history(&[dim, dim, bright, bright, dim]).swings(0, 0), 2);
        assert_eq!(history(&[bright; 5]).swings(0, 0), 0);
        assert_eq!(history(&[]).swings(0, 0), 0);
    }

    #[test]
    fn a_light_that_a_button_switches_is_told_from_one_that_goes_by_itself() {
        let (off, on) = ((200, false, 0, 0), (200, false, 200, 0));
        let press = |rises| (100, true, 50, rises);
        assert!(history(&[off, press(1), on]).switches(0, 0, 1));
        assert!(!history(&[on, press(0), on]).switches(0, 0, 1));
        assert!(!history(&[off, off, on]).switches(0, 0, 1));
        // It changed many times: the button has nothing to do with it.
        assert!(!history(&[off, press(9), on]).switches(0, 0, 1));
    }

    #[test]
    fn a_range_of_nothing_takes_the_first_value_as_both_its_ends() {
        let mut range = Range::default();
        assert!(range.low > range.high);
        range.take(2.0);
        assert_eq!(
            range,
            Range {
                low: 2.0,
                high: 2.0
            }
        );
        range.take(-1.0);
        assert_eq!(
            range,
            Range {
                low: -1.0,
                high: 2.0
            }
        );
    }
}
