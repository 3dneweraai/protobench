//! What each step says, in English and in Portuguese, to somebody with the
//! part in hand.

use std::fmt::Write as _;

use protobench_project::{
    BANDS, Both, Good, Jumper, Kind, Part, Terminal, WIRE_NAMES, bands, wire_color,
};

use crate::{Assembly, Stage, Step, What};

/// Where one leg, or one end of a wire, goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    /// Which leg it is. `None` where either will do, and for a wire.
    pub leg: Option<Both>,
    /// The hole, the pin, or the end of a leg on the desk.
    pub at: Terminal,
    /// The same as it is found on a real table: `hole c4`, `pin 9`.
    pub words: Both,
}

/// Something more about a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Whether getting it wrong breaks something, or leaves the circuit dead.
    pub is_care: bool,
    /// What it says.
    pub text: Both,
}

/// All that a step says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    /// What to take in hand: `Red LED, 5 mm`, `Yellow wire`.
    pub title: Both,
    /// What the project calls it, for a part: `Roof (D1)`.
    pub name: Option<String>,
    /// Where each leg or each end goes.
    pub spots: Vec<Spot>,
    /// What else there is to know, the most important first.
    pub notes: Vec<Note>,
}

fn both(english: &str, portuguese: &str) -> Both {
    [english.to_owned(), portuguese.to_owned()]
}

fn note(english: &str, portuguese: &str) -> Note {
    Note {
        is_care: false,
        text: both(english, portuguese),
    }
}

fn care(english: &str, portuguese: &str) -> Note {
    Note {
        is_care: true,
        text: both(english, portuguese),
    }
}

impl Stage {
    /// What it is called.
    pub fn title(self) -> [&'static str; 2] {
        match self {
            Self::Boards => ["The boards", "As placas"],
            Self::Parts => ["The parts", "Os componentes"],
            Self::Signals => ["The signal wires", "Os fios de sinal"],
            Self::Ground => ["The ground wires", "Os fios do GND"],
            Self::Supply => ["The 5V wires", "Os fios do 5V"],
            Self::Power => ["Power", "Energia"],
        }
    }
}

impl Words {
    /// All of it as plain text, in one of the two languages: 0 for English and
    /// 1 for Portuguese.
    // Writing to a string never fails.
    pub fn text(&self, language: usize) -> String {
        let language = language.min(1);
        let mut text = self.title[language].clone();
        if let Some(name) = &self.name {
            let _ = write!(text, ", {name}");
        }
        text += ".";
        let spots = self.spots.iter().map(|spot| match &spot.leg {
            Some(leg) => format!("{}: {}", leg[language], spot.words[language]),
            None => spot.words[language].clone(),
        });
        let spots: Vec<String> = spots.collect();
        if !spots.is_empty() {
            let _ = write!(text, " {}.", spots.join("; "));
        }
        for note in &self.notes {
            text += " ";
            text += &note.text[language];
        }
        text
    }
}

impl Assembly {
    /// What a step says.
    pub fn words(&self, step: Step) -> Words {
        match step.what {
            What::Board => Words {
                title: both("Arduino Uno", "Arduino Uno"),
                name: None,
                spots: Vec::new(),
                notes: vec![
                    care(
                        "Keep the USB cable out until the last step.",
                        "Deixe o cabo USB fora até o último passo.",
                    ),
                    note(
                        "Lay it with the USB socket to the left, and pins 0 to 13 away from you.",
                        "Deixe com a entrada USB pra esquerda, e os pinos 0 a 13 longe de você.",
                    ),
                ],
            },
            What::Breadboard => Words {
                title: both("Breadboard", "Protoboard"),
                name: None,
                spots: Vec::new(),
                notes: vec![
                    note(
                        "To the right of the Arduino, with column 1 on the left and row a on your \
                         side.",
                        "À direita do Arduino, com a coluna 1 na esquerda e a linha a do seu lado.",
                    ),
                    note(
                        "The rails go by their lines: red is +, and blue or black is −.",
                        "Os trilhos vão pela cor da linha: vermelha é +, e azul ou preta é −.",
                    ),
                ],
            },
            What::Part(n) => self.part_words(n),
            What::Wire(n) => self.wire_words(n),
            What::Cable => Words {
                title: both("USB cable", "Cabo USB"),
                name: None,
                spots: Vec::new(),
                notes: vec![
                    care(
                        "First look it over: no bare legs touching, and nothing between 5V and GND.",
                        "Antes, confira: nenhuma perna encostada em outra, e nada entre o 5V e o \
                         GND.",
                    ),
                    care(
                        "If something gets hot or smells, pull the cable out at once.",
                        "Se algo esquentar ou cheirar, tire o cabo na hora.",
                    ),
                ],
            },
        }
    }

