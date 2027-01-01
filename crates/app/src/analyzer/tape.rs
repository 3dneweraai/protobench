//! What is recorded, what is waited for in it, and what was said there: all
//! of the analyzer but how it looks.

use protobench_instruments::{
    Capture, Decoded, Decoder, Level, Limit, Look, Names, Row, Trigger, Want, Way, rows,
};
use protobench_project::{Board, Recording, Terminal};
use web_time::Instant;

use crate::{
    scope::{name_of, points},
    sim::Sim,
};

/// How many lines there are at most.
pub(super) const LINES: usize = 16;
/// What is on the screen is between these, in picoseconds: a nanosecond, and
/// ten minutes.
const SPANS: [u64; 2] = [1_000, 600_000_000_000_000];
/// The time across the screen to begin with: 100 ms.
const FIRST: u64 = 100_000_000_000;
/// How many screens are recorded after what was waited for.
const AFTER: u64 = 10;
/// How often what was said is read again, in seconds.
const PACE: f64 = 0.1;

/// Something that is said on lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Uart,
    I2c,
    Spi,
    OneWire,
    Dht,
    Ws2812,
    Pwm,
    Servo,
}

impl Kind {
    pub(super) const ALL: [Self; 8] = [
        Self::Uart,
        Self::I2c,
        Self::Spi,
        Self::OneWire,
        Self::Dht,
        Self::Ws2812,
        Self::Pwm,
        Self::Servo,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Uart => "UART",
            Self::I2c => "I²C",
            Self::Spi => "SPI",
            Self::OneWire => "1-Wire",
            Self::Dht => "DHT11/DHT22",
            Self::Ws2812 => "WS2812",
            Self::Pwm => "PWM",
            Self::Servo => "Servo",
        }
    }

    /// Its lines, and whether each may be left out.
    pub(super) fn lines(self) -> &'static [(&'static str, bool)] {
        match self {
            Self::Uart => &[("TX", false)],
            Self::I2c => &[("SDA", false), ("SCL", false)],
            Self::Spi => &[
                ("SCK", false),
                ("MOSI", false),
                ("MISO", true),
                ("SS", true),
            ],
            Self::OneWire | Self::Dht | Self::Ws2812 | Self::Pwm | Self::Servo => {
                &[("DATA", false)]
            }
        }
    }

    /// The pins of a board its lines are on, in the same order: none of what
    /// can be on any.
    fn usual(self, board: Board) -> Vec<Terminal> {
        match self {
            Self::Uart => vec![board.prints()],
            Self::I2c => board.two_wire().to_vec(),
            Self::Spi => board.spi().to_vec(),
            Self::OneWire | Self::Dht | Self::Ws2812 | Self::Pwm | Self::Servo => Vec::new(),
        }
    }
}

/// Lines that are read as something that is said on them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Bus {
    pub(super) kind: Kind,
    /// Where each of its lines is, in the order of [`Kind::lines`].
    pub(super) lines: Vec<Option<Terminal>>,
    /// Bits a second of a serial line; `None` to find out.
    pub(super) baud: Option<f64>,
    pub(super) mode: u8,
    pub(super) lowest_first: bool,
}

impl Bus {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            lines: vec![None; kind.lines().len()],
            baud: None,
            mode: 0,
            lowest_first: false,
        }
    }

    /// How it is read, when all the lines it needs are among these.
    fn decoder(&self, all: &[Terminal]) -> Option<Decoder> {
        let line = |n: usize| {
            let at = (*self.lines.get(n)?)?;
            all.iter().position(|line| *line == at)
        };
        let first = line(0)?;
        Some(match self.kind {
            Kind::Uart => Decoder::uart(first, self.baud),
            Kind::I2c => Decoder::I2c {
                sda: first,
                scl: line(1)?,
            },
            Kind::Spi => Decoder::Spi {
                clock: first,
                data: [Some(line(1)?), line(2)],
                select: line(3),
                mode: self.mode,
                lowest_first: self.lowest_first,
            },
            Kind::OneWire => Decoder::OneWire { line: first },
            Kind::Dht => Decoder::Dht { line: first },
            Kind::Ws2812 => Decoder::Ws2812 { line: first },
            Kind::Pwm => Decoder::Pwm { line: first },
            Kind::Servo => Decoder::Servo { line: first },
        })
    }
}

