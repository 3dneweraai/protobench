//! The parts there are to build with, and how they are found.

use protobench_project::{Kind, LedColor};

use crate::text::{capacitance, describe, nominal, tr};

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

/// What parts are kept together by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Basics,
    Inputs,
    Shows,
    Power,
    Chips,
}

impl Group {
    pub(crate) const ALL: [Self; 5] = [
        Self::Basics,
        Self::Inputs,
        Self::Shows,
        Self::Power,
        Self::Chips,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Basics => tr("Basics", "Básicos"),
            Self::Inputs => tr("Inputs and sensors", "Entradas e sensores"),
            Self::Shows => tr("Light and sound", "Luz e som"),
            Self::Power => tr("Movement and power", "Movimento e potência"),
            Self::Chips => "Chips",
        }
    }

    /// The same where there is little room for it.
    pub(crate) fn short(self) -> &'static str {
        match self {
            Self::Inputs => tr("Inputs", "Entradas"),
            Self::Shows => tr("Light", "Luz"),
            Self::Power => tr("Power", "Potência"),
            Self::Basics | Self::Chips => self.title(),
        }
    }

    /// The part that stands for it, by its picture.
    pub(crate) fn picture(self) -> usize {
        let stands = |kind: &Kind| match self {
            Self::Basics => matches!(kind, Kind::Resistor { .. }),
            Self::Inputs => matches!(kind, Kind::Button),
            Self::Shows => matches!(kind, Kind::Led { .. }),
            Self::Power => matches!(kind, Kind::Motor),
            Self::Chips => matches!(kind, Kind::ShiftRegister),
        };
        kinds().iter().position(stands).unwrap_or(0)
    }
}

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

/// What it does, in both languages: in a few words that need no other part to
/// be understood.
pub(crate) fn hints(kind: Kind) -> [&'static str; 2] {
    match kind {
        Kind::Resistor { .. } => [
            "Limits the current through a circuit",
            "Limita a corrente de um circuito",
        ],
        Kind::Diode => [
            "Lets current pass in one direction only",
            "Deixa a corrente passar num sentido só",
        ],
        Kind::Button => [
            "Closes a contact while you press it",
            "Fecha um contato enquanto você aperta",
        ],
        Kind::Switch { .. } => [
            "Turns on or off and stays that way",
            "Liga ou desliga e fica assim",
        ],
        Kind::LightSensor { .. } => [
            "Measures how bright it is around it",
            "Mede a claridade do ambiente",
        ],
        Kind::Buzzer => [
            "Beeps at a fixed pitch when powered",
            "Apita num tom fixo quando recebe energia",
        ],
        Kind::PassiveBuzzer => [
            "Plays notes and melodies from a program",
            "Toca notas e melodias que o programa manda",
        ],
        Kind::Potentiometer { .. } => [
            "A knob the program reads as a number",
            "Um botão de girar que o programa lê como número",
        ],
        Kind::Capacitor { .. } => [
            "Smooths fast noise in the supply",
            "Filtra ruídos rápidos da alimentação",
        ],
        Kind::Electrolytic { .. } => [
            "Stores charge and steadies the voltage",
            "Guarda carga e segura a tensão firme",
        ],
        Kind::Transistor => [
            "Switches a large current with a small one",
            "Liga uma corrente grande com uma pequena",
        ],
        Kind::TemperatureSensor { .. } => [
            "Measures temperature by its resistance",
            "Mede temperatura pela resistência",
        ],
        Kind::DistanceSensor { .. } => [
            "Measures distance from 2 to 400 cm by sound",
            "Mede distâncias de 2 a 400 cm com som",
        ],
        Kind::MotionSensor { .. } => [
            "Detects people and animals moving nearby",
            "Detecta gente e animais se mexendo por perto",
        ],
        Kind::Keypad => [
            "16 keys to type numbers and passwords",
            "16 teclas pra digitar números e senhas",
        ],
        Kind::Encoder { .. } => [
            "A knob that counts turns, with a push button",
            "Botão giratório que conta os giros e também aperta",
        ],
        Kind::Dht11 { .. } => [
            "Measures temperature and humidity of the air",
            "Mede a temperatura e a umidade do ar",
        ],
        Kind::Dht22 { .. } => [
            "Measures temperature and humidity in tenths, below zero too",
            "Mede temperatura e umidade em décimos, até abaixo de zero",
        ],
        Kind::RgbLed => [
            "One light that mixes into any color",
            "Uma luz só que vira qualquer cor",
        ],
        Kind::SevenSegment => ["Shows a digit from 0 to 9", "Mostra um número de 0 a 9"],
        Kind::Lcd => [
            "Shows two lines of 16 characters",
            "Mostra duas linhas de 16 letras",
        ],
        Kind::Oled => [
            "Shows text and drawings on 128 × 64 dots",
            "Mostra textos e desenhos em 128 × 64 pontos",
        ],
        Kind::Ws2812 => [
            "8 lights, each with its own color",
            "8 luzes, cada uma com a sua cor",
        ],
        Kind::Servo => [
            "Turns to an angle and holds it",
            "Gira até um ângulo e fica parado nele",
        ],
        Kind::Motor => [
            "Spins a propeller while it has power",
            "Gira uma hélice enquanto tem energia",
        ],
        Kind::Relay => [
            "Lets a pin switch a separate circuit",
            "Faz um pino ligar um circuito separado",
        ],
        Kind::ShiftRegister => [
            "Gives 8 outputs using only 3 pins",
            "Dá 8 saídas usando só 3 pinos",
        ],
        Kind::Led { .. } => [
            "Lights up when current passes through",
            "Acende quando passa corrente",
        ],
    }
}

