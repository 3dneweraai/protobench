//! What `run` tells of the points it is asked to watch: how often they moved,
//! for how long, and what a bus on them said. A few words for each stretch,
//! however much went by.

use std::fmt::Write as _;

use protobench_project::Terminal;
use serde_json::{Map, Value};

use super::circuit::terminal;
use crate::{
    decode::{self, Frame, Item, Row, Spi},
    monitor::USUAL,
    signal::{Count, Lengths, Tally, Wire, hertz, seconds},
    sim::Sim,
    text::quantity,
};

/// How many points are watched at most, all buses together.
const MOST: usize = 8;
/// Edges of a serial line from which its rate is found once and for all.
const SURE: usize = 40;
/// How much of what a bus said is told for each stretch, in characters.
const TOLD: usize = 700;

const SHAPE: &str = "`watch` is a list of points, such as \"D9\", \"R1.1\" or \"c10\", and of \
                     buses: {\"uart\": \"D1\", \"baud\": 9600}, {\"i2c\": [\"A4\", \"A5\"]} (SDA, \
                     then SCL) or {\"spi\": [\"D13\", \"D11\"], \"select\": \"D10\", \"mode\": 0} \
                     (the clock, then one or two lines of data)";

/// One thing that is watched, by the names it was asked by and the channels
/// they are on.
struct Watched {
    names: Vec<String>,
    lines: Vec<usize>,
    bus: Option<Bus>,
    /// Up to when what it said was told.
    told: Option<u64>,
    /// When the last talk on it began, which may not be over.
    began: Option<u64>,
}

enum Bus {
    /// Bits a second; `None` to find out.
    Uart(Option<f64>),
    I2c,
    Spi {
        /// Whether the last line is the one that selects.
        selects: bool,
        mode: u8,
        lowest_first: bool,
    },
}

/// All that is watched in a run.
#[derive(Default)]
pub(super) struct Watch(Vec<Watched>);

/// The names of a bus: one, or a list of them.
fn names(value: &Value) -> Option<Vec<String>> {
    let name = |value: &Value| value.as_str().map(str::to_owned);
    match value {
        Value::Array(all) => all.iter().map(name).collect(),
        one => Some(vec![name(one)?]),
    }
}

/// Refuses a setting a bus does not have.
fn only(told: &Map<String, Value>, takes: &[&str]) -> Result<(), String> {
    match told.keys().find(|key| !takes.contains(&key.as_str())) {
        Some(key) => Err(format!("no `{key}` there: {SHAPE}")),
        None => Ok(()),
    }
}

/// The lines and the bus one of the things to watch asks for.
fn read(told: &Value) -> Result<(Vec<String>, Option<Bus>), String> {
    let shape = || SHAPE.to_owned();
    let told = match told {
        Value::String(name) => return Ok((vec![name.clone()], None)),
        Value::Object(told) => told,
        _ => return Err(shape()),
    };
    if let Some(line) = told.get("uart") {
        only(told, &["uart", "baud"])?;
        let names = names(line).filter(|names| names.len() == 1);
        let baud = match told.get("baud") {
            None | Some(Value::Null) => None,
            Some(baud) => {
                let baud = baud.as_f64().filter(|baud| (50.0..=2e6).contains(baud));
                Some(baud.ok_or("`baud` is from 50 to 2000000")?)
            }
        };
        return Ok((names.ok_or_else(shape)?, Some(Bus::Uart(baud))));
    }
    if let Some(lines) = told.get("i2c") {
        only(told, &["i2c"])?;
        let names = names(lines).filter(|names| names.len() == 2);
        return Ok((names.ok_or_else(shape)?, Some(Bus::I2c)));
    }
    let lines = told.get("spi").ok_or_else(shape)?;
    only(told, &["spi", "select", "mode", "first"])?;
    let names = names(lines).filter(|names| (2..=3).contains(&names.len()));
    let mut names = names.ok_or_else(shape)?;
    let select = match told.get("select") {
        None | Some(Value::Null) => None,
        Some(select) => Some(select.as_str().ok_or_else(shape)?),
    };
    names.extend(select.map(str::to_owned));
    let mode = match told.get("mode") {
        None | Some(Value::Null) => Some(0),
        Some(mode) => mode.as_u64().and_then(|mode| u8::try_from(mode).ok()),
    };
    let lowest_first = match told.get("first").map(Value::as_str) {
        None | Some(Some("msb")) => false,
        Some(Some("lsb")) => true,
        _ => return Err("`first` is \"msb\" or \"lsb\"".to_owned()),
    };
    let bus = Bus::Spi {
        selects: select.is_some(),
        mode: mode.filter(|mode| *mode < 4).ok_or("`mode` is 0 to 3")?,
        lowest_first,
    };
    Ok((names, Some(bus)))
}

