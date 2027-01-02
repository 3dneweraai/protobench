//! What must be true, as it is written: `D1: lit`, `pin 9: { duty: 50% }`.

use protobench_library::Shows;
use protobench_project::{Pick, Project, Terminal, fill};

use crate::{
    Flaw,
    amount::{Near, Unit, near},
    pattern::Pattern,
    tree::{Entry, Node, What},
};

/// What is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Subject {
    Part(usize),
    Pin(Terminal),
    /// The LED soldered to the board, marked `L`.
    Led,
    Serial,
    /// All the window lists as wrong with the circuit.
    Problems,
    /// What of that would break something on a real table.
    Dangers,
}

/// What it must be, or do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Want {
    Lit,
    Dark,
    Blinking,
    Blinks(Near),
    /// Red, green and blue, each lit or not.
    Color([bool; 3]),
    /// What each light of a strip shows, from the first.
    Colors(Vec<Shade>),
    /// On each line of a display, or on any of them when there is only one.
    Shows(Vec<Pattern>),
    Digit(String),
    Dots(Near),
    Angle(Near),
    Turning,
    Stopped,
    Speed(Near),
    Pulled,
    Released,
    Sounding,
    Silent,
    Sounds(Near),
    /// From the last output to the first; `None` for any.
    Outputs(Vec<Option<bool>>),
    High,
    Low,
    Floating,
    Duty(Near),
    Frequency(Near),
    Current(Near),
    Peak(Near),
    Voltage(Near),
    Burning,
    Prints(Vec<Pattern>),
    PrintsNot(Pattern),
    /// No problem, or no danger.
    Nothing,
    /// This one, by its name: `no-resistor:D1`, or `no-resistor` alone.
    Found(String),
}

/// What a light of a strip shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shade {
    Any,
    /// Just this.
    Exactly([u8; 3]),
    /// A color that has a name, dim or bright.
    Named([bool; 3]),
}

impl Shade {
    pub(crate) fn is(self, color: [u8; 3]) -> bool {
        match self {
            Self::Any => true,
            Self::Exactly(goal) => goal == color,
            Self::Named(lights) => {
                // What is under half of the brightest only tints it.
                let half = color.iter().max().map_or(0, |most| most / 2);
                lights == color.map(|part| part > half)
            }
        }
    }

    pub(crate) fn name(self) -> String {
        match self {
            Self::Any => "any".to_owned(),
            Self::Exactly(color) => hex(color),
            Self::Named(lights) => color_name(lights).to_owned(),
        }
    }
}

/// A color as it is written.
pub(crate) fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// One thing that must be true.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Check {
    pub(crate) line: usize,
    /// What it is about, as it was written.
    pub(crate) name: String,
    pub(crate) subject: Subject,
    pub(crate) want: Want,
}

impl Check {
    /// That nothing is about to break: what every scenario asks, from the
    /// line it begins on.
    pub(crate) fn no_danger(line: usize) -> Self {
        Self {
            line,
            name: "dangers".to_owned(),
            subject: Subject::Dangers,
            want: Want::Nothing,
        }
    }

    /// Whether what it finds of what the board said is not found again.
    pub(crate) fn takes_lines(&self) -> bool {
        matches!(self.want, Want::Prints(_))
    }
}

/// The states and the measures there are of what a part shows.
fn seen(shows: Shows) -> (&'static [&'static str], &'static [&'static str]) {
    match shows {
        Shows::Light => (&["lit", "dark", "blinking"], &["blinks"]),
        Shows::Color => (&[], &["color"]),
        Shows::Text => (&["lit", "dark"], &["shows"]),
        Shows::Dots => (&["lit", "dark"], &["dots"]),
        Shows::Colors => (&["lit", "dark"], &["colors"]),
        Shows::Angle => (&[], &["angle"]),
        Shows::Speed => (&["turning", "stopped"], &["speed"]),
        Shows::Pull => (&["pulled", "released"], &[]),
        Shows::Sound => (&["sounding", "silent"], &[]),
        Shows::Note => (&[], &["sounds"]),
        Shows::Outputs => (&[], &["outputs"]),
    }
}