fn hint(kind: Kind) -> &'static str {
    let [english, portuguese] = hints(kind);
    tr(english, portuguese)
}

/// What it has to have around it to work, a line for each thing: the same
/// that is told of it at length once it is on the bench.
pub(crate) fn needs(kind: Kind) -> Vec<&'static str> {
    let power = tr("5 V on VCC, and GND", "5 V no VCC, e GND");
    let bus = tr(
        "SDA on A4 and SCL on A5, the pins of I²C",
        "SDA no A4 e SCL no A5, os pinos do I²C",
    );
    let reads = tr(
        "A resistor of 10 kΩ in line, for an analog pin to read it",
        "Um resistor de 10 kΩ em série, pra um pino analógico ler",
    );
    let either = tr("Any way around: it has no sides", "Não tem lado certo");
    let data = tr(
        "A resistor of 10 kΩ from DATA to 5 V",
        "Um resistor de 10 kΩ do DATA pro 5 V",
    );
    let driven = tr(
        "A transistor: a pin cannot give what it takes",
        "Um transistor: um pino não dá o que ele puxa",
    );
    let across = tr("A diode across it", "Um diodo junto dele");
    match kind {
        Kind::Resistor { .. } => vec![either],
        Kind::Potentiometer { .. } => vec![
            tr("Its ends on 5 V and GND", "As pontas no 5 V e no GND"),
            tr(
                "OUT on an analog pin, A0 to A5",
                "OUT num pino analógico, A0 a A5",
            ),
        ],
        Kind::Capacitor { .. } => vec![
            tr(
                "Between 5 V and GND, close to the chip",
                "Entre o 5 V e o GND, perto do chip",
            ),
            either,
        ],
        Kind::Electrolytic { .. } => vec![tr(
            "The stripe, −, on the negative side: the wrong way around it bursts",
            "A faixa, −, no lado negativo: ao contrário, ele estoura",
        )],
        Kind::Diode => vec![tr(
            "The side with the band, −, where the current leaves",
            "O lado da faixa, −, por onde a corrente sai",
        )],
        Kind::Transistor => vec![tr(
            "A resistor of 1 kΩ between the pin and the base, B",
            "Um resistor de 1 kΩ entre o pino e a base, B",
        )],
        Kind::Button => vec![
            tr(
                "One leg on a pin, the other on GND",
                "Uma perna num pino, a outra no GND",
            ),
            tr("The pin's own pull-up", "O pull-up do próprio pino"),
        ],
        Kind::Switch { .. } => vec![tr(
            "To be in line with what it turns on",
            "Ficar em série com o que ela liga",
        )],
        Kind::Encoder { .. } => vec![
            tr("5 V on +, and GND", "5 V no +, e GND"),
            tr(
                "A pin each for CLK, DT and SW, and the pull-up of the one on SW",
                "Um pino pra cada: CLK, DT e SW, e o pull-up do que está no SW",
            ),
        ],
        Kind::Keypad => vec![
            tr(
                "Eight pins, one for each wire",
                "Oito pinos, um pra cada fio",
            ),
            tr(
                "The pull-ups of the pins on the columns",
                "O pull-up dos pinos das colunas",
            ),
        ],
        Kind::LightSensor { .. } | Kind::TemperatureSensor { .. } => vec![reads],
        Kind::DistanceSensor { .. } => vec![
            power,
            tr(
                "Two pins, for TRIG and ECHO",
                "Dois pinos, pro TRIG e pro ECHO",
            ),
        ],
        Kind::MotionSensor { .. } => vec![power, tr("A pin for OUT", "Um pino pro OUT")],
        Kind::Dht11 { .. } | Kind::Dht22 { .. } => {
            vec![power, tr("A pin for DATA", "Um pino pro DATA"), data]
        }
        Kind::Led { .. } => vec![
            tr("A resistor in line, always", "Um resistor em série, sempre"),
            tr(
                "The longer leg, +, on the side of the pin",
                "A perna mais comprida, +, do lado do pino",
            ),
        ],
        Kind::RgbLed => vec![
            tr(
                "A resistor on each color: R, G and B",
                "Um resistor em cada cor: R, G e B",
            ),
            tr("The second leg, −, on GND", "A segunda perna, −, no GND"),
        ],
        Kind::SevenSegment => vec![
            tr("A resistor on each segment", "Um resistor em cada segmento"),
            tr(
                "The two in the middle, −, on GND",
                "As duas do meio, −, no GND",
            ),
        ],
        Kind::Lcd | Kind::Oled => vec![power, bus],
        Kind::Ws2812 => vec![
            power,
            tr("Any pin for DIN", "Qualquer pino pro DIN"),
            tr(
                "Up to 60 mA for each light that is white",
                "Até 60 mA pra cada luz que estiver branca",
            ),
        ],
        Kind::Buzzer => vec![
            "5 V",
            tr("The + on the positive side", "O + no lado positivo"),
        ],
        Kind::PassiveBuzzer => vec![
            tr(
                "A resistor of 100 Ω in line",
                "Um resistor de 100 Ω em série",
            ),
            tr(
                "A pin that goes up and down, as tone() makes it",
                "Um pino que sobe e desce, como o tone() faz",
            ),
        ],
        Kind::Servo => vec![power, tr("A pin for SIG", "Um pino pro SIG")],
        Kind::Motor => vec![driven, across],
        Kind::Relay => vec![
            tr("5 V between S1 and S2", "5 V entre S1 e S2"),
            driven,
            across,
        ],
        Kind::ShiftRegister => vec![
            tr(
                "5 V on VCC and MR, GND on GND and OE",
                "5 V no VCC e no MR, GND no GND e no OE",
            ),
            tr(
                "Three pins, for DS, SHCP and STCP",
                "Três pinos, pro DS, SHCP e STCP",
            ),
            tr("A resistor for each LED", "Um resistor pra cada LED"),
        ],
    }
}