impl Watch {
    /// Puts a probe on each point that is asked for, all of them checked
    /// first.
    pub(super) fn new(sim: &mut Sim, asked: &Value) -> Result<Self, String> {
        let asked = match asked {
            Value::Null => return Ok(Self::default()),
            Value::Array(asked) => asked.as_slice(),
            one @ (Value::String(_) | Value::Object(_)) => std::slice::from_ref(one),
            _ => return Err(SHAPE.to_owned()),
        };
        let mut points: Vec<Terminal> = Vec::new();
        let mut decoded: Vec<usize> = Vec::new();
        let mut all = Vec::new();
        for (n, told) in asked.iter().enumerate() {
            let wrong = |e| format!("watch {} of {}, {told}: {e}", n + 1, asked.len());
            let (names, bus) = read(told).map_err(wrong)?;
            let mut lines = Vec::new();
            for name in &names {
                let at = terminal(&sim.opened.project, name).map_err(wrong)?;
                let line = points.iter().position(|point| *point == at);
                lines.push(line.unwrap_or(points.len()));
                if line.is_none() {
                    points.push(at);
                }
            }
            if bus.is_some() {
                decoded.extend(&lines);
            }
            all.push(Watched {
                names,
                lines,
                bus,
                told: None,
                began: None,
            });
        }
        if points.len() > MOST {
            return Err(format!(
                "`watch` has {} points, and {MOST} is the most a call takes",
                points.len()
            ));
        }
        sim.watch(&points);
        for (n, channel) in sim.channels.iter_mut().enumerate() {
            if !channel.is_wired() {
                return Err(format!(
                    "watch: nothing is plugged in at {}, so there is nothing to see there",
                    channel.at
                ));
            }
            channel.counts(decoded.contains(&n));
        }
        Ok(Self(all))
    }

    /// Starts to count again.
    pub(super) fn begin(sim: &mut Sim) {
        for count in sim.channels.iter_mut().filter_map(|c| c.count.as_mut()) {
            count.begin();
        }
    }

    /// What each did since `begin`, a line each.
    pub(super) fn tell(&mut self, sim: &mut Sim, from: u64) -> String {
        let mut told = String::new();
        for watched in &mut self.0 {
            let _ = match &watched.bus {
                None => writeln!(
                    told,
                    "  watched {}: {}",
                    watched.names[0],
                    moved(sim, watched.lines[0], from)
                ),
                Some(_) => writeln!(told, "  {}", watched.said(sim)),
            };
        }
        // What was told is let go of, and a byte half said is not.
        for (n, channel) in sim.channels.iter_mut().enumerate() {
            let buses = self.0.iter().filter(|w| w.bus.is_some());
            let needed = buses.filter(|w| w.lines.contains(&n)).map(|w| w.began);
            if let (Some(count), Some(needed)) = (&mut channel.count, needed.min()) {
                // `None` is less than any: a bus that has not begun keeps all.
                count.forget(needed);
            }
        }
        told
    }
}