/// The states and the measures there are of something, as they are written.
fn offers(project: &Project, subject: Subject) -> (Vec<&'static str>, Vec<&'static str>) {
    let (states, measures): (Vec<&'static str>, Vec<&'static [&'static str]>) = match subject {
        Subject::Pin(_) => {
            let measures = &["voltage", "duty", "frequency", "current", "peak"];
            return (vec!["high", "low", "floating"], measures.to_vec());
        }
        Subject::Led => return (vec!["lit", "dark", "blinking"], vec!["blinks"]),
        Subject::Serial => return (Vec::new(), vec!["prints", "does not print"]),
        Subject::Problems | Subject::Dangers => return (vec!["none"], vec!["found"]),
        Subject::Part(part) => {
            let shows = &project.parts[part].kind.package().shows;
            let all = || shows.iter().copied().map(seen);
            let states = all().flat_map(|(states, _)| states);
            (
                states.copied().collect(),
                all().map(|(_, one)| one).collect(),
            )
        }
    };
    let measures: Vec<&'static str> = measures.into_iter().flatten().copied().collect();
    let states = states.iter().chain(&["burning"]).copied().collect();
    let common = &["current", "peak", "voltage"];
    let measures = measures.iter().chain(common).copied().collect();
    (states, measures)
}

/// Names between accents, as they are said: `a`, `b` or `c`.
pub(crate) fn listed(names: &[&str], pick: Pick) -> String {
    match names {
        [] => String::new(),
        [one] => format!("`{one}`"),
        [all @ .., last] => format!("`{}` {} `{last}`", all.join("`, `"), pick("or", "ou")),
    }
}

/// The part that is called that: by its id, or by the name a person gave it.
pub(crate) fn part_called(project: &Project, name: &str) -> Option<usize> {
    let parts = &project.parts;
    let by_id = parts.iter().position(|part| part.id == name);
    by_id.or_else(|| {
        let named = |part: &protobench_project::Part| part.name.as_deref() == Some(name);
        let first = parts.iter().position(named)?;
        // Two that are called the same are told apart by their ids.
        (parts.iter().filter(|part| named(part)).count() == 1).then_some(first)
    })
}

/// What to say of a name that is of no part.
pub(crate) fn no_part(project: &Project, name: &str, pick: Pick) -> String {
    let ids: Vec<&str> = project.parts.iter().map(|part| part.id.as_str()).collect();
    let said = if ids.is_empty() {
        pick(
            "there is no part called `{name}`: there are no parts",
            "não há peça chamada `{name}`: não há peças",
        )
    } else {
        pick(
            "there is no part called `{name}`: there is {ids}",
            "não há peça chamada `{name}`: há {ids}",
        )
    };
    fill(said, &[("name", name), ("ids", &ids.join(", "))])
}

/// `9`, `D9` or `A0`, as the board has them printed.
fn pin(name: &str) -> Option<Terminal> {
    let name = name.trim();
    let digital = name.parse::<u8>().ok().map(|n| format!("D{n}"));
    let at = Terminal::parse(digital.as_deref().unwrap_or(name))?;
    matches!(at, Terminal::Digital(_) | Terminal::Analog(_)).then_some(at)
}

/// What a name stands for.
fn subject(project: &Project, name: &str, pick: Pick) -> Result<Subject, String> {
    if let Some(part) = part_called(project, name) {
        return Ok(Subject::Part(part));
    }
    match name {
        "L" => return Ok(Subject::Led),
        "serial" => return Ok(Subject::Serial),
        "problems" => return Ok(Subject::Problems),
        "dangers" => return Ok(Subject::Dangers),
        _ => {}
    }
    if let Some(named) = name.strip_prefix("pin ") {
        let at = pin(named).ok_or_else(|| {
            let said = pick(
                "there is no `{name}`: the pins are 0 to 13 and A0 to {last}, as in `pin 9`",
                "não há `{name}`: os pinos são 0 a 13 e A0 a {last}, como em `pin 9`",
            );
            let last = project.board.pins().last();
            let last = last.map_or_else(String::new, |(at, _)| at.to_string());
            fill(said, &[("name", name), ("last", &last)])
        })?;
        let ends = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
        // One that stands on the breadboard has what is beside its pins.
        let ends = ends.chain(project.seats_in_use().map(|(pin, _)| pin));
        let legs = project
            .parts
            .iter()
            .flat_map(|part| part.legs.iter().copied());
        // The LED of the board is always on 13.
        if at != Terminal::Digital(13) && !ends.chain(legs).any(|end| end == at) {
            let said = pick(
                "nothing is plugged into {pin} in this project, so there is nothing to see there",
                "não há nada ligado em {pin} neste projeto, então não há o que ver ali",
            );
            return Err(fill(said, &[("pin", &at.to_string())]));
        }
        return Ok(Subject::Pin(at));
    }
    let said = no_part(project, name, pick);
    if pin(name).is_some() {
        let more = pick(
            "for the pin of the board, write `pin {name}`",
            "para o pino da placa, escreva `pin {name}`",
        );
        let name = name.trim_start_matches('D');
        return Err(format!("{said}; {}", fill(more, &[("name", name)])));
    }
    Err(said)
}

/// The colors that have a name, as red, green and blue.
const COLORS: [(&str, [bool; 3]); 10] = [
    ("red", [true, false, false]),
    ("green", [false, true, false]),
    ("blue", [false, false, true]),
    ("yellow", [true, true, false]),
    ("cyan", [false, true, true]),
    ("magenta", [true, false, true]),
    ("purple", [true, false, true]),
    ("white", [true, true, true]),
    ("dark", [false, false, false]),
    ("off", [false, false, false]),
];

/// What a color made of these lights is called.
pub(crate) fn color_name(lights: [bool; 3]) -> &'static str {
    let found = COLORS.iter().find(|(_, color)| *color == lights);
    found.map_or("dark", |(name, _)| *name)
}

