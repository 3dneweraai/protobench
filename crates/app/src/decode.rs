//! What the lines of a bus say: the bytes of a serial port, of I²C and of
//! SPI, read off their edges as a device on the bus reads them.

use std::fmt::Write as _;

use crate::{monitor::USUAL, signal::Wire};

/// Something said on a bus, and from when to when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) from: u64,
    pub(crate) to: u64,
    /// Which of the ways of the bus it went, for one that has two.
    pub(crate) lane: usize,
    pub(crate) what: What,
}

/// What was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    /// A byte, or up to nine bits, of a serial port. A wrong one has no stop
    /// bit where it should, or the wrong parity.
    Frame { value: u16, wrong: bool },
    /// A master takes the bus, or keeps it for another talk.
    Start { again: bool },
    /// Who it talks to, whether to read from it, and whether that answered.
    Address { address: u8, read: bool, ack: bool },
    /// A byte on I²C, and whether who took it said so.
    Data { value: u8, ack: bool },
    /// The bus is let go of.
    Stop,
    /// A byte on SPI.
    Byte(u8),
    /// So many bits that did not get to be a byte.
    Cut(u8),
}

impl What {
    /// In as few letters as fit in a box.
    pub(crate) fn label(self) -> String {
        match self {
            Self::Frame { wrong: true, .. } => "!".to_owned(),
            Self::Frame { value, .. } => match char::from_u32(value.into()) {
                Some(c) if c.is_ascii_graphic() => c.to_string(),
                Some(' ') => "·".to_owned(),
                Some('\n') => "\\n".to_owned(),
                Some('\r') => "\\r".to_owned(),
                _ => format!("{value:02X}"),
            },
            Self::Start { again: false } => "S".to_owned(),
            Self::Start { again: true } => "Sr".to_owned(),
            Self::Address { address, read, ack } => {
                format!("{address:02X} {}{}", way(read), nak(ack))
            }
            Self::Data { value, ack } => format!("{value:02X}{}", nak(ack)),
            Self::Stop => "P".to_owned(),
            Self::Byte(value) => format!("{value:02X}"),
            Self::Cut(bits) => format!("{bits}b!"),
        }
    }

    /// Whether something went wrong in it.
    pub(crate) fn is_wrong(self) -> bool {
        matches!(
            self,
            Self::Frame { wrong: true, .. } | Self::Address { ack: false, .. } | Self::Cut(_)
        )
    }
}

fn way(read: bool) -> char {
    if read { 'R' } else { 'W' }
}

fn nak(ack: bool) -> &'static str {
    if ack { "" } else { " NAK" }
}

/// How a serial port sends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    /// How long a bit is, in picoseconds.
    pub(crate) bit: f64,
    pub(crate) bits: u8,
    pub(crate) odd: Option<bool>,
}

impl Frame {
    /// As most send: eight bits, no parity.
    pub(crate) fn usual(baud: f64) -> Self {
        Self {
            bit: 1e12 / baud,
            bits: 8,
            odd: None,
        }
    }
}

/// How fast a serial line goes, in bits a second, by its shortest pulse: that
/// is one bit in nearly any text. `None` when there is too little to tell.
pub(crate) fn baud(line: &Wire) -> Option<f64> {
    let pulses = line.edges.windows(2).map(|pair| pair[1].at - pair[0].at);
    let shortest = pulses.clone().min().filter(|p| *p > 0)?;
    if line.edges.len() < 4 {
        return None;
    }
    // Over all that is no longer than a byte, a clock that is a little off
    // evens out.
    let (mut sum, mut bits) = (0_u64, 0_u64);
    for pulse in pulses.filter(|p| *p < shortest * 10) {
        sum += pulse;
        bits += (pulse + shortest / 2) / shortest;
    }
    #[allow(clippy::cast_precision_loss)]
    let found = bits as f64 * 1e12 / sum as f64;
    let near = |usual: &&f64| (found / **usual - 1.0).abs() < 0.03;
    Some(USUAL.iter().find(near).copied().unwrap_or(found))
}

