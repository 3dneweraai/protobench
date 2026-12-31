//! What a board wired as a project says would answer, with room for what no
//! two boards have the same: the pull-ups, the supply, the LEDs, and how each
//! switch and knob was left.

use std::{
    pin::pin,
    task::{Context, Poll, Waker},
    time::Duration,
};

use protobench_project::{Kind, Part, Project, Terminal};

use crate::{
    Answer, Heard, Plan, Simulated, Step,
    protocol::{ANALOG, PINS, SUPPLY, pin_of},
    run,
    simulated::Volts,
    ways::Ways,
};

/// The pin with an LED of the board on it: straight, on some boards, and
/// behind an amplifier that weighs nothing, on others.
const BOARD_LED: u8 = 13;

/// The longest a cable takes between an answer and what is asked next.
const LATE: Duration = Duration::from_millis(20);

/// What a digital pin should read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    Low,
    High,
    /// Either may come of a circuit that is right.
    Either,
}

impl Level {
    fn of(is_high: bool) -> Self {
        if is_high { Self::High } else { Self::Low }
    }

    fn or(self, other: Self) -> Self {
        if self == other { self } else { Self::Either }
    }

    /// The same where the LED of the board may pull it down.
    fn by_light(self) -> Self {
        self.or(Self::Low)
    }

    fn against(self, is_high: bool) -> Cost {
        match self {
            Self::Either => Cost::VAGUE,
            _ if self == Self::of(is_high) => Cost::default(),
            _ => Cost::MISS,
        }
    }
}

/// How far what a board said is from what was expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) struct Cost {
    /// How many readings are not what they should be.
    pub(crate) misses: u32,
    /// How many say nothing, for either would do. Of two that miss as much,
    /// the one that foretold more is better.
    pub(crate) vague: u32,
}

impl Cost {
    const MISS: Self = Self {
        misses: 1,
        vague: 0,
    };
    const VAGUE: Self = Self {
        misses: 0,
        vague: 1,
    };

    fn add(&mut self, other: Self) {
        self.misses += other.misses;
        self.vague += other.vague;
    }
}

type Band = (f64, f64);

/// What is expected of one step.
#[derive(Debug, Clone, PartialEq)]
struct Expected {
    /// Which have a way to 5V, where all are let go of, and, where one is to be
    /// held low, whether something is too strong for that; and which are high
    /// once it is done.
    up: [Level; PINS as usize],
    high: [Level; PINS as usize],
    /// Between which voltages A0 to A5 are, where something holds them.
    volts: [Option<Band>; 6],
    /// Between which times the pin that is pulled goes up, in halves of a
    /// microsecond.
    took: Option<Band>,
}

/// What is expected of a board, step by step.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Forecast(Vec<Expected>);

/// How much of the variety of real boards is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Care {
    /// The typical one, to tell the likely from the unlikely.
    Quick,
    /// All.
    Full,
}

impl Forecast {
    /// What the board of `project` would say, asked what `plan` asks. `None`
    /// when it makes no circuit, or one no board runs on.
    pub(crate) fn new(project: &Project, plan: &Plan, care: Care) -> Option<Self> {
        if Ways::new(project).is_short() {
            return None;
        }
        let mut all: Option<Self> = None;
        // What fills takes in more the longer the cable takes to hand things
        // over.
        let is_filled = |part: &Part| {
            matches!(
                part.kind,
                Kind::Capacitor { .. } | Kind::Electrolytic { .. }
            )
        };
        let late = plan.later(LATE);
        for (n, variant) in variants(project, care).iter().enumerate() {
            let is_late = n % 2 == 1 && project.parts.iter().any(is_filled);
            let one = Self::of_one(variant, if is_late { &late } else { plan })?;
            all = Some(match all {
                None => one,
                Some(all) => {
                    let both = all.0.into_iter().zip(&one.0);
                    Self(both.map(|(all, one)| all.or(one)).collect())
                }
            });
        }
        all
    }

