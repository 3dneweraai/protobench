//! The oscilloscope: up to four points of the circuit over simulated time,
//! in volts or as logic levels, and what a bus among them says.

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Key, Layout, Modifiers, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use protobench_project::{Board, Terminal};
use protobench_view::Thing;
use web_time::Instant;

use crate::{
    app::App,
    bars::{Bar, OnBar},
    decode::{self, Frame, Item, Row, Spi},
    explain::pin_name,
    feature::{Action, Feature, Section, Sign},
    monitor::USUAL,
    signal::{Tally, Trace, Wire, hertz, seconds},
    sim::Sim,
    text::{nominal, quantity, short, tr},
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("scope")
    .actions(ACTIONS)
    .places(&[("scope", "the oscilloscope")])
    .shows(&[("the oscilloscope", |app| app.scope.open)])
    .bar(&[OnBar::new("scope", Bar::Views, 60).lit(|app| app.scope.open)]);

const ACTIONS: &[Action] = &[Action::new(
    "scope",
    Section::Panels,
    ["Oscilloscope", "Osciloscópio"],
    "scope signal wave voltage logic analyzer sinal onda tensao analisador logico i2c spi uart",
    Sign::Drawn(wave),
    |app, _| {
        if app.comes_forward(|app| app.scope.open) {
            app.toggle_scope();
        }
    },
)
.key(Modifiers::NONE, Key::O)
.on(|app| app.scope.open && !app.is_behind())
.at(40)
.suggested(100)];

/// How many points it is on at most.
const CHANNELS: usize = 4;
/// Time across a division, in picoseconds.
const BASES: [u64; 24] = [
    100_000,
    200_000,
    500_000,
    1_000_000,
    2_000_000,
    5_000_000,
    10_000_000,
    20_000_000,
    50_000_000,
    100_000_000,
    200_000_000,
    500_000_000,
    1_000_000_000,
    2_000_000_000,
    5_000_000_000,
    10_000_000_000,
    20_000_000_000,
    50_000_000_000,
    100_000_000_000,
    200_000_000_000,
    500_000_000_000,
    1_000_000_000_000,
    2_000_000_000_000,
    5_000_000_000_000,
];
/// The one it opens with: 50 ms.
const FIRST: usize = 17;
/// Divisions across the screen, and how many of them come before the trigger.
const ACROSS: u64 = 10;
const BEFORE: u64 = 2;
/// With no trigger for this long, in picoseconds, what comes is shown anyway.
const PATIENCE: u64 = 300_000_000_000;
/// The edges seen before it sets itself.
const ENOUGH: usize = 6;
/// How often the readings change, in seconds: any faster is not read.
const PACE: f64 = 0.25;
/// Narrower than this, what is under the screen takes one more line.
const NARROW: f32 = 560.0;
/// How many lines of what a bus said are listed.
const LISTED: usize = 300;

/// How a channel is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Look {
    /// By what it does: a logic level when it only ever is at one.
    #[default]
    Auto,
    Volts,
    Logic,
}

/// A bus the scope can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Protocol {
    Uart,
    I2c,
    Spi,
}

impl Protocol {
    /// The names of its lines.
    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Uart => &["TX", "RX"],
            Self::I2c => &["SDA", "SCL"],
            Self::Spi => &["SCK", "MOSI", "MISO", "CS"],
        }
    }

    /// The pins of a board its lines are on, in the same order.
    fn pins(self, board: Board) -> Vec<Terminal> {
        match self {
            Self::Uart => vec![board.prints(), board.listens()],
            Self::I2c => board.two_wire().to_vec(),
            Self::Spi => board.spi().to_vec(),
        }
    }

    /// How many of its lines it cannot be read without.
    fn needs(self) -> usize {
        match self {
            Self::Uart => 1,
            Self::I2c | Self::Spi => 2,
        }
    }
}

/// What is being decoded, and how.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bus {
    protocol: Protocol,
    /// The point each of its lines is at.
    lines: [Option<Terminal>; 4],
    /// Bits a second; `None` to find out.
    baud: Option<f64>,
    mode: u8,
    lowest_first: bool,
}

impl Bus {
    /// The edge that begins a talk on it.
    fn trigger(&self) -> Option<(Terminal, bool)> {
        self.lines[0].map(|at| (at, self.protocol == Protocol::Spi))
    }
}

/// What is shown, and from when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// As it comes, with now at the right.
    Rolling,
    /// Around the last trigger.
    Triggered,
    /// Armed, for one trigger.
    Waiting,
    /// Held still.
    Held,
}

/// What was made of the traces, to draw and to read. It is made again as
/// they grow, and less often when that takes long.
#[derive(Debug, Default)]
struct Read {
    lines: Vec<Line>,
    items: Vec<Item>,
    rows: Vec<Row>,
    /// The rate that was found, or that was asked for.
    baud: Option<f64>,
    /// Up to when the traces were known.
    until: u64,
    /// When this was made, and how long it took, in seconds.
    made: f64,
    took: f64,
}

