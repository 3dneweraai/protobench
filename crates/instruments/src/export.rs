//! A recording as a file other programs open.

use std::{collections::BTreeMap, fmt::Write as _};

#[cfg(test)]
use crate::Line;
use crate::{Capture, Level};

/// The steps a VCD file may count its time in, in picoseconds, and what it
/// calls them.
const STEPS: [(u64, &str); 13] = [
    (1, "1 ps"),
    (10, "10 ps"),
    (100, "100 ps"),
    (1_000, "1 ns"),
    (10_000, "10 ns"),
    (100_000, "100 ns"),
    (1_000_000, "1 us"),
    (10_000_000, "10 us"),
    (100_000_000, "100 us"),
    (1_000_000_000, "1 ms"),
    (10_000_000_000, "10 ms"),
    (100_000_000_000, "100 ms"),
    (1_000_000_000_000, "1 s"),
];

/// `PulseView` makes a sample of each step of the file, whether anything
/// changed in it or not: more than this and it runs out of memory.
const MOST_STEPS: u64 = 1_000_000_000;

/// The changes of all the lines between two instants, by when they were.
fn changes(capture: &Capture, from: u64, to: u64) -> BTreeMap<u64, Vec<(usize, Level)>> {
    let mut all: BTreeMap<u64, Vec<(usize, Level)>> = BTreeMap::new();
    for (n, line) in capture.lines().iter().enumerate() {
        for edge in line.between(from.saturating_add(1), to) {
            all.entry(edge.at).or_default().push((n, edge.to));
        }
    }
    all
}

/// The recording between two instants as a table: a line for each instant at
/// which something changed, with the time in seconds and each line as 1, 0, or
/// nothing while nobody holds it.
///
/// The time has all its twelve decimals: it is exact.
pub fn csv(capture: &Capture, from: u64, to: u64) -> String {
    let to = to.min(capture.range().1);
    let mut text = "time_s".to_owned();
    for name in capture.names() {
        let _ = write!(text, ",{}", field(name));
    }
    text.push('\n');
    let mut levels: Vec<Level> = capture.lines().iter().map(|l| l.level(from)).collect();
    row(&mut text, from, &levels);
    for (at, changed) in changes(capture, from, to) {
        for (n, to) in changed {
            levels[n] = to;
        }
        row(&mut text, at, &levels);
    }
    text
}

fn row(text: &mut String, at: u64, levels: &[Level]) {
    const SECOND: u64 = 1_000_000_000_000;
    let _ = write!(text, "{}.{:012}", at / SECOND, at % SECOND);
    for level in levels {
        text.push_str(match level {
            Level::Low => ",0",
            Level::High => ",1",
            Level::Open => ",",
        });
    }
    text.push('\n');
}

/// A name as a field of a table.
fn field(name: &str) -> String {
    if name.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_owned()
    }
}

/// The recording between two instants as a VCD file, which `GTKWave` and
/// `PulseView` open.
///
/// Its time is counted in the longest step every change falls on, so that it
/// is exact. Only what is too long for a program that takes a sample at every
/// step is rounded, and no pulse is lost in that: a comment in the file says
/// by how much.
pub fn vcd(capture: &Capture, from: u64, to: u64) -> String {
    let to = to.min(capture.range().1);
    let changes = changes(capture, from, to);
    let falls = |step: u64| changes.keys().all(|at| at.is_multiple_of(step));
    let exact = STEPS.iter().rposition(|(step, _)| falls(*step));
    let exact = exact.filter(|_| !changes.is_empty()).unwrap_or(0);
    let is_short = |(step, _): &(u64, &str)| to.saturating_sub(from) / step <= MOST_STEPS;
    let short = STEPS.iter().position(is_short).unwrap_or(STEPS.len() - 1);
    let (step, called) = STEPS[exact.max(short)];
    let base = from / step;

    let mut text = "$version Protobench $end\n".to_owned();
    let _ = writeln!(
        text,
        "$comment #0 is {} s after power came $end",
        exactly(base * step)
    );
    if short > exact {
        let _ = writeln!(text, "$comment every change is rounded to {called} $end");
    }
    let _ = writeln!(text, "$timescale {called} $end");
    text.push_str("$scope module bench $end\n");
    for (n, name) in capture.names().iter().enumerate() {
        let _ = writeln!(text, "$var wire 1 {} {} $end", id(n), word(name));
    }
    text.push_str("$upscope $end\n$enddefinitions $end\n#0\n$dumpvars\n");
    for (n, line) in capture.lines().iter().enumerate() {
        value(&mut text, n, line.level(from));
    }
    text.push_str("$end\n");

    // Two changes of a line that round to the same step are put one after the
    // other: they were a pulse, and still are.
    let mut last = vec![0; capture.lines().len()];
    let mut rounded: BTreeMap<u64, Vec<(usize, Level)>> = BTreeMap::new();
    for (at, changed) in changes {
        for (n, to) in changed {
            let at = (at + step / 2) / step - base;
            let at = if exact < short {
                at.max(last[n] + 1)
            } else {
                at
            };
            last[n] = at;
            rounded.entry(at).or_default().push((n, to));
        }
    }
    for (at, changed) in &rounded {
        let _ = writeln!(text, "#{at}");
        for (n, to) in changed {
            value(&mut text, *n, *to);
        }
    }
    // Up to where it is known, though nothing changes there.
    let end = to.div_ceil(step).saturating_sub(base);
    if rounded.keys().next_back().is_none_or(|last| *last < end) && end > 0 {
        let _ = writeln!(text, "#{end}");
    }
    text
}