/// The shortest and the longest of some pulses, or how long all of them are.
fn lengths(of: &Lengths) -> String {
    #[allow(clippy::cast_precision_loss)]
    let time = |ps: u64| seconds(ps as f64 / 1e12);
    let (shortest, longest) = (time(of.shortest), time(of.longest));
    if shortest == longest {
        shortest
    } else {
        format!("{shortest} to {longest}")
    }
}

/// How a point moved: its edges, its frequency and its pulses.
fn moved(sim: &Sim, channel: usize, from: u64) -> String {
    let channel = &sim.channels[channel];
    let Some(count) = &channel.count else {
        return String::new();
    };
    let volts = |v: f32| quantity(f64::from(v), "V");
    let Some((low, high)) = count.swing() else {
        return "it floats, joined to nothing that says a voltage".to_owned();
    };
    // By the levels of a pin, all of them counted; and what swings by less
    // by the middle of its way, as far as its moves are kept.
    let mut of = "edges";
    let mut tally = &count.tally;
    let small: Tally;
    let mut is_cut = false;
    if tally.rises + tally.falls == 0 {
        small = Tally::of(channel.trace.wire().between(from, u64::MAX));
        if small.rises + small.falls > 0 {
            tally = &small;
            of = "edges through the middle of its swing";
            let kept = channel.trace.range().map_or(from, |(first, _)| first);
            is_cut = kept > from;
        }
    }
    let edges = tally.rises + tally.falls;
    if edges == 0 {
        let (low, high) = (volts(low), volts(high));
        return if low == high {
            format!("no edges, still at {low}")
        } else {
            format!("no edges, from {low} to {high}")
        };
    }
    let mut told = format!("{edges} {of}");
    if edges == 1 {
        let way = if tally.rises == 1 { "up" } else { "down" };
        told = format!("1 {} {way}", of.replacen("edges", "edge", 1));
    }
    if is_cut {
        told += " in the end of the stretch, which is all that is kept of them";
    }
    let turns = &tally.turns;
    if let (Some(rate), Some(duty)) = (tally.hertz(), tally.duty()) {
        // Alike, give or take a twentieth.
        let is_even = turns.longest - turns.shortest <= turns.longest / 20;
        let duty = duty * 100.0;
        let _ = if is_even {
            write!(told, ", {}, high {duty:.1}% of the time", hertz(rate))
        } else {
            write!(
                told,
                ", no steady frequency ({} apart, {} on average), high {duty:.1}% of the time",
                lengths(turns),
                hertz(rate)
            )
        };
    }
    for (pulses, name) in [(&tally.high, "high"), (&tally.low, "low")] {
        if pulses.count > 0 {
            let _ = write!(told, ", {name} pulses {}", lengths(pulses));
        }
    }
    let _ = write!(told, ", {} to {}", volts(low), volts(high));
    told
}