    /// The same of one board, with nothing about it left open.
    fn of_one(project: &Project, plan: &Plan) -> Option<Self> {
        let ways = Ways::new(project);
        let spare = ways.is_used(BOARD_LED).then(|| spare(&ways)).flatten();
        let looks = match spare {
            None => look(project, plan)?,
            // What is on pin 13 is tried on a pin with nothing of its own.
            Some(spare) => {
                // Of a board that stands on the breadboard, what is on it is
                // beside it.
                let place = |n| project.board.seat(pin_of(n)).unwrap_or(pin_of(n));
                let to = project.plug(pin_of(spare))?;
                let there = |at: Terminal| {
                    if at.is_joined_to(place(BOARD_LED)) {
                        to
                    } else {
                        at
                    }
                };
                let mut moved = project.clone();
                for part in &mut moved.parts {
                    part.legs.iter_mut().for_each(|leg| *leg = there(*leg));
                }
                for wire in &mut moved.wires {
                    (wire.from, wire.to) = (there(wire.from), there(wire.to));
                }
                let swapped = Swap(spare);
                let looks = look(&moved, &swapped.plan(plan))?;
                looks.into_iter().map(|look| swapped.look(look)).collect()
            }
        };
        let is_open = ways.is_used(BOARD_LED) && spare.is_none();
        let expected = looks.iter().zip(plan.steps());
        let expected = expected.map(|(look, step)| expect(*step, look, &ways, is_open));
        Some(Self(expected.collect()))
    }

    /// How far a board is from it.
    pub(crate) fn against(&self, heard: &Heard) -> Cost {
        let mut cost = Cost::default();
        self.each(heard, |_, one| cost.add(one));
        cost
    }

    /// The pins that say something they should not, in order.
    pub(crate) fn missed(&self, heard: &Heard) -> Vec<u8> {
        let mut all = Vec::new();
        self.each(heard, |pin, cost| {
            if cost.misses > 0 {
                all.push(pin);
            }
        });
        all.sort_unstable();
        all.dedup();
        all
    }

