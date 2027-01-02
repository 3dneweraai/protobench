//! A leg that is brought somewhere by what is around it: the output of an
//! amplifier, of a comparator, of a regulator.
//!
//! Its aim is a straight line of the voltages around it, held between how near
//! it gets to each side and how fast it goes; what it gives is a straight line
//! of how far the leg is from that, held between nothing and the most it can.
//! So at each place it is on a straight piece, and all go along from a piece to
//! the one beside it, never over one: with an amplifier of a hundred thousand
//! times, whose whole range is fifty microvolts at its input, one that jumps
//! from end to end goes back and forth for ever.

use protobench_contracts::{NodeId, Side, Steering};

use super::{LEAK, Rows};
use crate::math::exp;

/// Less than this over an end is still on it, in volts and in amperes.
const EDGE: f64 = 1e-9;
/// How many times it goes twice as far to find where a piece ends.
const FARTHEST: usize = 60;

/// How a leg goes to its aim while the rest is solved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Aims {
    /// It is there.
    There,
    /// It stays where it is.
    Held,
    /// So many seconds later it has moved with the rest.
    After(f64),
}

/// The piece of it that it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct On {
    /// Going down or up as fast as it can, or not.
    speed: i8,
    /// As near as it gets to its lower side, or to its higher, or between. And
    /// 2 or -2 where the leg is held farther out than that by something else:
    /// it lets go of it there.
    pub(super) end: i8,
    /// What goes by it: the most to the lower side, some, some from the higher,
    /// the most. 0 when its supply is too little for it to do anything.
    flow: i8,
}

impl On {
    /// As a number, to be kept with the junctions of the others. Zero is where
    /// all begin.
    pub(super) fn kept(self) -> f64 {
        f64::from((self.speed + 1) + 3 * (self.end + 2) + 15 * (self.flow + 2) + 1)
    }

    pub(super) fn of(kept: f64) -> Self {
        #[allow(clippy::cast_possible_truncation)]
        let code = kept as i8 - 1;
        if code < 0 {
            return Self {
                speed: 0,
                end: 0,
                flow: 1,
            };
        }
        Self {
            speed: code % 3 - 1,
            end: code / 3 % 5 - 2,
            flow: code / 15 - 2,
        }
    }
}

/// Where its aim is above what it is told from: `none + each * across`, no less
/// than `least` and no more than `most`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Law {
    none: f64,
    each: f64,
    least: f64,
    most: f64,
}

/// One of them, with what it is told by.
#[derive(Debug)]
pub(super) struct Leg {
    pub(super) out: NodeId,
    pub(super) high: Option<Side>,
    pub(super) low: Option<Side>,
    pub(super) steering: Steering,
}

/// What a solution makes of one.
pub(super) struct Found {
    /// The piece it is on by it.
    pub(super) on: On,
    /// Where it aims, above what that is told from.
    pub(super) aim: f64,
    /// How far what steers it would take it, with no end.
    pub(super) wants: f64,
    /// How far its aim is from the end below it and from the one above.
    pub(super) room: [f64; 2],
    /// What it gives, and what it takes.
    pub(super) gives: f64,
    pub(super) takes: f64,
}

/// How much of a step goes by where it ends and not by where it began, for what
/// goes `lengths` times its own time to come out where it does: half for a
/// short one, all for a long one.
fn share(lengths: f64) -> f64 {
    if lengths < 1e-3 {
        0.5
    } else {
        1.0 / (1.0 - exp(-lengths)) - 1.0 / lengths
    }
}

impl Leg {
    /// Whether it takes a while to get where it aims.
    pub(super) fn is_slow(&self) -> bool {
        self.steering.hertz.is_finite()
    }

    /// How much of the way to its aim it goes in a second, with what steers it
    /// standing still.
    fn rate(&self) -> f64 {
        std::f64::consts::TAU * self.steering.hertz / self.steering.gain
    }

    /// How fast it goes when it is at `aim` and wants to be elsewhere.
    pub(super) fn speed(&self, aim: f64, wants: f64, end: i8) -> f64 {
        let slew = self.steering.slew;
        let speed = ((wants - aim) * self.rate()).clamp(-slew, slew);
        // At an end it goes no further.
        if speed * f64::from(end) > 0.0 {
            0.0
        } else {
            speed
        }
    }

