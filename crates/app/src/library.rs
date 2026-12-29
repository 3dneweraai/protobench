//! The parts there are to build with, and how they are found.

use protobench_project::{Kind, LedColor};

use crate::text::{describe, nominal, tr};

/// One line of the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub(crate) kind: Kind,
    pub(crate) name: String,
    /// What it is for, in a few words.
    pub(crate) hint: &'static str,
    /// Which picture shows it.
    pub(crate) picture: usize,
}

/// A title and what is under it.
pub(crate) type Section = (&'static str, Vec<Entry>);

/// Every kind there is, as it comes out of the box. The index of each is the
/// index of its picture.
pub(crate) fn kinds() -> Vec<Kind> {
    let mut all = vec![
        Kind::Resistor { ohms: 220.0 },
        Kind::Potentiometer {
            ohms: 10e3,
            turn: 0.5,
        },
        Kind::Capacitor { farads: 100e-9 },
        Kind::Electrolytic { farads: 100e-6 },
        Kind::Diode,
        Kind::Transistor,
        Kind::Button,
        Kind::Switch { closed: false },
        Kind::Encoder { position: 0 },
        Kind::Keypad,
        Kind::LightSensor { light: 0.5 },
        Kind::TemperatureSensor { celsius: 25.0 },
        Kind::DistanceSensor { cm: 30.0 },
        Kind::MotionSensor { moving: false },
        Kind::Dht11 {
            celsius: 24.0,
            humidity: 50.0,
        },
        Kind::Dht22 {
            celsius: 24.0,
            humidity: 50.0,
        },
        Kind::RgbLed,
        Kind::SevenSegment,
        Kind::Lcd,
        Kind::Oled,
        Kind::Ws2812,
        Kind::Buzzer,
        Kind::PassiveBuzzer,
        Kind::Servo,
        Kind::Motor,
        Kind::Relay,
        Kind::ShiftRegister,
    ];
    all.extend(LedColor::ALL.map(|color| Kind::Led { color }));
    all
}

fn hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Resistor { .. } => tr("Limits the current", "Limita a corrente"),
        Kind::Diode => tr("One way only", "Só deixa passar num sentido"),
        Kind::Button => tr("On while pressed", "Liga enquanto aperta"),
        Kind::Switch { .. } => tr("Stays on or off", "Fica ligada ou desligada"),
        Kind::LightSensor { .. } => tr("Feels the light", "Sente a luz do ambiente"),
        Kind::Buzzer => tr("Beeps with 5 V", "Apita com 5 V"),
        Kind::PassiveBuzzer => tr("Plays the note it is given", "Toca a nota que recebe"),
        Kind::Potentiometer { .. } => tr("A knob to read", "Um botão de girar"),
        Kind::Capacitor { .. } => tr("Takes noise away", "Tira o ruído"),
        Kind::Electrolytic { .. } => tr("Stores more energy", "Guarda mais energia"),
        Kind::Transistor => tr("A pin runs more with it", "O pino controla mais corrente"),
        Kind::TemperatureSensor { .. } => tr("NTC of 10 kΩ", "NTC de 10 kΩ"),
        Kind::DistanceSensor { .. } => tr("Ultrasonic, HC-SR04", "Ultrassônico, HC-SR04"),
        Kind::MotionSensor { .. } => tr("Sees who passes, PIR", "Vê quem passa, PIR"),
        Kind::Keypad => tr("16 keys on 8 wires", "16 teclas em 8 fios"),
        Kind::Encoder { .. } => tr(
            "A knob that turns forever, by clicks",
            "Um botão que gira sem fim, aos cliques",
        ),
        Kind::Dht11 { .. } => tr(
            "Warmth and humidity, on one wire",
            "Temperatura e umidade, num fio só",
        ),
        Kind::Dht22 { .. } => tr(
            "The finer one: tenths, and below zero",
            "O mais fino: décimos, e abaixo de zero",
        ),
        Kind::RgbLed => tr("Any color", "Qualquer cor"),
        Kind::SevenSegment => tr("Shows a digit", "Mostra um número"),
        Kind::Lcd => tr(
            "Two lines of text, over I²C",
            "Duas linhas de texto, por I²C",
        ),
        Kind::Oled => tr("128 × 64 dots, over I²C", "128 × 64 pontos, por I²C"),
        Kind::Ws2812 => tr(
            "8 lights of any color, on one wire",
            "8 luzes de qualquer cor, num fio só",
        ),
        Kind::Servo => tr("Goes to an angle", "Vai até um ângulo"),
        Kind::Motor => tr("Turns, with a propeller", "Gira, com hélice"),
        Kind::Relay => tr("Turns on another circuit", "Liga outro circuito"),
        Kind::ShiftRegister => tr(
            "8 outputs from 3 pins, 74HC595",
            "8 saídas com 3 pinos, 74HC595",
        ),
        Kind::Led { .. } => tr(
            "Five colors, with a resistor",
            "Cinco cores, com um resistor",
        ),
    }
}

