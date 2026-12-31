//! What there is to buy to put a project on a real table, and how to wire it
//! there by hand: the two tables a person takes from the bench to the desk.

use std::collections::HashMap;

use crate::{
    Board, Kind, LedColor, Part, Project, Terminal, amount::capacitance, build::Joined, nominal,
};

/// The same words in English and in Portuguese.
pub type Both = [String; 2];

fn same(text: impl Into<String>) -> Both {
    let text = text.into();
    [text.clone(), text]
}

fn both(english: &str, portuguese: &str) -> Both {
    [english.to_owned(), portuguese.to_owned()]
}

/// One after another, with commas between.
fn listed(all: impl IntoIterator<Item = Both>) -> Both {
    let (english, portuguese): (Vec<String>, Vec<String>) =
        all.into_iter().map(|[one, other]| (one, other)).unzip();
    [english.join(", "), portuguese.join(", ")]
}

/// What a jumper wire has at its two ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Jumper {
    /// A pin at both: from a hole or the board to a hole or the board.
    MaleMale,
    /// A pin, and a socket for the pins of a module.
    MaleFemale,
    /// A socket at both, from module to module.
    FemaleFemale,
    /// A pin, and a crocodile clip for a bare leg.
    MaleClip,
    /// A clip at both, from leg to leg.
    ClipClip,
}

/// What one end of a wire has on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tip {
    Pin,
    Socket,
    Clip,
}

impl Jumper {
    fn between(one: Tip, other: Tip) -> Self {
        match (one, other) {
            (Tip::Pin, Tip::Pin) => Self::MaleMale,
            (Tip::Pin, Tip::Socket) | (Tip::Socket, Tip::Pin) => Self::MaleFemale,
            (Tip::Socket, Tip::Socket) => Self::FemaleFemale,
            (Tip::Pin, Tip::Clip) | (Tip::Clip, Tip::Pin) => Self::MaleClip,
            // A clip holds the pin of a module as well as a leg.
            (Tip::Clip, _) | (_, Tip::Clip) => Self::ClipClip,
        }
    }
}

/// One thing to buy, whatever it is set to on the bench.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Good {
    /// The board.
    Board(Board),
    /// The breadboard.
    Breadboard,
    /// A part of a kind.
    Part(Kind),
    /// Jumper wires.
    Jumpers(Jumper),
}

impl Good {
    /// The word it goes by where a program reads it: for a part, its `kind`
    /// in a project file.
    pub fn key(self) -> String {
        match self {
            Self::Board(board) => board.id().to_owned(),
            Self::Breadboard => "breadboard".to_owned(),
            Self::Jumpers(_) => "jumper".to_owned(),
            Self::Part(kind) => {
                let told = serde_json::to_value(kind).unwrap_or_default();
                told["kind"].as_str().unwrap_or_default().to_owned()
            }
        }
    }

    /// What tells it from others with the same [`Good::key`], when there are
    /// others: `220 Ω`, `red`, `male-female`.
    pub fn value(self) -> Option<String> {
        match self {
            Self::Part(Kind::Resistor { ohms } | Kind::Potentiometer { ohms, .. }) => {
                Some(nominal(ohms, "Ω"))
            }
            Self::Part(Kind::Capacitor { farads } | Kind::Electrolytic { farads }) => {
                Some(capacitance(farads))
            }
            Self::Part(Kind::Led { color }) => Some(
                match color {
                    LedColor::Red => "red",
                    LedColor::Yellow => "yellow",
                    LedColor::Green => "green",
                    LedColor::Blue => "blue",
                    LedColor::White => "white",
                }
                .to_owned(),
            ),
            Self::Jumpers(jumper) => Some(
                match jumper {
                    Jumper::MaleMale => "male-male",
                    Jumper::MaleFemale => "male-female",
                    Jumper::FemaleFemale => "female-female",
                    Jumper::MaleClip => "male-clip",
                    Jumper::ClipClip => "clip-clip",
                }
                .to_owned(),
            ),
            _ => None,
        }
    }

    /// What it goes by where one value is told from another: `resistor:220 Ω`,
    /// or its [`Good::key`] alone when it has none.
    pub fn id(self) -> String {
        let key = self.key();
        match self.value() {
            Some(value) => format!("{key}:{value}"),
            None => key,
        }
    }

