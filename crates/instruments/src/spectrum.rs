//! What a signal is made of: how much of each frequency there is in it.

mod fourier;
#[cfg(test)]
mod tests;

use protobench_core::Moment;

use crate::signal::pieces;

/// How many times more frequencies are worked out than are told: what is above
/// them all comes back as a lower one, and by then there is little of it.
const SPARE: usize = 8;
/// How many frequencies on each side of a tone it spills over to.
const SPILL: usize = 4;
/// Tones this much smaller than the largest are not told.
const FAINT: f64 = 1e-3;

/// How much of each frequency there is in a stretch of a signal.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    step: f64,
    heights: Vec<f64>,
    mean: f64,
    /// A tone is spread over some frequencies: their squares, added up, are so
    /// many times that of its height.
    spread: f64,
}

/// One frequency of a signal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// How many times a second.
    pub hertz: f64,
    /// How far it goes from its middle, in volts.
    pub volts: f64,
}

/// A signal as what repeats in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Tones {
    /// How often all of it repeats. It may be small, or not there at all.
    pub fundamental: Tone,
    /// What is at twice that, three times and on: by how many times it is, in
    /// order. What is too faint to matter is left out.
    pub harmonics: Vec<(u32, Tone)>,
}

impl Tones {
    /// How much of it is harmonics, against the fundamental: 0 for a sine, and
    /// 0.48 for a square wave.
    pub fn distortion(&self) -> f64 {
        let squares = self
            .harmonics
            .iter()
            .map(|(_, tone)| tone.volts * tone.volts);
        squares.sum::<f64>().sqrt() / self.fundamental.volts
    }
}

impl Spectrum {
    /// Of what a probe saw between two instants, in picoseconds: `count`
    /// frequencies, rounded up to a power of two, each a turn more in all that
    /// time than the one before. `None` when nothing was seen, or no time went
    /// by.
    pub fn of(moments: &[Moment], from: u64, until: u64, count: usize) -> Option<Self> {
        /// More than any screen has, and little enough to work out at once.
        const MOST: usize = 1 << 15;
        if moments.is_empty() || until <= from {
            return None;
        }
        let count = count.clamp(16, MOST).next_power_of_two();
        let samples = averages(moments, from, until, count * SPARE * 2);
        #[allow(clippy::cast_precision_loss)]
        let (long, size) = ((until - from) as f64 / 1e12, samples.len() as f64);
        let mean = samples.iter().sum::<f64>() / size;
        let mut power = 0.0;
        let windowed = samples.iter().enumerate().map(|(n, volts)| {
            #[allow(clippy::cast_precision_loss)]
            let window = fourier::window(n as f64 / size);
            power += window * window;
            (volts - mean) * window
        });
        let mut parts: Vec<(f64, f64)> = windowed.map(|volts| (volts, 0.0)).collect();
        fourier::transform(&mut parts);
        let heights = parts.iter().take(count).enumerate().map(|(n, (re, im))| {
            // Each sample is an average, which takes from the fast ones: give
            // it back.
            #[allow(clippy::cast_precision_loss)]
            let turn = std::f64::consts::PI * n as f64 / size;
            let droop = if n == 0 { 1.0 } else { libm::sin(turn) / turn };
            2.0 * libm::hypot(*re, *im) / (size * fourier::WINDOW) / droop
        });
        Some(Self {
            step: 1.0 / long,
            heights: heights.collect(),
            mean,
            spread: power / size / (fourier::WINDOW * fourier::WINDOW),
        })
    }

    /// How far apart its frequencies are, in hertz: the first is at zero.
    pub fn step(&self) -> f64 {
        self.step
    }

    /// How much there is of each frequency, in volts from the middle of it.
    pub fn heights(&self) -> &[f64] {
        &self.heights
    }

    /// What is left when all that moves is taken away, in volts.
    pub fn mean(&self) -> f64 {
        self.mean
    }

    /// The tones that stand out, the largest first: what there is to tell of a
    /// signal that does not repeat.
    pub fn strongest(&self) -> Vec<Tone> {
        let tones = self.peaks().into_iter().map(|(place, volts)| Tone {
            hertz: place * self.step,
            volts,
        });
        let mut tones: Vec<Tone> = tones.collect();
        tones.sort_by(|a, b| b.volts.total_cmp(&a.volts));
        tones
    }

