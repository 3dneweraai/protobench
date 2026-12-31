//! What a bus said, in words.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{Fault, Item, What};

/// What each address of an I²C bus is, by what a person calls it.
pub type Names = BTreeMap<u8, String>;

/// Something said in both languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// In English.
    pub en: String,
    /// In Brazilian Portuguese.
    pub pt: String,
}

impl Said {
    pub(crate) fn new(en: impl Into<String>, pt: impl Into<String>) -> Self {
        let (en, pt) = (en.into(), pt.into());
        Self { en, pt }
    }
}

/// How long something took, with three digits: `1.94 µs`.
#[allow(clippy::cast_precision_loss)]
pub fn time(ps: u64) -> String {
    let scales = [
        (1e12, "s"),
        (1e9, "ms"),
        (1e6, "µs"),
        (1e3, "ns"),
        (1.0, "ps"),
    ];
    let value = ps as f64;
    let fits = scales
        .into_iter()
        .find(|(scale, _)| value >= scale * 0.9995);
    let (scale, unit) = fits.unwrap_or((1.0, "ps"));
    format!("{} {unit}", digits(value / scale))
}

/// A frequency, with four digits: `490.2 Hz`.
pub fn hertz(value: f64) -> String {
    let scales = [(1e9, "GHz"), (1e6, "MHz"), (1e3, "kHz")];
    let fits = scales
        .into_iter()
        .find(|(scale, _)| value >= scale * 0.99995);
    let (scale, unit) = fits.unwrap_or((1.0, "Hz"));
    let shown = value / scale;
    let places = match shown {
        s if s < 9.9995 => 3,
        s if s < 99.995 => 2,
        s if s < 999.95 => 1,
        _ => 0,
    };
    format!("{} {unit}", plain(format!("{shown:.places$}")))
}

fn digits(value: f64) -> String {
    let places = match value {
        v if v < 9.995 => 2,
        v if v < 99.95 => 1,
        _ => 0,
    };
    plain(format!("{value:.places$}"))
}

/// A number without zeros that say nothing.
fn plain(number: String) -> String {
    if number.contains('.') {
        let number = number.trim_end_matches('0').trim_end_matches('.');
        number.to_owned()
    } else {
        number
    }
}

/// Tenths, as a number.
fn tenths(value: i32) -> String {
    plain(format!("{:.1}", f64::from(value) / 10.0))
}

impl What {
    /// In as few letters as fit in a box over the trace.
    pub fn label(&self) -> String {
        match self {
            Self::Frame { value } => letter(*value),
            Self::Start { again: false } => "S".to_owned(),
            Self::Start { again: true } => "Sr".to_owned(),
            Self::Address { address, read, .. } => format!("{address:02X} {}", way(*read)),
            Self::Data { value, .. } | Self::Byte(value) | Self::Slots { value, .. } => {
                format!("{value:02X}")
            }
            Self::Stop => "P".to_owned(),
            Self::Bits(count) => format!("{count}b"),
            Self::Reset { .. } => "R".to_owned(),
            Self::Slot(length) | Self::Asked(length) => time(*length),
            Self::Climate { percent, celsius } => {
                format!("{}% {}°C", tenths(*percent), tenths(*celsius))
            }
            Self::Color([red, green, blue]) => format!("#{red:02X}{green:02X}{blue:02X}"),
            Self::Turns { .. } => {
                let (duty, hertz) = (self.duty(), self.hertz().map(hertz));
                let duty = digits(duty.unwrap_or(0.0) * 100.0);
                format!("{duty}% {}", hertz.unwrap_or_default())
            }
            Self::Servo { high, .. } => match Self::angle(*high) {
                Some(angle) => format!("{angle:.0}°"),
                None => time(*high),
            },
        }
    }
}

fn way(read: bool) -> char {
    if read { 'R' } else { 'W' }
}

/// A frame of a serial line as the letter it is, or as its number.
fn letter(value: u16) -> String {
    match char::from_u32(value.into()) {
        Some(c) if c.is_ascii_graphic() => c.to_string(),
        Some(' ') => "·".to_owned(),
        Some('\n') => "\\n".to_owned(),
        Some('\r') => "\\r".to_owned(),
        Some('\t') => "\\t".to_owned(),
        _ => format!("{value:02X}"),
    }
}

/// What the first byte after a reset of a 1-Wire bus asks for.
fn command(value: u8) -> Option<&'static str> {
    Some(match value {
        0x33 => "READ ROM",
        0x55 => "MATCH ROM",
        0xCC => "SKIP ROM",
        0xEC => "ALARM SEARCH",
        0xF0 => "SEARCH ROM",
        _ => return None,
    })
}

