//! How much of each frequency a circuit lets through, and how late.

use protobench_core::Moment;

use crate::signal::{Phasor, once_around};

/// What a circuit does to a sine of one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Through {
    /// How many times a second.
    pub hertz: f64,
    /// How large it comes out, against how large it went in.
    pub gain: f64,
    /// How far ahead it comes out, in degrees: less than zero when it is late.
    pub phase: f64,
}

impl Through {
    /// By one turn of what went in and of what came out, between two instants
    /// in picoseconds. `None` when nothing went in.
    pub fn of(went_in: &[Moment], came_out: &[Moment], from: u64, until: u64) -> Option<Self> {
        if until <= from {
            return None;
        }
        let (before, after) = (
            once_around(went_in, from, until),
            once_around(came_out, from, until),
        );
        // Less than a tenth of a millivolt is what a solver leaves behind.
        if before.size() < 1e-4 {
            return None;
        }
        let by = after.over(before);
        #[allow(clippy::cast_precision_loss)]
        let hertz = 1e12 / (until - from) as f64;
        Some(Self {
            hertz,
            gain: by.size(),
            phase: libm::atan2(by.im, by.re).to_degrees(),
        })
    }

    /// Its gain in decibels: 0 for all of it, -3 for the half of its power.
    pub fn decibels(&self) -> f64 {
        20.0 * libm::log10(self.gain.max(1e-9))
    }

    /// Whether another says the same, but for a thousandth.
    pub fn is_near(&self, other: &Self) -> bool {
        let point = |of: &Self| {
            let (sin, cos) = libm::sincos(of.phase.to_radians());
            Phasor {
                re: of.gain * cos,
                im: of.gain * sin,
            }
        };
        let apart = point(self).minus(point(other)).size();
        apart <= 1e-3 * self.gain.max(1e-3)
    }
}

/// Where a circuit begins to hold back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// Half of the power is through here, 3 dB less than where most is.
    pub at: Through,
    /// Whether what is held back is above it, or below.
    pub is_upper: bool,
}

/// What a circuit does to each frequency: what a Bode plot draws.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Response {
    points: Vec<Through>,
}

impl Response {
    /// Everything that was measured, from the lowest frequency.
    pub fn points(&self) -> &[Through] {
        &self.points
    }

    /// Puts one where it goes.
    pub fn add(&mut self, point: Through) {
        let place = self.points.partition_point(|p| p.hertz < point.hertz);
        self.points.insert(place, point);
    }

    /// Where the most gets through.
    pub fn top(&self) -> Option<Through> {
        let points = self.points.iter().copied();
        points.max_by(|a, b| a.gain.total_cmp(&b.gain))
    }

    /// Where the gain is 3 dB below the top. None are told while the top itself
    /// may be past the end of what was measured: there it still climbs.
    pub fn corners(&self) -> Vec<Corner> {
        let Some(top) = self.top() else {
            return Vec::new();
        };
        let half = top.decibels() - 10.0 * libm::log10(2.0);
        let mut corners = Vec::new();
        for [low, high] in self.points.array_windows() {
            let (was, is) = (low.decibels(), high.decibels());
            if (was >= half) == (is >= half) {
                continue;
            }
            let is_upper = was >= half;
            if self.climbs(top, is_upper) {
                continue;
            }
            // Both scales are of how many times, so between two points it is
            // near enough a straight line.
            let part = (half - was) / (is - was);
            corners.push(Corner {
                at: Through {
                    hertz: low.hertz * libm::pow(high.hertz / low.hertz, part),
                    gain: libm::pow(10.0, half / 20.0),
                    phase: low.phase + (high.phase - low.phase) * part,
                },
                is_upper,
            });
        }
        corners
    }

    /// Whether it is still going up at the end of what was measured that is on
    /// the side the most gets through: more than 1 dB each ten times.
    fn climbs(&self, top: Through, is_upper: bool) -> bool {
        let ends = if is_upper {
            self.points
                .first_chunk::<2>()
                .map(|[end, next]| (end, next))
        } else {
            self.points.last_chunk::<2>().map(|[next, end]| (end, next))
        };
        let Some((end, next)) = ends else {
            return false;
        };
        // One that is far below the top is the other side of a band.
        let is_near = top.decibels() - end.decibels() < 1.0;
        let pace = (end.decibels() - next.decibels()) / libm::log10(end.hertz / next.hertz).abs();
        is_near && pace > 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A low-pass and a high-pass, one after the other, told apart by their
    /// corners.
    fn band(low: f64, high: f64, from: f64, to: f64) -> Response {
        let mut response = Response::default();
        let mut hertz = from;
        while hertz <= to {
            let (over, under) = (hertz / high, low / hertz);
            let gain = 1.0 / (1.0 + over * over).sqrt() / (1.0 + under * under).sqrt();
            let phase = (libm::atan(under) - libm::atan(over)).to_degrees();
            response.add(Through { hertz, gain, phase });
            hertz *= libm::pow(10.0, 0.1);
        }
        response
    }

    #[test]
    fn a_corner_is_where_half_of_the_power_is() {
        let [corner] = band(0.0, 1_000.0, 10.0, 1e5).corners()[..] else {
            panic!("a low-pass has one corner")
        };
        assert!(corner.is_upper);
        assert!((corner.at.hertz - 1_000.0).abs() < 5.0, "{corner:?}");
        assert!((corner.at.phase + 45.0).abs() < 0.5, "{corner:?}");
        assert!((corner.at.decibels() + 3.01).abs() < 0.01);

        let corners = band(100.0, 1e5, 1.0, 1e7).corners();
        let told: Vec<bool> = corners.iter().map(|corner| corner.is_upper).collect();
        assert_eq!(told, [false, true]);
        assert!((corners[0].at.hertz - 100.0).abs() < 1.0);
    }

    #[test]
    fn no_corner_is_told_by_a_top_that_was_not_seen() {
        // All of it on the way down, and then on the way up.
        assert_eq!(band(0.0, 10.0, 1_000.0, 1e6).corners(), []);
        assert_eq!(band(1e6, 1e9, 1.0, 1e4).corners(), []);
        assert_eq!(Response::default().corners(), []);
        // Nothing is held back.
        assert_eq!(band(0.0, 1e9, 1.0, 1e4).corners(), []);
    }
}