fn color(name: &str) -> Option<[bool; 3]> {
    let found = COLORS.iter().find(|(known, _)| *known == name);
    found.map(|(_, color)| *color)
}

/// A color of a strip: `#ff8000`, or a name.
fn shade(text: &str) -> Option<Shade> {
    if text == "any" {
        return Some(Shade::Any);
    }
    if let Some(lights) = color(text) {
        return Some(Shade::Named(lights));
    }
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let part = |n: usize| u8::from_str_radix(&digits[n * 2..n * 2 + 2], 16).ok();
    Some(Shade::Exactly([part(0)?, part(1)?, part(2)?]))
}

/// The text of a value, or of each one of a list.
fn texts(value: &Node) -> Option<Vec<&str>> {
    match &value.what {
        What::Text(text) => Some(vec![text.as_str()]),
        What::List(all) if !all.is_empty() => all.iter().map(Node::text).collect(),
        _ => None,
    }
}

/// Everything that must be true together.
pub(crate) fn checks(project: &Project, node: &Node, pick: Pick) -> Result<Vec<Check>, Flaw> {
    let entries = match &node.what {
        What::Map(entries) if !entries.is_empty() => entries,
        _ => {
            let said = pick(
                "what must be true is written under it, each on a line: `D1: lit`",
                "o que deve ser verdade vem embaixo, um em cada linha: `D1: lit`",
            );
            return Err(Flaw::new(node.line, said));
        }
    };
    let mut all = Vec::new();
    for entry in entries {
        let at = |line| move |said: String| Flaw::new(line, said);
        let subject = subject(project, &entry.key, pick).map_err(at(entry.line))?;
        let mut add = |line, want| {
            all.push(Check {
                line,
                name: entry.key.clone(),
                subject,
                want,
            });
        };
        match &entry.value.what {
            What::Text(word) => {
                let want = state(project, subject, entry, word, pick);
                add(entry.line, want.map_err(at(entry.line))?);
            }
            What::Map(measures) if !measures.is_empty() => {
                for measure in measures {
                    let want = self::measure(project, subject, entry, measure, pick);
                    add(measure.line, want.map_err(at(measure.line))?);
                }
            }
            _ => {
                let said = no_word(project, subject, entry, "", pick);
                return Err(Flaw::new(entry.line, said));
            }
        }
    }
    Ok(all)
}