/// What a serial line says. Only what ended is told.
pub(crate) fn uart(line: &Wire, frame: Frame, lane: usize) -> Vec<Item> {
    let mut all = Vec::new();
    if !frame.bit.is_finite() || frame.bit < 1.0 {
        return all;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let after = |start: u64, bits: f64| start + (bits * frame.bit) as u64;
    let length = 1.0 + f64::from(frame.bits) + f64::from(u8::from(frame.odd.is_some()));
    let mut from = line.from;
    while let Some(start) = line.next(false, from) {
        // Each bit is looked at in its middle, as a receiver does.
        let stop = after(start, length + 0.5);
        if stop > line.until {
            break;
        }
        if line.is_high(after(start, 0.5)) {
            // Too short to be a start.
            from = start + 1;
            continue;
        }
        let bit = |n: u8| line.is_high(after(start, 1.5 + f64::from(n)));
        let value = (0..frame.bits).fold(0, |all, n| all | u16::from(bit(n)) << n);
        let ones = value.count_ones() + u32::from(frame.odd.is_some() && bit(frame.bits));
        let is_odd = ones % 2 == 1;
        let ended = line.is_high(stop);
        all.push(Item {
            from: start,
            to: after(start, length + 1.0),
            lane,
            what: What::Frame {
                value,
                wrong: !ended || frame.odd.is_some_and(|odd| odd != is_odd),
            },
        });
        // With no stop bit it is lost, and waits for the line to rest.
        from = if ended {
            stop
        } else {
            match line.next(true, stop) {
                Some(rest) => rest,
                None => break,
            }
        };
    }
    all
}

/// What is said on the two wires of I²C.
pub(crate) fn i2c(sda: &Wire, scl: &Wire) -> Vec<Item> {
    // At the same instant the clock comes down first, then the data moves,
    // then the clock goes up: that is how a device tells a bit from a start.
    let clock = scl.edges.iter().map(|e| (e.at, u8::from(e.up) * 2, e.up));
    let data = sda.edges.iter().map(|e| (e.at, 1, e.up));
    let mut edges: Vec<(u64, u8, bool)> = clock.chain(data).collect();
    edges.sort_unstable();
    let (mut high, mut level) = (scl.first, sda.first);
    let mut all: Vec<Item> = Vec::new();
    // The bits since the last whole byte, and when the first of them began;
    // `None` while nobody has the bus.
    let mut bits: Option<(u16, u8)> = None;
    let (mut began, mut is_address) = (0, false);
    for (at, line, up) in edges {
        if line != 1 {
            high = up;
            let Some((value, count)) = bits.as_mut().filter(|_| up) else {
                continue;
            };
            if *count == 0 {
                began = at;
            }
            *value = *value << 1 | u16::from(level);
            *count += 1;
            if *count < 9 {
                continue;
            }
            let ack = *value & 1 == 0;
            let [_, byte] = (*value >> 1).to_be_bytes();
            let what = if is_address {
                What::Address {
                    address: byte >> 1,
                    read: byte & 1 == 1,
                    ack,
                }
            } else {
                What::Data { value: byte, ack }
            };
            is_address = false;
            bits = Some((0, 0));
            // Up to where the clock of the answer comes down again.
            let to = scl.next(false, at).unwrap_or(at);
            all.push(Item {
                from: began,
                to,
                lane: 0,
                what,
            });
            continue;
        }
        level = up;
        if !high {
            continue;
        }
        // The data moved with the clock up: a start, or a stop.
        if let Some((_, count @ 2..)) = bits {
            // One bit is what the clock going up for this looked like.
            all.push(Item {
                from: began,
                to: at,
                lane: 0,
                what: What::Cut(count - 1),
            });
        }
        let what = if up {
            What::Stop
        } else {
            What::Start {
                again: bits.is_some(),
            }
        };
        if up && bits.is_none() {
            // The end of a talk that began before this was looked at.
            continue;
        }
        bits = (!up).then_some((0, 0));
        is_address = !up;
        all.push(Item {
            from: at,
            to: at,
            lane: 0,
            what,
        });
    }
    all
}

/// The lines of an SPI bus: of the two that carry data either may be left
/// out, and so may the one that says who is talked to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spi<'a> {
    pub(crate) clock: &'a Wire,
    pub(crate) data: [Option<&'a Wire>; 2],
    pub(crate) select: Option<&'a Wire>,
    /// 0 to 3, as datasheets number them: the higher bit is where the clock
    /// rests, the lower whether the second edge is the one to read at.
    pub(crate) mode: u8,
    /// Whether the lowest bit goes first.
    pub(crate) lowest_first: bool,
}

/// What is said on SPI, the two ways apart. With no line to select, a byte
/// begins after the clock rested for longer than a few bits.
pub(crate) fn spi(bus: Spi) -> Vec<Item> {
    let rests_high = bus.mode & 2 != 0;
    let second = bus.mode & 1 != 0;
    let reads_up = rests_high == second;
    let ticks = || bus.clock.edges.iter().filter(|edge| edge.up == reads_up);
    let turns = ticks().zip(ticks().skip(1)).map(|(a, b)| b.at - a.at);
    let rest = turns.min().unwrap_or(0).saturating_mul(4);
    let mut all = Vec::new();
    let mut values = [0_u8; 2];
    let (mut count, mut began, mut last) = (0_u8, 0, 0);
    let cut = |all: &mut Vec<Item>, count: u8, from, to| {
        if count > 0 {
            all.push(Item {
                from,
                to,
                lane: 0,
                what: What::Cut(count),
            });
        }
    };
    for tick in ticks() {
        if bus.select.is_some_and(|select| select.was_high(tick.at)) {
            cut(&mut all, std::mem::take(&mut count), began, last);
            last = tick.at;
            continue;
        }
        let chosen = bus.select.map(|s| !s.between(last, tick.at).is_empty());
        let rested = chosen.unwrap_or(tick.at - last > rest);
        if count > 0 && rested {
            cut(&mut all, std::mem::take(&mut count), began, last);
        }
        if count == 0 {
            began = tick.at;
            values = [0; 2];
        }
        for (value, line) in values.iter_mut().zip(bus.data) {
            // What it was up to then: what moves at that instant is late.
            let bit = u8::from(line.is_some_and(|line| line.was_high(tick.at)));
            *value |= if bus.lowest_first {
                bit << count
            } else {
                bit << (7 - count)
            };
        }
        last = tick.at;
        count += 1;
        if count < 8 {
            continue;
        }
        count = 0;
        let to = bus.clock.next(!reads_up, tick.at).unwrap_or(tick.at);
        for (lane, value) in values.into_iter().enumerate() {
            if bus.data[lane].is_some() {
                all.push(Item {
                    from: began,
                    to,
                    lane,
                    what: What::Byte(value),
                });
            }
        }
    }
    all
}

/// A line of the table: what was said in one go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) from: u64,
    pub(crate) to: u64,
    pub(crate) lane: usize,
    pub(crate) text: String,
}

