//! What the window says, in English or in Portuguese: the language of the
//! system, until the person picks one, and theirs from then on.

use std::sync::atomic::{AtomicU8, Ordering};

use protobench_project::{Kind, LedColor};

/// A language the window speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Language {
    English,
    Portuguese,
}

impl Language {
    pub(crate) const ALL: [Self; 2] = [Self::English, Self::Portuguese];

    /// How it is written where it is kept, and on a page.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Portuguese => "pt",
        }
    }

    /// What it calls itself.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Portuguese => "Português",
        }
    }

    /// The one that was kept, by its code.
    pub(crate) fn read(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    /// The one a system speaks, by its locale: `pt-BR` is Portuguese, and
    /// any other is English.
    pub(crate) fn of_system(locale: Option<&str>) -> Self {
        if locale.is_some_and(|locale| locale.to_lowercase().starts_with("pt")) {
            Self::Portuguese
        } else {
            Self::English
        }
    }

    /// Its words, of the two.
    pub(crate) fn pick(self, english: &'static str, portuguese: &'static str) -> &'static str {
        match self {
            Self::English => english,
            Self::Portuguese => portuguese,
        }
    }
}

/// The language being spoken: 0 until it is first asked for.
static SPOKEN: AtomicU8 = AtomicU8::new(0);

/// The language the window speaks: the one the person picked, here or last
/// time, and with none picked the one of the system.
pub(crate) fn language() -> Language {
    match SPOKEN.load(Ordering::Relaxed) {
        1 => Language::English,
        2 => Language::Portuguese,
        _ => {
            let system = || Language::of_system(sys_locale::get_locale().as_deref());
            let language = crate::store::load_language().unwrap_or_else(system);
            set(language);
            language
        }
    }
}

fn set(language: Language) {
    let spoken = match language {
        Language::English => 1,
        Language::Portuguese => 2,
    };
    SPOKEN.store(spoken, Ordering::Relaxed);
}

/// Speaks another language from now on, and the next time too.
pub(crate) fn speak(language: Language) {
    set(language);
    crate::store::save_language(language);
}

/// Picks the English or the Portuguese words.
pub(crate) fn tr(english: &'static str, portuguese: &'static str) -> &'static str {
    language().pick(english, portuguese)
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

/// A name of a person's own cut to this many letters, where there is no room
/// for all of it.
pub(crate) fn short(name: &str, most: usize) -> String {
    if name.chars().count() <= most {
        return name.to_owned();
    }
    let start: String = name.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", start.trim_end())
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
        Kind::PassiveBuzzer => tr("Passive buzzer", "Buzzer passivo").to_owned(),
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
        Kind::Oled => tr("OLED display, 128 × 64", "Display OLED 128 × 64").to_owned(),
        Kind::Encoder { .. } => tr("Rotary encoder", "Encoder rotativo").to_owned(),
        Kind::Keypad => tr("Keypad, 4 × 4", "Teclado 4 × 4").to_owned(),
        Kind::Ws2812 => tr("Light strip, 8 × WS2812", "Fita de 8 LEDs WS2812").to_owned(),
        Kind::Dht11 { .. } => tr("DHT11 sensor", "Sensor DHT11").to_owned(),
        Kind::Dht22 { .. } => tr("DHT22 sensor", "Sensor DHT22").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_the_one_picked_or_the_one_of_the_system() {
        for (locale, language) in [
            (Some("pt-BR"), Language::Portuguese),
            (Some("pt_PT.UTF-8"), Language::Portuguese),
            (Some("PT"), Language::Portuguese),
            (Some("en-US"), Language::English),
            (Some("es-AR"), Language::English),
            (Some(""), Language::English),
            (None, Language::English),
        ] {
            assert_eq!(Language::of_system(locale), language, "{locale:?}");
        }
        // What is kept reads back, and what is not a language is none.
        for language in Language::ALL {
            assert_eq!(Language::read(language.code()), Some(language));
        }
        for code in ["", "pt-BR", "PT", "fr", "english"] {
            assert_eq!(Language::read(code), None, "{code}");
        }
        assert_eq!(Language::English.pick("Pause", "Pausar"), "Pause");
        assert_eq!(Language::Portuguese.pick("Pause", "Pausar"), "Pausar");
        assert_eq!(Language::Portuguese.name(), "Português");
    }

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