/// What was said on a bus so far.
#[derive(Debug, Default)]
pub(super) struct Heard {
    pub(super) decoded: Option<Decoded>,
    pub(super) rows: Vec<Row>,
    /// What the part at each address is.
    pub(super) names: Names,
    /// The rate of a serial line, once it is known.
    pub(super) baud: Option<f64>,
}

/// What is waited for, by the points and not by their place among the lines.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) enum Waits {
    #[default]
    Nothing,
    Edge(Terminal, Way),
    /// Each of these at its level at once.
    Levels(Vec<(Terminal, Level)>),
    Pulse {
        at: Terminal,
        level: Level,
        limit: Limit,
    },
    Said {
        bus: usize,
        want: Want,
    },
}

/// What is recorded, or was.
#[derive(Debug, Default)]
pub(super) enum Tape {
    #[default]
    Blank,
    On(Recording),
    Off(Capture),
}

impl Tape {
    pub(super) fn capture(&self) -> Option<&Capture> {
        match self {
            Self::Blank => None,
            Self::On(recording) => Some(recording.capture()),
            Self::Off(capture) => Some(capture),
        }
    }
}

/// Where a recording is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Stage {
    #[default]
    Stopped,
    Rolling,
    /// Looked through up to here, and what is waited for was not there.
    Waiting(u64),
    /// It was then, and what comes after it is still recorded.
    Found(u64),
}

/// The analyzer, and how it was left.
// Each of its switches is a thing of its own that is on or off.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Default)]
pub(super) struct Analyzer {
    pub(super) open: bool,
    /// Whether it was open before.
    pub(super) is_known: bool,
    pub(super) lines: Vec<Terminal>,
    pub(super) buses: Vec<Bus>,
    /// What was said on each of them.
    pub(super) heard: Vec<Heard>,
    pub(super) waits: Waits,
    pub(super) tape: Tape,
    pub(super) stage: Stage,
    /// When what was waited for came, also once it stopped.
    pub(super) found: Option<u64>,
    /// Which bench the probes are on.
    pub(super) epoch: u64,
    /// The instant at the left of the screen, and the time across it.
    pub(super) start: i64,
    pub(super) span: u64,
    /// Whether the screen goes along with what comes.
    pub(super) follows: bool,
    pub(super) cursors: Option<[u64; 2]>,
    pub(super) grabbed: Option<usize>,
    /// How far down the lines are scrolled.
    pub(super) down: f32,
    pub(super) search: String,
    /// Every row there is and that is searched for: of which bus, and which.
    pub(super) table: Vec<(usize, usize)>,
    pub(super) searched: String,
    /// What is being typed for the trigger.
    pub(super) typed: String,
    /// The row that was clicked, by when it was.
    pub(super) chosen: Option<(usize, u64)>,
    /// Whether something changed that what was read does not know of.
    pub(super) stale: bool,
    /// Up to when it was read, when that was, and how long it took.
    pub(super) read: (u64, f64, f64),
    /// The folder its files are saved in, when it is not where downloads go.
    #[cfg(test)]
    pub(super) folder: Option<std::path::PathBuf>,
}

