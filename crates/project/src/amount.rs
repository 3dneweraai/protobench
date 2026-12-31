//! Quantities as people write them.

/// A capacitance as people write it: in farads there are only tiny ones, and
/// nobody says millifarad.
pub fn capacitance(farads: f64) -> String {
    let (value, unit) = match farads {
        f if f < 0.999e-9 => (f * 1e12, "pF"),
        f if f < 0.999e-6 => (f * 1e9, "nF"),
        f => (f * 1e6, "µF"),
    };
    let text = format!("{value:.1}");
    format!(
        "{} {unit}",
        text.trim_end_matches('0').trim_end_matches('.')
    )
}

/// The colors a resistor is marked with, and what each is called. The first
/// ten are the digits, from 0 to 9.
pub const BANDS: [[&str; 2]; 12] = [
    ["black", "preto"],
    ["brown", "marrom"],
    ["red", "vermelho"],
    ["orange", "laranja"],
    ["yellow", "amarelo"],
    ["green", "verde"],
    ["blue", "azul"],
    ["violet", "violeta"],
    ["gray", "cinza"],
    ["white", "branco"],
    ["gold", "dourado"],
    ["silver", "prateado"],
];

/// The bands that tell the value of a resistor, each by its place in
/// [`BANDS`]: `DIGITS` of them, and the one that says by how much they are
/// multiplied. Common ones have two digits, and the more exact ones three.
pub fn bands<const DIGITS: usize>(ohms: f64) -> ([usize; DIGITS], usize) {
    const GOLD: usize = 10;
    const SILVER: usize = 11;
    let count = i32::try_from(DIGITS).unwrap_or(2);
    // The digits as one number, `limit` or more of it being one digit too many.
    let limit = 10_f64.powi(count);
    let (mut value, mut power) = (ohms, 0_i32);
    while value >= limit - 0.5 && power < 9 {
        value /= 10.0;
        power += 1;
    }
    while value < limit / 10.0 - 0.05 && power > -2 {
        value *= 10.0;
        power -= 1;
    }
    let mut left = value.round().clamp(0.0, limit - 1.0);
    let mut digits = [0; DIGITS];
    for digit in digits.iter_mut().rev() {
        let last = left % 10.0;
        *digit = (0..10_u8)
            .find(|n| (f64::from(*n) - last).abs() < 0.5)
            .map_or(0, usize::from);
        left = (left / 10.0).floor();
    }
    let times = match power {
        -2 => SILVER,
        -1 => GOLD,
        power => usize::try_from(power).unwrap_or(0),
    };
    (digits, times)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resistor_is_told_by_its_bands() {
        let told = |ohms: f64| {
            let ([a, b], times) = bands::<2>(ohms);
            [a, b, times].map(|band| BANDS[band][0]).join(" ")
        };
        for (ohms, bands) in [
            (220.0, "red red brown"),
            (1_000.0, "brown black red"),
            (47_000.0, "yellow violet orange"),
            (10.0, "brown black black"),
            (4.7, "yellow violet gold"),
            (0.47, "yellow violet silver"),
            (1e6, "brown black green"),
        ] {
            assert_eq!(told(ohms), bands, "{ohms}");
        }
        let exact = |ohms: f64| {
            let ([a, b, c], times) = bands::<3>(ohms);
            [a, b, c, times].map(|band| BANDS[band][0]).join(" ")
        };
        assert_eq!(exact(220.0), "red red black black");
        assert_eq!(exact(10_000.0), "brown black black red");
        assert_eq!(exact(4.7), "yellow violet black silver");
    }
}
