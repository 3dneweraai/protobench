//! The fast Fourier transform, and the window a stretch of signal is looked at
//! through.

use std::f64::consts::TAU;

/// The average of [`window`].
pub(super) const WINDOW: f64 = 0.358_75;

/// How much of a signal is let through at a part of the stretch, from 0 to 1:
/// nothing at its ends, so that cutting it there adds nothing to it. It is the
/// window of Blackman and Harris, which spills a hundred-thousandth.
pub(super) fn window(part: f64) -> f64 {
    let turn = |times: f64| libm::cos(TAU * times * part);
    WINDOW - 0.488_29 * turn(1.0) + 0.141_28 * turn(2.0) - 0.011_68 * turn(3.0)
}

/// Turns samples, as many as a power of two, into how much there is of each
/// frequency, real and imaginary.
#[allow(clippy::cast_precision_loss)]
pub(super) fn transform(parts: &mut [(f64, f64)]) {
    let count = parts.len();
    if count < 2 {
        return;
    }
    debug_assert!(count.is_power_of_two());
    let bits = count.trailing_zeros();
    for n in 0..count {
        let other = n.reverse_bits() >> (usize::BITS - bits);
        if other > n {
            parts.swap(n, other);
        }
    }
    let turns: Vec<(f64, f64)> = (0..count / 2)
        .map(|n| {
            let (sin, cos) = libm::sincos(-TAU * n as f64 / count as f64);
            (cos, sin)
        })
        .collect();
    let mut half = 1;
    while half < count {
        for block in parts.chunks_exact_mut(half * 2) {
            let (low, high) = block.split_at_mut(half);
            let turns = turns.iter().step_by(count / 2 / half);
            for ((a, b), (cos, sin)) in low.iter_mut().zip(high).zip(turns) {
                let turned = (b.0 * cos - b.1 * sin, b.0 * sin + b.1 * cos);
                *b = (a.0 - turned.0, a.1 - turned.1);
                *a = (a.0 + turned.0, a.1 + turned.1);
            }
        }
        half *= 2;
    }
}