impl Fault {
    /// What went wrong, and what that usually means.
    pub fn said(&self, names: &Names) -> Said {
        match self {
            Self::NoStop => Said::new(
                "no stop bit: the line is low where it should have come back up, so the baud \
                 is probably another",
                "sem o bit de parada: a linha está baixa onde já devia ter subido, então o baud \
                 provavelmente é outro",
            ),
            Self::Parity => Said::new(
                "the parity does not add up: a bit changed on the way, or the sender has \
                 another parity",
                "a paridade não fecha: um bit mudou no caminho, ou quem envia usa outra \
                 paridade",
            ),
            Self::Break => Said::new(
                "a break: the line was held low for longer than a whole byte",
                "um break: a linha ficou baixa por mais tempo que um byte inteiro",
            ),
            Self::NoAnswer(address) => no_answer(*address, names),
            Self::Refused(value) => Said::new(
                format!("0x{value:02X} was not taken: who it was sent to gave no ACK for it"),
                format!("0x{value:02X} não foi aceito: quem devia receber não deu ACK"),
            ),
            Self::Cut(bits) => Said::new(
                format!("cut short: only {bits} of the 8 bits of a byte came"),
                format!("cortado: só vieram {bits} dos 8 bits de um byte"),
            ),
            Self::Nobody => Said::new(
                "no presence pulse after the reset: nothing on the wire answers",
                "sem pulso de presença depois do reset: nada responde no fio",
            ),
            Self::OddSlot(length) => Said::new(
                format!(
                    "held low for {}: too long for a bit, which is 120 µs at most, and too \
                     short for a reset, which is 480 µs at least",
                    time(*length)
                ),
                format!(
                    "segurado em nível baixo por {}: demais para um bit, que tem no máximo \
                     120 µs, e pouco para um reset, que tem no mínimo 480 µs",
                    time(*length)
                ),
            ),
            Self::Silent(length) => silent(*length),
            Self::Short { bits, of } => Said::new(
                format!("only {bits} of {of} bits came"),
                format!("só vieram {bits} de {of} bits"),
            ),
            Self::Sum { told, is } => Said::new(
                format!(
                    "the sum is wrong: 0x{told:02X} was sent and the bytes add up to 0x{is:02X}"
                ),
                format!("a soma não confere: veio 0x{told:02X} e os bytes somam 0x{is:02X}"),
            ),
            Self::Stray(length) => Said::new(
                format!(
                    "a pulse of {} is neither a 0, of 0.4 µs, nor a 1, of 0.8 µs, by the \
                     datasheet",
                    time(*length)
                ),
                format!(
                    "um pulso de {} não é nem um 0, de 0,4 µs, nem um 1, de 0,8 µs, pela folha \
                     de dados",
                    time(*length)
                ),
            ),
            Self::NoAngle(length) => Said::new(
                format!(
                    "a pulse of {} says no angle: a servo goes by 0.5 to 2.5 ms",
                    time(*length)
                ),
                format!(
                    "um pulso de {} não diz ângulo nenhum: um servo entende de 0,5 a 2,5 ms",
                    time(*length)
                ),
            ),
        }
    }
}

/// Nobody took a byte with an address: who should have, by its name.
fn no_answer(address: u8, names: &Names) -> Said {
    match names.get(&address) {
        Some(name) => Said::new(
            format!(
                "no ACK from 0x{address:02X}: {name} is on the bus at that address and \
                 does not answer; does it have power?"
            ),
            format!(
                "sem ACK de 0x{address:02X}: {name} está no barramento nesse endereço e \
                 não responde; ele está alimentado?"
            ),
        ),
        None => Said::new(
            format!("no ACK from 0x{address:02X}: nothing on the bus answers at that address"),
            format!("sem ACK de 0x{address:02X}: nada no barramento responde nesse endereço"),
        ),
    }
}

/// A DHT that was asked by a line held low for so long said nothing.
fn silent(length: u64) -> Said {
    let held = time(length);
    if length < 18_000_000_000 {
        Said::new(
            format!(
                "asked, and no answer: it was held low for {held}, which is enough \
                 for a DHT22 and not for a DHT11, which wants 18 ms"
            ),
            format!(
                "perguntou e não teve resposta: ficou em nível baixo por {held}, o \
                 que basta para um DHT22 e não para um DHT11, que pede 18 ms"
            ),
        )
    } else {
        Said::new(
            "asked, and no answer: the sensor has no power, is on another pin, or \
             was asked in the first second after power came",
            "perguntou e não teve resposta: o sensor está sem alimentação, está em \
             outro pino, ou foi consultado no primeiro segundo depois de ligar",
        )
    }
}

/// A line of the table: what was said in one go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// When it began, in picoseconds since power came.
    pub from: u64,
    /// When it was over.
    pub to: u64,
    /// Which way it went, on a bus with two.
    pub lane: usize,
    /// What was said.
    pub text: String,
    /// All that went wrong in it, each once.
    pub faults: Vec<Fault>,
}