/// What to say of a word that is not of what it is about.
fn no_word(project: &Project, subject: Subject, entry: &Entry, word: &str, pick: Pick) -> String {
    let (states, measures) = offers(project, subject);
    let begins = if word.is_empty() {
        String::new()
    } else {
        format!("`{word}`: ")
    };
    let mut ways = Vec::new();
    if !states.is_empty() {
        let said = pick("can be {states}", "pode estar {states}");
        ways.push(fill(said, &[("states", &listed(&states, pick))]));
    }
    if let Some(first) = measures.first() {
        let said = pick(
            "has {measures}, as in `{example}`",
            "tem {measures}, como em `{example}`",
        );
        let example = format!("{}: {{ {first}: … }}", entry.key);
        let measures = listed(&measures, pick);
        ways.push(fill(
            said,
            &[("measures", &measures), ("example", &example)],
        ));
    }
    format!(
        "{begins}{} {}",
        entry.key,
        ways.join(pick(", and ", ", e "))
    )
}

fn state(
    project: &Project,
    subject: Subject,
    entry: &Entry,
    word: &str,
    pick: Pick,
) -> Result<Want, String> {
    let (states, _) = offers(project, subject);
    let want = match word {
        "lit" => Want::Lit,
        "dark" => Want::Dark,
        "blinking" => Want::Blinking,
        "turning" => Want::Turning,
        "stopped" => Want::Stopped,
        "pulled" => Want::Pulled,
        "released" => Want::Released,
        "sounding" => Want::Sounding,
        "silent" => Want::Silent,
        "high" => Want::High,
        "low" => Want::Low,
        "floating" => Want::Floating,
        "burning" => Want::Burning,
        _ => Want::Nothing,
    };
    if states.contains(&word) {
        Ok(want)
    } else {
        Err(no_word(project, subject, entry, word, pick))
    }
}