/// What it is called in the list, without a value: that is chosen later.
pub(crate) fn title(kind: Kind) -> String {
    match kind {
        Kind::Resistor { .. } => "Resistor",
        Kind::Potentiometer { .. } => tr("Potentiometer", "Potenciômetro"),
        Kind::Capacitor { .. } => tr("Ceramic capacitor", "Capacitor cerâmico"),
        Kind::Electrolytic { .. } => tr("Electrolytic capacitor", "Capacitor eletrolítico"),
        _ => return describe(kind),
    }
    .to_owned()
}

/// More words someone may look for, in both languages.
fn words(kind: Kind) -> &'static str {
    match kind {
        Kind::Resistor { .. } => "resistor resistencia ohm r",
        Kind::Diode => "diode diodo 1n4148 retificador",
        Kind::Button => "button botao push tecla entrada input",
        Kind::Switch { .. } => "switch chave interruptor slide entrada input",
        Kind::LightSensor { .. } => "ldr light sensor luz fotoresistor claridade",
        Kind::Buzzer => "buzzer beep som sound apito campainha active ativo",
        Kind::PassiveBuzzer => {
            "buzzer passive passivo som sound tone tom nota note musica music melody melodia \
             speaker alto-falante piezo ky-006"
        }
        Kind::Potentiometer { .. } => "potentiometer potenciometro knob pot trimpot analog",
        Kind::Capacitor { .. } => "capacitor ceramic ceramico condensador",
        Kind::Electrolytic { .. } => "capacitor electrolytic eletrolitico condensador",
        Kind::Transistor => "transistor npn 2n2222 bc547 bc548",
        Kind::TemperatureSensor { .. } => "temperature temperatura ntc termistor calor sensor",
        Kind::DistanceSensor { .. } => "distance distancia ultrasonic ultrassonico hc-sr04 sensor",
        Kind::MotionSensor { .. } => "motion movimento presenca pir hc-sr501 sensor",
        Kind::Keypad => {
            "keypad teclado keys teclas 4x4 matrix matriz membrane membrana senha password \
             numbers numeros entrada input"
        }
        Kind::Encoder { .. } => {
            "encoder rotary rotativo ky-040 ky040 ec11 knob girar clique click quadrature \
             quadratura menu volume entrada input"
        }
        Kind::Dht11 { .. } => {
            "dht11 dht temperature temperatura humidity umidade sensor clima weather ar air"
        }
        Kind::Dht22 { .. } => {
            "dht22 am2302 dht temperature temperatura humidity umidade sensor clima weather ar air"
        }
        Kind::RgbLed => "led rgb color cor colorido",
        Kind::SevenSegment => "display 7 segment segmentos digit numero digito",
        Kind::Lcd => "lcd display tela texto text 16x2 1602 i2c twi pcf8574 hd44780 visor",
        Kind::Oled => {
            "oled display tela ssd1306 128x64 0.96 i2c twi grafico graphic pixels pontos visor"
        }
        Kind::Ws2812 => {
            "ws2812 ws2812b neopixel strip stick fita led rgb pixels luzes lights cores colors \
             addressable enderecavel arco-iris rainbow"
        }
        Kind::Servo => "servo motor sg90 angle angulo",
        Kind::Motor => "motor dc fan helice ventilador",
        Kind::Relay => "relay rele",
        Kind::ShiftRegister => {
            "shift register registrador deslocamento 74hc595 595 chip ci spi outputs saidas"
        }
        Kind::Led { .. } => "led light luz diode diodo lampada",
    }
}

fn section(kind: Kind) -> &'static str {
    match kind {
        Kind::Resistor { .. }
        | Kind::Potentiometer { .. }
        | Kind::Capacitor { .. }
        | Kind::Electrolytic { .. }
        | Kind::Diode
        | Kind::Transistor => tr("Basics", "Básicos"),
        Kind::Button
        | Kind::Switch { .. }
        | Kind::Encoder { .. }
        | Kind::Keypad
        | Kind::LightSensor { .. }
        | Kind::TemperatureSensor { .. }
        | Kind::DistanceSensor { .. }
        | Kind::MotionSensor { .. }
        | Kind::Dht11 { .. }
        | Kind::Dht22 { .. } => tr("Inputs and sensors", "Entradas e sensores"),
        Kind::Led { .. }
        | Kind::RgbLed
        | Kind::SevenSegment
        | Kind::Lcd
        | Kind::Oled
        | Kind::Ws2812
        | Kind::Buzzer
        | Kind::PassiveBuzzer => tr("Light and sound", "Luz e som"),
        Kind::Servo | Kind::Motor | Kind::Relay => tr("Movement and power", "Movimento e potência"),
        Kind::ShiftRegister => "Chips",
    }
}