impl Watched {
    /// What was said on a bus since this was last asked.
    fn said(&mut self, sim: &Sim) -> String {
        let names = self.names.join(", ");
        let counts = || {
            self.lines
                .iter()
                .filter_map(|n| sim.channels[*n].count.as_ref())
        };
        let wires: Vec<&Wire> = counts().filter_map(|count| count.wire()).collect();
        if wires.len() != self.lines.len() {
            return format!("watched {names}: nothing to read");
        }
        let mut is_found = true;
        let mut how = match &self.bus {
            None => return String::new(),
            Some(Bus::Uart(_)) => format!("watched {names} as UART"),
            Some(Bus::I2c) => format!("watched {names} as I²C"),
            Some(Bus::Spi { mode, .. }) => format!("watched {names} as SPI, mode {mode}"),
        };
        let mut found = None;
        let items = match &self.bus {
            None => Vec::new(),
            Some(Bus::Uart(asked)) => {
                let own = sim.built.serial.framing();
                let at = sim.channels[self.lines[0]].at;
                let is_own = matches!(at, Terminal::Digital(0 | 1)) && (own.sends || own.listens);
                let frame = match asked {
                    Some(baud) => Some(Frame::usual(*baud)),
                    // As the program set it.
                    #[allow(clippy::cast_precision_loss)]
                    None if is_own => Some(Frame {
                        bit: own.bit.as_ps() as f64,
                        bits: own.bits,
                        odd: own.odd,
                    }),
                    None => {
                        let baud = decode::baud(wires[0]);
                        found = baud.filter(|_| wires[0].edges.len() >= SURE);
                        baud.map(Frame::usual)
                    }
                };
                is_found = frame.is_some();
                frame.map_or_else(Vec::new, |frame| {
                    let baud = 1e12 / frame.bit;
                    let near = |usual: &&f64| (baud / **usual - 1.0).abs() < 0.03;
                    let baud = USUAL.iter().find(near).copied().unwrap_or(baud);
                    let _ = write!(how, " at {baud:.0} baud");
                    decode::uart(wires[0], frame, 0)
                })
            }
            Some(Bus::I2c) => decode::i2c(wires[0], wires[1]),
            Some(Bus::Spi {
                selects,
                mode,
                lowest_first,
            }) => {
                let data = wires.len() - usize::from(*selects);
                decode::spi(Spi {
                    clock: wires[0],
                    data: [Some(wires[1]), wires[..data].get(2).copied()],
                    select: wires.last().copied().filter(|_| *selects),
                    mode: *mode,
                    lowest_first: *lowest_first,
                })
            }
        };
        let is_new = |item: &&Item| self.told.is_none_or(|told| item.to > told);
        let new: Vec<Item> = items.iter().filter(is_new).copied().collect();
        // The last talk may go on: it is read again with what comes.
        let lost = counts().any(Count::is_full);
        let rows = decode::rows(&items);
        let last = |lane| {
            rows.iter()
                .rfind(|row| row.lane == lane)
                .map(|row| row.from)
        };
        let began = [0, 1].into_iter().filter_map(last).min();
        self.told = new.iter().map(|item| item.to).max().or(self.told);
        self.began = began.or(self.began);
        if let (Some(Bus::Uart(asked @ None)), Some(baud)) = (&mut self.bus, found) {
            // A few bytes say it, and what comes after goes by it.
            *asked = Some(baud);
        }
        let what = if new.is_empty() {
            let moved = counts().any(|count| count.tally.rises + count.tally.falls > 0);
            match (is_found, !moved) {
                (_, true) => "nothing moved".to_owned(),
                (false, _) => "too little to find the baud: give it".to_owned(),
                _ => "nothing whole was said".to_owned(),
            }
        } else {
            listed(&decode::rows(&new))
        };
        let lost = if lost {
            " (more went by than is kept, and the end of the stretch was not read)"
        } else {
            ""
        };
        format!("{how}{lost}: {what}")
    }
}

/// The talks or the lines of a bus, one after the other, those alike told
/// once: as many as fit, and how many more there were.
fn listed(rows: &[Row]) -> String {
    let is_two = rows.iter().any(|row| row.lane > 0);
    let mut told = String::new();
    let mut n = 0;
    while let Some(row) = rows.get(n) {
        let alike = rows[n..]
            .iter()
            .take_while(|r| (r.lane, &r.text) == (row.lane, &row.text));
        let alike = alike.count();
        let way = match row.lane {
            _ if !is_two => "",
            0 => "out ",
            _ => "in ",
        };
        let mut text = format!("{way}{}", row.text);
        if alike > 1 {
            let _ = write!(text, " (x{alike})");
        }
        let left = TOLD.saturating_sub(told.chars().count());
        if text.chars().count() + 3 > left {
            if told.is_empty() {
                // One that alone is too long: its start.
                told.extend(text.chars().take(TOLD));
                told += "…";
                n += alike;
            }
            break;
        }
        if n > 0 {
            told += "; ";
        }
        told += &text;
        n += alike;
    }
    if n < rows.len() {
        let _ = write!(told, "; and {} more", rows.len() - n);
    }
    told
}