    /// Everything that stands out, from the lowest: where, among the
    /// frequencies, and how high.
    fn peaks(&self) -> Vec<(f64, f64)> {
        let most = self.heights.iter().copied().fold(0.0, f64::max);
        // Less than a tenth of a millivolt is what a solver leaves behind.
        let least = (most * FAINT).max(1e-4);
        let is_peak = |n: &usize| {
            let [before, here, after] = [n - 1, *n, n + 1].map(|n| self.heights[n]);
            here >= least && here > before && here >= after
        };
        let last = self.heights.len() - 1;
        let peaks = (SPILL..last).filter(is_peak);
        peaks.map(|n| self.near(n)).collect()
    }

    /// What there is around a frequency, as if it was one tone: where, and how
    /// high.
    #[allow(clippy::cast_precision_loss)]
    fn near(&self, n: usize) -> (f64, f64) {
        let all = n.saturating_sub(SPILL)..(n + SPILL + 1).min(self.heights.len());
        let (mut power, mut place) = (0.0, 0.0);
        for n in all {
            let square = self.heights[n] * self.heights[n];
            power += square;
            place += square * n as f64;
        }
        if power <= 0.0 {
            return (n as f64, 0.0);
        }
        (place / power, (power / self.spread).sqrt())
    }

    /// The fundamental and the harmonics. `None` when nothing in it moves, and
    /// when it did not go around some five times: then there is too little to
    /// tell.
    pub fn tones(&self) -> Option<Tones> {
        /// The least turns there have to be, and into how many parts the
        /// largest tone is cut in search of what repeats.
        const TURNS: f64 = 5.0;
        const PARTS: u32 = 8;
        let peaks = self.peaks();
        let largest = peaks.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        // How many times a tone is another one, when it is a whole number.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let times = |place: f64, of: f64| {
            let times = (place / of).round();
            let is_near = (place - times * of).abs() < 0.5 && times >= 1.0;
            is_near.then_some(times as u32)
        };
        let explains = |of: f64| {
            let own = peaks
                .iter()
                .filter(|(place, _)| times(*place, of).is_some());
            own.map(|(_, height)| height * height).sum::<f64>()
        };
        let places = (1..=PARTS).map(|part| largest.0 / f64::from(part));
        let places: Vec<(f64, f64)> = places
            .filter(|place| *place >= TURNS)
            .map(|place| (place, explains(place)))
            .collect();
        let most = places.iter().map(|(_, power)| *power).fold(0.0, f64::max);
        // Half of what repeats explains as much as what repeats: the first
        // that does is it.
        let (place, _) = places
            .into_iter()
            .find(|(_, power)| *power >= most * 0.98)?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (_, volts) = self.near(place.round() as usize);
        let tone = |place: f64, volts| Tone {
            hertz: place * self.step,
            volts,
        };
        let harmonics = peaks.iter().filter_map(|&(at, volts)| {
            let times = times(at, place).filter(|times| *times > 1)?;
            Some((times, tone(at, volts)))
        });
        Some(Tones {
            fundamental: tone(place, volts),
            harmonics: harmonics.collect(),
        })
    }
}

/// A signal as so many averages, one after the other, with nothing between
/// them: what is shorter than one of them still counts for what it is.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn averages(moments: &[Moment], from: u64, until: u64, count: usize) -> Vec<f64> {
    let mut all = vec![0.0; count];
    let step = (until - from) as f64 / 1e12 / count as f64;
    for piece in pieces(moments, from, until) {
        let slope = (piece.end - piece.start) / (piece.to - piece.from);
        let mut at = piece.from;
        let mut n = ((at / step) as usize).min(count - 1);
        while at < piece.to && n < count {
            let end = (step * (n + 1) as f64).min(piece.to);
            if end > at {
                let middle = piece.start + slope * (f64::midpoint(at, end) - piece.from);
                all[n] += middle * (end - at) / step;
                at = end;
            }
            n += 1;
        }
    }
    all
}