    /// What to ask for in a shop, with its value.
    pub fn name(self) -> Both {
        let kind = match self {
            Self::Board(board) => return board.package().shopping.clone(),
            Self::Breadboard => {
                return both("Breadboard, 400 points", "Protoboard de 400 furos");
            }
            Self::Jumpers(jumper) => return jumper.name(),
            Self::Part(kind) => kind,
        };
        let value = self.value().unwrap_or_default();
        let valued = |english: &str, portuguese: &str| {
            [
                format!("{english} {value}"),
                format!("{portuguese} {value}"),
            ]
        };
        match kind {
            Kind::Resistor { .. } => valued("Resistor", "Resistor"),
            Kind::Potentiometer { .. } => valued("Potentiometer", "Potenciômetro"),
            Kind::Capacitor { .. } => valued("Ceramic capacitor", "Capacitor cerâmico"),
            Kind::Electrolytic { .. } => valued("Electrolytic capacitor", "Capacitor eletrolítico"),
            Kind::Led { color } => match color {
                LedColor::Red => both("Red LED, 5 mm", "LED vermelho de 5 mm"),
                LedColor::Yellow => both("Yellow LED, 5 mm", "LED amarelo de 5 mm"),
                LedColor::Green => both("Green LED, 5 mm", "LED verde de 5 mm"),
                LedColor::Blue => both("Blue LED, 5 mm", "LED azul de 5 mm"),
                LedColor::White => both("White LED, 5 mm", "LED branco de 5 mm"),
            },
            Kind::Button => both("Push button", "Botão de apertar"),
            Kind::Diode => both("Diode 1N4148", "Diodo 1N4148"),
            Kind::Switch { .. } => both("Slide switch", "Chave liga-desliga"),
            Kind::LightSensor { .. } => both("Light sensor (LDR)", "Sensor de luz (LDR)"),
            Kind::Buzzer => both("Active buzzer, 5 V", "Buzzer ativo de 5 V"),
            Kind::PassiveBuzzer => both("Passive buzzer", "Buzzer passivo"),
            Kind::Transistor => both("NPN transistor 2N2222", "Transistor NPN 2N2222"),
            Kind::TemperatureSensor { .. } => both(
                "Temperature sensor (NTC, 10 kΩ)",
                "Sensor de temperatura (NTC de 10 kΩ)",
            ),
            Kind::DistanceSensor { .. } => {
                both("Distance sensor HC-SR04", "Sensor de distância HC-SR04")
            }
            Kind::MotionSensor { .. } => {
                both("Motion sensor HC-SR501", "Sensor de movimento HC-SR501")
            }
            Kind::RgbLed => both("RGB LED, common cathode", "LED RGB, catodo comum"),
            Kind::SevenSegment => both(
                "7-segment display, 1 digit, common cathode",
                "Display de 7 segmentos, 1 dígito, catodo comum",
            ),
            Kind::Servo => both("Servo motor SG90", "Servo motor SG90"),
            Kind::Motor => both("Small DC motor, 5 V", "Motor DC pequeno de 5 V"),
            Kind::Relay => both("Relay, 5 V coil", "Relé com bobina de 5 V"),
            Kind::Lcd => both(
                "LCD display 16 × 2, with I²C adapter",
                "Display LCD 16 × 2, com adaptador I²C",
            ),
            Kind::ShiftRegister => both(
                "Shift register 74HC595",
                "Registrador de deslocamento 74HC595",
            ),
            Kind::Oled => both(
                "OLED display 128 × 64, I²C (SSD1306)",
                "Display OLED 128 × 64, I²C (SSD1306)",
            ),
            Kind::Dht11 { .. } => both(
                "Temperature and humidity sensor DHT11",
                "Sensor de temperatura e umidade DHT11",
            ),
            Kind::Dht22 { .. } => both(
                "Temperature and humidity sensor DHT22",
                "Sensor de temperatura e umidade DHT22",
            ),
            Kind::Encoder { .. } => both("Rotary encoder KY-040", "Encoder rotativo KY-040"),
            Kind::Keypad => both("Membrane keypad 4 × 4", "Teclado de membrana 4 × 4"),
            Kind::Ws2812 => both("Light stick, 8 × WS2812B", "Barra de 8 LEDs WS2812B"),
        }
    }
}

impl Jumper {
    fn name(self) -> Both {
        match self {
            Self::MaleMale => both("Jumper wires, male to male", "Fios jumper macho-macho"),
            Self::MaleFemale => both("Jumper wires, male to female", "Fios jumper macho-fêmea"),
            Self::FemaleFemale => both("Jumper wires, female to female", "Fios jumper fêmea-fêmea"),
            Self::MaleClip => both(
                "Wires, crocodile clip to male pin",
                "Fios com garra jacaré e ponta macho",
            ),
            Self::ClipClip => both(
                "Wires with crocodile clips",
                "Fios com garra jacaré nas duas pontas",
            ),
        }
    }
}