/// How many bytes go on a line at most.
const ACROSS: usize = 16;

/// What was said, a line for each talk: on I²C from a start to a stop, and
/// elsewhere bytes that came close together, up to the end of a line of text.
pub(crate) fn rows(items: &[Item]) -> Vec<Row> {
    let mut rows = Vec::new();
    let last = items.iter().map(|item| item.lane).max().unwrap_or(0);
    for lane in 0..=last {
        let mut group: Vec<Item> = Vec::new();
        for item in items.iter().filter(|item| item.lane == lane) {
            if group.last().is_some_and(|last| parts(&group, last, item)) {
                rows.push(row(&group));
                group.clear();
            }
            group.push(*item);
        }
        if !group.is_empty() {
            rows.push(row(&group));
        }
    }
    rows.sort_by_key(|row| (row.from, row.lane));
    rows
}

/// Whether something goes on a line of its own, after the last of a group.
fn parts(group: &[Item], last: &Item, next: &Item) -> bool {
    match next.what {
        What::Start { .. } => true,
        What::Address { .. } | What::Data { .. } | What::Stop => last.what == What::Stop,
        _ => {
            let is_far = next.from.saturating_sub(last.to) > (last.to - last.from) * 3;
            let is_over = matches!(last.what, What::Frame { value: 10, .. });
            let across = if matches!(next.what, What::Frame { .. }) {
                ACROSS * 3
            } else {
                ACROSS
            };
            is_far || is_over || group.len() >= across
        }
    }
}

