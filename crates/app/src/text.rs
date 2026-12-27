//! What the window says, in the language of the system.

use std::sync::OnceLock;

use protobench_project::{Kind, LedColor};

/// Picks the English or the Portuguese words.
pub(crate) fn tr(english: &'static str, portuguese: &'static str) -> &'static str {
    static PORTUGUESE: OnceLock<bool> = OnceLock::new();
    let is_portuguese = || sys_locale::get_locale().is_some_and(|l| l.starts_with("pt"));
    if *PORTUGUESE.get_or_init(is_portuguese) {
        portuguese
    } else {
        english
    }
}

/// A quantity with three digits and a prefix, such as `12.9 mA`.
pub(crate) fn quantity(value: f64, unit: &str) -> String {
    let size = value.abs();
    let (scale, prefix) = match size {
        // Less than this is what a solver leaves behind, not a measurement.
        _ if size < 5e-9 => return format!("0 {unit}"),
        _ if size < 1e-6 => (1e9, "n"),
        _ if size < 1e-3 => (1e6, "µ"),
        _ if size < 1.0 => (1e3, "m"),
        _ if size < 1e3 => (1.0, ""),
        _ if size < 1e6 => (1e-3, "k"),
        _ => (1e-6, "M"),
    };
    let shown = value * scale;
    let digits = match shown.abs() {
        s if s < 9.995 => 2,
        s if s < 99.95 => 1,
        _ => 0,
    };
    format!("{shown:.digits$} {prefix}{unit}")
}

/// The same without zeros that say nothing, for a value someone chose.
pub(crate) fn nominal(value: f64, unit: &str) -> String {
    let text = quantity(value, unit);
    match text.split_once(' ') {
        Some((number, unit)) if number.contains('.') => {
            let number = number.trim_end_matches('0').trim_end_matches('.');
            format!("{number} {unit}")
        }
        _ => text,
    }
}

/// What a part is, in a few words.
pub(crate) fn describe(kind: Kind) -> String {
    match kind {
        Kind::Resistor { ohms } => format!("{} {}", tr("Resistor", "Resistor"), nominal(ohms, "Ω")),
        Kind::Led { color } => match color {
            LedColor::Red => tr("Red LED", "LED vermelho"),
            LedColor::Yellow => tr("Yellow LED", "LED amarelo"),
            LedColor::Green => tr("Green LED", "LED verde"),
            LedColor::Blue => tr("Blue LED", "LED azul"),
            LedColor::White => tr("White LED", "LED branco"),
        }
        .to_owned(),
        Kind::Button => tr("Push button", "Botão").to_owned(),
        Kind::Diode => tr("Diode", "Diodo").to_owned(),
        Kind::Switch { .. } => tr("Switch", "Chave").to_owned(),
        Kind::LightSensor { .. } => tr("Light sensor", "Sensor de luz").to_owned(),
        Kind::Buzzer => "Buzzer".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_keep_three_digits() {
        assert_eq!(quantity(0.012_88, "A"), "12.9 mA");
        assert_eq!(quantity(5.0, "V"), "5.00 V");
        assert_eq!(quantity(0.0, "W"), "0 W");
        assert_eq!(quantity(142.4e-6, "A"), "142 µA");
        assert_eq!(quantity(-0.002, "A"), "-2.00 mA");
        assert_eq!(nominal(220.0, "Ω"), "220 Ω");
        assert_eq!(nominal(4_700.0, "Ω"), "4.7 kΩ");
        assert_eq!(nominal(1_000.0, "Ω"), "1 kΩ");
    }
}