/// How many bytes go on a line at most.
const ACROSS: usize = 16;

/// What was said, a line for each talk: on I²C from a start to a stop, on
/// 1-Wire from a reset on, and elsewhere what came close together, up to the
/// end of a line of text.
pub fn rows(items: &[Item], names: &Names) -> Vec<Row> {
    let mut rows = Vec::new();
    let last = items.iter().map(|item| item.lane).max().unwrap_or(0);
    for lane in 0..=last {
        let mut group: Vec<&Item> = Vec::new();
        for item in items.iter().filter(|item| item.lane == lane) {
            if group.last().is_some_and(|last| parts(&group, last, item)) {
                rows.push(row(&group, names));
                group.clear();
            }
            group.push(item);
        }
        if !group.is_empty() {
            rows.push(row(&group, names));
        }
    }
    rows.sort_by_key(|row| (row.from, row.lane));
    rows
}

/// Whether something goes on a line of its own, after the last of a group.
fn parts(group: &[&Item], last: &Item, next: &Item) -> bool {
    let is_far = || next.from.saturating_sub(last.to) > (last.to - last.from) * 3;
    match next.what {
        What::Start { again } => !again,
        What::Address { .. } | What::Data { .. } | What::Stop => last.what == What::Stop,
        What::Slots { .. } | What::Slot(_) => group.len() > ACROSS,
        What::Climate { .. } => !matches!(last.what, What::Asked(_)),
        What::Reset { .. } | What::Asked(_) | What::Turns { .. } | What::Servo { .. } => true,
        // The line low for 50 µs shows them.
        What::Color(_) => next.from - last.to >= 50_000_000 || group.len() >= ACROSS / 2,
        What::Frame { .. } => {
            let is_over = last.what == What::Frame { value: 10 };
            is_far() || is_over || group.len() >= ACROSS * 3
        }
        // What was cut short goes with the talk it was in.
        What::Bits(_) if !matches!(last.what, What::Byte(_) | What::Bits(_)) => false,
        What::Byte(_) | What::Bits(_) => is_far() || group.len() >= ACROSS,
    }
}

fn row(group: &[&Item], names: &Names) -> Row {
    let (first, last) = (group[0], group[group.len() - 1]);
    let mut faults: Vec<Fault> = Vec::new();
    for fault in group.iter().filter_map(|item| item.fault.as_ref()) {
        if !faults.contains(fault) {
            faults.push(fault.clone());
        }
    }
    Row {
        from: first.from,
        to: last.to,
        lane: first.lane,
        text: words(group, names),
        faults,
    }
}

/// Text as text, in quotes, and anything else byte by byte.
fn words(group: &[&Item], names: &Names) -> String {
    let bytes = group.iter().map(|item| match (&item.what, &item.fault) {
        (What::Frame { value }, None) => u8::try_from(*value).ok(),
        _ => None,
    });
    let text = bytes.collect::<Option<Vec<u8>>>();
    let text = text.and_then(|bytes| String::from_utf8(bytes).ok());
    let is_text = |c: char| !c.is_control() || matches!(c, '\n' | '\r' | '\t');
    if let Some(text) = text.filter(|text| text.chars().all(is_text)) {
        let text = text.escape_debug().to_string();
        return format!("\"{}\"", text.replace("\\'", "'"));
    }
    let mut told = String::new();
    for item in group {
        if !told.is_empty() {
            told.push(' ');
        }
        let bad = if item.fault.is_some() { "!" } else { "" };
        let _ = match &item.what {
            What::Frame { value } => write!(told, "{value:02X}{bad}"),
            What::Address { address, read, ack } => {
                let name = names.get(address).map(|name| format!(" {name}"));
                let (name, way) = (name.unwrap_or_default(), way(*read));
                write!(told, "0x{address:02X}{name} {way}{}", nak(*ack))
            }
            What::Data { value, ack } => write!(told, "{value:02X}{}", nak(*ack)),
            What::Slots { value, place } => match command(*value).filter(|_| *place == 0) {
                Some(name) => write!(told, "{value:02X} {name}"),
                None => write!(told, "{value:02X}"),
            },
            What::Reset { present } => {
                write!(told, "RESET{}", if *present { "" } else { "!" })
            }
            What::Bits(count) => write!(told, "{count}b!"),
            What::Asked(length) => write!(told, "? {}{bad}", time(*length)),
            What::Servo { high, .. } => match What::angle(*high) {
                Some(angle) => write!(told, "{angle:.1}° ({})", time(*high)),
                None => write!(told, "{}!", time(*high)),
            },
            what => write!(told, "{}{bad}", what.label()),
        };
    }
    told
}

fn nak(ack: bool) -> &'static str {
    if ack { "" } else { " NAK" }
}
