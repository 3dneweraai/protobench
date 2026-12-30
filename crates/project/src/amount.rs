//! Quantities as people write them.

/// A quantity with three digits and a prefix, such as `12.9 mA`.
pub fn quantity(value: f64, unit: &str) -> String {
    let size = value.abs();
    // Less than this is what a solver leaves behind, or no meter shows.
    if size < 5e-9 || unit == "V" && size < 5e-4 {
        return format!("0 {unit}");
    }
    // The first prefix with which it does not round to a thousand.
    let prefixes = [(1e9, "n"), (1e6, "µ"), (1e3, "m"), (1.0, ""), (1e-3, "k")];
    let fits = prefixes.into_iter().find(|(scale, _)| size * scale < 999.5);
    let (scale, prefix) = fits.unwrap_or((1e-6, "M"));
    let shown = value * scale;
    let digits = match shown.abs() {
        s if s < 9.995 => 2,
        s if s < 99.95 => 1,
        _ => 0,
    };
    format!("{shown:.digits$} {prefix}{unit}")
}

/// The same without zeros that say nothing, for a value someone chose.
pub fn nominal(value: f64, unit: &str) -> String {
    let text = quantity(value, unit);
    match text.split_once(' ') {
        Some((number, unit)) if number.contains('.') => {
            let number = number.trim_end_matches('0').trim_end_matches('.');
            format!("{number} {unit}")
        }
        _ => text,
    }
}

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