/// A channel, read.
#[derive(Debug, Default)]
struct Line {
    wire: Wire,
    is_logic: bool,
    /// What there is to see of it in volts: the top and the bottom.
    top: f32,
    bottom: f32,
}

/// The oscilloscope in the window.
// Each of its switches is a thing of its own that is on or off.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub(crate) struct Scope {
    pub(crate) open: bool,
    /// The channel that is being pointed at on the bench: one more when it is
    /// as many as there are.
    pub(crate) picking: Option<usize>,
    base: usize,
    /// The point whose edge starts the picture, and whether it goes up.
    trigger: Option<(Terminal, bool)>,
    /// Since when it waits for a single trigger.
    armed: Option<u64>,
    /// The last trigger.
    fired: Option<u64>,
    held: bool,
    /// The left of the screen, and what is zero for the cursors: the trigger,
    /// or now.
    start: i64,
    zero: i64,
    state: State,
    /// The two cursors, from zero.
    cursors: Option<[i64; 2]>,
    /// The cursor in hand.
    grabbed: Option<usize>,
    looks: Vec<(Terminal, Look)>,
    bus: Option<Bus>,
    /// Whether it sets itself as soon as there is something to go by.
    sets_itself: bool,
    /// Scrolled, and not yet a step of the time base.
    scrolled: f32,
    read: Read,
    /// Whether something changed that `read` does not know of.
    stale: bool,
    /// The readings of each channel, and when they were taken.
    figures: (f64, Vec<[String; 5]>),
}

impl Default for Scope {
    fn default() -> Self {
        Self {
            open: false,
            picking: None,
            base: FIRST,
            trigger: None,
            armed: None,
            fired: None,
            held: false,
            start: 0,
            zero: 0,
            state: State::Rolling,
            cursors: None,
            grabbed: None,
            looks: Vec::new(),
            bus: None,
            sets_itself: true,
            scrolled: 0.0,
            read: Read::default(),
            stale: true,
            figures: (f64::NEG_INFINITY, Vec::new()),
        }
    }
}