    fn wire_words(&self, n: usize) -> Words {
        let Some(wire) = self.project.wires.get(n) else {
            return nothing();
        };
        // The end on the board first, where the eye starts from.
        let mut ends = [wire.from, wire.to];
        ends.sort_by_key(|end| !end.is_on_board());
        let spots = ends.map(|at| Spot {
            leg: None,
            at,
            words: self.place(at),
        });
        let mut notes = Vec::new();
        match self.project.wire_ends().get(n) {
            Some(Jumper::MaleFemale) => {
                notes.push(note("A male to female wire.", "Um fio macho-fêmea."));
            }
            Some(Jumper::FemaleFemale) => {
                notes.push(note("A female to female wire.", "Um fio fêmea-fêmea."));
            }
            Some(Jumper::MaleClip) => notes.push(note(
                "A wire with a pin at one end and a clip at the other.",
                "Um fio com ponta macho de um lado e garra jacaré do outro.",
            )),
            Some(Jumper::ClipClip) => notes.push(note(
                "A wire with a clip at each end.",
                "Um fio com garra jacaré nas duas pontas.",
            )),
            _ => {}
        }
        if ends.iter().any(|end| matches!(end, Terminal::Rail { .. })) {
            notes.push(note(
                "Any hole of that rail will do: they are all joined.",
                "Qualquer furo desse trilho serve: são todos ligados.",
            ));
        }
        let [english, portuguese] =
            wire_color(&wire.color).map_or(["", ""], |color| WIRE_NAMES[color].1);
        Words {
            title: [
                capital(format!("{english} wire").trim_start()),
                format!("Fio {portuguese}").trim_end().to_owned(),
            ],
            name: None,
            spots: spots.to_vec(),
            notes,
        }
    }

    fn part_words(&self, n: usize) -> Words {
        let Some(part) = self.project.parts.get(n) else {
            return nothing();
        };
        let legs = part.legs.iter().enumerate();
        let spots = legs.map(|(leg, at)| Spot {
            leg: (!has_no_sides(part.kind)).then(|| part.kind.leg_words(leg)),
            at: *at,
            words: self.place(*at),
        });
        Words {
            title: Good::Part(part.kind).name(),
            name: Some(part.titled()),
            spots: if part.is_loose() {
                Vec::new()
            } else {
                spots.collect()
            },
            notes: self.part_notes(n, part),
        }
    }