/// What one is called with what it is set to, when that is not the usual:
/// the value of a resistor, the color of an LED.
pub(crate) fn called(kind: Kind) -> String {
    match kind {
        Kind::Led {
            color: LedColor::Red,
        } => "LED".to_owned(),
        kind => describe(kind),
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

/// What it is called where there is room for one word: what tells it from the
/// others, which for some is the value.
pub(crate) fn short(kind: Kind) -> String {
    match kind {
        Kind::Resistor { ohms } => return nominal(ohms, "Ω"),
        Kind::Capacitor { farads } | Kind::Electrolytic { farads } => return capacitance(farads),
        Kind::Potentiometer { .. } => tr("Knob", "Potenc."),
        Kind::Diode => tr("Diode", "Diodo"),
        Kind::Transistor => "NPN",
        Kind::Button => tr("Button", "Botão"),
        Kind::Switch { .. } => tr("Switch", "Chave"),
        Kind::Encoder { .. } => "Encoder",
        Kind::Keypad => tr("Keypad", "Teclado"),
        Kind::LightSensor { .. } => "LDR",
        Kind::TemperatureSensor { .. } => "NTC",
        Kind::DistanceSensor { .. } => "HC-SR04",
        Kind::MotionSensor { .. } => "PIR",
        Kind::Dht11 { .. } => "DHT11",
        Kind::Dht22 { .. } => "DHT22",
        Kind::RgbLed => "RGB",
        Kind::SevenSegment => tr("Digit", "Dígito"),
        Kind::Lcd => "LCD",
        Kind::Oled => "OLED",
        Kind::Ws2812 => tr("Strip", "Fita"),
        Kind::Buzzer => "Buzzer",
        Kind::PassiveBuzzer => tr("Passive", "Passivo"),
        Kind::Servo => "Servo",
        Kind::Motor => "Motor",
        Kind::Relay => tr("Relay", "Relé"),
        Kind::ShiftRegister => "74HC595",
        Kind::Led { .. } => "LED",
    }
    .to_owned()
}

/// More words someone may look for, in both languages.
pub(crate) fn words(kind: Kind) -> &'static str {
    match kind {
        Kind::Resistor { .. } => "resistor resistencia ohm r",
        Kind::Diode => "diode diodo 1n4148 retificador",
        Kind::Button => "button botao push tecla pushbutton tactile entrada input",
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
        Kind::RgbLed => "led rgb color cor colorido red green blue vermelho verde azul",
        Kind::SevenSegment => "display 7 seven sete segment segmentos digit numero number digito",
        Kind::Lcd => "lcd display tela texto text 16x2 1602 i2c twi pcf8574 hd44780 visor",
        Kind::Oled => {
            "oled display tela ssd1306 128x64 0.96 i2c twi grafico graphic pixels pontos visor"
        }
        Kind::Ws2812 => {
            "ws2812 ws2812b neopixel strip stick fita led rgb pixels luzes lights cores colors \
             addressable enderecavel arco-iris rainbow"
        }
        Kind::Servo => "servo motor sg90 angle angulo pwm",
        Kind::Motor => "motor dc fan helice ventilador",
        Kind::Relay => "relay rele interruptor chave switch 5v",
        Kind::ShiftRegister => {
            "shift register registrador deslocamento 74hc595 595 chip ci spi outputs saidas"
        }
        Kind::Led { .. } => "led light luz diode diodo lampada",
    }
}

/// The words of the colors an LED comes in.
fn color_words(color: LedColor) -> &'static str {
    match color {
        LedColor::Red => "red vermelho vermelha",
        LedColor::Yellow => "yellow amarelo amarela",
        LedColor::Green => "green verde",
        LedColor::Blue => "blue azul",
        LedColor::White => "white branco branca",
    }
}