/// A line of the list: one good, how many of it, and what they are for.
#[derive(Debug, Clone, PartialEq)]
pub struct Buy {
    /// What to buy.
    pub good: Good,
    /// How many.
    pub count: usize,
    /// The parts of the project it is, by index, in the project's order. Of
    /// jumper wires, the modules that some of them plug in the breadboard.
    pub parts: Vec<usize>,
    /// Of jumper wires, how many of each color the bench has, as
    /// [`WIRE_NAMES`] counts them, the most first. The ones a module is
    /// plugged with are of any color, and are not among them.
    pub colors: Vec<(usize, usize)>,
}

/// The colors wires are told by, and what each is called.
pub const WIRE_NAMES: [([u8; 3], [&str; 2]); 12] = [
    ([0x2b, 0x2d, 0x31], ["black", "preto"]),
    ([0xd8, 0x3a, 0x34], ["red", "vermelho"]),
    ([0xe0, 0xa5, 0x26], ["yellow", "amarelo"]),
    ([0x3f, 0x7f, 0xd9], ["blue", "azul"]),
    ([0x3a, 0xa8, 0x61], ["green", "verde"]),
    ([0xb4, 0x5b, 0xd0], ["purple", "roxo"]),
    ([0xe8, 0x75, 0x2f], ["orange", "laranja"]),
    ([0x2f, 0xb3, 0xb8], ["teal", "verde-água"]),
    ([0xe3, 0x6a, 0xa0], ["pink", "rosa"]),
    ([0xf2, 0xf2, 0xf2], ["white", "branco"]),
    ([0x8a, 0x8d, 0x93], ["gray", "cinza"]),
    ([0x6b, 0x3f, 0x22], ["brown", "marrom"]),
];

/// So many wires of a color of [`WIRE_NAMES`], in words: `9 black`, `9 pretos`.
/// `None` when there is no such color.
pub fn wires_words(color: usize, count: usize) -> Option<Both> {
    let (_, [english, portuguese]) = WIRE_NAMES.get(color)?;
    let several = match *portuguese {
        "azul" => "azuis".to_owned(),
        "marrom" => "marrons".to_owned(),
        // Named after a thing, they stay as they are.
        "laranja" | "verde-água" | "rosa" | "cinza" => (*portuguese).to_owned(),
        name => format!("{name}s"),
    };
    let portuguese = if count == 1 { *portuguese } else { &several };
    Some([
        format!("{count} {english}"),
        format!("{count} {portuguese}"),
    ])
}

/// The color of [`WIRE_NAMES`] nearest to a `#rrggbb`, by index. `None` when
/// the text is no color.
pub fn wire_color(text: &str) -> Option<usize> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [_, given @ ..] = number.to_be_bytes();
    let far = |named: &[u8; 3]| -> u32 {
        let by = named
            .iter()
            .zip(&given)
            .map(|(a, b)| u32::from(a.abs_diff(*b)));
        by.map(|by| by * by).sum()
    };
    let nearest = WIRE_NAMES.iter().enumerate();
    nearest
        .min_by_key(|(_, (named, _))| far(named))
        .map(|(n, _)| n)
}

/// What a leg is joined to by wires and by the breadboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// A pin of the board.
    Pin(Terminal),
    /// A leg of a part, both by index.
    Leg {
        /// The part.
        part: usize,
        /// Its leg.
        leg: usize,
    },
}

/// A line of the wiring: a leg, where it goes, and what that joins it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// The part, by index.
    pub part: usize,
    /// Its leg, by index.
    pub leg: usize,
    /// The hole or the pin it is plugged in, or its own end on the desk.
    pub at: Terminal,
    /// The pins of the board it is joined to; when there are none, the legs
    /// of other parts. Empty when it is joined to nothing.
    pub joined: Vec<End>,
}

impl Kind {
    /// What a wire needs at its end to hold on to a leg of it that is not in
    /// a breadboard.
    fn tip(self) -> Tip {
        match self {
            Self::DistanceSensor { .. }
            | Self::MotionSensor { .. }
            | Self::Lcd
            | Self::Oled
            | Self::Encoder { .. } => Tip::Socket,
            // Their own cable ends in sockets.
            Self::Servo | Self::Keypad => Tip::Pin,
            _ => Tip::Clip,
        }
    }

