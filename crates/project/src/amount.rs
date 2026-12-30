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