pub(crate) fn group(kind: Kind) -> Group {
    match kind {
        Kind::Resistor { .. }
        | Kind::Potentiometer { .. }
        | Kind::Capacitor { .. }
        | Kind::Electrolytic { .. }
        | Kind::Diode
        | Kind::Transistor => Group::Basics,
        Kind::Button
        | Kind::Switch { .. }
        | Kind::Encoder { .. }
        | Kind::Keypad
        | Kind::LightSensor { .. }
        | Kind::TemperatureSensor { .. }
        | Kind::DistanceSensor { .. }
        | Kind::MotionSensor { .. }
        | Kind::Dht11 { .. }
        | Kind::Dht22 { .. } => Group::Inputs,
        Kind::Led { .. }
        | Kind::RgbLed
        | Kind::SevenSegment
        | Kind::Lcd
        | Kind::Oled
        | Kind::Ws2812
        | Kind::Buzzer
        | Kind::PassiveBuzzer => Group::Shows,
        Kind::Servo | Kind::Motor | Kind::Relay => Group::Power,
        Kind::ShiftRegister => Group::Chips,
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
        '²' => '2',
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

/// Reads a capacitance as people write it: `100n`, `4n7`, `10 uF`, `22 pF`.
/// With no prefix it is not one: nobody means a farad.
pub(crate) fn farads(text: &str) -> Option<f64> {
    let text = plain(text).replace(' ', "").replace(',', ".");
    let text = text.strip_suffix('f').unwrap_or(&text);
    let at = text.find(['p', 'n', 'u', 'µ', 'μ'])?;
    let prefix = text[at..].chars().next()?;
    let times = match prefix {
        'p' => 1e-12,
        'n' => 1e-9,
        _ => 1e-6,
    };
    let (before, after) = (&text[..at], &text[at + prefix.len_utf8()..]);
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if !before.starts_with(|c: char| c.is_ascii_digit()) || !digits(before) || !digits(after) {
        return None;
    }
    let point = if after.is_empty() { "" } else { "." };
    let value = format!("{before}{point}{after}").parse::<f64>().ok()? * times;
    (1e-12..=0.1).contains(&value).then_some(value)
}

/// One line of the list, for a kind as it is.
pub(crate) fn entry(kind: Kind) -> Entry {
    Entry {
        name: match kind {
            Kind::Led { .. } => "LED".to_owned(),
            _ => title(kind),
        },
        hint: hint(kind),
        picture: picture_of(kind),
        kind,
    }
}

/// The picture of a kind, whatever it is set to.
pub(crate) fn picture_of(kind: Kind) -> usize {
    let alike = |k: &Kind| match (*k, kind) {
        (Kind::Led { color }, Kind::Led { color: other }) => color == other,
        (k, kind) => std::mem::discriminant(&k) == std::mem::discriminant(&kind),
    };
    kinds().iter().position(alike).unwrap_or(0)
}

/// Every kind once: an LED is one, for its color changes later.
fn once() -> impl Iterator<Item = Kind> {
    let again = |kind: &Kind| matches!(kind, Kind::Led { color } if *color != LedColor::Red);
    kinds().into_iter().filter(move |kind| !again(kind))
}

/// Everything there is, each under what it is kept with.
pub(crate) fn all() -> Vec<(Group, Vec<Entry>)> {
    let of = |wanted: Group| {
        let kinds = once().filter(|kind| group(*kind) == wanted);
        kinds.map(entry).collect()
    };
    Group::ALL.map(|group| (group, of(group))).into()
}

/// How many there are.
#[cfg(test)]
pub(crate) fn all_of_them() -> usize {
    once().count()
}

/// How far what a word was found in is from being the name of the part: the
/// less the better, and none when it is not found.
fn far(word: &str, name: &str, more: &str, hints: &str) -> Option<u32> {
    let parts = |text: &str| -> Vec<String> {
        let split = text.split(|c: char| !c.is_alphanumeric());
        split.filter(|w| !w.is_empty()).map(str::to_owned).collect()
    };
    // One letter is in nearly everything.
    let long = word.len() > 1;
    if name == word {
        Some(0)
    } else if name.starts_with(word) {
        Some(1)
    } else if parts(name).iter().any(|w| w.starts_with(word)) {
        Some(2)
    } else if more.split_whitespace().any(|w| w == word) {
        Some(3)
    } else if more.split_whitespace().any(|w| w.starts_with(word)) || long && name.contains(word) {
        Some(5)
    } else if long && more.contains(word) {
        Some(6)
    } else if long && hints.split_whitespace().any(|w| w.starts_with(word)) {
        Some(8)
    } else {
        None
    }
}

/// What a search finds, the best first: by name, by other words for it in
/// either language, by what it is for, and by value. A resistance or a
/// capacitance finds a part of that value, ready to be put down.
pub(crate) fn find(query: &str) -> Vec<Entry> {
    let resistance = ohms(query);
    let capacity = farads(query);
    // `470` alone may be the name of something: `470 Ω` is not.
    let bare = query.trim().bytes().all(|b| b.is_ascii_digit());
    let query = plain(query);
    let wanted: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(u32, Entry)> = Vec::new();
    for mut kind in kinds() {
        // One line for LEDs, unless a color is asked for.
        let color = match kind {
            Kind::Led { color } => Some(color),
            _ => None,
        };
        let colored = color.filter(|color| {
            let is_its = |w: &&str| w.len() > 2 && color_words(*color).contains(*w);
            wanted.iter().any(is_its)
        });
        if color.is_some_and(|color| color != LedColor::Red) && colored.is_none() {
            continue;
        }
        let made = match (&mut kind, resistance, capacity) {
            (Kind::Resistor { ohms }, Some(value), _) => {
                *ohms = value;
                true
            }
            (Kind::Capacitor { farads }, _, Some(value)) if value < 1.001e-6 => {
                *farads = value;
                true
            }
            (Kind::Electrolytic { farads }, _, Some(value)) if value > 0.999e-6 => {
                *farads = value;
                true
            }
            _ => false,
        };
        // These come in one value each.
        let is_of = |ohms: f64| resistance.is_some_and(|value| (value / ohms - 1.0).abs() < 1e-6);
        let has = match kind {
            Kind::Potentiometer { ohms, .. } => is_of(ohms),
            Kind::TemperatureSensor { .. } => is_of(10e3),
            _ => false,
        };
        let mut entry = entry(kind);
        if made || colored.is_some() {
            entry.name = describe(kind);
        }
        let name = plain(&entry.name);
        let mut more = words(kind).to_owned();
        if let Some(color) = colored {
            more = format!("{more} {}", color_words(color));
        }
        let hints = plain(&hints(kind).join(" "));
        let named = wanted
            .iter()
            .map(|word| far(word, &name, &more, &hints))
            .sum::<Option<u32>>();
        let valued = match (made, has) {
            (true, _) => Some(if bare { 4 } else { 0 }),
            (_, true) => Some(5),
            _ => None,
        };
        // Its name has the value in it by now, which would count twice.
        let Some(far) = valued.or(named) else {
            continue;
        };
        found.push((far, entry));
    }
    // It keeps the order they come in among those that are as near.
    found.sort_by_key(|(far, _)| *far);
    found.into_iter().map(|(_, entry)| entry).collect()
}

/// How many letters are to be changed, put in or taken out to make one word
/// of another.
fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (n, letter) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = n + 1;
        for (m, other) in b.iter().enumerate() {
            let change = corner + usize::from(letter != *other);
            corner = row[m + 1];
            row[m + 1] = change.min(corner + 1).min(row[m] + 1);
        }
    }
    row[b.len()]
}