    /// What its aim is by, when it was at `aim` and going at `speed`, `left`
    /// from where it will be.
    pub(super) fn law(&self, aims: Aims, aim: f64, speed: f64, left: f64) -> Law {
        let Steering {
            gain, volts, slew, ..
        } = self.steering;
        let free = Law {
            none: gain * volts.0,
            each: gain,
            least: f64::NEG_INFINITY,
            most: f64::INFINITY,
        };
        match aims {
            Aims::Held if self.is_slow() => Law {
                none: aim,
                each: 0.0,
                ..free
            },
            Aims::After(seconds) if self.is_slow() => {
                let lengths = if left * speed > 0.0 {
                    seconds * speed / left
                } else {
                    0.0
                };
                let share = share(lengths);
                let from = aim + seconds * (1.0 - share) * speed;
                let by = seconds * share * self.rate();
                let (kept, by) = (from / (1.0 + by), by / (1.0 + by));
                Law {
                    none: kept + by * free.none,
                    each: by * gain,
                    least: from - seconds * share * slew,
                    most: from + seconds * share * slew,
                }
            }
            _ => free,
        }
    }

    fn has(side: Option<Side>) -> bool {
        side.is_some_and(|side| side.most.0 > 0.0)
    }

    /// Adds what it does to a piece of circuit, by the piece of it it is on.
    pub(super) fn add(&self, rows: &mut Rows, on: On, law: &Law) {
        let by = 1.0 / self.steering.series.0;
        let (from, out) = (self.steering.from, self.out);
        // How far its aim is above the leg: volts of some node, and the rest.
        let (node, rest, each) = match (on.end, self.high, self.low) {
            (1, Some(high), _) => (high.node, -high.drop.0, 0.0),
            (-1, _, Some(low)) => (low.node, low.drop.0, 0.0),
            _ => match on.speed {
                -1 if law.least.is_finite() => (from, law.least, 0.0),
                1 if law.most.is_finite() => (from, law.most, 0.0),
                _ => (from, law.none, law.each),
            },
        };
        let [plus, minus] = self.steering.of.unwrap_or([out; 2]);
        for (side, sign) in [(self.high, 1_i8), (self.low, -1)] {
            let Some(side) = side else { continue };
            // What goes from the leg to this side: less than nothing when it
            // comes from it.
            let terms = [
                (-by, node, out),
                (-by * each, plus, minus),
                (LEAK, out, side.node),
            ];
            let (terms, offset) = match on.flow * sign {
                _ if on.end.abs() == 2 => (&terms[2..], 0.0),
                1 => (&terms[..], -by * rest),
                2 => (&terms[2..], -f64::from(sign) * side.most.0),
                _ => (&terms[2..], 0.0),
            };
            rows.current(out, side.node, terms, offset);
        }
    }

    /// What it comes to at these voltages, when it was taken to be on `was`.
    pub(super) fn find(&self, volts: impl Fn(NodeId) -> f64, law: &Law, was: On) -> Found {
        let (from, out) = (volts(self.steering.from), volts(self.out));
        let across = self
            .steering
            .of
            .map_or(0.0, |[plus, minus]| volts(plus) - volts(minus));
        let wants = self.steering.gain * (self.steering.volts.0 + across);
        let free = law.none + law.each * across;
        let speed = i8::from(free > law.most + EDGE) - i8::from(free < law.least - EDGE);
        let free = from + free.clamp(law.least, law.most);
        let top = self.high.map(|high| volts(high.node) - high.drop.0);
        let bottom = self.low.map(|low| volts(low.node) + low.drop.0);
        if let (Some(top), Some(bottom)) = (top, bottom)
            && top < bottom - EDGE
        {
            // There is not enough to feed it.
            let on = On {
                speed,
                end: 0,
                flow: 0,
            };
            return Found {
                on,
                aim: 0.0,
                wants: 0.0,
                room: [f64::INFINITY; 2],
                gives: 0.0,
                takes: 0.0,
            };
        }
        // Past an end it takes nothing from a leg that is held farther out. On
        // a corner, which is where all is with nothing fed, it stays on the
        // side it was: rounding chooses none.
        let edge = |is: bool| if is { -EDGE } else { EDGE };
        let (mut aim, mut end) = (free, 0);
        if let Some(top) = top.filter(|top| free - top.max(out) > edge(was.end > 0)) {
            aim = top.max(out);
            end = if out - top > edge(was.end == 2) { 2 } else { 1 };
        }
        if let Some(bottom) = bottom.filter(|low| low.min(out) - free > edge(was.end < 0)) {
            aim = bottom.min(out);
            end = if bottom - out > edge(was.end == -2) {
                -2
            } else {
                -1
            };
        }
        let gives = (aim - out) / self.steering.series.0;
        let most = |side: Option<Side>| side.map_or(0.0, |side| side.most.0);
        let (up, down) = (most(self.high), most(self.low));
        let flow = match gives {
            _ if gives > up + EDGE => 2,
            _ if gives < -down - EDGE => -2,
            // With nothing through it, either side does: rounding chooses none.
            _ if gives.abs() <= EDGE && was.flow == 1 && Self::has(self.high) => 1,
            _ if gives.abs() <= EDGE && was.flow == -1 && Self::has(self.low) => -1,
            _ if gives > 0.0 && Self::has(self.high) => 1,
            _ if gives < 0.0 && Self::has(self.low) => -1,
            _ if Self::has(self.high) => 1,
            _ => -1,
        };
        Found {
            on: On { speed, end, flow },
            aim: aim - from,
            wants,
            room: [
                bottom.map_or(f64::INFINITY, |bottom| aim - bottom),
                top.map_or(f64::INFINITY, |top| top - aim),
            ],
            gives: gives.clamp(0.0, up),
            takes: (-gives).clamp(0.0, down),
        }
    }
}

