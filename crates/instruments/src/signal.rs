//! A voltage that moves, as straight lines from one instant to the next: what
//! a probe of the bench wrote down.

use std::f64::consts::TAU;

use protobench_contracts::Volt;
use protobench_core::Moment;

/// A straight piece of a signal. Times are in seconds from where it was asked
/// from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Piece {
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) start: f64,
    pub(crate) end: f64,
}

/// The voltages of each moment, before it and after. While nothing holds a
/// line, it is told as what it was last.
fn known(moments: &[Moment]) -> impl Iterator<Item = (u64, f64, f64)> {
    let first = moments
        .iter()
        .find_map(|moment| moment.before.or(moment.after));
    let mut held = first.map_or(0.0, |volts| volts.0);
    moments.iter().map(move |moment| {
        let mut take = |volts: Option<Volt>| {
            held = volts.map_or(held, |volts| volts.0);
            held
        };
        let before = take(moment.before);
        (moment.at.as_ps(), before, take(moment.after))
    })
}

#[allow(clippy::cast_precision_loss)]
fn seconds(picoseconds: u64) -> f64 {
    picoseconds as f64 / 1e12
}

/// A signal between two instants, in straight pieces that leave nothing out.
/// Before the first moment it is what that found, and after the last what that
/// left.
pub(crate) fn pieces(moments: &[Moment], from: u64, until: u64) -> Vec<Piece> {
    let mut all = Vec::new();
    let mut put = |(at, start): (u64, f64), (to, end): (u64, f64)| {
        let (low, high) = (at.max(from), to.min(until));
        if low >= high {
            return;
        }
        let slope = (end - start) / seconds(to - at);
        all.push(Piece {
            from: seconds(low - from),
            to: seconds(high - from),
            start: start + slope * seconds(low - at),
            end: start + slope * seconds(high - at),
        });
    };
    let mut last = None;
    for (at, before, after) in known(moments) {
        put(last.unwrap_or((0, before)), (at, before));
        last = Some((at, after));
    }
    if let Some((at, volts)) = last {
        put((at, volts), (u64::MAX, volts));
    }
    all
}

/// What a signal is at an instant: at that of a jump, what it became.
fn value(moments: &[Moment], at: u64) -> f64 {
    let next = moments.partition_point(|moment| moment.at.as_ps() <= at);
    // One more than that, for where it was going.
    let near = &moments[next.saturating_sub(1)..moments.len().min(next + 1)];
    let pieces = pieces(near, at, at + 1);
    pieces.first().map_or(0.0, |piece| piece.start)
}

/// Something that turns: how large it is, and how far along, as the two sides
/// of a triangle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Phasor {
    pub(crate) re: f64,
    pub(crate) im: f64,
}

impl Phasor {
    pub(crate) fn size(self) -> f64 {
        libm::hypot(self.re, self.im)
    }

    /// This by another one: how many times as large, and how far ahead.
    pub(crate) fn over(self, other: Self) -> Self {
        let whole = other.re * other.re + other.im * other.im;
        Self {
            re: (self.re * other.re + self.im * other.im) / whole,
            im: (self.im * other.re - self.re * other.im) / whole,
        }
    }

    pub(crate) fn minus(self, other: Self) -> Self {
        Self {
            re: self.re - other.re,
            im: self.im - other.im,
        }
    }
}

/// The part of a signal that goes around exactly once between two instants:
/// its height, in volts. What drifts at a steady pace meanwhile, as a capacitor
/// that is still filling does, is left out of it.
pub(crate) fn once_around(moments: &[Moment], from: u64, until: u64) -> Phasor {
    let whole = seconds(until - from);
    let pace = TAU / whole;
    let mut sum = Phasor::default();
    for piece in pieces(moments, from, until) {
        let slope = (piece.end - piece.start) / (piece.to - piece.from);
        // What the integral of `v e^-iwt` is up to an instant.
        let up_to = |at: f64, volts: f64| {
            let (sin, cos) = libm::sincos(pace * at);
            let (one, other) = (slope / (pace * pace), volts / pace);
            // (one + i other) (cos - i sin)
            Phasor {
                re: one * cos + other * sin,
                im: other * cos - one * sin,
            }
        };
        let (end, start) = (up_to(piece.to, piece.end), up_to(piece.from, piece.start));
        sum.re += end.re - start.re;
        sum.im += end.im - start.im;
    }
    sum.im -= (value(moments, until) - value(moments, from)) / pace;
    Phasor {
        re: sum.re * 2.0 / whole,
        im: sum.im * 2.0 / whole,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use protobench_contracts::Time;

    use super::*;

    /// A signal by what it is at each step, in straight lines between them.
    pub(crate) fn drawn(count: u32, step: u64, volts: impl Fn(f64) -> f64) -> Vec<Moment> {
        let moment = |n: u32| {
            let at = u64::from(n) * step;
            let volts = Some(Volt(volts(seconds(at))));
            Moment {
                at: Time::from_ps(at),
                before: volts,
                after: volts,
            }
        };
        (0..=count).map(moment).collect()
    }

    /// The same, but it jumps at each step and stays there until the next.
    pub(crate) fn stepped(moments: Vec<Moment>) -> Vec<Moment> {
        let mut last = None;
        let step = |mut moment: Moment| {
            moment.before = last.unwrap_or(moment.after);
            last = Some(moment.after);
            moment
        };
        moments.into_iter().map(step).collect()
    }

    #[test]
    fn a_signal_is_cut_anywhere() {
        // From 0 to 1 V in a second, and then it falls to 0 at once.
        let mut moments = drawn(1, 1_000_000_000_000, |at| at);
        moments[1].after = Some(Volt(0.0));
        let all = pieces(&moments, 250_000_000_000, 2_000_000_000_000);
        let expected = [(0.0, 0.75, 0.25, 1.0), (0.75, 1.75, 0.0, 0.0)];
        let told = all.iter().map(|p| (p.from, p.to, p.start, p.end));
        assert_eq!(told.collect::<Vec<_>>(), expected);
        assert_eq!(pieces(&[], 0, 1_000), []);
        let [middle, after] = [500_000_000_000, 1_000_000_000_000].map(|at| value(&moments, at));
        assert_eq!((middle, after), (0.5, 0.0));
        // With nothing on it, it stays where it was.
        moments[1].after = None;
        let last = pieces(&moments, 0, 3_000_000_000_000)[1];
        assert_eq!((last.start, last.end), (1.0, 1.0));
    }

    #[test]
    fn what_goes_around_once_is_found_and_what_drifts_is_not_it() {
        // Two volts, a sixth of a turn late, on something that climbs.
        let wave = |at: f64| 2.0 * libm::sin(TAU * at * 1e3 - TAU / 6.0) + 300.0 * at;
        let moments = drawn(3_000, 1_000_000, wave);
        let sine = drawn(3_000, 1_000_000, |at| libm::sin(TAU * at * 1e3));
        let (from, until) = (1_000_000_000, 2_000_000_000);
        let by = once_around(&moments, from, until).over(once_around(&sine, from, until));
        assert!((by.size() - 2.0).abs() < 1e-5, "{by:?}");
        let late = libm::atan2(by.im, by.re).to_degrees();
        assert!((late + 60.0).abs() < 1e-3, "{late}");
        // In steps, it is still there.
        let steps = once_around(&stepped(sine), from, until).size();
        assert!((steps - 1.0).abs() < 1e-3, "{steps}");
    }
}
