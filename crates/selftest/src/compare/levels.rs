//! The levels of the pins over time, as the shadow tells them, and where those
//! of two boards part.

use std::time::Duration;

/// Between two looks at the pins, by the clock of the chip.
const FRAME: Duration = Duration::from_micros(768);
/// Two boards are never in step to the frame.
const SLACK: f64 = 3.0;
/// Nor do their clocks agree: the resonator of an Uno is within half a
/// percent.
const DRIFT: f64 = 0.006;
/// A pin that changes more often than each so many frames is known by how much
/// of the time it is high.
const FAST: usize = 8;

/// The levels of all pins over a while.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Levels {
    /// The frame each change was seen in, and all the pins then: a bit for
    /// each, by its number.
    changes: Vec<(u32, u32)>,
    /// How many frames there were.
    frames: u32,
    /// The bytes of a frame that is not over.
    part: Vec<u8>,
}

impl Levels {
    /// Takes in what came over the cable. What is no frame, such as what the
    /// bootloader says, is passed over.
    pub fn hear(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if byte & 0x80 != 0 {
                self.part.clear();
            } else if self.part.is_empty() {
                continue;
            }
            self.part.push(*byte);
            if let [first, second, third] = self.part[..] {
                self.part.clear();
                self.frame(first, second, third);
            }
        }
    }

    fn frame(&mut self, first: u8, second: u8, third: u8) {
        let count = u32::from(first >> 4 & 7);
        // Some may have been lost, but not eight in a row.
        self.frames += match self.frames {
            0 => count + 1,
            frames => (count + 8 - (frames - 1) % 8 + 7) % 8 + 1,
        };
        let digital = u32::from(first & 0x0f) << 4 | u32::from(second & 0x60) >> 3;
        let digital = digital | u32::from(third & 0x3f) << 8;
        let analog = u32::from(second & 0x1f) | u32::from(third & 0x40) >> 1;
        let pins = digital | analog << 14;
        if self.changes.last().is_none_or(|(_, last)| *last != pins) {
            self.changes.push((self.frames - 1, pins));
        }
    }

    /// How long they were heard for.
    pub fn time(&self) -> Duration {
        FRAME * self.frames
    }

    /// When a pin, by its number, changed, and to what. The first is how it
    /// began.
    pub fn of(&self, pin: u8) -> Vec<(Duration, bool)> {
        let edges = self.edges(pin, u32::MAX);
        let edges = edges.into_iter();
        edges.map(|(frame, high)| (FRAME * frame, high)).collect()
    }

    fn edges(&self, pin: u8, until: u32) -> Vec<(u32, bool)> {
        let all = self.changes.iter().take_while(|(frame, _)| *frame < until);
        let mut edges: Vec<(u32, bool)> = all
            .map(|(frame, pins)| (*frame, pins >> pin & 1 == 1))
            .collect();
        edges.dedup_by_key(|(_, high)| *high);
        edges
    }

    /// Where a pin of a real board, this one, parts from that of the
    /// simulated one, for as long as both were heard. `None` when one was not
    /// heard at all.
    pub fn against(&self, simulated: &Self, pin: u8) -> Option<Parting> {
        let until = self.frames.min(simulated.frames);
        let (real, simulated) = (self.edges(pin, until), simulated.edges(pin, until));
        let ((_, first), (_, should)) = (*real.first()?, *simulated.first()?);
        Some(match (&real[1..], &simulated[1..]) {
            ([], []) if first == should => Parting::Same,
            ([], []) => Parting::Level { high: first },
            ([], _) => Parting::Still { high: first },
            (_, []) => Parting::Restless,
            (moves, others) if is_fast(moves, until) && is_fast(others, until) => {
                let apart = share(&real, until) - share(&simulated, until);
                if apart.abs() < 0.05 {
                    Parting::Same
                } else {
                    Parting::Share { by: apart }
                }
            }
            (moves, others) => paired(moves, others, until),
        })
    }
}

/// How a pin of a real board is not as the simulated one.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Parting {
    /// It is.
    Same,
    /// Neither moves, and they are not at the same level: the real one is
    /// `high` or not.
    Level {
        /// Where the real one is.
        high: bool,
    },
    /// The real one never moves, and the simulated one does.
    Still {
        /// Where it stays.
        high: bool,
    },
    /// The real one moves, and the simulated one never does.
    Restless,
    /// Both go up and down fast, and the real one is high for more of the
    /// time, or for less.
    Share {
        /// How much more, from -1 to 1.
        by: f64,
    },
    /// They do the same, one faster than the other.
    Timing {
        /// How much longer the real one takes: 0.1 is a tenth.
        by: f64,
    },
    /// They do the same until then.
    Unlike {
        /// Since the start.
        at: Duration,
    },
}

fn is_fast(moves: &[(u32, bool)], until: u32) -> bool {
    moves.len() > usize::try_from(until).unwrap_or(usize::MAX) / FAST
}

/// How much of the time a pin is high.
fn share(edges: &[(u32, bool)], until: u32) -> f64 {
    let ends = edges.iter().skip(1).map(|(frame, _)| *frame);
    let spans = edges.iter().zip(ends.chain([until]));
    let high = spans.filter(|((_, high), _)| *high);
    let high: u32 = high.map(|((from, _), to)| to - from).sum();
    f64::from(high) / f64::from(until.max(1))
}

/// Two pins that both move, and not too fast: one move against the other.
fn paired(real: &[(u32, bool)], simulated: &[(u32, bool)], until: u32) -> Parting {
    let at = |frame: u32| FRAME * frame;
    let both: Vec<(f64, f64)> = real
        .iter()
        .zip(simulated)
        .map(|(a, b)| (f64::from(a.0), f64::from(b.0)))
        .collect();
    let is_near = |by: f64, drift: f64| {
        move |(real, simulated): &(f64, f64)| {
            (real - simulated * by).abs() <= SLACK + simulated * drift
        }
    };
    // One that moved once more has to have done so just at the end.
    let more = real.get(both.len()).or(simulated.get(both.len()));
    let is_whole = |by: f64| {
        let end = f64::from(until) * (1.0 - (by - 1.0).abs()) * (1.0 - DRIFT) - SLACK;
        more.is_none_or(|(frame, _)| f64::from(*frame) >= end)
    };
    let starts_same = real.first().map(|edge| edge.1) == simulated.first().map(|edge| edge.1);
    if starts_same {
        if both.iter().all(is_near(1.0, DRIFT)) && is_whole(1.0) {
            return Parting::Same;
        }
        let by = both
            .last()
            .map_or(1.0, |(real, simulated)| real / simulated);
        if both.len() > 2 && both.iter().all(is_near(by, DRIFT)) && is_whole(by) {
            return Parting::Timing { by: by - 1.0 };
        }
    }
    let near = is_near(1.0, DRIFT);
    let same = if starts_same {
        both.iter().take_while(|pair| near(pair)).count()
    } else {
        0
    };
    let moves = [real.get(same), simulated.get(same)];
    let first = moves.into_iter().flatten().map(|(frame, _)| *frame).min();
    Parting::Unlike {
        at: at(first.unwrap_or(until)),
    }
}
