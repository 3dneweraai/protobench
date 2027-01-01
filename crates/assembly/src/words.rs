//! What each step says, in English and in Portuguese, to somebody with the
//! part in hand.

use std::fmt::Write as _;

use protobench_library::{Note as Told, RealLegs};
use protobench_project::{
    BANDS, Board, Both, Good, Jumper, Kind, Part, Terminal, WIRE_NAMES, bands, wire_color,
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
            What::Board if self.project.board.is_on_breadboard() => self.standing_words(),
            What::Board => Words {
                title: self.project.board.called().map(str::to_owned),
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
                    if self.project.board.is_on_breadboard() {
                        note(
                            "With column 1 on the left and row a on your side.",
                            "Com a coluna 1 na esquerda e a linha a do seu lado.",
                        )
                    } else {
                        note(
                            "To the right of the Arduino, with column 1 on the left and row a on \
                             your side.",
                            "À direita do Arduino, com a coluna 1 na esquerda e a linha a do seu \
                             lado.",
                        )
                    },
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

    /// The step of a board that goes in the breadboard, with the holes of the
    /// four pins at its corners.
    fn standing_words(&self) -> Words {
        let board = self.project.board;
        let spots = corners(board).into_iter().map(|(name, at)| Spot {
            leg: Some([format!("pin {name}"), format!("pino {name}")]),
            at,
            words: [format!("hole {at}"), format!("furo {at}")],
        });
        Words {
            title: board.called().map(str::to_owned),
            name: None,
            spots: spots.collect(),
            notes: vec![
                care(
                    "Keep the USB cable out until the last step.",
                    "Deixe o cabo USB fora até o último passo.",
                ),
                note(
                    "It goes across the gap, with the USB socket to the left. See that every pin \
                     is over its hole, and press it down by both ends, a little at a time.",
                    "Ela atravessa o vão, com a entrada USB pra esquerda. Veja se cada pino está \
                     em cima do seu furo, e aperte pelas duas pontas, um pouco de cada vez.",
                ),
            ],
        }
    }

    fn wire_words(&self, n: usize) -> Words {
        let Some(wire) = self.project.wires.get(n) else {
            return nothing();
        };
        // The end on the board first, where the eye starts from.
        let mut ends = [wire.from, wire.to];
        let board = self.project.board;
        ends.sort_by_key(|end| !end.is_on_board() && board.pin_by(*end).is_none());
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
        let package = part.kind.package();
        for told in &package.assembly {
            notes.extend(match told {
                Told::Note(text) => Some(Note {
                    is_care: false,
                    text: text.clone(),
                }),
                Told::Care(text) => Some(Note {
                    is_care: true,
                    text: text.clone(),
                }),
                Told::Bands(setting) => {
                    let mut settings = part.kind.settings().into_iter();
                    let ohms = settings.find(|(name, _)| name == setting);
                    ohms.map(|(_, ohms)| band_note(ohms))
                }
                Told::Front(what) => facing_note(part, what),
                Told::Notch => Some(notch_note(part)),
                Told::Point => Some(digit_note(part)),
                Told::Legs => package.stands.real_legs.map(|legs| match legs {
                    RealLegs::FourAcross => self.button_note(n, part),
                    RealLegs::ThreeInLine => self.switch_note(n, part),
                }),
            });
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

    /// The digital pin that is next to another on the board, which is how one
    /// of many `GND` is found.
    fn beside(&self, at: Terminal) -> Option<u8> {
        let pins = &self.project.board.package().pins;
        let from = self.project.board.package().pin(&at.to_string())?.at;
        let is_next = |to: [u16; 2]| from[0].abs_diff(to[0]) + from[1].abs_diff(to[1]) == 100;
        let mut next = pins.iter().filter(|pin| is_next(pin.at));
        next.find_map(|pin| match Terminal::parse(&pin.name)? {
            Terminal::Digital(n) => Some(n),
            _ => None,
        })
    }

    /// Where something goes, as it is found on a real table.
    fn place(&self, at: Terminal) -> Both {
        if let Terminal::GroundAlso(_) | Terminal::FiveAlso(_) = at
            && let Some(n) = self.beside(at)
        {
            let name = match at.strip() {
                Terminal::Ground => "GND",
                _ => "5V",
            };
            return [
                format!("{name}, beside pin {n}"),
                format!("{name}, ao lado do pino {n}"),
            ];
        }
        match at {
            // As the board has them printed.
            Terminal::Digital(n) => [format!("pin {n}"), format!("pino {n}")],
            Terminal::Ground => both("GND, beside 5V", "GND, ao lado do 5V"),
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
            at => {
                let [english, portuguese] = self.project.place_words(at);
                // By its number and by the pin it is in line with, to be sure.
                match self.printed(at) {
                    Some(pin) => [
                        format!("{english}, in line with pin {pin}"),
                        format!("{portuguese}, alinhado com o pino {pin}"),
                    ],
                    None => [english, portuguese],
                }
            }
        }
    }

    /// What is printed on the board that stands there, by the pin that is
    /// joined to a hole.
    fn printed(&self, at: Terminal) -> Option<&'static str> {
        let mut pins = self.project.board.stands_in();
        let (pin, _) = pins.find(|(_, hole)| hole.is_joined_to(at))?;
        Some(pin.print.as_str())
    }
}

/// The pins at the corners of a board that stands on the breadboard, by what is
/// printed beside each, and their holes: the first and the last of each row.
pub(crate) fn corners(board: Board) -> Vec<(&'static str, Terminal)> {
    let all: Vec<_> = board.stands_in().collect();
    let row = |at: Terminal| match at {
        Terminal::Hole { row, .. } => Some(row),
        _ => None,
    };
    let is_end = |n: usize| {
        let own = row(all[n].1);
        let before = n.checked_sub(1).map(|n| row(all[n].1));
        let after = all.get(n + 1).map(|(_, at)| row(*at));
        before != Some(own) || after != Some(own)
    };
    let ends = (0..all.len()).filter(|n| is_end(*n));
    ends.map(|n| {
        let (pin, at) = all[n];
        (pin.print.as_str(), at)
    })
    .collect()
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
    kind.package().is_alike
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

fn facing_note(part: &Part, [english, portuguese]: &Both) -> Option<Note> {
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