    /// Whether each leg of it goes in a breadboard by a wire of its own, and not
    /// by the leg itself: a display, a servo, a keypad.
    pub fn takes_a_wire_a_leg(self) -> bool {
        self.cable().is_some()
    }

    /// What each leg of it is plugged in a breadboard with, when it is not by
    /// the leg itself.
    fn cable(self) -> Option<Jumper> {
        let is_cabled = self.stands_apart() && self.tip() != Tip::Clip;
        is_cabled.then(|| Jumper::between(Tip::Pin, self.tip()))
    }

    /// What a leg is called, in as few words as tell it from the others.
    fn leg_short(self, leg: usize) -> Both {
        match self.legs().get(leg).copied().unwrap_or_default() {
            "" => [format!("leg {}", leg + 1), format!("perna {}", leg + 1)],
            "-" => same("−"),
            name => same(name),
        }
    }

    /// What a leg is called, and how it is found by someone with the part in
    /// hand.
    pub fn leg_words(self, leg: usize) -> Both {
        let name = self.legs().get(leg).copied().unwrap_or_default();
        match (self, name) {
            (Self::Diode, "+") => both("+ (end with no band)", "+ (ponta sem a faixa)"),
            (Self::Diode, "-") => both("− (end with the band)", "− (ponta com a faixa)"),
            (
                Self::Led { .. } | Self::Buzzer | Self::PassiveBuzzer | Self::Electrolytic { .. },
                "+",
            ) => both("+ (long leg)", "+ (perna comprida)"),
            (
                Self::Led { .. } | Self::Buzzer | Self::PassiveBuzzer | Self::Electrolytic { .. },
                "-",
            ) => both("− (short leg)", "− (perna curta)"),
            (Self::RgbLed, "-") => both("− (longest leg)", "− (perna mais comprida)"),
            (Self::ShiftRegister, name) if !name.is_empty() => [
                format!("{name} (pin {})", leg + 1),
                format!("{name} (pino {})", leg + 1),
            ],
            _ => self.leg_short(leg),
        }
    }
}

impl Part {
    /// What tells it from the others: its name, when it has one, and its id.
    pub fn titled(&self) -> String {
        match &self.name {
            Some(name) => format!("{name} ({})", self.id),
            None => self.id.clone(),
        }
    }
}

impl Project {
    /// What there is to buy to build it: the board, the breadboard when
    /// something is plugged in it, each part by kind and value, in the order
    /// they first come, and the wires.
    ///
    /// Two parts are one line when a shop would sell the same thing for both:
    /// how warm a sensor is, or where a knob is turned to, does not count.
    pub fn shopping(&self) -> Vec<Buy> {
        let one = |good| Buy {
            good,
            count: 1,
            parts: Vec::new(),
            colors: Vec::new(),
        };
        let mut list = vec![one(Good::Board(self.board))];
        if self.uses_breadboard() {
            list.push(one(Good::Breadboard));
        }
        let mut lines: HashMap<(String, Option<String>), usize> = HashMap::new();
        for (n, part) in self.parts.iter().enumerate() {
            let good = Good::Part(part.kind);
            let line = *lines.entry((good.key(), good.value())).or_insert_with(|| {
                list.push(Buy {
                    count: 0,
                    ..one(good)
                });
                list.len() - 1
            });
            if let Some(line) = list.get_mut(line) {
                line.count += 1;
                line.parts.push(n);
            }
        }
        list.extend(self.jumpers());
        list
    }

    /// What a wire needs at its end to hold on to each leg that is loose.
    fn tips(&self) -> HashMap<Terminal, Tip> {
        let mut tips = HashMap::new();
        for part in &self.parts {
            let loose = |leg: &&Terminal| matches!(leg, Terminal::Loose(_));
            let ends = part.legs.iter().filter(loose);
            tips.extend(ends.map(|leg| (*leg, part.kind.tip())));
        }
        tips
    }

    /// What each wire of it has at its ends, in their order.
    pub fn wire_ends(&self) -> Vec<Jumper> {
        let tips = self.tips();
        let tip = |end: Terminal| tips.get(&end).copied().unwrap_or(Tip::Pin);
        let wires = self.wires.iter();
        wires
            .map(|wire| Jumper::between(tip(wire.from), tip(wire.to)))
            .collect()
    }