    fn part_notes(&self, n: usize, part: &Part) -> Vec<Note> {
        let mut notes = Vec::new();
        if part.is_loose() {
            notes.push(if part.kind.takes_a_wire_a_leg() {
                note(
                    "It stays on the table. Each of its pins takes a wire, in the steps ahead.",
                    "Fica na mesa. Cada pino dele recebe um fio, nos próximos passos.",
                )
            } else {
                note(
                    "It stays on the table, with its legs free for the wires.",
                    "Fica na mesa, com as pernas livres pros fios.",
                )
            });
        }
        match part.kind {
            Kind::Resistor { ohms } => {
                notes.push(band_note(ohms));
                notes.push(either_way());
            }
            Kind::LightSensor { .. } | Kind::TemperatureSensor { .. } | Kind::Capacitor { .. } => {
                notes.push(either_way());
            }
            Kind::Motor => notes.push(note(
                "Its two wires go in the holes. Swapped, it turns the other way.",
                "Os dois fios dele vão nos furos. Trocados, ele gira pro outro lado.",
            )),
            Kind::Led { .. } => notes.push(care(
                "The wrong way round it does not light. The flat side of its rim is the −.",
                "Ao contrário, ele não acende. O lado chato da borda é o −.",
            )),
            Kind::RgbLed => notes.push(care(
                "Find the longest leg first: it is the −, the second one.",
                "Ache primeiro a perna mais comprida: é o −, a segunda.",
            )),
            Kind::Electrolytic { .. } => notes.push(care(
                "The stripe on its side marks the −. The wrong way round it can burst.",
                "A faixa na lateral marca o −. Ao contrário, ele pode estourar.",
            )),
            Kind::Diode => notes.push(care(
                "The band is at the − end. The wrong way round the circuit does not work.",
                "A faixa fica na ponta do −. Ao contrário, o circuito não funciona.",
            )),
            Kind::Buzzer | Kind::PassiveBuzzer => notes.push(care(
                "Most have a + on top, over the leg that is the +.",
                "A maioria tem um + em cima, sobre a perna do +.",
            )),
            Kind::Button => notes.push(self.button_note(n, part)),
            Kind::Switch { .. } => notes.push(self.switch_note(n, part)),
            Kind::Potentiometer { .. } => notes.push(note(
                "With legs 1 and 2 swapped, it only turns the other way.",
                "Com as pernas 1 e 2 trocadas, ele só gira ao contrário.",
            )),
            Kind::Transistor => notes.push(care(
                "Which leg is which changes with the maker: find C, B and E in the data sheet of \
                 yours.",
                "A ordem das pernas muda com o fabricante: ache C, B e E na folha de dados do seu.",
            )),
            Kind::Relay => notes.push(care(
                "S1 and S2 are the coil. Go by the drawing on its case.",
                "S1 e S2 são a bobina. Vá pelo desenho na caixa dele.",
            )),
            Kind::ShiftRegister => notes.push(notch_note(part)),
            Kind::SevenSegment => notes.push(digit_note(part)),
            Kind::Dht11 { .. } | Kind::Dht22 { .. } => {
                notes.extend(facing_note(part, ["The grid", "A grade"]));
                notes.push(care(
                    "On a small board with three pins, go by the names printed on it.",
                    "Se for uma plaquinha de três pinos, vá pelos nomes impressos nela.",
                ));
            }
            Kind::DistanceSensor { .. } => {
                notes.extend(facing_note(part, ["Its two eyes", "Os dois olhos"]));
            }
            Kind::Ws2812 => notes.push(care(
                "Use the end marked DIN, and not DOUT. Its pads may need a wire soldered to each.",
                "Use a ponta marcada DIN, e não DOUT. Pode ser preciso soldar um fio em cada \
                 contato.",
            )),
            Kind::Keypad => notes.push(note(
                "With the keys facing you, its wires are R1 to R4 and then C1 to C4, from the left.",
                "Com as teclas viradas pra você, os fios são R1 a R4 e depois C1 a C4, da esquerda.",
            )),
            Kind::Servo => notes.push(care(
                "GND is the brown or black wire, VCC the red one, and SIG the orange or yellow one.",
                "GND é o fio marrom ou preto, VCC o vermelho, e SIG o laranja ou amarelo.",
            )),
            Kind::Lcd | Kind::Oled | Kind::MotionSensor { .. } | Kind::Encoder { .. } => {
                notes.push(care(
                    "Go by the names printed on it: the order changes from one to another.",
                    "Vá pelos nomes impressos nele: a ordem muda de um pra outro.",
                ));
            }
        }
        // What can go wrong is read first.
        notes.sort_by_key(|note| !note.is_care);
        notes
    }

    fn button_note(&self, n: usize, part: &Part) -> Note {
        if part.is_loose() {
            return care(
                "If it has four legs, use two that are across from each other, corner to corner.",
                "Se ele tiver quatro pernas, use duas opostas, em diagonal.",
            );
        }
        let mut holes = part.legs.clone();
        holes.extend(self.spare(n));
        if holes.len() < 4 {
            return care(
                "This place takes a button with two legs. One with four needs two columns of its \
                 own, across the gap: move it on the bench first.",
                "Este lugar é pra um botão de duas pernas. Um de quatro precisa de duas colunas só \
                 pra ele, atravessando o vão: mude ele de lugar na bancada antes.",
            );
        }
        holes.sort_unstable();
        let holes: Vec<String> = holes.iter().map(ToString::to_string).collect();
        let [first @ .., last] = &holes[..] else {
            return either_way();
        };
        let first = first.join(", ");
        Note {
            is_care: false,
            text: [
                format!("It goes across the gap, with its four legs in {first} and {last}."),
                format!("Ele atravessa o vão, com as quatro pernas em {first} e {last}."),
            ],
        }
    }

    fn switch_note(&self, n: usize, part: &Part) -> Note {
        match self.spare(n) {
            [third] if !part.is_loose() => Note {
                is_care: true,
                text: [
                    format!("One with three legs has the third in {third}, joined to nothing."),
                    format!(
                        "Uma de três pernas fica com a terceira em {third}, sem ligar em nada."
                    ),
                ],
            },
            _ => care(
                "If it has three legs, use the one in the middle and one at an end.",
                "Se ela tiver três pernas, use a do meio e uma da ponta.",
            ),
        }
    }