/// Lower case with no accents, so `botao` finds `Botão`.
fn plain(text: &str) -> String {
    let bare = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' | 'ü' => 'u',
        'ç' => 'c',
        c => c,
    };
    text.chars()
        .flat_map(char::to_lowercase)
        .map(bare)
        .collect()
}

/// Reads a resistance as people write it: `220`, `4.7k`, `4k7`, `1M`, `10 kΩ`.
pub(crate) fn ohms(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches(['Ω', 'Ω']).trim();
    let text = plain(text)
        .trim_end_matches("ohms")
        .trim_end_matches("ohm")
        .replace(' ', "")
        .replace(',', ".");
    let (digits, times) = match text.find(['k', 'm', 'r']) {
        Some(at) => {
            let times = match text.as_bytes()[at] {
                b'k' => 1e3,
                b'm' => 1e6,
                _ => 1.0,
            };
            let (before, after) = (&text[..at], &text[at + 1..]);
            // `4k7` is 4.7k.
            let point = if after.is_empty() { "" } else { "." };
            (format!("{before}{point}{after}"), times)
        }
        None => (text, 1.0),
    };
    let numeric = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let value = digits.parse::<f64>().ok().filter(|_| numeric)? * times;
    (0.1..=100e6).contains(&value).then_some(value)
}

/// What a search finds, by section. Nothing typed finds everything, and a
/// resistance finds a resistor of that value.
pub(crate) fn find(query: &str) -> Vec<Section> {
    let value = ohms(query);
    let wanted = plain(query);
    let wanted: Vec<&str> = wanted.split_whitespace().collect();
    let mut sections: Vec<Section> = Vec::new();
    for (picture, mut kind) in kinds().into_iter().enumerate() {
        let name = title(kind);
        let all = format!("{} {}", plain(&name), words(kind));
        let named = wanted.iter().all(|word| all.contains(word));
        // One line for LEDs, unless a color is asked for: it changes later.
        let colored = matches!(kind, Kind::Led { .. })
            && wanted
                .iter()
                .any(|w| w.len() > 2 && *w != "led" && plain(&name).contains(w));
        if matches!(kind, Kind::Led { color } if color != LedColor::Red) && !colored {
            continue;
        }
        let valued = matches!(kind, Kind::Resistor { .. }) && value.is_some();
        if !named && !valued {
            continue;
        }
        if let (Kind::Resistor { ohms }, Some(value)) = (&mut kind, value) {
            *ohms = value;
        }
        let entry = Entry {
            name: match kind {
                Kind::Resistor { ohms } if value.is_some() => {
                    format!("Resistor {}", nominal(ohms, "Ω"))
                }
                Kind::Led { .. } if !colored => "LED".to_owned(),
                _ => name,
            },
            hint: hint(kind),
            kind,
            picture,
        };
        let title = section(kind);
        match sections.iter_mut().find(|(t, _)| *t == title) {
            Some((_, entries)) => entries.push(entry),
            None => sections.push((title, vec![entry])),
        }
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(query: &str) -> Vec<Kind> {
        let sections = find(query);
        sections
            .into_iter()
            .flat_map(|(_, all)| all)
            .map(|e| e.kind)
            .collect()
    }

    #[test]
    fn parts_are_found_by_name_with_or_without_accents() {
        assert_eq!(found("").len(), kinds().len() - 4);
        assert_eq!(found("botão"), [Kind::Button]);
        assert_eq!(found("BOTAO"), [Kind::Button]);
        assert_eq!(found("ldr"), [Kind::LightSensor { light: 0.5 }]);
        // The two LEDs, the display that has one in its name, and the strip
        // of them.
        assert_eq!(found("led").len(), 4);
        assert_eq!(found("neopixel"), [Kind::Ws2812]);
        assert_eq!(found("ssd1306"), [Kind::Oled]);
        assert_eq!(found("capacitor").len(), 2);
        assert_eq!(found("hc-sr04").len(), 1);
        assert_eq!(found("74hc595"), [Kind::ShiftRegister]);
        assert_eq!(found("registrador"), [Kind::ShiftRegister]);
        assert_eq!(found("motor"), [Kind::Servo, Kind::Motor]);
        let blue = Kind::Led {
            color: LedColor::Blue,
        };
        assert_eq!(found(&plain(&describe(blue))), [blue]);
        assert_eq!(found("xyz"), []);
    }

    #[test]
    fn a_value_finds_that_resistor() {
        for (query, ohms) in [
            ("470", 470.0),
            ("4k7", 4_700.0),
            ("10 kΩ", 10e3),
            ("1M", 1e6),
        ] {
            assert_eq!(found(query), [Kind::Resistor { ohms }], "{query}");
        }
        assert_eq!(ohms("4,7k"), Some(4_700.0));
        for bad in ["", "k", "led", "0", "1e9", "-5", "4k7k"] {
            assert_eq!(ohms(bad), None, "{bad}");
        }
    }
}