    /// The wires to buy, by what they have at their ends.
    fn jumpers(&self) -> Vec<Buy> {
        let tips = self.tips();
        let tip = |end: Terminal| tips.get(&end).copied().unwrap_or(Tip::Pin);
        let mut lines: Vec<(Jumper, Buy)> = Vec::new();
        let mut line = |jumper: Jumper, add: &mut dyn FnMut(&mut Buy)| {
            if let Some((_, buy)) = lines.iter_mut().find(|(of, _)| *of == jumper) {
                return add(buy);
            }
            let mut buy = Buy {
                good: Good::Jumpers(jumper),
                count: 0,
                parts: Vec::new(),
                colors: Vec::new(),
            };
            add(&mut buy);
            lines.push((jumper, buy));
        };
        for wire in &self.wires {
            let color = wire_color(&wire.color);
            line(Jumper::between(tip(wire.from), tip(wire.to)), &mut |buy| {
                buy.count += 1;
                let Some(color) = color else {
                    return;
                };
                match buy.colors.iter_mut().find(|(of, _)| *of == color) {
                    Some((_, count)) => *count += 1,
                    None => buy.colors.push((color, 1)),
                }
            });
        }
        for (n, part) in self.parts.iter().enumerate() {
            if let Some(jumper) = part.kind.cable().filter(|_| !part.is_loose()) {
                line(jumper, &mut |buy| {
                    buy.count += part.legs.len();
                    buy.parts.push(n);
                });
            }
        }
        lines.sort_by_key(|(jumper, _)| *jumper);
        let mut lines: Vec<Buy> = lines.into_iter().map(|(_, buy)| buy).collect();
        for buy in &mut lines {
            buy.colors
                .sort_by_key(|(color, count)| (std::cmp::Reverse(*count), *color));
        }
        lines
    }

    /// Where every leg goes and what it is joined to, part by part.
    pub fn wiring(&self) -> Vec<Placed> {
        let mut joined = Joined::default();
        for wire in &self.wires {
            joined.join(wire.from, wire.to);
        }
        for (one, other) in self.joints() {
            joined.join(one, other);
        }
        let mut pins: HashMap<usize, Vec<Terminal>> = HashMap::new();
        let mut legs: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        let placed = self.parts.iter().enumerate().flat_map(|(part, its)| {
            let legs = its.legs.iter().enumerate();
            legs.map(move |(leg, at)| (part, leg, *at))
        });
        let placed: Vec<(usize, usize, Terminal)> = placed.collect();
        let wires = self.wires.iter().flat_map(|wire| [wire.from, wire.to]);
        let seats: Vec<Terminal> = self.seats_in_use().map(|(pin, _)| pin).collect();
        for end in wires.chain(placed.iter().map(|(.., at)| *at)).chain(seats) {
            if end.is_on_board() {
                pins.entry(joined.of(end)).or_default().push(end.strip());
            }
        }
        for pins in pins.values_mut() {
            pins.sort_unstable();
            pins.dedup();
        }
        for (part, leg, at) in &placed {
            legs.entry(joined.of(*at)).or_default().push((*part, *leg));
        }
        let row = |(part, leg, at): (usize, usize, Terminal)| {
            let net = joined.of(at);
            let pins = pins.get(&net).into_iter().flatten().copied().map(End::Pin);
            let mut with: Vec<End> = pins.collect();
            if with.is_empty() {
                let others = legs.get(&net).into_iter().flatten();
                let others = others.filter(|other| **other != (part, leg));
                with.extend(others.map(|&(part, leg)| End::Leg { part, leg }));
            }
            Placed {
                part,
                leg,
                at,
                joined: with,
            }
        };
        placed.into_iter().map(row).collect()
    }

    /// Where something is plugged in, for someone who looks for it on a real
    /// board: `hole c4`, `pin D9`. The end of a leg that lies on the desk is
    /// told by its part.
    pub fn place_words(&self, at: Terminal) -> Both {
        match at {
            Terminal::Digital(_) | Terminal::Analog(_) => {
                [format!("pin {at}"), format!("pino {at}")]
            }
            Terminal::Ground | Terminal::GroundAlso(_) => same("GND"),
            Terminal::Five => same("5V"),
            Terminal::Three => same("3V3"),
            Terminal::Hole { .. } => [format!("hole {at}"), format!("furo {at}")],
            Terminal::Rail { top, plus, column } => {
                let sign = if plus { "+" } else { "−" };
                let [side, lado] = if top {
                    ["beside row j", "do lado da linha j"]
                } else {
                    ["beside row a", "do lado da linha a"]
                };
                [
                    format!("{sign} rail {side}, column {column}"),
                    format!("trilho {sign} {lado}, coluna {column}"),
                ]
            }
            Terminal::Loose(_) => {
                let leg = self.parts.iter().enumerate().find_map(|(part, its)| {
                    let leg = its.legs.iter().position(|leg| *leg == at)?;
                    Some(End::Leg { part, leg })
                });
                leg.map_or_else(|| same(at.to_string()), |leg| self.end_words(leg))
            }
        }
    }