    /// Where something goes, as it is found on a real table.
    fn place(&self, at: Terminal) -> Both {
        match at {
            // As the board has them printed.
            Terminal::Digital(n) => [format!("pin {n}"), format!("pino {n}")],
            Terminal::Ground => both("GND, beside 5V", "GND, ao lado do 5V"),
            Terminal::GroundAlso(3) => both("GND, beside pin 13", "GND, ao lado do pino 13"),
            Terminal::GroundAlso(_) => both("GND, beside VIN", "GND, ao lado do VIN"),
            // A real rail has fewer holes than there are columns, in groups.
            Terminal::Rail { top, plus, column } => {
                let sign = if plus { "+" } else { "−" };
                let row = if top { 'j' } else { 'a' };
                [
                    format!("{sign} rail beside row {row}, near column {column}"),
                    format!("trilho {sign} do lado da linha {row}, perto da coluna {column}"),
                ]
            }
            Terminal::Loose(_) => {
                let parts = self.project.parts.iter();
                let mut legs = parts.filter_map(|part| {
                    let leg = part.legs.iter().position(|leg| *leg == at)?;
                    let title = part.titled();
                    let [english, portuguese] = part.kind.leg_words(leg);
                    Some([
                        format!("{english} of {title}"),
                        format!("{portuguese} do {title}"),
                    ])
                });
                legs.next().unwrap_or_else(|| self.project.place_words(at))
            }
            at => self.project.place_words(at),
        }
    }
}

/// A step of something that is not there. No step is.
fn nothing() -> Words {
    Words {
        title: Both::default(),
        name: None,
        spots: Vec::new(),
        notes: Vec::new(),
    }
}

/// Whether its legs are all the same to it.
fn has_no_sides(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Resistor { .. }
            | Kind::Capacitor { .. }
            | Kind::LightSensor { .. }
            | Kind::TemperatureSensor { .. }
            | Kind::Button
            | Kind::Switch { .. }
            | Kind::Motor
    )
}

fn either_way() -> Note {
    note("Either way round.", "De qualquer lado.")
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// The bands that tell it from the others in the drawer.
fn band_note(ohms: f64) -> Note {
    let ([first, second], times) = bands::<2>(ohms);
    let (digits, more) = bands::<3>(ohms);
    let told = |all: &[usize], language: usize| {
        let names = all.iter().map(|band| BANDS[*band][language]);
        names.collect::<Vec<_>>().join(", ")
    };
    let four = [first, second, times];
    let five = [digits[0], digits[1], digits[2], more];
    Note {
        is_care: false,
        text: [
            format!(
                "Bands: {}, and gold. With five bands: {}, and the last one.",
                told(&four, 0),
                told(&five, 0)
            ),
            format!(
                "Faixas: {} e dourado. Com cinco faixas: {} e a última.",
                told(&four, 1),
                told(&five, 1)
            ),
        ],
    }
}

/// Whether what has a front looks at the person, when its legs are in line
/// from one side to the other.
fn is_facing(part: &Part) -> Option<bool> {
    let (first, last) = (part.legs.first()?, part.legs.last()?);
    match (first, last) {
        (Terminal::Hole { row: r, column: a }, Terminal::Hole { row: s, column: b }) if r == s => {
            Some(a < b)
        }
        _ => None,
    }
}

fn facing_note(part: &Part, [english, portuguese]: [&str; 2]) -> Option<Note> {
    Some(if is_facing(part)? {
        note(
            &format!("{english} toward you."),
            &format!("{portuguese} pro seu lado."),
        )
    } else {
        note(
            &format!("{english} away from you."),
            &format!("{portuguese} pro lado de lá."),
        )
    })
}

/// Whether leg `a` is in a column before that of leg `b`.
fn is_before(part: &Part, a: usize, b: usize) -> bool {
    let column = |leg: usize| match part.legs.get(leg) {
        Some(Terminal::Hole { column, .. }) => *column,
        _ => 0,
    };
    column(a) < column(b)
}

fn notch_note(part: &Part) -> Note {
    if part.is_loose() {
        return care(
            "Pin 1 is the one by the dot, to the left of the notch seen from above.",
            "O pino 1 é o do pontinho, à esquerda do entalhe visto de cima.",
        );
    }
    if is_before(part, 0, 1) {
        care(
            "It goes across the gap, with its notch to the left. The other way round it burns.",
            "Ele atravessa o vão, com o entalhe pra esquerda. Ao contrário, ele queima.",
        )
    } else {
        care(
            "It goes across the gap, with its notch to the right. The other way round it burns.",
            "Ele atravessa o vão, com o entalhe pra direita. Ao contrário, ele queima.",
        )
    }
}

fn digit_note(part: &Part) -> Note {
    if part.is_loose() || is_before(part, 0, 4) {
        care(
            "It goes with the point at the bottom right, seen from your side.",
            "Vai com o ponto embaixo, à direita, visto do seu lado.",
        )
    } else {
        care(
            "It goes upside down: with the point at the top left, seen from your side.",
            "Vai de cabeça pra baixo: com o ponto em cima, à esquerda, visto do seu lado.",
        )
    }
}