fn row(group: &[Item]) -> Row {
    let (first, last) = (group[0], group[group.len() - 1]);
    Row {
        from: first.from,
        to: last.to,
        lane: first.lane,
        text: words(group),
    }
}

/// Text as text, in quotes, and anything else byte by byte.
fn words(group: &[Item]) -> String {
    let bytes = group.iter().map(|item| match item.what {
        What::Frame {
            value,
            wrong: false,
        } => u8::try_from(value).ok(),
        _ => None,
    });
    let text = bytes.collect::<Option<Vec<u8>>>();
    let text = text.and_then(|bytes| String::from_utf8(bytes).ok());
    let is_text = |c: char| !c.is_control() || matches!(c, '\n' | '\r' | '\t');
    if let Some(text) = text.filter(|text| text.chars().all(is_text)) {
        return format!(
            "\"{}\"",
            text.escape_debug().to_string().replace("\\'", "'")
        );
    }
    let mut told = String::new();
    for item in group {
        let space = if told.is_empty() { "" } else { " " };
        let _ = match item.what {
            What::Frame { value, wrong } => {
                let wrong = if wrong { "!" } else { "" };
                write!(told, "{space}{value:02X}{wrong}")
            }
            What::Address { address, read, ack } => {
                write!(told, "{space}0x{address:02X} {}{}", way(read), nak(ack))
            }
            what => write!(told, "{space}{}", what.label()),
        };
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Edge;

    /// A line that is at each level for so long, from low or high.
    fn line(first: bool, lengths: &[u64]) -> Wire {
        let (mut at, mut up, mut edges) = (0, first, Vec::new());
        for length in lengths {
            at += length;
            up = !up;
            edges.push(Edge { at, up });
        }
        Wire {
            from: 0,
            until: at + 100_000,
            first,
            edges,
        }
    }

    /// A line made of levels, one for each step of so long.
    fn drawn(levels: &str, step: u64) -> Wire {
        let levels: Vec<bool> = levels.chars().map(|c| c == '1').collect();
        let edges = (1..).zip(levels.windows(2));
        let edges = edges.filter(|(_, pair)| pair[0] != pair[1]);
        Wire {
            from: 0,
            until: levels.len() as u64 * step,
            first: levels[0],
            edges: edges
                .map(|(n, pair)| Edge {
                    at: n * step,
                    up: pair[1],
                })
                .collect(),
        }
    }

    fn told(items: &[Item]) -> Vec<String> {
        rows(items).into_iter().map(|row| row.text).collect()
    }

    /// The levels of bytes on a serial line, with `more` after each eight.
    fn sent(bytes: &[u8], more: impl Fn(u8) -> &'static str) -> String {
        let mut levels = "1".repeat(12);
        for byte in bytes {
            let bits: String = (0..8)
                .map(|n| if byte >> n & 1 == 1 { '1' } else { '0' })
                .collect();
            levels.extend(["0", &bits, more(*byte)]);
        }
        levels + &"1".repeat(12)
    }

    #[test]
    fn a_serial_line_is_read_at_the_rate_it_goes() {
        // 9600 baud as an Uno makes it: 16 MHz by 16 by 104.
        let bit = 104_000_000;
        let line = drawn(&sent(b"Hi, 21!\nok\n", |_| "1"), bit);
        let found = baud(&line).unwrap();
        assert!((found - 9_600.0).abs() < 1e-9, "{found}");
        let items = uart(&line, Frame::usual(found), 0);
        assert_eq!(told(&items), ["\"Hi, 21!\\n\"", "\"ok\\n\""]);
        assert_eq!(items[0].from, 12 * bit);
        // At the wrong rate it is garbage, and says so.
        let items = uart(&line, Frame::usual(19_200.0), 0);
        assert!(items.iter().any(|item| item.what.is_wrong()));
        // Too little to tell the rate by.
        assert_eq!(baud(&drawn("1101", bit)), None);
        assert_eq!(baud(&Wire::default()), None);
    }

    #[test]
    fn parity_is_checked_when_there_is_one() {
        let even = |byte: u8| ["01", "11"][byte.count_ones() as usize % 2];
        let line = drawn(&sent(&[0x41, 0x07], even), 1_000_000);
        let frame = |odd| Frame {
            odd: Some(odd),
            ..Frame::usual(1e6)
        };
        let wrong = |odd| {
            let items = uart(&line, frame(odd), 0);
            items.iter().map(|i| i.what.is_wrong()).collect::<Vec<_>>()
        };
        assert_eq!(wrong(false), [false, false]);
        assert_eq!(wrong(true), [true, true]);
    }

    #[test]
    fn i2c_tells_who_is_talked_to_and_who_answers() {
        // Address 0x27 to write, answered; 0xA5, not answered; then again to
        // read a byte, 0x3C, and a stop.
        let byte = |byte: u8, ack: bool| -> (String, String) {
            let (mut sda, mut scl) = (String::new(), String::new());
            for n in (0..9).rev() {
                let bit = if n == 0 {
                    !ack
                } else {
                    byte >> (n - 1) & 1 == 1
                };
                sda += if bit { "1111" } else { "0000" };
                scl += "0110";
            }
            (sda, scl)
        };
        let (mut sda, mut scl) = ("1110".to_owned(), "1111".to_owned());
        for (value, ack) in [(0x4E, true), (0xA5, false)] {
            let (d, c) = byte(value, ack);
            (sda, scl) = (sda + &d, scl + &c);
        }
        (sda, scl) = (sda + "1100", scl + "0111");
        for (value, ack) in [(0x4F, true), (0x3C, false)] {
            let (d, c) = byte(value, ack);
            (sda, scl) = (sda + &d, scl + &c);
        }
        (sda, scl) = (sda + "00111", scl + "01111");
        let items = i2c(&drawn(&sda, 1_000), &drawn(&scl, 1_000));
        assert_eq!(told(&items), ["S 0x27 W A5 NAK", "Sr 0x27 R 3C NAK P"]);
        assert_eq!(items[1].what.label(), "27 W");
        assert!(items.iter().all(|item| item.from <= item.to));
        // Looked at from the middle on, it waits for the next start.
        let half = i2c(&drawn(&sda[30..], 1_000), &drawn(&scl[30..], 1_000));
        assert_eq!(told(&half).last().unwrap(), "S 0x27 R 3C NAK P");
    }

    #[test]
    fn spi_is_read_in_any_of_its_modes() {
        for mode in 0..4_u8 {
            let (rest, second) = (mode >> 1, mode & 1);
            let level = |up: u8| if up == 1 { '1' } else { '0' };
            let (mut clock, mut data) = (level(rest).to_string(), "0".to_owned());
            for byte in [0xA5_u8, 0x0F] {
                for n in (0..8).rev() {
                    let bit = level(byte >> n & 1);
                    // Out at one edge, and read at the other.
                    let (one, two) = if second == 1 {
                        (1 - rest, rest)
                    } else {
                        (rest, 1 - rest)
                    };
                    clock.extend([level(one), level(two)]);
                    data.extend([bit, bit]);
                }
            }
            clock.extend([level(rest); 3]);
            data.push_str("000");
            let (clock, data) = (drawn(&clock, 1_000), drawn(&data, 1_000));
            let bus = Spi {
                clock: &clock,
                data: [Some(&data), None],
                select: None,
                mode,
                lowest_first: false,
            };
            assert_eq!(told(&spi(bus)), ["A5 0F"], "mode {mode}");
            let bus = Spi {
                lowest_first: true,
                ..bus
            };
            assert_eq!(told(&spi(bus)), ["A5 F0"], "mode {mode}");
        }
    }

    #[test]
    fn a_byte_cut_short_is_told_as_that() {
        // Three ticks, a long rest, and a whole byte of ones.
        let mut lengths = vec![100, 10, 10, 10, 10, 10, 500];
        lengths.extend([10; 15]);
        let clock = line(false, &lengths);
        let data = line(true, &[]);
        let bus = Spi {
            clock: &clock,
            data: [Some(&data), None],
            select: None,
            mode: 0,
            lowest_first: false,
        };
        let items = spi(bus);
        assert_eq!(told(&items), ["3b!", "FF"]);
        // Nobody selected: nothing is said to anybody.
        let select = line(true, &[]);
        let bus = Spi {
            select: Some(&select),
            ..bus
        };
        assert_eq!(told(&spi(bus)), [] as [&str; 0]);
    }
}