fn value(text: &mut String, line: usize, level: Level) {
    let level = match level {
        Level::Low => '0',
        Level::High => '1',
        Level::Open => 'z',
    };
    let _ = writeln!(text, "{level}{}", id(line));
}

/// What a line is called inside the file: `!`, `"` and on, and with two
/// letters after the 94th.
fn id(line: usize) -> String {
    const COUNT: usize = 94;
    let letter = |n: usize| char::from(b'!' + u8::try_from(n).unwrap_or(0));
    let mut name = letter(line % COUNT).to_string();
    if line >= COUNT {
        name.push(letter((line / COUNT - 1) % COUNT));
    }
    name
}

/// A name in one word, which is what the format takes.
fn word(name: &str) -> String {
    let plain = |c: char| if c.is_whitespace() { '_' } else { c };
    let word: String = name.chars().map(plain).collect();
    // On its own this would end what it is written in.
    if word.is_empty() || word.starts_with('$') {
        format!("_{word}")
    } else {
        word
    }
}

fn exactly(ps: u64) -> String {
    let mut text = String::new();
    row(&mut text, ps, &[]);
    text.trim_end().to_owned()
}

/// Reads the lines of a VCD file, for the tests: only what this writes.
#[cfg(test)]
fn read(text: &str) -> Vec<(String, Line)> {
    let mut words = text.split_whitespace();
    let mut step = 0;
    let mut all: Vec<(String, String, Line)> = Vec::new();
    let mut at = None;
    while let Some(word) = words.next() {
        let mut told = || -> Vec<&str> { words.by_ref().take_while(|w| *w != "$end").collect() };
        match word {
            "$timescale" => {
                let told = told().join(" ");
                step = STEPS.iter().find(|(_, name)| *name == told).unwrap().0;
            }
            "$var" => {
                let told = told();
                assert_eq!(told[..2], ["wire", "1"]);
                all.push((told[2].to_owned(), told[3].to_owned(), Line::default()));
            }
            "$dumpvars" | "$end" => {}
            _ if word.starts_with('$') => drop(told()),
            _ if word.starts_with('#') => {
                let next: u64 = word[1..].parse().unwrap();
                assert!(at.is_none_or(|at| at < next), "time goes on: {word}");
                at = Some(next);
            }
            _ => {
                let to = match &word[..1] {
                    "0" => Level::Low,
                    "1" => Level::High,
                    "z" => Level::Open,
                    other => panic!("a value of {other}"),
                };
                let line = all.iter_mut().find(|(id, ..)| *id == word[1..]);
                let (_, _, line) = line.unwrap();
                match at.unwrap() {
                    0 => line.first = to,
                    at => line.edges.push(crate::Edge { at: at * step, to }),
                }
            }
        }
    }
    let until = at.unwrap_or(0) * step;
    let ended = all.into_iter().map(|(_, name, mut line)| {
        line.until = until;
        (name, line)
    });
    ended.collect()
}

#[cfg(test)]
mod tests {
    use protobench_contracts::{Time, Volt};
    use protobench_core::Moment;

    use super::*;

    /// Lines made of levels, one letter for each step: `1`, `0`, or `z`.
    fn drawn(lines: &[(&str, &str)], step: u64) -> Capture {
        let names = lines.iter().map(|(name, _)| (*name).to_owned()).collect();
        let mut capture = Capture::new(names, Time::ZERO);
        let volts = |level: char| match level {
            '1' => Some(Volt(5.0)),
            '0' => Some(Volt(0.0)),
            _ => None,
        };
        let moments = |levels: &str| -> Vec<Moment> {
            let after: Vec<_> = levels.chars().map(volts).collect();
            let moment = |(n, after): (usize, &Option<Volt>)| Moment {
                at: Time::from_ps(n as u64 * step),
                before: levels.chars().nth(n.saturating_sub(1)).and_then(volts),
                after: *after,
            };
            after.iter().enumerate().map(moment).collect()
        };
        let seen: Vec<_> = lines.iter().map(|(_, levels)| moments(levels)).collect();
        let longest = lines.iter().map(|(_, levels)| levels.len()).max();
        let until = longest.unwrap_or(0) as u64 * step;
        capture.take(&seen, Time::from_ps(until));
        capture
    }