fn signed(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

fn unsigned(at: i64) -> u64 {
    u64::try_from(at).unwrap_or(0)
}

/// Picoseconds, in seconds.
#[allow(clippy::cast_precision_loss)]
fn secs(ps: i64) -> f64 {
    ps as f64 / 1e12
}

impl Scope {
    /// The time across the screen.
    fn span(&self) -> u64 {
        BASES[self.base] * ACROSS
    }

    fn look(&self, at: Terminal) -> Look {
        let known = self.looks.iter().find(|(point, _)| *point == at);
        known.map_or(Look::Auto, |(_, look)| *look)
    }

    fn set_look(&mut self, at: Terminal, look: Look) {
        self.looks.retain(|(point, _)| *point != at);
        self.looks.push((at, look));
        self.stale = true;
    }

    /// Makes of the traces what is drawn and read, when they grew.
    fn reads(&mut self, sim: &Sim, now: f64) {
        let until = known(sim);
        if until < self.read.until {
            // The bench started over.
            self.fired = None;
            self.armed = self.armed.map(|_| 0);
            self.stale = true;
        }
        let rested = now - self.read.made > self.read.took * 10.0;
        if !self.stale && (until == self.read.until || !rested) {
            return;
        }
        let begun = Instant::now();
        let lines = sim.channels.iter().map(|channel| {
            let is_logic = match self.look(channel.at) {
                Look::Auto => is_logic(channel.at, &channel.trace),
                look => look == Look::Logic,
            };
            let range = channel.trace.range().unwrap_or_default();
            let (low, high) = channel.trace.swing(range.0, range.1).unwrap_or_default();
            // The next of these above what it reached.
            let tops = [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
            let above = |most: f32| tops.into_iter().find(|top| *top >= most * 0.98);
            Line {
                wire: channel.trace.wire(),
                is_logic,
                top: above(high).unwrap_or(high),
                bottom: if low < -0.05 {
                    -above(-low).unwrap_or(-low)
                } else {
                    0.0
                },
            }
        });
        let lines: Vec<Line> = lines.collect();
        let (items, baud) = self
            .bus
            .map(|bus| decoded(&bus, sim, &lines))
            .unwrap_or_default();
        self.read = Read {
            rows: decode::rows(&items),
            lines,
            items,
            baud,
            until,
            made: now,
            took: begun.elapsed().as_secs_f64(),
        };
        self.stale = false;
    }

    /// Where the screen begins now, by what came and by the trigger.
    fn follows(&mut self, sim: &Sim) {
        if self.held {
            self.state = State::Held;
            return;
        }
        let until = self.read.until;
        let span = self.span();
        let before = span / ACROSS * BEFORE;
        let after = span - before;
        let source = self.trigger.and_then(|(at, up)| {
            let channel = sim.channels.iter().position(|c| c.at == at)?;
            Some((&self.read.lines.get(channel)?.wire, up))
        });
        // On a bus it is what begins a talk, and not any edge like it.
        let rows = &self.read.rows;
        let is_talk = self
            .bus
            .is_some_and(|bus| self.trigger == bus.trigger() && !rows.is_empty());
        let next = |wire: &Wire, up, from| {
            let next = rows.partition_point(|row| row.from < from);
            let talk = || rows.get(next).map(|row| row.from);
            if is_talk { talk() } else { wire.next(up, from) }
        };
        let last_one = |wire: &Wire, up, until| {
            let next = rows.partition_point(|row| row.from <= until);
            let talk = || rows[..next].last().map(|row| row.from);
            if is_talk {
                talk()
            } else {
                wire.last(up, until)
            }
        };
        if let Some((wire, up)) = source {
            if let Some(since) = self.armed {
                if let Some(at) = next(wire, up, since).filter(|at| at + after <= until) {
                    self.fired = Some(at);
                    self.armed = None;
                    self.start = signed(at) - signed(before);
                    self.zero = signed(at);
                    self.held = true;
                    self.state = State::Held;
                    return;
                }
            } else {
                // One picture after another: none begins inside the last.
                let last = self.fired.map_or(wire.from, |at| at + after);
                let mut from = last.max(until.saturating_sub(span * 1_000));
                let mut found = None;
                while let Some(at) = next(wire, up, from).filter(|at| at + after <= until) {
                    found = Some(at);
                    from = at + after;
                }
                // What happens once in a long while, seen from very near.
                let rare = || last_one(wire, up, until.saturating_sub(after));
                let found = found.or_else(|| rare().filter(|at| *at >= last));
                self.fired = found.or(self.fired);
            }
        }
        // What a bus said stays until it says more.
        let patience = match self.bus {
            Some(_) => u64::MAX,
            None => span * 2 + PATIENCE,
        };
        let fresh = self
            .fired
            .filter(|at| source.is_some() && until - at.min(&until) <= patience);
        let waits = self.armed.is_some() && source.is_some();
        if let Some(at) = fresh.filter(|_| !waits) {
            self.start = signed(at) - signed(before);
            self.zero = signed(at);
            self.state = State::Triggered;
        } else {
            self.start = signed(until) - signed(span);
            self.zero = signed(until);
            self.state = if waits {
                State::Waiting
            } else {
                State::Rolling
            };
        }
    }

    /// Changes the time base by steps, with one instant staying where it is.
    fn zoom(&mut self, steps: isize, around: Option<i64>) {
        let before = signed(self.span());
        let last = BASES.len() - 1;
        self.base = self.base.saturating_add_signed(steps).min(last);
        self.sets_itself = false;
        if self.held {
            let end = self.start + before;
            let zero = Some(self.zero).filter(|at| (self.start..end).contains(at));
            let at = around.or(zero).unwrap_or(self.start + before / 2);
            let part = secs(at - self.start) / secs(before);
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            let left = (part * self.span() as f64) as i64;
            self.start = at - left;
        }
    }

    /// Whether enough was seen for it to set itself.
    fn has_enough(&self) -> bool {
        if self.bus.is_some() {
            return !self.read.items.is_empty();
        }
        let edges = self.read.lines.iter().map(|l| l.wire.edges.len());
        edges.max().unwrap_or(0) >= ENOUGH
    }

    /// The time across the screen in which a talk on the bus is seen whole,
    /// or some bytes of a long one.
    fn talk(&self) -> Option<u64> {
        fn middle(mut all: Vec<u64>) -> Option<u64> {
            all.sort_unstable();
            all.get(all.len() / 2).copied()
        }
        let bytes = self.read.items.iter().map(|item| item.to - item.from);
        let byte = middle(bytes.filter(|long| *long > 0).collect())?;
        let talks = self.read.rows.iter().map(|row| row.to - row.from);
        Some((byte * 6).min(middle(talks.collect())? * 3 / 2))
    }

    /// Picks a time base and a trigger by what the busiest channel does: some
    /// turns of what repeats, and a few bytes of what does not.
    fn set_itself(&mut self, sim: &Sim) {
        self.sets_itself = false;
        self.armed = None;
        self.fired = None;
        let lines = self.read.lines.iter().enumerate();
        let busiest = lines.max_by_key(|(n, line)| (line.wire.edges.len(), usize::MAX - n));
        let Some((n, line)) = busiest.filter(|(_, line)| line.wire.edges.len() > 1) else {
            self.trigger = None;
            self.base = FIRST;
            return;
        };
        let edges = &line.wire.edges;
        let tally = Tally::of(&edges[edges.len().saturating_sub(2_000)..]);
        let shortest = tally.high.shortest.min(tally.low.shortest);
        let is_steady = tally.turns.count > 0
            && tally.turns.longest <= tally.turns.shortest.saturating_mul(3) / 2;
        let (wanted, up) = if is_steady {
            (tally.turns.shortest.saturating_mul(4), true)
        } else {
            // A bus rests high, nearly always, and what rests low begins by
            // going up.
            let rests_high = tally.high.longest > tally.low.longest;
            (shortest.saturating_mul(60), !rests_high)
        };
        let wanted = self.talk().unwrap_or(wanted);
        let base = BASES.iter().position(|base| base * ACROSS >= wanted);
        self.base = base.unwrap_or(BASES.len() - 1);
        // A bus being read starts by what begins a talk on it.
        if self.bus.is_none() || self.trigger.is_none() {
            self.trigger = sim.channels.get(n).map(|channel| (channel.at, up));
        }
    }

    /// Reads a bus from now on, or none. The pins of the board it is on get a
    /// channel each when they are in use, in the place of the last ones when
    /// there is no other.
    fn listen(&mut self, sim: &mut Sim, protocol: Option<Protocol>) {
        self.stale = true;
        let Some(protocol) = protocol else {
            self.bus = None;
            return;
        };
        let mut bus = Bus {
            protocol,
            lines: [None; 4],
            baud: None,
            mode: 0,
            lowest_first: false,
        };
        let lines = &mut bus.lines;
        let pins = protocol.pins(sim.opened.project.board);
        for (n, pin) in pins.iter().enumerate() {
            let is_used = sim.built.net(*pin).is_some_and(|_| {
                let (pins, _) = points(sim);
                pins.contains(pin)
            });
            // Those of the serial port go to the USB cable as well.
            lines[n] = (is_used || protocol == Protocol::Uart).then_some(*pin);
        }
        if lines.iter().flatten().count() >= protocol.needs() {
            let mut all: Vec<Terminal> = sim.channels.iter().map(|c| c.at).collect();
            let new: Vec<Terminal> = lines
                .iter()
                .flatten()
                .copied()
                .filter(|pin| !all.contains(pin))
                .collect();
            while all.len() + new.len() > CHANNELS {
                let spare = all.iter().rposition(|at| !lines.contains(&Some(*at)));
                all.remove(spare.unwrap_or(0));
            }
            if !new.is_empty() {
                all.extend(new);
                sim.watch(&all);
            }
            if !self.held {
                self.sets_itself = true;
                self.trigger = bus.trigger();
                self.fired = None;
            }
        }
        self.bus = Some(bus);
    }

    /// What each channel reads between the ends of the screen.
    fn measures(&mut self, sim: &Sim, now: f64) {
        let is_known = self.figures.1.len() == sim.channels.len();
        if is_known && now - self.figures.0 < PACE && !self.held {
            return;
        }
        let from = unsigned(self.start);
        let to = unsigned(self.start + signed(self.span())).min(self.read.until);
        let figures = sim.channels.iter().zip(&self.read.lines);
        let figures = figures.map(|(channel, line)| {
            let none = || "—".to_owned();
            let tally = Tally::of(line.wire.between(from, to));
            let range = channel.trace.range().unwrap_or_default();
            let swing = channel.trace.swing(from.max(range.0), to);
            let volts = |v: f32| quantity(f64::from(v), "V");
            [
                tally.hertz().map_or_else(none, hertz),
                tally
                    .duty()
                    .map_or_else(none, |duty| format!("{:.1}%", duty * 100.0)),
                tally.high.mean().map_or_else(none, seconds),
                swing.map_or_else(none, |(low, _)| volts(low)),
                swing.map_or_else(none, |(_, high)| volts(high)),
            ]
        });
        self.figures = (now, figures.collect());
    }
}

/// Up to when the points are known.
fn known(sim: &Sim) -> u64 {
    let ends = sim.channels.iter().filter_map(|c| c.trace.range());
    ends.map(|(_, end)| end).max().unwrap_or(0)
}

/// Whether a point is a logic level by itself: one that never moved is, when
/// it is a digital pin.
fn is_logic(at: Terminal, trace: &Trace) -> bool {
    let moves = trace.range().and_then(|(from, to)| trace.swing(from, to));
    let moves = moves.is_some_and(|(low, high)| high - low > 1.5);
    trace.is_logic() && (moves || matches!(at, Terminal::Digital(_)))
}

/// What a bus said on the channels its lines are at, and how fast it went.
fn decoded(bus: &Bus, sim: &Sim, lines: &[Line]) -> (Vec<Item>, Option<f64>) {
    let line = |n: usize| {
        let at = bus.lines[n]?;
        let channel = sim.channels.iter().position(|c| c.at == at)?;
        lines.get(channel).map(|line| &line.wire)
    };
    match bus.protocol {
        Protocol::Uart => {
            let mut all = Vec::new();
            let mut found = bus.baud;
            for (lane, at) in bus.lines.iter().enumerate().take(2) {
                let Some(wire) = line(lane) else { continue };
                // The chip's own port is set as its program set it.
                let own = sim.built.serial.framing();
                let is_own = matches!(at, Some(Terminal::Digital(0 | 1)));
                let is_set = is_own && (own.sends || own.listens) && bus.baud.is_none();
                let frame = if is_set {
                    #[allow(clippy::cast_precision_loss)]
                    let bit = own.bit.as_ps() as f64;
                    Some(Frame {
                        bit,
                        bits: own.bits,
                        odd: own.odd,
                    })
                } else {
                    let baud = bus.baud.or_else(|| decode::baud(wire));
                    baud.map(Frame::usual)
                };
                let Some(frame) = frame else { continue };
                let baud = 1e12 / frame.bit;
                let near = |usual: &&f64| (baud / **usual - 1.0).abs() < 0.03;
                found = found.or(Some(USUAL.iter().find(near).copied().unwrap_or(baud)));
                all.extend(decode::uart(wire, frame, lane));
            }
            (all, found)
        }
        Protocol::I2c => {
            let both = line(0).zip(line(1));
            let said = both.map(|(sda, scl)| decode::i2c(sda, scl));
            (said.unwrap_or_default(), None)
        }
        Protocol::Spi => {
            let data = [line(1), line(2)];
            let clock = line(0).filter(|_| data.iter().any(Option::is_some));
            let said = clock.map(|clock| {
                decode::spi(Spi {
                    clock,
                    data,
                    select: line(3),
                    mode: bus.mode,
                    lowest_first: bus.lowest_first,
                })
            });
            (said.unwrap_or_default(), None)
        }
    }
}

/// The color of a channel: four that also those who see fewer colors tell
/// apart, by day and by night.
pub(crate) fn color(t: Tokens, channel: usize) -> Color32 {
    let rgb = Color32::from_rgb;
    let all = if t.dark {
        [
            rgb(210, 142, 5),
            rgb(0, 168, 136),
            rgb(152, 135, 239),
            rgb(226, 77, 139),
        ]
    } else {
        [
            rgb(184, 118, 0),
            rgb(0, 144, 111),
            rgb(106, 76, 226),
            rgb(216, 67, 127),
        ]
    };
    all[channel % all.len()]
}

/// How many letters of the name of a part there is room for.
const LETTERS: usize = 14;

/// What a point is called in few letters: a pin by its name, and a hole by
/// the leg that is in it.
pub(crate) fn name_of(at: Terminal, sim: &Sim) -> String {
    name_within(at, sim, LETTERS)
}

/// The same, with this many letters of the name of the part at most.
fn name_within(at: Terminal, sim: &Sim, most: usize) -> String {
    if !matches!(
        at,
        Terminal::Hole { .. } | Terminal::Rail { .. } | Terminal::Loose(_)
    ) {
        return pin_name(at);
    }
    let found = sim.opened.project.parts.iter().find_map(|part| {
        let leg = part.legs.iter().position(|leg| *leg == at)?;
        Some((part, leg))
    });
    match found {
        Some((part, leg)) => leg_name(&short(part.called(), most), part.kind.legs()[leg], leg),
        None => at.to_string(),
    }
}

fn leg_name(part: &str, name: &str, leg: usize) -> String {
    match name {
        "" => format!("{part}.{}", leg + 1),
        "-" => format!("{part} −"),
        name => format!("{part} {name}"),
    }
}

/// Whether a point is joined to 5 V or to ground: there is little to see.
fn is_power(at: Terminal, sim: &Sim) -> bool {
    let pin = sim.paths.pin(at).unwrap_or(at);
    matches!(pin, Terminal::Ground | Terminal::Five)
}

/// The pins of the board in use, and the legs that are on no pin: what there
/// is to look at.
pub(crate) fn points(sim: &Sim) -> (Vec<Terminal>, Vec<Terminal>) {
    let project = &sim.opened.project;
    let wires = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = || project.parts.iter().flat_map(|p| p.legs.iter().copied());
    let is_pin = |at: &Terminal| matches!(at, Terminal::Digital(_) | Terminal::Analog(_));
    // Those of a board that stands on the breadboard are in no end of a wire.
    let seats = project.seats_in_use().map(|(pin, _)| pin);
    let ends = wires.chain(legs()).chain(seats);
    let mut pins: Vec<Terminal> = ends.filter(is_pin).collect();
    pins.sort_unstable();
    pins.dedup();
    let is_on_pin = |at: &Terminal| is_pin(at) || project.board.pin_by(*at).is_some();
    let rest =
        legs().filter(|at| !is_on_pin(at) && !is_power(*at, sim) && sim.built.net(*at).is_some());
    (pins, rest.collect())
}

impl App {
    /// Opens the scope, on the pins that are in use when it is on nothing;
    /// or puts it away.
    pub(crate) fn toggle_scope(&mut self) {
        self.scope.open = !self.scope.open;
        self.scope.picking = None;
        let is_at_home = self.is_seeing_all();
        if self.scope.open {
            // They share the place under the bench.
            self.talk.open = false;
            if self.whole_rect.width() < crate::app::NARROW {
                self.clear_column();
                self.listed = false;
            }
            let is_gone = |sim: &Sim| sim.channels.iter().all(|c| !c.is_wired());
            if is_gone(&self.sim) {
                let (mut pins, legs) = points(&self.sim);
                if let Some(at) = self.asked.and_then(|thing| self.point_of(thing, None)) {
                    pins.retain(|pin| *pin != at);
                    pins.insert(0, at);
                } else if pins.is_empty() {
                    pins = legs;
                }
                pins.truncate(CHANNELS);
                self.sim.watch(&pins);
                self.scope.sets_itself = true;
            }
            self.scope.stale = true;
            if self.whole_rect.width() < crate::app::NARROW {
                // It is where they are.
                self.stop_choosing();
            }
        }
        self.sim.keeping = self.scope.open && !self.scope.held;
        // Opened, the bench goes to where the scope does not cover it, from
        // wherever it was being looked at.
        if is_at_home || self.scope.open {
            self.see_all();
        }
    }

    /// Puts a channel on a point: a new one, when it is one more than there
    /// are.
    fn put_channel(&mut self, channel: usize, at: Terminal) {
        let mut all: Vec<Terminal> = self.sim.channels.iter().map(|c| c.at).collect();
        if all.contains(&at) {
            return;
        }
        if let Some(place) = all.get_mut(channel) {
            let before = std::mem::replace(place, at);
            if let Some((source, _)) = &mut self.scope.trigger
                && *source == before
            {
                *source = at;
            }
        } else if all.len() < CHANNELS {
            all.push(at);
        } else {
            return;
        }
        self.sim.watch(&all);
        self.scope.stale = true;
    }

    fn remove_channel(&mut self, at: Terminal) {
        let all: Vec<Terminal> = self.sim.channels.iter().map(|c| c.at).collect();
        let all: Vec<Terminal> = all.into_iter().filter(|point| *point != at).collect();
        self.sim.watch(&all);
        self.scope.trigger.take_if(|(source, _)| *source == at);
        self.scope.stale = true;
    }

    /// The point of the circuit something on the bench is: of a part, the leg
    /// nearest to where it was touched.
    fn point_of(&self, thing: Thing, touched: Option<Pos2>) -> Option<Terminal> {
        let project = &self.sim.opened.project;
        match thing {
            Thing::Pin(at) | Thing::Hole(at) => Some(at),
            Thing::Wire(n) => project.wires.get(n).map(|wire| wire.from),
            Thing::Leg { part, leg } => project.parts.get(part)?.legs.get(leg).copied(),
            Thing::Part(n) => {
                let legs = project.parts.get(n)?.legs.iter().copied();
                let place = self.projection(self.whole_rect);
                let far = |at: &Terminal| {
                    let there = place(self.sim.scene.place(*at));
                    let far = there
                        .zip(touched)
                        .map(|((there, _), at)| there.distance(at));
                    far.unwrap_or(f32::from(u8::from(is_power(*at, &self.sim))))
                };
                legs.min_by(|a, b| far(a).total_cmp(&far(b)))
            }
            _ => None,
        }
    }

    /// Takes what was clicked on the bench as the point of a channel. Answers
    /// whether one was being pointed at.
    pub(crate) fn picked(&mut self, thing: Option<Thing>, at: Option<Pos2>) -> bool {
        let Some(channel) = self.scope.picking else {
            return false;
        };
        if let Some(at) = thing.and_then(|thing| self.point_of(thing, at)) {
            self.put_channel(channel, at);
            self.scope.picking = None;
        }
        true
    }

    /// Where each channel is, on the bench.
    pub(crate) fn probes(&self, ui: &Ui) {
        if !self.scope.open {
            return;
        }
        let t = theme::of(ui);
        let place = self.projection(ui.max_rect());
        for (n, channel) in self.sim.channels.iter().enumerate() {
            let Some((at, _)) = place(self.sim.scene.place(channel.at)) else {
                continue;
            };
            let painter = ui.painter();
            painter.circle_filled(at, 7.5, Color32::from_black_alpha(170));
            painter.circle_filled(at, 6.0, color(t, n));
            painter.circle_stroke(at, 6.0, Stroke::new(1.5, Color32::WHITE));
        }
    }

    /// How tall the scope is in a panel this wide, when there is room.
    pub(crate) fn scope_height(wide: f32) -> f32 {
        if wide - 24.0 < NARROW { 440.0 } else { 392.0 }
    }

    /// The panel.
    pub(crate) fn oscilloscope(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let now = self.now;
        self.scope.reads(&self.sim, now);
        if self.scope.sets_itself && self.scope.has_enough() {
            self.scope.set_itself(&self.sim);
        }
        self.scope.follows(&self.sim);
        self.sim.keeping = !self.scope.held;
        self.scope.measures(&self.sim, now);

        ui.set_max_height(size.y);
        glass.panel(ui, 16, 12, |ui| {
            let wide = size.x - 24.0;
            ui.set_width(wide);
            ui.spacing_mut().item_spacing.y = 0.0;
            self.scope_head(ui);
            ui.add_space(4.0);
            let is_narrow = wide < NARROW;
            let under = if is_narrow { 34.0 } else { 0.0 } + 6.0 + 30.0 + 6.0 + 102.0;
            let tall = (size.y - 24.0 - 34.0 - under).max(60.0);
            self.screen(ui, vec2(wide, tall));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                self.time_base(ui);
                theme::divider(ui);
                self.trigger(ui);
                if !is_narrow {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.tabs(ui));
                }
            });
            if is_narrow {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.set_height(30.0);
                    self.tabs(ui);
                });
            }
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(wide, 102.0), Sense::hover());
            let mut under = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            under.spacing_mut().item_spacing.y = 0.0;
            if self.scope.bus.is_some() {
                self.said_on_bus(&mut under, glass);
            } else {
                self.figures(&mut under, glass);
            }
        });
    }

    /// Its name, what it is doing, and what can be done with it.
    fn scope_head(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            let name = tr("Oscilloscope", "Osciloscópio");
            ui.label(
                egui::RichText::new(name)
                    .font(theme::bold(13.0))
                    .color(t.ink),
            );
            let wide = ui.available_width();
            ui.add_space(4.0);
            let (state, ink) = match self.scope.state {
                _ if self.scope.picking.is_some() => (
                    tr("Click a pin, hole or leg", "Clique num pino, furo ou perna"),
                    t.accent,
                ),
                State::Rolling => (tr("rolling", "correndo"), t.ink_dim),
                State::Triggered => (tr("triggered", "disparado"), t.ok),
                State::Waiting => (tr("waiting", "esperando"), t.warn),
                State::Held => (tr("held", "parado"), t.ink_dim),
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                    self.toggle_scope();
                }
                let name = tr("Cursors", "Cursores");
                let is_on = self.scope.cursors.is_some();
                if theme::drawn_button(ui, name, is_on, two_cursors).clicked() {
                    let (from, span) = (self.scope.start, signed(self.scope.span()));
                    let at = |part| from + span / 10 * part - self.scope.zero;
                    self.scope.cursors = (!is_on).then(|| [at(3), at(7)]);
                }
                let name = tr("One trigger, and hold", "Um disparo, e parar");
                let waits = self.scope.state == State::Waiting;
                let one = |painter: &Painter, middle, ink| {
                    painter.text(middle, Align2::CENTER_CENTER, "1×", theme::bold(12.0), ink);
                };
                if theme::drawn_button(ui, name, waits, one).clicked() {
                    self.arm();
                }
                let (picture, name) = if self.scope.held {
                    (icon::PLAY, tr("Go on", "Continuar"))
                } else {
                    (icon::PAUSE, tr("Hold the picture", "Parar a imagem"))
                };
                if theme::icon_button(ui, picture, name, self.scope.held).clicked() {
                    self.scope.held = !self.scope.held;
                    self.scope.armed = None;
                    self.scope.fired = None;
                }
                if self.scope.picking.is_none() {
                    ui.add_space(4.0);
                    self.instruments(ui, wide >= NARROW);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let font = theme::medium(11.5);
                    let whole = ui.painter().layout_no_wrap(state.to_owned(), font, ink);
                    if self.scope.picking.is_some() || whole.size().x <= ui.available_width() {
                        let text = egui::RichText::new(state).font(theme::medium(11.5));
                        ui.add(egui::Label::new(text.color(ink)).truncate());
                        return;
                    }
                    // Its color, where there is no room for the word.
                    let (place, light) = ui.allocate_exact_size(vec2(8.0, 30.0), Sense::hover());
                    ui.painter().circle_filled(place.center(), 3.5, ink);
                    light.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, state));
                    light.on_hover_text(state);
                });
            });
        });
    }

    /// Waits for one trigger from now on: by a channel, the first with no
    /// other said.
    fn arm(&mut self) {
        if self.scope.trigger.is_none() {
            self.scope.trigger = self.sim.channels.first().map(|c| (c.at, true));
        }
        self.scope.sets_itself = false;
        self.scope.held = false;
        self.scope.fired = None;
        let now = self.sim.built.bench.now();
        self.scope.armed = Some(now.as_ps());
    }

    /// How much time a division is, and a button that finds out.
    fn time_base(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let less = tr("Less time per division", "Menos tempo por divisão");
        if theme::drawn_button(ui, less, false, |p, at, ink| sign(p, at, ink, false)).clicked() {
            self.scope.zoom(-1, None);
        }
        let (track, _) = ui.allocate_exact_size(vec2(84.0, 28.0), Sense::hover());
        ui.painter().rect_filled(track, 8.0, t.inset);
        #[allow(clippy::cast_precision_loss)]
        let base = nominal(BASES[self.scope.base] as f64 / 1e12, "s");
        let text = format!("{base}/div");
        let center = Align2::CENTER_CENTER;
        ui.painter()
            .text(track.center(), center, text, FontId::monospace(11.5), t.ink);
        let more = tr("More time per division", "Mais tempo por divisão");
        if theme::drawn_button(ui, more, false, |p, at, ink| sign(p, at, ink, true)).clicked() {
            self.scope.zoom(1, None);
        }
        let name = tr("Set by itself", "Ajustar sozinho");
        let auto = |painter: &Painter, middle, ink| {
            painter.text(middle, center, "Auto", theme::bold(11.0), ink);
        };
        if theme::drawn_button(ui, name, false, auto).clicked() {
            self.scope.held = false;
            self.scope.set_itself(&self.sim);
        }
    }

    /// The edge that starts a picture, and on which channel.
    fn trigger(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        for up in [true, false] {
            let name = if up {
                tr("Start at a rise", "Começar numa subida")
            } else {
                tr("Start at a fall", "Começar numa descida")
            };
            let is_on = self.scope.trigger.is_some_and(|(_, rises)| rises == up);
            let clicked =
                theme::drawn_button(ui, name, is_on, |p, at, ink| step(p, at, ink, up)).clicked();
            if !clicked {
                continue;
            }
            let source = self.scope.trigger.map(|(at, _)| at);
            let source = source.or(self.sim.channels.first().map(|c| c.at));
            self.scope.trigger = source.filter(|_| !is_on).map(|at| (at, up));
            self.scope.armed = None;
            self.scope.fired = None;
            self.scope.sets_itself = false;
        }
        let Some((at, up)) = self.scope.trigger else {
            return;
        };
        let channels = &self.sim.channels;
        let Some(n) = channels.iter().position(|c| c.at == at) else {
            self.scope.trigger = None;
            return;
        };
        let hint = tr(
            "The channel it starts by: click for the next",
            "O canal que dá a partida: clique pro próximo",
        );
        let whole = name_within(at, &self.sim, usize::MAX);
        if tag(ui, color(t, n), &name_of(at, &self.sim))
            .on_hover_text(format!("{whole}\n{hint}"))
            .clicked()
        {
            let next = channels[(n + 1) % channels.len()].at;
            self.scope.trigger = Some((next, up));
            self.scope.fired = None;
        }
    }

    /// Readings, or one of the buses.
    fn tabs(&mut self, ui: &mut Ui) {
        let choices = [
            (None, tr("Readings", "Leituras")),
            (Some(Protocol::Uart), "UART"),
            (Some(Protocol::I2c), "I²C"),
            (Some(Protocol::Spi), "SPI"),
        ];
        let chosen = self.scope.bus.map(|bus| bus.protocol);
        if let Some(protocol) = theme::segmented(ui, &choices, chosen) {
            self.scope.listen(&mut self.sim, protocol);
        }
    }
}