/// The parts whose names are nearest to what was typed and not found, for
/// whoever wrote it another way: three at most, and none when nothing is.
pub(crate) fn nearest(query: &str) -> Vec<Entry> {
    let query = plain(query);
    let typed: Vec<&str> = query.split_whitespace().filter(|w| w.len() > 2).collect();
    let mut near: Vec<(usize, Entry)> = once()
        .filter_map(|kind| {
            let entry = entry(kind);
            let all = format!("{} {}", plain(&entry.name), words(kind));
            let nearness = |word: &str| {
                let long = word.chars().count();
                all.split_whitespace()
                    .filter(|other| other.len() > 2)
                    .map(|other| {
                        // What is not typed to the end is near as well.
                        let start: String = other.chars().take(long).collect();
                        apart(word, other).min(apart(word, &start) + 1) * 100 / long
                    })
                    .min()
            };
            let best = typed.iter().filter_map(|word| nearness(word)).min()?;
            (best <= 45).then_some((best, entry))
        })
        .collect();
    near.sort_by_key(|(far, _)| *far);
    near.into_iter().map(|(_, entry)| entry).take(3).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(query: &str) -> Vec<Kind> {
        find(query).into_iter().map(|e| e.kind).collect()
    }

    #[test]
    fn everything_is_in_one_group_and_shown_by_its_picture() {
        let all: Vec<Entry> = all().into_iter().flat_map(|(_, all)| all).collect();
        assert_eq!(all.len(), kinds().len() - 4);
        assert_eq!(found("").len(), all.len());
        for entry in all {
            assert_eq!(kinds()[entry.picture], entry.kind);
        }
        assert_eq!(kinds()[Group::Power.picture()], Kind::Motor);
    }

    #[test]
    fn parts_are_found_by_name_with_or_without_accents() {
        assert_eq!(found("botão")[0], Kind::Button);
        assert_eq!(found("BOTAO")[0], Kind::Button);
        assert_eq!(found("ldr"), [Kind::LightSensor { light: 0.5 }]);
        // The two LEDs, the display that has one in its name, and the strip
        // of them.
        assert_eq!(found("led").len(), 4);
        assert!(matches!(found("led")[0], Kind::Led { .. }));
        assert_eq!(found("neopixel"), [Kind::Ws2812]);
        assert_eq!(found("ssd1306"), [Kind::Oled]);
        assert_eq!(found("capacitor").len(), 2);
        assert_eq!(found("hc-sr04").len(), 1);
        assert_eq!(found("registrador"), [Kind::ShiftRegister]);
        assert_eq!(found("motor").len(), 2);
        let blue = Kind::Led {
            color: LedColor::Blue,
        };
        assert_eq!(found(&plain(&describe(blue)))[0], blue);
        assert_eq!(found("xyz"), []);
    }

    #[test]
    fn a_part_is_found_in_either_language_whatever_the_window_speaks() {
        for (query, kind) in [
            ("button", Kind::Button),
            ("interruptor", Kind::Switch { closed: false }),
            ("relay", Kind::Relay),
            ("relé", Kind::Relay),
            ("keypad", Kind::Keypad),
            ("teclado", Kind::Keypad),
            ("fita", Kind::Ws2812),
            ("strip", Kind::Ws2812),
            ("diodo", Kind::Diode),
        ] {
            assert_eq!(found(query)[0], kind, "{query}");
        }
        for query in ["blue led", "led azul", "azul led"] {
            let blue = LedColor::Blue;
            assert!(found(query).contains(&Kind::Led { color: blue }), "{query}");
        }
        // And by what it is for.
        assert_eq!(found("propeller"), [Kind::Motor]);
        assert!(found("i2c").contains(&Kind::Lcd) && found("i2c").contains(&Kind::Oled));
    }

    #[test]
    fn a_value_finds_that_resistor() {
        for (query, ohms) in [
            ("470", 470.0),
            ("4k7", 4_700.0),
            ("10 kΩ", 10e3),
            ("1M", 1e6),
        ] {
            assert_eq!(found(query)[0], Kind::Resistor { ohms }, "{query}");
        }
        assert_eq!(ohms("4,7k"), Some(4_700.0));
        for bad in ["", "k", "led", "0", "1e9", "-5", "4k7k"] {
            assert_eq!(ohms(bad), None, "{bad}");
        }
        // What else comes in that value is there too, after it.
        assert_eq!(found("10k").len(), 3);
        assert_eq!(found("4k7").len(), 1);
        // A number that is a name is looked for as one first.
        assert_eq!(found("595")[0], Kind::ShiftRegister);
        assert_eq!(found("74hc595"), [Kind::ShiftRegister]);
    }

    #[test]
    fn a_value_finds_that_capacitor() {
        for (query, value) in [("100n", 100e-9), ("4n7", 4.7e-9), ("22 pF", 22e-12)] {
            let [Kind::Capacitor { farads }] = found(query)[..] else {
                panic!("{query} is a ceramic one");
            };
            assert!((farads / value - 1.0).abs() < 1e-9, "{query}: {farads}");
        }
        for query in ["470uF", "470 µF", "470 μF"] {
            let [Kind::Electrolytic { farads }] = found(query)[..] else {
                panic!("{query} is an electrolytic one");
            };
            assert!((farads / 470e-6 - 1.0).abs() < 1e-9, "{query}: {farads}");
        }
        // There is one of each of a microfarad.
        assert_eq!(found("1uF").len(), 2);
        for bad in ["", "n", "100", "npn", "1n4148n", "input", "5f"] {
            assert_eq!(farads(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_written_another_way_finds_what_is_near() {
        let near = |query: &str| -> Vec<Kind> {
            assert_eq!(found(query), [], "{query}");
            nearest(query).into_iter().map(|e| e.kind).collect()
        };
        assert_eq!(near("servvo")[0], Kind::Servo);
        assert_eq!(near("potensiometro").len(), 1);
        assert_eq!(near("bottom")[0], Kind::Button);
        assert!(matches!(near("rezistor")[0], Kind::Resistor { .. }));
        assert_eq!(near("zzzzzz"), []);
    }

    #[test]
    fn what_a_part_needs_is_told_of_every_one() {
        for kind in kinds() {
            assert!(!needs(kind).is_empty(), "{kind:?}");
            assert!(short(kind).chars().count() <= 8, "{}", short(kind));
        }
    }
}