    fn each(&self, heard: &Heard, mut tell: impl FnMut(u8, Cost)) {
        for (expected, (step, answer)) in self.0.iter().zip(heard.answers()) {
            let step = *step;
            match (step, answer) {
                (Step::Rest, Answer::Rest(up)) => {
                    for (n, level) in (0..).zip(expected.up) {
                        tell(n, level.against(up >> n & 1 == 1));
                    }
                }
                // It says which have a way to 5V too, which was told already:
                // but that this one was not held is of its own.
                (Step::Hold(n), Answer::Strong(_)) => {
                    tell(n, expected.up[usize::from(n)].against(true));
                }
                (_, Answer::Seen(seen)) => {
                    if let Step::Hold(n) = step {
                        tell(n, expected.up[usize::from(n)].against(false));
                    }
                    for (n, level) in (0..).zip(expected.high) {
                        tell(n, level.against(seen.high >> n & 1 == 1));
                    }
                    for (n, band) in expected.volts.iter().enumerate() {
                        let volts = seen.volts(n);
                        let pin = ANALOG + u8::try_from(n).unwrap_or_default();
                        tell(pin, within(*band, volts));
                    }
                    if let (Step::Pull(n), Some(took)) = (step, seen.took) {
                        tell(n, within(expected.took, f64::from(took)));
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether no board that answers as this one would also be one of `other`.
    pub(crate) fn is_apart_from(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| {
            let levels = a.up.iter().chain(&a.high).zip(b.up.iter().chain(&b.high));
            let mut levels = levels.map(|(a, b)| (*a, *b));
            let bands = a.volts.iter().chain([&a.took]);
            let mut bands = bands.zip(b.volts.iter().chain([&b.took]));
            levels.any(|pair| matches!(pair, (Level::Low, Level::High) | (Level::High, Level::Low)))
                || bands.any(|pair| match pair {
                    (Some(a), Some(b)) => a.1 < b.0 || b.1 < a.0,
                    _ => false,
                })
        })
    }
}

fn within(band: Option<Band>, value: f64) -> Cost {
    match band {
        None => Cost::VAGUE,
        Some((low, high)) if (low..=high).contains(&value) => Cost::default(),
        Some(_) => Cost::MISS,
    }
}

impl Expected {
    /// What is expected of a board that is one or the other.
    fn or(mut self, other: &Self) -> Self {
        let levels = self.up.iter_mut().zip(&other.up);
        for (level, other) in levels.chain(self.high.iter_mut().zip(&other.high)) {
            *level = level.or(*other);
        }
        let bands = self.volts.iter_mut().zip(&other.volts);
        for (band, other) in bands.chain([(&mut self.took, &other.took)]) {
            *band = match (*band, *other) {
                (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                _ => None,
            };
        }
        self
    }
}

/// What the simulated board said in a step, and the voltages behind it.
#[derive(Debug, Clone)]
struct Look {
    answer: Answer,
    volts: Volts,
}

/// Has a simulated board go through the plan.
fn look(project: &Project, plan: &Plan) -> Option<Vec<Look>> {
    let mut board = Simulated::new(project)?;
    let heard = {
        let test = pin!(run(&mut board, plan, |_, _| {}));
        // It never waits for anything: its time is counted.
        match test.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(heard) => heard.ok()?,
            Poll::Pending => return None,
        }
    };
    // The last line is of when it let go of everything.
    let then = board.then();
    let first = then.len().checked_sub(heard.answers().len() + 1)?;
    let looks = heard.answers().iter().zip(then.get(first..)?);
    let looks = looks.map(|((_, answer), volts)| Look {
        answer: *answer,
        volts: *volts,
    });
    Some(looks.collect())
}

/// A pin with nothing on it, for what is on pin 13.
fn spare(ways: &Ways) -> Option<u8> {
    (2..BOARD_LED).find(|n| !ways.is_used(*n))
}

/// Pin 13 in the place of another, and that one in its.
#[derive(Debug, Clone, Copy)]
struct Swap(u8);

impl Swap {
    fn pin(self, n: u8) -> u8 {
        match n {
            BOARD_LED => self.0,
            n if n == self.0 => BOARD_LED,
            n => n,
        }
    }

    fn set(self, set: u32) -> u32 {
        let pins = (0..PINS).filter(|n| set >> n & 1 == 1);
        pins.fold(0, |all, n| all | 1 << self.pin(n))
    }

    fn plan(self, plan: &Plan) -> Plan {
        let step = |step: &Step| match *step {
            Step::Rest => Step::Rest,
            Step::Pull(n) => Step::Pull(self.pin(n)),
            Step::Hold(n) => Step::Hold(self.pin(n)),
            Step::Shine(n) => Step::Shine(self.pin(n)),
        };
        plan.changed(self.set(plan.low), plan.steps().iter().map(step).collect())
    }

    fn look(self, mut look: Look) -> Look {
        look.volts.swap(usize::from(BOARD_LED), usize::from(self.0));
        look.answer = match look.answer {
            Answer::Rest(up) => Answer::Rest(self.set(up)),
            Answer::Strong(up) => Answer::Strong(self.set(up)),
            Answer::Seen(mut seen) => {
                (seen.up, seen.high) = (self.set(seen.up), self.set(seen.high));
                Answer::Seen(seen)
            }
            other => other,
        };
        look
    }
}

/// How far a voltage of a real board may be from the simulated one: its
/// supply and its converter, and, where an LED holds it, which one it is.
fn around(volts: f64) -> Band {
    let (mut low, mut high) = (volts - 0.12, volts + 0.12);
    if (0.9..3.2).contains(&volts) {
        low -= 0.2;
        high += 0.35;
    }
    (low, high)
}

/// What a pin reads at a voltage. Each step starts with all of them low, and
/// one that is low stays so until it is past 2.6 V, on a chip at 5 V.
fn reads((low, high): Band) -> Level {
    if high <= 2.2 {
        Level::Low
    } else if low >= 3.0 {
        Level::High
    } else {
        Level::Either
    }
}

/// What a step makes of each pin, from what the simulated board did.
/// `is_open` when what is on pin 13 could not be told from its own LED.
fn expect(step: Step, look: &Look, ways: &Ways, is_open: bool) -> Expected {
    let (up, seen) = match look.answer {
        Answer::Rest(up) | Answer::Strong(up) => (up, None),
        Answer::Seen(seen) => (seen.up, Some(seen)),
        _ => (0, None),
    };
    let pulled = match step {
        Step::Pull(n) => Some(n),
        _ => None,
    };
    // The LED of the board may weigh on what is up, and only pulls down.
    let with_light = ways.joined_to(BOARD_LED);
    let is_light = |n: u8| with_light >> n & 1 == 1;
    // Whether something settles what a pin is at, and it is known what.
    let is_known = |n: u8| {
        let is_own = pulled == Some(n) || step == Step::Rest;
        let is_sure = !ways.is_fickle(n) && (is_own || !ways.is_pushed(n));
        let asks = pulled.is_some_and(|n| ways.asks(n));
        is_sure && !(asks && ways.is_pushed(n)) && !(is_open && is_light(n))
    };
    let level = |n: u8, bit: bool| {
        let at = usize::from(n);
        let is_held = match step {
            Step::Hold(_) => true,
            _ => ways.is_held(n, pulled),
        };
        let level = if !is_known(n) {
            Level::Either
        } else if !ways.is_used(n) {
            match step {
                Step::Hold(held) => Level::of(held != n),
                _ if pulled == Some(n) => Level::High,
                // It was left low, with nothing on it: it is no news.
                _ => Level::Either,
            }
        } else if let (true, Some(volts)) = (is_held, look.volts[at]) {
            let reads = reads(around(volts));
            // What has not come to rest yet is told by both.
            reads.or(Level::of(bit))
        } else {
            Level::Either
        };
        if is_light(n) { level.by_light() } else { level }
    };
    let mut expected = Expected {
        up: [Level::Either; PINS as usize],
        high: [Level::Either; PINS as usize],
        volts: [None; 6],
        took: None,
    };
    if step == Step::Rest {
        for (n, there) in (2..).zip(expected.up.iter_mut().skip(2)) {
            // With nothing to pull it up, a pin that was low stays so.
            let is_left = is_known(n) && !(ways.is_used(n) && ways.is_held(n, None));
            *there = if is_left {
                Level::Low
            } else {
                level(n, up >> n & 1 == 1)
            };
        }
        return expected;
    }
    if let Step::Hold(n) = step {
        // What a capacitor keeps can be too strong as well, for a while.
        expected.up[usize::from(n)] = Level::of(seen.is_none());
    }
    let Some(seen) = seen else {
        return expected;
    };
    for (n, high) in (2..).zip(expected.high.iter_mut().skip(2)) {
        *high = level(n, seen.high >> n & 1 == 1);
    }
    for (n, band) in (ANALOG..).zip(&mut expected.volts) {
        let is_pulled = pulled == Some(n) || matches!(step, Step::Hold(held) if held != n);
        let is_held = is_pulled || ways.is_held(n, pulled);
        let volts = if ways.is_used(n) {
            look.volts[usize::from(n)]
        } else {
            is_pulled.then_some(SUPPLY)
        };
        let measured = seen.volts(usize::from(n - ANALOG));
        *band = volts
            .filter(|_| is_held && is_known(n) && !is_light(n))
            .map(|volts| {
                // It is measured a little before, and may still be on its way.
                let (then, now) = (around(measured), around(volts));
                (then.0.min(now.0), then.1.max(now.1))
            });
    }
    if let (Some(n), Some(took)) = (pulled, seen.took)
        && !is_light(n)
    {
        let took = f64::from(took);
        // What is only the wires is over in a few microseconds.
        expected.took = Some((took / 4.0 - 20.0, took * 4.0 + 40.0));
    }
    expected
}

/// The same project on tables that are all right: its resistances against a
/// pull-up that is anything from 20 to 50 kΩ, and each switch, knob and sensor
/// at one end and at the other.
fn variants(project: &Project, care: Care) -> Vec<Project> {
    let mut all = vec![project.clone()];
    if care == Care::Quick {
        return all;
    }
    let is_free = |kind: Kind| set(kind, true) != set(kind, false);
    let count = project
        .parts
        .iter()
        .filter(|part| is_free(part.kind))
        .count();
    for turn in 0..if count > 1 { 4 } else { 2 } {
        // All to one side, all to the other, and by turns.
        let side = |part: usize| match turn {
            0 => true,
            1 => false,
            2 => part.is_multiple_of(2),
            _ => !part.is_multiple_of(2),
        };
        // The pull-up at 20 kΩ and at 50 kΩ.
        let scale = if turn == 0 || turn == 2 {
            35.0 / 20.0
        } else {
            35.0 / 50.0
        };
        let mut one = project.clone();
        let mut seen = 0;
        for part in &mut one.parts {
            let kind = set(part.kind, side(seen));
            if is_free(part.kind) {
                seen += 1;
            }
            part.kind = scaled(kind, scale);
        }
        all.push(one);
    }
    all
}

/// A part a hand or the air changes, all the way to one side.
pub(crate) fn set(kind: Kind, side: bool) -> Kind {
    let share = if side { 0.98 } else { 0.02 };
    match kind {
        Kind::Switch { .. } => Kind::Switch { closed: side },
        Kind::Potentiometer { ohms, .. } => Kind::Potentiometer { ohms, turn: share },
        Kind::LightSensor { .. } => Kind::LightSensor { light: share },
        Kind::TemperatureSensor { .. } => Kind::TemperatureSensor {
            celsius: if side { 60.0 } else { -10.0 },
        },
        Kind::MotionSensor { .. } => Kind::MotionSensor { moving: side },
        other => other,
    }
}

/// The parts as a pull-up that is `scale` times stronger feels them: a
/// capacitor fills sooner, or later, and by a fifth more, which is what they
/// are off by.
pub(crate) fn scaled(kind: Kind, scale: f64) -> Kind {
    let farads = |farads: f64| farads / scale * if scale > 1.0 { 0.8 } else { 1.2 };
    match kind {
        Kind::Capacitor { farads: some } => Kind::Capacitor {
            farads: farads(some),
        },
        Kind::Electrolytic { farads: some } => Kind::Electrolytic {
            farads: farads(some),
        },
        Kind::Resistor { ohms } => Kind::Resistor { ohms: ohms * scale },
        Kind::Potentiometer { ohms, turn } => Kind::Potentiometer {
            ohms: ohms * scale,
            turn,
        },
        other => other,
    }
}