    /// A byte on SPI, 0x93, as the hardware of the chip sends it: a step is a
    /// cycle of 62.5 ns.
    fn spi() -> Capture {
        let clock = "zz0000001100110011001100110011001100110000";
        let data_ = "zz0000111100000000111100000000111111111111";
        let latch = "zz1100000000000000000000000000000000000111";
        drawn(&[("D13", clock), ("D11", data_), ("D10", latch)], 62_500)
    }

    #[test]
    fn a_table_has_a_line_for_each_instant_something_changed() {
        let capture = drawn(&[("D9", "z0110"), ("a, b", "00011")], 62_500);
        let expected = "time_s,D9,\"a, b\"\n\
                        0.000000000000,,0\n\
                        0.000000062500,0,0\n\
                        0.000000125000,1,0\n\
                        0.000000187500,1,1\n\
                        0.000000250000,0,1\n";
        assert_eq!(csv(&capture, 0, 1_000_000), expected);
        // Only a part of it, from what it was at by then.
        let part = csv(&capture, 130_000, 200_000);
        assert_eq!(
            part.lines().skip(1).collect::<Vec<_>>(),
            ["0.000000130000,1,0", "0.000000187500,1,1"]
        );
    }

    #[test]
    fn a_vcd_file_is_the_one_other_programs_opened() {
        let capture = spi();
        let text = vcd(&capture, 0, u64::MAX);
        assert_eq!(text, include_str!("../tests/spi.vcd"));
    }

    #[test]
    fn a_vcd_file_says_all_that_was_recorded() {
        let capture = spi();
        let back = read(&vcd(&capture, 0, u64::MAX));
        assert_eq!(back.len(), 3);
        let known = capture
            .names()
            .iter()
            .cloned()
            .zip(capture.lines().to_vec());
        assert_eq!(back, known.collect::<Vec<_>>());
        // From the middle on, its time begins there.
        let part = read(&vcd(&capture, 500_000, 1_000_000));
        let edges: Vec<u64> = part[0].1.edges.iter().map(|edge| edge.at).collect();
        assert_eq!(edges, [125_000, 250_000, 375_000, 500_000]);
    }

    #[test]
    fn a_long_recording_is_rounded_and_keeps_its_glitches() {
        // An hour with a pulse of one cycle in it, and one of a picosecond.
        let hour = 3_600_000_000_000_000;
        let mut capture = Capture::new(vec!["D2".to_owned()], Time::ZERO);
        let moment = |at, after: f64| Moment {
            at: Time::from_ps(at),
            before: Some(Volt(5.0 - after)),
            after: Some(Volt(after)),
        };
        let seen = vec![
            moment(0, 0.0),
            moment(1_000_062_500, 5.0),
            moment(1_000_125_000, 0.0),
            moment(hour / 2 + 7, 5.0),
            moment(hour / 2 + 8, 0.0),
        ];
        capture.take(&[seen], Time::from_ps(hour));
        let text = vcd(&capture, 0, u64::MAX);
        assert!(text.contains("rounded to 10 us"), "{text}");
        let back = read(&text);
        let edges = &back[0].1.edges;
        assert_eq!(edges.len(), 4);
        assert!(edges.windows(2).all(|pair| pair[0].at < pair[1].at));
        assert_eq!(edges[0].at, 1_000_000_000);
        assert_eq!(back[0].1.until, hour);
    }

    #[test]
    fn what_a_line_is_called_does_not_break_the_file() {
        let odd = [("R1 leg 2", "01"), ("$end", "10"), ("", "11")];
        let back = read(&vcd(&drawn(&odd, 1_000), 0, u64::MAX));
        let names: Vec<&str> = back.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["R1_leg_2", "_$end", "_"]);
        // Each of many is called something else.
        let ids: std::collections::HashSet<String> = (0..500).map(id).collect();
        assert_eq!(ids.len(), 500);
        // Of nothing there is a file with nothing in it.
        let empty = Capture::new(Vec::new(), Time::ZERO);
        assert!(read(&vcd(&empty, 0, u64::MAX)).is_empty());
        assert_eq!(csv(&empty, 0, u64::MAX), "time_s\n0.000000000000\n");
    }
}