pub(super) fn signed(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

pub(super) fn unsigned(at: i64) -> u64 {
    u64::try_from(at).unwrap_or(0)
}

impl Analyzer {
    /// Begins to record when nothing was, on the lines it was on, or on what is in use when it
    /// never was on any.
    pub(super) fn wake(&mut self, sim: &mut Sim) {
        if !self.is_known {
            self.is_known = true;
            self.span = FIRST;
        }
        if matches!(self.tape, Tape::Blank) {
            self.record(sim);
        }
    }

    /// The pins in use, and the bus of I²C when there is something on it.
    fn choose(&mut self, sim: &Sim) {
        let (pins, legs) = points(sim);
        self.lines = if pins.is_empty() { legs } else { pins };
        self.lines.truncate(LINES);
        self.buses.clear();
        self.waits = Waits::Nothing;
        let mut bus = Bus::new(Kind::I2c);
        let [sda, scl] = sim.opened.project.board.two_wire();
        let has = |at| self.lines.contains(&at);
        if has(sda) && has(scl) && !sim.opened.project.on_i2c(sda, scl).is_empty() {
            bus.lines = vec![Some(sda), Some(scl)];
            self.buses = vec![bus];
        }
    }

    /// Records from now on, and lets go of what was recorded before.
    pub(super) fn record(&mut self, sim: &mut Sim) {
        if self.epoch == sim.epoch {
            self.stop(sim);
        }
        self.epoch = sim.epoch;
        self.lines.retain(|at| {
            let probe = sim.built.watch(*at);
            probe.map(|probe| sim.built.bench.unwatch(probe)).is_some()
        });
        if self.lines.is_empty() {
            self.choose(sim);
        } else if self.trigger().is_none() {
            // It was waiting for something on a line that is there no more.
            self.waits = Waits::Nothing;
        }
        let named = self.lines.iter().map(|at| (name_of(*at, sim), *at));
        let named: Vec<(String, Terminal)> = named.collect();
        self.tape = Recording::new(&mut sim.built, &named).map_or(Tape::Blank, Tape::On);
        let now = sim.built.bench.now().as_ps();
        self.stage = match self.waits {
            Waits::Nothing => Stage::Rolling,
            _ => Stage::Waiting(now),
        };
        self.found = None;
        self.follows = true;
        self.chosen = None;
        self.forget_said();
    }

    /// Records no more, and keeps what there is.
    pub(super) fn stop(&mut self, sim: &mut Sim) {
        self.tape = match std::mem::take(&mut self.tape) {
            Tape::On(recording) => Tape::Off(recording.stop(&mut sim.built)),
            other => other,
        };
        self.stage = Stage::Stopped;
        self.follows = false;
    }

    /// Reads all of it again, from the beginning.
    pub(super) fn forget_said(&mut self) {
        self.heard = Vec::new();
        self.stale = true;
    }

    /// Records one more point.
    pub(super) fn add(&mut self, sim: &mut Sim, at: Terminal) {
        if self.lines.contains(&at) || self.lines.len() >= LINES {
            return;
        }
        let name = name_of(at, sim);
        if let Tape::On(recording) = &mut self.tape {
            if recording.add(&mut sim.built, name, at) {
                self.lines.push(at);
            }
        } else {
            // What is there does not know that one: it begins again.
            self.lines.push(at);
            self.record(sim);
        }
        self.forget_said();
    }

    /// Takes a line away, and what needs it.
    pub(super) fn remove(&mut self, sim: &mut Sim, line: usize) {
        if line >= self.lines.len() {
            return;
        }
        let gone = self.lines.remove(line);
        match &mut self.tape {
            Tape::On(recording) => recording.remove(&mut sim.built, line),
            Tape::Off(capture) => capture.remove(line),
            Tape::Blank => {}
        }
        for n in (0..self.buses.len()).rev() {
            let bus = &mut self.buses[n];
            for (at, (_, is_spare)) in bus.lines.iter_mut().zip(bus.kind.lines()) {
                if *is_spare {
                    at.take_if(|at| *at == gone);
                }
            }
            if bus.lines.contains(&Some(gone)) {
                self.remove_bus(n);
            }
        }
        let is_waited_for = match &mut self.waits {
            Waits::Nothing | Waits::Said { .. } => false,
            Waits::Edge(at, _) | Waits::Pulse { at, .. } => *at == gone,
            Waits::Levels(all) => {
                all.retain(|(at, _)| *at != gone);
                all.is_empty()
            }
        };
        if is_waited_for {
            self.wait_for(Waits::Nothing);
        }
        self.forget_said();
    }

    /// Reads one more thing: on the pins it is always on, or on the first line
    /// there is. Its lines are recorded too.
    pub(super) fn add_bus(&mut self, sim: &mut Sim, kind: Kind) {
        let mut bus = Bus::new(kind);
        let first = self.lines.first().copied();
        let usual = kind.usual(sim.opened.project.board);
        for (n, (at, (_, is_spare))) in bus.lines.iter_mut().zip(kind.lines()).enumerate() {
            let has = |at: &Terminal| self.lines.contains(at);
            // What may be left out is, unless it is there already.
            *at = usual
                .get(n)
                .copied()
                .or(first)
                .filter(|at| !is_spare || has(at));
        }
        let needed: Vec<Terminal> = bus.lines.iter().flatten().copied().collect();
        for at in needed {
            self.add(sim, at);
        }
        self.buses.push(bus);
        self.forget_said();
    }

    pub(super) fn remove_bus(&mut self, bus: usize) {
        self.buses.remove(bus);
        // What is waited for is told by its place among them.
        if let Waits::Said { bus: waited, .. } = &mut self.waits {
            if *waited == bus {
                self.wait_for(Waits::Nothing);
            } else if *waited > bus {
                *waited -= 1;
            }
        }
        self.forget_said();
    }

    /// Waits for something else, from now on.
    pub(super) fn wait_for(&mut self, waits: Waits) {
        self.waits = waits;
        let until = self.tape.capture().map_or(0, |capture| capture.range().1);
        if self.stage != Stage::Stopped {
            self.found = None;
            self.follows = true;
            self.stage = match self.waits {
                Waits::Nothing => Stage::Rolling,
                _ => Stage::Waiting(until),
            };
        }
    }

    /// What is waited for, by the places of the lines.
    fn trigger(&self) -> Option<Trigger> {
        let line = |at: &Terminal| self.lines.iter().position(|line| line == at);
        Some(match &self.waits {
            Waits::Nothing => return None,
            Waits::Edge(at, way) => Trigger::Edge {
                line: line(at)?,
                way: *way,
            },
            Waits::Levels(all) => {
                let all = all.iter().map(|(at, level)| Some((line(at)?, *level)));
                Trigger::Pattern(all.collect::<Option<_>>()?)
            }
            Waits::Pulse { at, level, limit } => Trigger::Pulse {
                line: line(at)?,
                level: *level,
                limit: *limit,
            },
            Waits::Said { bus, want } => {
                let decoder = self.buses.get(*bus)?.decoder(&self.lines)?;
                // By the rate that is known by now.
                let known = self
                    .heard
                    .get(*bus)
                    .and_then(|heard| heard.decoded.as_ref());
                Trigger::Frame {
                    decoder: known.map_or(decoder, |known| known.decoder().clone()),
                    want: *want,
                }
            }
        })
    }

    /// Takes in what the lines did, looks for what is waited for, and reads
    /// what was said.
    pub(super) fn follow(&mut self, sim: &mut Sim, now: f64) {
        if self.epoch != sim.epoch {
            // Another bench: the probes were on the one before.
            self.epoch = sim.epoch;
            if let Tape::On(recording) = std::mem::take(&mut self.tape) {
                self.tape = Tape::Off(recording.left());
                self.record(sim);
            }
        }
        if let Tape::On(recording) = &mut self.tape {
            recording.collect(&mut sim.built);
        }
        let Some(capture) = self.tape.capture() else {
            return;
        };
        let (from, until) = capture.range();
        if let (Stage::Waiting(since), Some(trigger)) = (self.stage, self.trigger()) {
            // The run may have gone back since, to before what was looked at.
            match trigger.look(capture.lines(), since.min(until).max(from)) {
                Look::From(at) => self.stage = Stage::Waiting(at),
                Look::Found(at) => {
                    self.stage = Stage::Found(at);
                    self.found = Some(at);
                    self.follows = false;
                    self.start = signed(at) - signed(self.span / 5);
                }
            }
        }
        if let Stage::Found(at) = self.stage
            && until >= at.saturating_add(self.span.saturating_mul(AFTER))
        {
            self.stop(sim);
        }
        if self.follows {
            self.start = signed(until) - signed(self.span);
        }
        if self.open {
            self.listen(sim, now);
        }
    }

    /// Reads what was said since this was last done. When that takes long it
    /// is done less often.
    fn listen(&mut self, sim: &Sim, now: f64) {
        let Some(capture) = self.tape.capture() else {
            return;
        };
        let until = capture.range().1;
        let (read, made, took) = self.read;
        let is_due = now - made > PACE + took * 10.0;
        if !self.stale && (until == read || !is_due) {
            return;
        }
        let begun = Instant::now();
        let is_new = self.heard.len() != self.buses.len();
        if is_new {
            self.heard = self.buses.iter().map(|_| Heard::default()).collect();
        }
        for (bus, heard) in self.buses.iter().zip(&mut self.heard) {
            if is_new {
                heard.decoded = bus.decoder(&self.lines).map(Decoded::new);
                if let (Kind::I2c, [Some(sda), Some(scl)]) = (bus.kind, &bus.lines[..]) {
                    heard.names = sim.opened.project.on_i2c(*sda, *scl);
                }
            }
            if let Some(decoded) = &mut heard.decoded {
                decoded.take(capture);
                heard.rows = rows(decoded.items(), &heard.names);
                heard.baud = decoded.decoder().baud(capture.lines());
            }
        }
        self.stale = false;
        self.sift();
        self.read = (until, now, begun.elapsed().as_secs_f64());
    }

    /// Finds the rows that are searched for, in the order they were said.
    pub(super) fn sift(&mut self) {
        let words = self.search.trim().to_lowercase();
        self.table.clear();
        for (n, heard) in self.heard.iter().enumerate() {
            let is_wanted = |row: &Row| {
                let said = |text: &str| text.to_lowercase().contains(&words);
                words.is_empty()
                    || said(&row.text)
                    || said(self.buses[n].kind.name())
                    || row.faults.iter().any(|fault| {
                        let told = fault.said(&heard.names);
                        said(&told.en) || said(&told.pt)
                    })
            };
            let rows = heard.rows.iter().enumerate();
            let rows = rows.filter(|(_, row)| is_wanted(row));
            self.table.extend(rows.map(|(place, _)| (n, place)));
        }
        let heard = &self.heard;
        self.table
            .sort_by_key(|(bus, row)| heard[*bus].rows[*row].from);
        self.searched.clone_from(&self.search);
    }

    /// Makes the time across the screen so many times longer, around an
    /// instant that stays where it is.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(super) fn zoom(&mut self, times: f64, around: Option<i64>) {
        let was = self.span as f64;
        let [least, most] = SPANS;
        let span = ((was * times) as u64).clamp(least, most);
        let middle = self.start.saturating_add(signed(self.span / 2));
        let around = around.unwrap_or(middle);
        let part = (around - self.start) as f64 / was;
        self.span = span;
        if !self.follows {
            self.start = around - (part * span as f64) as i64;
        }
    }

    /// Shows what is between two instants, with some room around it.
    pub(super) fn show(&mut self, from: u64, to: u64) {
        let [least, most] = SPANS;
        let long = to.saturating_sub(from);
        self.span = (long + long / 5).clamp(least, most);
        self.start = signed(from) - signed((self.span - long.min(self.span)) / 2);
        self.follows = false;
    }

    /// Shows all there is.
    pub(super) fn show_all(&mut self) {
        if let Some(capture) = self.tape.capture() {
            let (from, to) = capture.range();
            self.show(from, to);
        }
    }

    /// Puts the two cursors on the screen, or takes them away.
    pub(super) fn toggle_cursors(&mut self) {
        let at = |third: u64| {
            let at = self.start + signed(self.span / 3 * third);
            self.snapped(unsigned(at), self.span / 20)
        };
        self.cursors = self.cursors.is_none().then(|| [at(1), at(2)]);
    }

    /// The nearest edge, when there is one that near; or the same instant.
    pub(super) fn snapped(&self, at: u64, reach: u64) -> u64 {
        let capture = self.tape.capture();
        let edge = capture.and_then(|capture| capture.snap(at, reach));
        edge.unwrap_or(at)
    }

    /// What is saved: what is between the cursors, or all there is.
    pub(super) fn saved(&self) -> (u64, u64) {
        let all = self.tape.capture().map_or((0, 0), Capture::range);
        self.cursors.map_or(all, |[one, other]| {
            (one.min(other).max(all.0), one.max(other).min(all.1))
        })
    }
}

/// A time as a person writes it with its unit, such as `10 us`, in
/// picoseconds.
pub(super) fn length_of(text: &str) -> Option<u64> {
    let units = [
        ("ns", 1e3),
        ("us", 1e6),
        ("µs", 1e6),
        ("ms", 1e9),
        ("s", 1e12),
    ];
    let text = text.trim();
    let (value, scale) = units
        .into_iter()
        .find_map(|(unit, scale)| Some((text.strip_suffix(unit)?, scale)))?;
    let value: f64 = value.trim().replace(',', ".").parse().ok()?;
    let length = value * scale;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = length.round() as u64;
    (1e3..=1e13).contains(&length).then_some(whole)
}

/// A number as a program writes it: `0x3C` or `60`.
pub(crate) fn number(text: &str) -> Option<u16> {
    let text = text.trim();
    let hex = text.strip_prefix("0x").or(text.strip_prefix("0X"));
    hex.map_or_else(
        || text.parse().ok(),
        |hex| u16::from_str_radix(hex, 16).ok(),
    )
}