/// All the legs of a piece of circuit, and the row each node is in.
pub(super) struct Walk<'a> {
    pub(super) laws: &'a [(usize, Leg, Law)],
    pub(super) row_of: &'a [usize],
}

impl Walk<'_> {
    fn find(&self, n: usize, all: &[f64], kept: &[[f64; 2]]) -> (On, Found) {
        let (element, leg, law) = &self.laws[n];
        let volts = |node: NodeId| all[self.row_of[node.0 as usize]];
        let was = On::of(kept[*element][0]);
        (was, leg.find(volts, law, was))
    }

    /// Whether one of them is on another piece than the one it is taken to be
    /// on.
    fn leaves(&self, all: &[f64], kept: &[[f64; 2]]) -> bool {
        (0..self.laws.len()).any(|n| {
            let (was, found) = self.find(n, all, kept);
            found.on != was
        })
    }

    fn put(&self, all: &[f64], kept: &mut [[f64; 2]]) {
        for (n, (element, ..)) in self.laws.iter().enumerate() {
            let (_, found) = self.find(n, all, kept);
            kept[*element] = [found.on.kept(), found.aim];
        }
    }

    /// Goes from `at`, where all of them are on the pieces they are kept on,
    /// in a straight line to what comes of those, and stops where the first of
    /// them leaves its own: there it takes the next one, and no other does.
    /// Nothing is skipped, so it cannot go around, and where the whole is
    /// turned, as in the middle of what feeds itself, the way out of it is
    /// back. That is how Katzenelson went through circuits of straight pieces.
    ///
    /// `at` is empty before the first of them, which goes there at once. It is
    /// left at where it stopped, and so is `solution`. Whether it is not there
    /// yet.
    pub(super) fn go(
        &self,
        at: &mut Vec<f64>,
        solution: &mut [f64],
        kept: &mut [[f64; 2]],
        is_turned: bool,
    ) -> bool {
        let is_off = self.leaves(solution, kept);
        if at.is_empty() {
            if is_turned && !is_off {
                // It is held in the middle only as a pencil is on its tip, and
                // falls to a side. One that takes its time does so by itself.
                for (n, (element, leg, _)) in self.laws.iter().enumerate() {
                    let (_, found) = self.find(n, solution, kept);
                    if leg.is_slow() || found.on.end != 0 {
                        continue;
                    }
                    let end = if Leg::has(leg.high) { 1 } else { -1 };
                    let on = On {
                        end,
                        flow: end,
                        ..found.on
                    };
                    kept[*element][0] = on.kept();
                    return true;
                }
            }
            self.put(solution, kept);
            at.extend_from_slice(solution);
            return is_off;
        }
        let along = |far: f64, all: &mut Vec<f64>| {
            all.clear();
            let pairs = at.iter().zip(&*solution);
            all.extend(pairs.map(|(from, to)| from + far * (to - from)));
        };
        let mut all = Vec::new();
        let way = if is_turned { -1.0 } else { 1.0 };
        let mut far = 1.0;
        let mut ends = is_off;
        if is_turned {
            ends = false;
            for _ in 0..FARTHEST {
                along(way * far, &mut all);
                ends = self.leaves(&all, kept);
                if ends {
                    break;
                }
                far *= 2.0;
            }
        }
        if !ends {
            self.put(solution, kept);
            at.copy_from_slice(solution);
            return is_off;
        }
        let mut near = 0.0;
        loop {
            let middle = f64::midpoint(near, far);
            if middle <= near || middle >= far {
                break;
            }
            along(way * middle, &mut all);
            if self.leaves(&all, kept) {
                far = middle;
            } else {
                near = middle;
            }
        }
        along(way * far, &mut all);
        self.put(&all, kept);
        solution.copy_from_slice(&all);
        at.copy_from_slice(&all);
        true
    }
}