/// A minus, or a plus.
fn sign(painter: &Painter, at: Pos2, ink: Color32, plus: bool) {
    let stroke = Stroke::new(1.6, ink);
    painter.line_segment([at - vec2(5.0, 0.0), at + vec2(5.0, 0.0)], stroke);
    if plus {
        painter.line_segment([at - vec2(0.0, 5.0), at + vec2(0.0, 5.0)], stroke);
    }
}

/// A wire that goes up, or down.
fn step(painter: &Painter, at: Pos2, ink: Color32, up: bool) {
    let y = if up { 5.0 } else { -5.0 };
    let line = vec![
        at + vec2(-7.0, y),
        at + vec2(0.0, y),
        at + vec2(0.0, -y),
        at + vec2(7.0, -y),
    ];
    painter.add(Shape::line(line, Stroke::new(1.6, ink)));
}

/// Two lines, and what is between them.
fn two_cursors(painter: &Painter, at: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    for x in [-5.5, 5.5] {
        painter.line_segment([at + vec2(x, -7.0), at + vec2(x, 7.0)], stroke);
    }
    painter.line_segment([at - vec2(3.0, 0.0), at + vec2(3.0, 0.0)], stroke);
}

/// A square wave: what opens the scope.
pub(crate) fn wave(painter: &Painter, at: Pos2, ink: Color32) {
    let corners = [
        (-8.0, 4.5),
        (-5.0, 4.5),
        (-5.0, -4.5),
        (0.0, -4.5),
        (0.0, 4.5),
        (5.0, 4.5),
        (5.0, -4.5),
        (8.0, -4.5),
    ];
    let line = corners.map(|(x, y)| at + vec2(x, y)).to_vec();
    painter.add(Shape::line(line, Stroke::new(1.6, ink)));
}

/// A name with the color of its channel, to click.
fn tag(ui: &mut Ui, color: Color32, name: &str) -> egui::Response {
    let t = theme::of(ui);
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), theme::medium(12.0), t.ink);
    let size = vec2(text.size().x + 26.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() {
        t.rule_strong
    } else {
        t.raised
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 7.0, ring, StrokeKind::Inside);
    }
    let dot = rect.left_center() + vec2(11.0, 0.0);
    ui.painter().circle_filled(dot, 4.0, color);
    let at = pos2(rect.left() + 20.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, t.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response
}

mod screen;
pub(crate) mod under;

#[cfg(test)]
mod tests;