fn measure(
    project: &Project,
    subject: Subject,
    entry: &Entry,
    measure: &Entry,
    pick: Pick,
) -> Result<Want, String> {
    let (_, measures) = offers(project, subject);
    let key = measure.key.as_str();
    if !measures.contains(&key) {
        return Err(no_word(project, subject, entry, key, pick));
    }
    let texts = texts(&measure.value).ok_or_else(|| {
        let said = pick(
            "`{key}` has nothing after it; what has a # or begins with a sign goes between quotes",
            "`{key}` não tem nada depois; o que tem # ou começa com um sinal vai entre aspas",
        );
        fill(said, &[("key", key)])
    })?;
    let several = matches!(key, "shows" | "prints" | "colors");
    let text = match texts[..] {
        [text, ..] if texts.len() == 1 || several => text,
        _ => {
            let said = pick("`{key}` is one thing", "`{key}` é uma coisa só");
            return Err(fill(said, &[("key", key)]));
        }
    };
    let near = |unit| near(text, unit, pick);
    let patterns = || texts.iter().map(|text| Pattern::read(text)).collect();
    match key {
        "blinks" => near(Unit::Hertz).map(Want::Blinks),
        "sounds" => near(Unit::Hertz).map(Want::Sounds),
        "frequency" => near(Unit::Hertz).map(Want::Frequency),
        "current" => near(Unit::Amperes).map(Want::Current),
        "peak" => near(Unit::Amperes).map(Want::Peak),
        "voltage" => near(Unit::Volts).map(Want::Voltage),
        "duty" => near(Unit::Percent).map(Want::Duty),
        "speed" => near(Unit::Percent).map(Want::Speed),
        "angle" => near(Unit::Degrees).map(Want::Angle),
        "dots" => near(Unit::Dots).map(Want::Dots),
        "color" => color(text).map(Want::Color).ok_or_else(|| {
            let names: Vec<&str> = COLORS.iter().map(|(name, _)| *name).collect();
            let said = pick("`{text}` is not one of {names}", "`{text}` não é {names}");
            fill(said, &[("text", text), ("names", &listed(&names, pick))])
        }),
        "colors" => {
            let colors: Option<Vec<_>> = texts.iter().map(|text| shade(text)).collect();
            let most = match subject {
                Subject::Part(n) => project.parts[n].kind.package().code.as_ref(),
                _ => None,
            };
            let most = most.map_or(0, |code| code.lights);
            let colors = colors.filter(|colors| colors.len() <= most);
            colors.map(Want::Colors).ok_or_else(|| {
                let said = pick(
                    "each light is a color as \"#ff8000\", between quotes, a name such as `red`, \
                     or `any`, {most} at most",
                    "cada luz é uma cor como \"#ff8000\", entre aspas, um nome como `red`, ou \
                     `any`, {most} no máximo",
                );
                fill(said, &[("most", &most.to_string())])
            })
        }
        "shows" => {
            let lines = match subject {
                Subject::Part(n) => project.parts[n].kind.package().lines(),
                _ => 0,
            };
            let is_lcd = lines > 0;
            if is_lcd && texts.len() <= lines {
                return Ok(Want::Shows(patterns()));
            }
            let has_digits = matches!(
                subject,
                Subject::Part(n) if !project.parts[n].kind.package().digits.is_empty()
            );
            if has_digits && texts.len() == 1 {
                // Bars make no difference of a letter and its capital.
                let is_plain = !text.contains('<');
                let text = is_plain.then(|| text.to_uppercase());
                let text = text.as_deref().unwrap_or(texts[0]);
                return Ok(Want::Shows(vec![Pattern::read(text)]));
            }
            if !is_lcd && !has_digits && texts.len() == 1 && digit(text) {
                return Ok(Want::Digit(text.to_uppercase()));
            }
            let said = if has_digits {
                pick(
                    "the digits are read as one text, as `12:34`",
                    "os dígitos são lidos como um texto só, como `12:34`",
                )
            } else if lines == 1 {
                pick(
                    "the display has one line: a text",
                    "o display tem uma linha: um texto",
                )
            } else if lines == 2 {
                pick(
                    "the display has two lines: a text, or a list of two",
                    "o display tem duas linhas: um texto, ou uma lista de dois",
                )
            } else if is_lcd {
                pick(
                    "the display has a few lines: a text, or a list of no more than it has",
                    "o display tem algumas linhas: um texto, ou uma lista de no máximo quantas ele tem",
                )
            } else {
                pick(
                    "a digit shows 0 to 9, A to F, - or nothing, with a point after it or not",
                    "um dígito mostra 0 a 9, A a F, - ou nada, com ponto depois ou sem",
                )
            };
            Err(said.to_owned())
        }
        "outputs" => {
            let bit = |letter: char| match letter {
                '0' => Some(Some(false)),
                '1' => Some(Some(true)),
                'x' => Some(None),
                _ => None,
            };
            let bits: Option<Vec<_>> = text.chars().filter(|c| *c != ' ').map(bit).collect();
            let bits = bits.filter(|bits| bits.len() == 8);
            bits.map(Want::Outputs).ok_or_else(|| {
                pick(
                    "`outputs` is eight of 0, 1 or x for any, from Q7 to Q0",
                    "`outputs` são oito de 0, 1 ou x para qualquer um, do Q7 ao Q0",
                )
                .to_owned()
            })
        }
        "prints" => Ok(Want::Prints(patterns())),
        "does not print" => Ok(Want::PrintsNot(Pattern::read(text))),
        _ => Ok(Want::Found(text.to_owned())),
    }
}

/// Whether a digit of seven segments can show it.
fn digit(text: &str) -> bool {
    let mark = text.strip_suffix('.').unwrap_or(text);
    let mut letters = mark.chars();
    match (letters.next(), letters.next()) {
        (None, _) => true,
        (Some(letter), None) => letter.is_ascii_hexdigit() || matches!(letter, '-' | ' '),
        _ => false,
    }
}