    /// What a leg goes in: a hole or a pin, or nothing when it lies on the
    /// desk for wires to be clipped to it.
    pub fn plugged_words(&self, at: Terminal) -> Both {
        match at {
            Terminal::Loose(_) => both("on the desk", "solta na mesa"),
            at => self.place_words(at),
        }
    }

    /// What a line of the list is for, in words: the parts it is, or the
    /// colors of the wires and the modules that take some of them. Nothing
    /// for the board and the breadboard.
    pub fn purpose_words(&self, buy: &Buy) -> Both {
        let parts = buy.parts.iter().filter_map(|part| self.parts.get(*part));
        let parts = parts.map(Part::titled).collect::<Vec<_>>().join(", ");
        let Good::Jumpers(_) = buy.good else {
            return same(parts);
        };
        let colors = buy.colors.iter();
        let colors = colors.filter_map(|(color, count)| wires_words(*color, *count));
        let mut all: Vec<Both> = colors.collect();
        if !parts.is_empty() {
            all.push([format!("for {parts}"), format!("para {parts}")]);
        }
        listed(all)
    }

    /// All that a leg is joined to, in words: `pin D9, pin D10`.
    pub fn joined_words(&self, row: &Placed) -> Both {
        if row.joined.is_empty() {
            return both("nothing", "nada");
        }
        listed(row.joined.iter().map(|end| self.end_words(*end)))
    }

