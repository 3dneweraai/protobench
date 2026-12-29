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

/// A capacitance as people write it: in farads there are only tiny ones, and
/// nobody says millifarad.
pub(crate) fn capacitance(farads: f64) -> String {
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
        Kind::Potentiometer { ohms, .. } => {
            let name = tr("Potentiometer", "Potenciômetro");
            format!("{name} {}", nominal(ohms, "Ω"))
        }
        Kind::Capacitor { farads } => {
            let name = tr("Ceramic capacitor", "Capacitor cerâmico");
            format!("{name} {}", capacitance(farads))
        }
        Kind::Electrolytic { farads } => {
            let name = tr("Electrolytic capacitor", "Capacitor eletrolítico");
            format!("{name} {}", capacitance(farads))
        }
        Kind::Transistor => tr("NPN transistor", "Transistor NPN").to_owned(),
        Kind::TemperatureSensor { .. } => {
            tr("Temperature sensor", "Sensor de temperatura").to_owned()
        }
        Kind::DistanceSensor { .. } => tr("Distance sensor", "Sensor de distância").to_owned(),
        Kind::MotionSensor { .. } => tr("Motion sensor", "Sensor de movimento").to_owned(),
        Kind::RgbLed => tr("RGB LED", "LED RGB").to_owned(),
        Kind::SevenSegment => tr("7-segment display", "Display de 7 segmentos").to_owned(),
        Kind::Servo => "Servo".to_owned(),
        Kind::Motor => tr("DC motor", "Motor DC").to_owned(),
        Kind::Relay => tr("Relay", "Relé").to_owned(),
        Kind::Lcd => tr("LCD display, 16 × 2", "Display LCD 16 × 2").to_owned(),
        Kind::ShiftRegister => tr("Shift register", "Registrador de deslocamento").to_owned(),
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
        // What rounds to a thousand of one prefix is one of the next.
        assert_eq!(quantity(999.6e-6, "A"), "1.00 mA");
        assert_eq!(quantity(999.4e-6, "A"), "999 µA");
        assert_eq!(quantity(0.9999, "V"), "1.00 V");
        assert_eq!(quantity(2.2e6, "Ω"), "2.20 MΩ");
        assert_eq!(nominal(220.0, "Ω"), "220 Ω");
        assert_eq!(nominal(4_700.0, "Ω"), "4.7 kΩ");
        assert_eq!(nominal(1_000.0, "Ω"), "1 kΩ");
        assert_eq!(capacitance(100e-9), "100 nF");
        assert_eq!(capacitance(22e-12), "22 pF");
        assert_eq!(capacitance(4.7e-6), "4.7 µF");
        assert_eq!(capacitance(1_000e-6), "1000 µF");
    }
}