    /// What a leg is joined to, in words: `pin D9`, `R1 leg 2`.
    pub fn end_words(&self, end: End) -> Both {
        match end {
            End::Pin(pin) => self.place_words(pin),
            End::Leg { part, leg } => {
                let Some(part) = self.parts.get(part) else {
                    return Both::default();
                };
                let title = part.titled();
                part.kind.leg_short(leg).map(|leg| format!("{title} {leg}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(parts: &str, wires: &str) -> Project {
        Project::read(&format!(
            r#"{{"format": 2, "name": "Test", "license": "MIT", "firmware": "a.hex",
                "parts": [{parts}], "wires": [{wires}]}}"#
        ))
        .unwrap()
    }

    /// The list as a program reads it.
    fn told(project: &Project) -> Vec<(String, usize)> {
        let line = |buy: Buy| match buy.good.value() {
            Some(value) => (format!("{} {value}", buy.good.key()), buy.count),
            None => (buy.good.key(), buy.count),
        };
        project.shopping().into_iter().map(line).collect()
    }

    fn line(text: &str, count: usize) -> (String, usize) {
        (text.to_owned(), count)
    }

    #[test]
    fn parts_a_shop_sells_as_one_are_one_line() {
        let project = read(
            r#"{"id": "R1", "kind": "resistor", "ohms": 220, "legs": ["f3", "e3"]},
               {"id": "D1", "kind": "led", "color": "red", "legs": ["c3", "c4"]},
               {"id": "R2", "kind": "resistor", "ohms": 220.0, "legs": ["f6", "e6"]},
               {"id": "D2", "kind": "led", "color": "blue", "legs": ["c6", "c7"]},
               {"id": "R3", "kind": "resistor", "ohms": 10000, "legs": ["f9", "e9"]},
               {"id": "L1", "kind": "light_sensor", "light": 0.1, "legs": ["f12", "e12"]},
               {"id": "L2", "kind": "light_sensor", "light": 0.9, "legs": ["f15", "e15"]}"#,
            "",
        );
        let list = [
            line("uno", 1),
            line("breadboard", 1),
            line("resistor 220 Ω", 2),
            line("led red", 1),
            line("led blue", 1),
            line("resistor 10 kΩ", 1),
            line("light_sensor", 2),
        ];
        assert_eq!(told(&project), list);
        assert_eq!(project.shopping()[2].parts, [0, 2]);
    }

    #[test]
    fn a_breadboard_is_bought_only_when_something_is_in_it() {
        let empty = Project::empty("Empty", "a.hex");
        assert!(empty.breadboard);
        assert_eq!(told(&empty), [line("uno", 1)]);
    }

    #[test]
    fn wires_are_told_by_their_ends_and_counted_by_color() {
        // A display on the desk has pins, a motor bare wires, and a servo a
        // cable that ends in sockets; a leg in a hole takes nothing.
        let project = read(
            r#"{"id": "LCD1", "kind": "lcd", "legs": ["~1", "~2", "~3", "~4"]},
               {"id": "M1", "kind": "motor", "legs": ["~5", "~6"]},
               {"id": "M2", "kind": "servo", "legs": ["~7", "~8", "~9"]},
               {"id": "OLED1", "kind": "oled", "legs": ["~10", "~11", "~12", "~13"]},
               {"id": "R1", "kind": "resistor", "ohms": 220, "legs": ["~14", "~15"]}"#,
            r##"{"from": "GND", "to": "~1", "color": "#2b2d31"},
                {"from": "5V", "to": "~2", "color": "#d83a34"},
                {"from": "D9", "to": "~9", "color": "#e0a526"},
                {"from": "~3", "to": "~13", "color": "#000000"},
                {"from": "D3", "to": "~5", "color": "#d83a34"},
                {"from": "GND2", "to": "a1", "color": "#2c2c30"},
                {"from": "~6", "to": "~14", "color": "nonsense"},
                {"from": "GND", "to": "a5", "color": "#2b2d31"}"##,
        );
        let list = told(&project);
        let wires = [
            line("jumper male-male", 3),
            line("jumper male-female", 2),
            line("jumper female-female", 1),
            line("jumper male-clip", 1),
            line("jumper clip-clip", 1),
        ];
        assert_eq!(list[list.len() - 5..], wires);
        let list = project.shopping();
        let colors = |n: usize| -> Vec<(&str, usize)> {
            let colors = list[list.len() - 5 + n].colors.iter();
            colors.map(|(n, of)| (WIRE_NAMES[*n].1[0], *of)).collect()
        };
        assert_eq!(colors(0), [("black", 2), ("yellow", 1)]);
        assert_eq!(colors(1), [("black", 1), ("red", 1)]);
        // One with no color that can be read is still a wire.
        assert_eq!(colors(4), []);
    }

    #[test]
    fn a_module_beside_the_breadboard_takes_wires_to_be_plugged_in_it() {
        let project = read(
            r#"{"id": "LCD1", "kind": "lcd", "legs": ["a1", "a2", "a3", "a4"]},
               {"id": "M1", "kind": "servo", "legs": ["a6", "a7", "a8"]},
               {"id": "U1", "kind": "distance_sensor", "cm": 20,
                "legs": ["a10", "a11", "a12", "a13"]}"#,
            r##"{"from": "GND", "to": "b1", "color": "#2b2d31"}"##,
        );
        let list = project.shopping();
        let [.., males, females] = &list[..] else {
            panic!("{list:?}");
        };
        // The three of the servo and the one that is drawn.
        assert_eq!(males.good, Good::Jumpers(Jumper::MaleMale));
        assert_eq!((males.count, &males.parts[..]), (4, &[1][..]));
        assert_eq!(males.colors, [(0, 1)]);
        assert_eq!(females.good, Good::Jumpers(Jumper::MaleFemale));
        assert_eq!((females.count, &females.parts[..]), (4, &[0][..]));
    }

    #[test]
    fn a_leg_is_told_by_the_pin_it_reaches_or_by_the_legs_beside_it() {
        let project = read(
            r#"{"id": "R1", "kind": "resistor", "ohms": 220, "legs": ["f3", "e3"]},
               {"id": "D1", "kind": "led", "color": "red", "name": "Roof", "legs": ["c3", "c4"]},
               {"id": "U1", "kind": "dht11", "celsius": 20, "humidity": 50,
                "legs": ["a10", "a11", "a12", "a13"]}"#,
            r##"{"from": "D2", "to": "j3", "color": "#e8752f"},
                {"from": "a4", "to": "B-4", "color": "#2b2d31"},
                {"from": "GND3", "to": "B-1", "color": "#2b2d31"}"##,
        );
        let rows = project.wiring();
        let said = |n: usize| -> [String; 3] {
            let row = &rows[n];
            let joined = row.joined.iter().map(|end| project.end_words(*end));
            let joined: Vec<String> = joined.map(|[english, _]| english).collect();
            let [leg, _] = project.parts[row.part].kind.leg_words(row.leg);
            let [at, _] = project.plugged_words(row.at);
            [leg, at, joined.join(", ")]
        };
        assert_eq!(rows.len(), 8);
        assert_eq!(said(0), ["leg 1", "hole f3", "pin D2"]);
        assert_eq!(said(1), ["leg 2", "hole e3", "Roof (D1) +"]);
        assert_eq!(said(2), ["+ (long leg)", "hole c3", "R1 leg 2"]);
        assert_eq!(said(3), ["− (short leg)", "hole c4", "GND"]);
        // The leg that is joined to nothing says so.
        assert_eq!(said(6), ["NC", "hole a12", ""]);
    }

    #[test]
    fn a_leg_straight_in_a_pin_and_one_on_the_desk_are_told() {
        let project = read(
            r#"{"id": "D1", "kind": "led", "color": "red", "legs": ["D13", "GND"]},
               {"id": "R1", "kind": "resistor", "ohms": 220, "legs": ["~1", "~2"]}"#,
            r##"{"from": "D9", "to": "~1", "color": "#e8752f"},
                {"from": "T+3", "to": "~2", "color": "#e8752f"}"##,
        );
        let rows = project.wiring();
        assert_eq!(rows[0].joined, [End::Pin(Terminal::Digital(13))]);
        assert_eq!(rows[2].joined, [End::Pin(Terminal::Digital(9))]);
        let words = |name: &str| project.place_words(Terminal::parse(name).unwrap());
        assert_eq!(words("~2"), ["R1 leg 2", "R1 perna 2"]);
        let desk = project.plugged_words(rows[2].at);
        assert_eq!(desk, ["on the desk", "solta na mesa"]);
        assert_eq!(
            words("T+3"),
            [
                "+ rail beside row j, column 3",
                "trilho + do lado da linha j, coluna 3"
            ]
        );
        assert_eq!(words("D9"), ["pin D9", "pino D9"]);
        assert_eq!(words("GND2"), ["GND", "GND"]);
    }

    #[test]
    fn every_kind_has_a_word_and_a_name_of_its_own() {
        let mut goods: Vec<Good> = crate::kind::every().into_iter().map(Good::Part).collect();
        goods.extend(Board::all().map(Good::Board));
        goods.push(Good::Breadboard);
        goods.extend(
            [
                Jumper::MaleMale,
                Jumper::MaleFemale,
                Jumper::FemaleFemale,
                Jumper::MaleClip,
                Jumper::ClipClip,
            ]
            .map(Good::Jumpers),
        );
        let mut seen: Vec<Both> = Vec::new();
        for good in goods {
            assert!(!good.key().is_empty(), "{good:?}");
            let name = good.name();
            assert!(name.iter().all(|name| name.len() > 5), "{good:?} {name:?}");
            assert!(!seen.contains(&name), "{name:?} is two things");
            seen.push(name);
        }
        for kind in crate::kind::every() {
            for leg in 0..kind.legs().len() {
                let words = kind.leg_words(leg);
                assert!(words.iter().all(|word| !word.is_empty()), "{kind:?} {leg}");
            }
        }
    }

    #[test]
    fn wires_of_a_color_are_counted_in_words() {
        let said = |name: &str, count| {
            let color = WIRE_NAMES.iter().position(|(_, [_, of])| *of == name);
            wires_words(color.unwrap(), count).unwrap()
        };
        assert_eq!(said("preto", 9), ["9 black", "9 pretos"]);
        assert_eq!(said("preto", 1), ["1 black", "1 preto"]);
        assert_eq!(said("azul", 2), ["2 blue", "2 azuis"]);
        assert_eq!(said("marrom", 2), ["2 brown", "2 marrons"]);
        assert_eq!(said("laranja", 2), ["2 orange", "2 laranja"]);
        assert_eq!(wires_words(WIRE_NAMES.len(), 1), None);
    }

    #[test]
    fn a_wire_is_told_by_the_color_nearest_to_its_own() {
        let named = |text| wire_color(text).map(|n| WIRE_NAMES[n].1[0]);
        for (color, name) in [
            ("#000000", Some("black")),
            ("#ff0000", Some("red")),
            ("#FFFFFF", Some("white")),
            ("#2fb3b8", Some("teal")),
            ("red", None),
            ("#+12345", None),
            ("#ééé", None),
            ("", None),
        ] {
            assert_eq!(named(color), name, "{color}");
        }
    }
}
