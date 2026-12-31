mod rewind;
mod tape;

pub(crate) use tape::Acts;
pub use tape::{Act, Found, Look, Past, Search, Sought};

use std::{collections::HashMap, fmt};

use protobench_contracts::{
    Ampere, DiodeModel, Element, Engine, Farad, Hertz, NodeId, Ohm, PinId, Span, Time,
    TransistorModel, Volt,
};
use protobench_core::{Bench, BenchError, EngineId, NetId, PartId, ProbeId};
use protobench_engine_avr::{Atmega328p, FlashError, pb, pc, pd};
use protobench_parts::{
    Asked, Dht, Dial, Ear, Framing, I2c, Keys, Knob, Lcd, Line, Load, Motion, Oled, Panel, Pixels,
    Ranger, Screen, ServoEar, ShiftRegister, Sort, Strip, Tone, UsbSerial,
};

use crate::{Kind, LedColor, Part, Project, Terminal, harm::Harms, heed::Heeds, kind::SHIFTED};

/// The board's crystal.
const CLOCK: u64 = 16_000_000;
const SUPPLY: Volt = Volt(5.0);
/// From the regulator or the ground plane to a header.
const RAIL: Ohm = Ohm(0.05);
/// A button's contact, closed and open.
const CLOSED: Ohm = Ohm(0.1);
const OPEN: Ohm = Ohm(1e10);
/// The board's own LED, on pin 13, and its resistor.
const BOARD_LED: LedColor = LedColor::Yellow;
const BOARD_LED_RESISTOR: Ohm = Ohm(1_000.0);

/// A project ready to run.
#[derive(Debug)]
pub struct Built {
    /// The bench.
    pub bench: Bench,
    /// The board's microcontroller.
    pub chip: EngineId,
    /// The LED soldered to the board.
    pub board_led: PartId,
    /// The board's serial port, as the computer at the other end of its USB
    /// cable has it: what the program prints, and a way to type to it.
    pub serial: Line,
    /// Each part of the project, in its order.
    parts: Vec<Made>,
    nets: HashMap<Terminal, NetId>,
    /// The pins of the chip something is plugged into.
    pins: Vec<(Terminal, PinId)>,
    /// The watches on all of it.
    pub(crate) heeds: Heeds,
    /// How hot all of it is.
    pub(crate) harms: Harms,
    /// What feeds the 5 V of the board.
    supply: EngineId,
    /// What it remembers of its run, when it was asked to.
    tape: Option<Box<tape::Tape>>,
    /// All that was done to it since the power came, when it was asked to.
    log: Option<Box<tape::Log>>,
    /// What is inside each generator of the project, in its order.
    pub(crate) generators: Vec<EngineId>,
}

/// A part on the bench.
#[derive(Debug)]
struct Made {
    kind: Kind,
    /// Each of its branches. A transistor is one, and its second branch is the
    /// current into its base.
    branches: Vec<PartId>,
    /// What a person sets on a module, or what a servo was told.
    dial: Option<Dial>,
    /// The second thing a person sets, on a module that has two: how damp
    /// the air is.
    second: Option<Dial>,
    /// What went on on the wire of a sensor that is asked.
    asked: Option<Asked>,
    /// The knob of an encoder: where it is, and where a hand takes it.
    knob: Option<Knob>,
    /// The keys of a keypad that are held.
    keys: Option<Keys>,
    /// Whether a button is held.
    is_held: bool,
    /// Whether it burned, and lets nothing through.
    is_burnt: bool,
    /// What each of its legs is on.
    legs: Vec<NetId>,
    /// What drives its legs, if anything does.
    engine: Option<EngineId>,
    moves: Moves,
    /// The glass of a display, and whether the light behind it was on when
    /// last looked at.
    screen: Option<(Screen, bool)>,
    /// The glass of a display of dots that shine, and what it took when last
    /// looked at.
    panel: Option<(Panel, f64)>,
    /// The lights of a strip, and what they took when last looked at.
    pixels: Option<(Pixels, f64)>,
    /// What a buzzer with no oscillator of its own is given to sound with.
    tone: Option<Tone>,
}

/// What moves in a part, for whoever draws it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Moves {
    /// Where a servo, a propeller or the knob of an encoder is, in degrees.
    /// A propeller goes around, and so does the knob, clockwise.
    pub angle: f64,
    /// Between 0 and 1, how much of the voltage a motor makes against what
    /// feeds it: how fast it turns.
    spin: f64,
    /// Whether a relay is pulled.
    pub is_pulled: bool,
}

impl Moves {
    /// How fast a motor turns, from 0, stopped, to 1.
    pub fn speed(&self) -> f64 {
        self.spin / FULL_SPIN
    }
}

/// How often what moves is looked at.
const TICK: Span = Span::from_ms(1);
/// The windings of the motor, and how much of the voltage it gives back at full
/// speed: 250 mA to start and 70 mA to go on, at 5 V.
const WINDING: f64 = 20.0;
const FULL_SPIN: f64 = 0.72;
/// Seconds it takes to get up to speed, and turns a second at 5 V.
const INERTIA: f64 = 0.12;
const TURNS: f64 = 6.0;
/// A servo holding still, and moving.
const HOLDING: Ohm = Ohm(500.0);
const SLEWING: Ohm = Ohm(28.0);
/// Degrees a second: 60° in 0.12 s.
const SLEW: f64 = 500.0;
/// The coil of the relay, and the voltages it pulls and lets go at.
const COIL: Ohm = Ohm(70.0);
const PULLS: f64 = 3.5;
const LETS_GO: f64 = 1.0;
/// What a display takes with the light behind it on, about 22 mA, and with it
/// off, 2 mA; and each resistor that pulls its bus up.
const LCD_LIT: Ohm = Ohm(230.0);
const LCD_DARK: Ohm = Ohm(2_500.0);
const PULL_UP: Ohm = Ohm(4_700.0);
/// What a display of dots that shine takes at 5 V, in amperes: asleep, on
/// with nothing lit, and for all its dots at their brightest on top of that.
const OLED_ASLEEP: f64 = 100e-6;
const OLED_ON: f64 = 1.5e-3;
const OLED_ALL: f64 = 22e-3;
/// What the sensors of temperature and humidity take while they measure:
/// 0.5 mA the DHT11, and 1.5 mA the DHT22.
const DHT11: Ohm = Ohm(10_000.0);
const DHT22: Ohm = Ohm(3_300.0);
/// Each resistor that pulls a contact of an encoder up, on its module.
const KNOB_PULL_UP: Ohm = Ohm(10_000.0);
/// What a shift register takes for itself: 50 µA at 5 V.
const QUIESCENT: Ohm = Ohm(100e3);

impl Built {
    /// The net a terminal is on. `None` when nothing is plugged in there.
    pub fn net(&self, terminal: Terminal) -> Option<NetId> {
        self.nets.get(&strip(terminal)).copied()
    }

    /// Watches a terminal from now on, for [`Bench::seen`] to tell what its
    /// voltage did. A pin of the chip can be watched with nothing plugged into
    /// it; `None` for a hole nothing is plugged in.
    pub fn watch(&mut self, terminal: Terminal) -> Option<ProbeId> {
        if let Some(net) = self.net(terminal) {
            return self.bench.watch_net(net).ok();
        }
        let pin = chip_pin(terminal)?;
        self.bench.watch_pin(self.chip, pin).ok()
    }

    /// What the 5 V of the board gives now to all that is joined to it, in
    /// amperes.
    pub(crate) fn supplied(&self) -> f64 {
        let given = self.bench.current(self.supply, Load::PIN);
        given.map_or(0.0, |i| i.0)
    }

    /// What a pin of the board gives now, in amperes: less than zero when it
    /// takes it in.
    pub(crate) fn given_by(&self, pin: Terminal) -> f64 {
        let given = chip_pin(pin).and_then(|pin| self.bench.current(self.chip, pin));
        given.map_or(0.0, |i| i.0)
    }

    /// The board's microcontroller, to look inside it.
    pub fn avr(&self) -> Option<&Atmega328p> {
        self.bench.engine(self.chip)
    }

    /// The same, to tell it where to stop.
    pub fn avr_mut(&mut self) -> Option<&mut Atmega328p> {
        self.bench.engine_mut(self.chip)
    }

    /// Runs until the chip has done one instruction, or gone into the
    /// interrupt that comes before it. One that sleeps is waited for, until
    /// it wakes or `most` is over. A stop where it is now is passed.
    pub fn step(&mut self, most: Span) -> Result<(), BenchError> {
        let cycles = |built: &Self| built.avr().map(Atmega328p::cycles);
        if let Some(chip) = self.avr_mut() {
            chip.pass_stop();
        }
        let (before, until) = (cycles(self), self.bench.now() + most);
        while cycles(self) == before && self.bench.now() < until {
            // A timer may move a pin before the instruction is over.
            let next = self.avr().and_then(Engine::next_event);
            let next = next.map_or(until, |at| at.min(until));
            if next > self.bench.now() {
                self.run_until(next)?;
            } else {
                self.run_until(self.bench.now())?;
            }
        }
        Ok(())
    }

    /// Runs until `deadline`, or until the chip stops. Answers too whether the
    /// last it did was at the very instant it was at already.
    fn advance(&mut self, deadline: Time) -> (bool, Result<(), BenchError>) {
        let moves = |made: &Made| {
            matches!(
                made.kind,
                Kind::Servo
                    | Kind::Motor
                    | Kind::Relay
                    | Kind::Lcd
                    | Kind::Oled
                    | Kind::Encoder { .. }
                    | Kind::Ws2812
            )
        };
        // At the instant it is at already nothing moves, and what there is to
        // do there is done all the same.
        if deadline <= self.bench.now() || !self.parts.iter().any(moves) {
            let from = self.bench.now();
            let ran = self.bench.run_until(deadline);
            return (self.bench.now() == from, ran);
        }
        while self.bench.now() < deadline {
            let from = self.bench.now();
            let to = (from + TICK).min(deadline);
            let ran = self.bench.run_until(to);
            if !matches!(ran, Ok(()) | Err(BenchError::Paused)) {
                return (false, ran);
            }
            // What moves went on for as long as there was.
            let to = self.bench.now();
            if to == from {
                return (true, ran);
            }
            let mut parts = 0..self.parts.len();
            let ticked = parts.try_for_each(|part| self.tick(part, to - from));
            if ticked.is_err() || ran.is_err() {
                return (false, ticked.and(ran));
            }
        }
        (false, Ok(()))
    }

    fn tick(&mut self, part: usize, span: Span) -> Result<(), BenchError> {
        let seconds = span.as_secs_f64();
        let volts = self.voltage(part);
        let made = &mut self.parts[part];
        let first = made.branches[0];
        match made.kind {
            Kind::Servo => {
                let told = made.dial.as_ref().map_or(0.0, Dial::get);
                let way = told - made.moves.angle;
                let is_moving = volts > 4.0 && way.abs() > 0.5;
                if is_moving {
                    made.moves.angle += way.clamp(-SLEW * seconds, SLEW * seconds);
                }
                let load = if is_moving { SLEWING } else { HOLDING };
                self.bench.set_resistance(first, load)
            }
            Kind::Motor => {
                let goal = if volts.abs() > 0.3 { FULL_SPIN } else { 0.0 };
                let before = made.moves.spin;
                let spin = before + (goal - before) * (seconds / INERTIA).min(1.0);
                made.moves.spin = spin;
                let turns = volts / 5.0 * spin / FULL_SPIN * TURNS;
                made.moves.angle = (made.moves.angle + turns * seconds * 360.0).rem_euclid(360.0);
                // Not for a hair of a change: each one solves the circuit.
                if (spin - before).abs() < 1e-4 {
                    return Ok(());
                }
                self.bench
                    .set_resistance(first, Ohm(WINDING / (1.0 - spin)))
            }
            Kind::Relay => {
                let pulls = if made.moves.is_pulled { LETS_GO } else { PULLS };
                let is_pulled = volts.abs() > pulls;
                if is_pulled == made.moves.is_pulled {
                    return Ok(());
                }
                made.moves.is_pulled = is_pulled;
                let [_, closed, open] = made.branches[..] else {
                    return Ok(());
                };
                let contact = |on| if on { CLOSED } else { OPEN };
                self.bench.set_resistance(closed, contact(!is_pulled))?;
                self.bench.set_resistance(open, contact(is_pulled))
            }
            Kind::Encoder { .. } => {
                let Some(knob) = &mut made.knob else {
                    return Ok(());
                };
                if !knob.pass(span) {
                    return Ok(());
                }
                made.moves.angle = knob.degrees();
                let [closes_a, closes_b] = knob.contacts();
                let [_, _, a, b, _] = made.branches[..] else {
                    return Ok(());
                };
                let contact = |on| if on { CLOSED } else { OPEN };
                self.bench.set_resistance(a, contact(closes_a))?;
                self.bench.set_resistance(b, contact(closes_b))
            }
            Kind::Lcd => {
                let Some((screen, was_lit)) = &mut made.screen else {
                    return Ok(());
                };
                let is_lit = screen.is_lit();
                if is_lit == std::mem::replace(was_lit, is_lit) {
                    return Ok(());
                }
                let takes = if is_lit { LCD_LIT } else { LCD_DARK };
                self.bench.set_resistance(first, takes)
            }
            Kind::Oled => {
                let Some((panel, took)) = &mut made.panel else {
                    return Ok(());
                };
                let takes = oled_takes(panel);
                // Not for a hair of a change: each one solves the circuit.
                if (takes - *took).abs() < 20e-6 {
                    return Ok(());
                }
                *took = takes;
                self.bench.set_resistance(first, Ohm(SUPPLY.0 / takes))
            }
            Kind::Ws2812 => {
                let Some((pixels, took)) = &mut made.pixels else {
                    return Ok(());
                };
                let takes = pixels.amperes();
                if (takes - *took).abs() < 20e-6 {
                    return Ok(());
                }
                *took = takes;
                self.bench.set_resistance(first, Ohm(SUPPLY.0 / takes))
            }
            _ => Ok(()),
        }
    }

    /// The current of each way through a part now, in the order of
    /// [`Kind::branches`].
    pub fn currents(&self, part: usize) -> Vec<f64> {
        let Some(made) = self.parts.get(part) else {
            return Vec::new();
        };
        let amps = |id| self.bench.part_current(id).map_or(0.0, |i| i.0);
        let mut all: Vec<f64> = made.branches.iter().map(|id| amps(*id)).collect();
        if made.kind == Kind::Transistor {
            let base = self.bench.base_current(made.branches[0]);
            all.push(base.map_or(0.0, |i| i.0));
        }
        if let (Kind::ShiftRegister, Some(engine)) = (made.kind, made.engine) {
            // What it gives a pin comes in by VCC; what it takes leaves by GND.
            let given = |pin| self.bench.current(engine, pin).map_or(0.0, |i| i.0);
            let given = SHIFTED.map(given);
            all.extend(given.map(|i| i.max(0.0)));
            all.extend(given.map(|i| (-i).max(0.0)));
        }
        all
    }

    /// The current of a part now: that of its first branch, or of all its
    /// lights, or all a chip takes in.
    pub fn current(&self, part: usize) -> f64 {
        let all = self.currents(part);
        let count = self.parts.get(part).map_or(1, |made| made.kind.taking());
        all.iter().take(count).sum()
    }

    /// The most current any branch with a limit takes now.
    pub fn worst(&self, part: usize) -> f64 {
        let Some(made) = self.parts.get(part) else {
            return 0.0;
        };
        let all = self.currents(part);
        let count = match made.kind {
            // Any of its outputs.
            Kind::ShiftRegister => all.len(),
            kind => kind.lights().max(1),
        };
        all.iter()
            .take(count)
            .fold(0.0, |most, i| most.max(i.abs()))
    }

    /// The voltage across a part now: across its first branch.
    pub fn voltage(&self, part: usize) -> f64 {
        let first = self.parts.get(part).map(|made| made.branches[0]);
        let volts = first.and_then(|first| self.bench.part_voltage(first));
        volts.map_or(0.0, |v| v.0)
    }

    /// The charge that went through each branch of a part since the start: over a
    /// stretch of time it gives the average current, with every pulse in it,
    /// however short.
    ///
    /// `None` for the base of a transistor, which nobody counts: take its
    /// current now.
    pub fn branch_charges(&self, part: usize) -> Vec<Option<f64>> {
        let Some(made) = self.parts.get(part) else {
            return Vec::new();
        };
        let charge = |id: &PartId| self.bench.usage(*id).map(|u| u.charge.0);
        let mut all: Vec<_> = made.branches.iter().map(charge).collect();
        all.resize(made.kind.branches().len(), None);
        all
    }

    /// The voltage across a part, added up since the start, in volts times
    /// seconds: over a stretch of time it gives the average of what
    /// [`Built::voltage`] tells of an instant.
    pub fn volt_seconds(&self, part: usize) -> f64 {
        let first = self.parts.get(part).map(|made| made.branches[0]);
        let usage = first.and_then(|first| self.bench.usage(first));
        usage.map_or(0.0, |usage| usage.volt_seconds)
    }

    /// The charge that went through each light of a part since the start.
    pub fn charges(&self, part: usize) -> Vec<f64> {
        let Some(made) = self.parts.get(part) else {
            return Vec::new();
        };
        let lights = made.branches.iter().take(made.kind.lights());
        let charge = |id: &PartId| self.bench.usage(*id).map_or(0.0, |u| u.charge.0);
        lights.map(charge).collect()
    }

    /// How many parts there are.
    pub(crate) fn part_count(&self) -> usize {
        self.parts.len()
    }

    /// How many legs a part has.
    pub(crate) fn leg_count(&self, part: usize) -> usize {
        self.parts.get(part).map_or(0, |made| made.legs.len())
    }

    /// The voltage of a leg of a part now. `None` while nothing holds it.
    pub(crate) fn leg_voltage(&self, part: usize, leg: usize) -> Option<f64> {
        let net = self.parts.get(part)?.legs.get(leg)?;
        self.bench.voltage(*net).map(|volts| volts.0)
    }

    /// What goes into the base of a transistor now, in amperes.
    pub(crate) fn base(&self, part: usize) -> f64 {
        let made = self.parts.get(part);
        let made = made.filter(|made| made.kind == Kind::Transistor);
        let base = made.and_then(|made| self.bench.base_current(*made.branches.first()?));
        base.map_or(0.0, |i| i.0)
    }

    /// Whether a part is closed now: a button or a key held, a switch left so,
    /// a relay pulled, or a motion sensor that sees something.
    pub(crate) fn is_closed(&self, part: usize) -> bool {
        let Some(made) = self.parts.get(part) else {
            return false;
        };
        match made.kind {
            Kind::Switch { closed } => closed,
            Kind::Relay => made.moves.is_pulled,
            Kind::Keypad => made.keys.is_some_and(|keys| keys.held().next().is_some()),
            Kind::MotionSensor { .. } => self.leg_voltage(part, 1).is_some_and(|v| v > 2.5),
            _ => made.is_held,
        }
    }

    /// Whether a button, or the one of an encoder, is held down.
    pub fn is_held(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|made| made.is_held)
    }

    /// What moves in a part.
    pub fn moves(&self, part: usize) -> Moves {
        self.parts
            .get(part)
            .map_or_else(Moves::default, |m| m.moves)
    }

    /// The glass of a display: what it shows now.
    pub fn screen(&self, part: usize) -> Option<&Screen> {
        let (screen, _) = self.parts.get(part)?.screen.as_ref()?;
        Some(screen)
    }

    /// What went on on the wire of a sensor that is asked: how often it
    /// answered, and how often it could not.
    pub fn asked(&self, part: usize) -> Option<&Asked> {
        self.parts.get(part)?.asked.as_ref()
    }

    /// The keys of a keypad that are held down.
    pub fn keys(&self, part: usize) -> Option<Keys> {
        self.parts.get(part)?.keys
    }

    fn push_key(&mut self, part: usize, key: usize, pressed: bool) -> Result<(), BenchError> {
        let made = self.parts.get_mut(part).ok_or(BenchError::UnknownPin)?;
        let (Some(keys), Some(branch)) = (&mut made.keys, made.branches.get(key).copied()) else {
            return Err(BenchError::UnknownPin);
        };
        if !keys.press(key, pressed) {
            return Ok(());
        }
        let to = if pressed { Keys::CONTACT } else { OPEN };
        self.bench.set_resistance(branch, to)
    }

    /// The knob of an encoder: where it is, and whether it is turning.
    pub fn knob(&self, part: usize) -> Option<&Knob> {
        self.parts.get(part)?.knob.as_ref()
    }

    /// The glass of a display of dots that shine: what it shows now.
    pub fn panel(&self, part: usize) -> Option<&Panel> {
        let (panel, _) = self.parts.get(part)?.panel.as_ref()?;
        Some(panel)
    }

    /// The lights of a strip: what each shows now.
    pub fn pixels(&self, part: usize) -> Option<&Pixels> {
        let (pixels, _) = self.parts.get(part)?.pixels.as_ref()?;
        Some(pixels)
    }

    /// The note a passive buzzer is given: how the voltage across it goes up
    /// and down.
    pub fn tone(&self, part: usize) -> Option<&Tone> {
        self.parts.get(part)?.tone.as_ref()
    }

    /// The pin of the chip that gives or takes the most current now.
    pub fn busiest_pin(&self) -> Option<(Terminal, f64)> {
        let pins = self.pins.iter().map(|&(terminal, pin)| {
            let current = self.bench.current(self.chip, pin);
            (terminal, current.map_or(0.0, |i| i.0.abs()))
        });
        pins.max_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn push(&mut self, button: usize, pressed: bool) -> Result<(), BenchError> {
        let to = if pressed { CLOSED } else { OPEN };
        let button = self.parts.get_mut(button).ok_or(BenchError::UnknownPin)?;
        // The button of an encoder comes after its contacts.
        let branch = usize::from(matches!(button.kind, Kind::Encoder { .. })) * 4;
        let branch = button.branches.get(branch).copied();
        let branch = branch.ok_or(BenchError::UnknownPin)?;
        button.is_held = pressed;
        self.bench.set_resistance(branch, to)
    }

    /// Lets nothing through a part any more, or puts another in its place.
    /// Whether nothing goes through it is the answer.
    fn open(&mut self, part: usize, is_open: bool) -> Result<bool, BenchError> {
        let made = self.parts.get_mut(part).ok_or(BenchError::UnknownPin)?;
        if made.engine.is_some() {
            return Ok(false);
        }
        made.is_burnt = is_open;
        for branch in made.branches.clone() {
            self.bench.set_open(branch, is_open)?;
        }
        Ok(is_open)
    }

    /// Burns a part, for having taken this much. Whether it burned is the
    /// answer.
    fn char(&mut self, part: usize, by: f64) -> Result<bool, BenchError> {
        let burned = self.open(part, true)?;
        if burned {
            self.harms.burned(part, by);
        }
        Ok(burned)
    }

    fn mend(&mut self, part: usize) -> Result<(), BenchError> {
        self.harms.replaced(part);
        self.open(part, false).map(drop)
    }

    /// Whether a part burned, and no other was put in its place.
    pub fn is_burnt(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|made| made.is_burnt)
    }

    /// How many parts there are.
    pub(crate) fn count_parts(&self) -> usize {
        self.parts.len()
    }

    /// What burned a part, when it did: the most it took, in amperes, or the
    /// volts an electrolytic capacitor was held at the wrong way around. 0 when
    /// it burned with nothing seen to go through it.
    pub fn burnt_by(&self, part: usize) -> Option<f64> {
        self.is_burnt(part).then(|| self.harms.took(part))
    }

    fn turn(&mut self, part: usize, kind: Kind) -> Result<(), BenchError> {
        let made = self.parts.get_mut(part).ok_or(BenchError::UnknownPin)?;
        made.kind = kind;
        if let (Some(dial), Some(value)) = (&made.dial, dialed(kind)) {
            dial.set(value);
        }
        if let (Some(dial), Some(value)) = (&made.second, dialed_too(kind)) {
            dial.set(value);
        }
        if let (Some(knob), Kind::Encoder { position }) = (&mut made.knob, kind) {
            // A hand takes it there, click by click.
            knob.turn_to(position);
        }
        let branches = made.branches.clone();
        for (branch, resistance) in branches.into_iter().zip(set_to(kind)) {
            self.bench.set_resistance(branch, resistance)?;
        }
        Ok(())
    }
}

/// A project that does not make a circuit.
#[derive(Debug)]
pub enum Problem {
    /// The program is too large for the chip.
    Flash(FlashError),
    /// It could not be on a table: see [`Project::check`].
    Unsound(String),
    /// The bench refused it.
    Bench(BenchError),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flash(error) => write!(f, "{error}"),
            Self::Unsound(why) => f.write_str(why),
            Self::Bench(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Problem {}

impl From<BenchError> for Problem {
    fn from(error: BenchError) -> Self {
        Self::Bench(error)
    }
}

/// The holes a breadboard joins inside, by the first of them: five in a column
/// on each side of the gap, and each rail from end to end.
pub(crate) fn strip(terminal: Terminal) -> Terminal {
    match terminal {
        Terminal::Hole { row, column } => Terminal::Hole {
            row: row / 5 * 5,
            column,
        },
        Terminal::Rail { top, plus, .. } => Terminal::Rail {
            top,
            plus,
            column: 1,
        },
        // Joined inside the board.
        Terminal::GroundAlso(_) => Terminal::Ground,
        other => other,
    }
}

/// The chip's pin behind a pin of the board.
pub(crate) fn chip_pin(terminal: Terminal) -> Option<PinId> {
    match terminal {
        Terminal::Digital(n @ 0..8) => Some(pd(u16::from(n))),
        Terminal::Digital(n) => Some(pb(u16::from(n) - 8)),
        Terminal::Analog(n) => Some(pc(u16::from(n))),
        _ => None,
    }
}

/// A buzzer with its own oscillator takes about 25 mA at 5 V.
const BUZZER: Ohm = Ohm(200.0);
/// The coil of a passive buzzer, as its datasheet has it.
const PASSIVE_BUZZER: Ohm = Ohm(16.0);
/// A 1N4148.
const SMALL_SIGNAL: DiodeModel = DiodeModel {
    saturation: Ampere(2.5e-9),
    emission: 1.75,
    series: Ohm(0.6),
};

/// A 2N2222.
const NPN: TransistorModel = TransistorModel {
    saturation: Ampere(1e-14),
    gain: 200.0,
    reverse_gain: 3.0,
};
/// What a display of dots that shine takes now, in amperes at 5 V: more the
/// more of them are lit, and the brighter.
fn oled_takes(panel: &Panel) -> f64 {
    if !panel.is_on() {
        return OLED_ASLEEP;
    }
    #[allow(clippy::cast_precision_loss)]
    let share = f64::from(panel.count()) / (Panel::ACROSS * Panel::DOWN) as f64;
    OLED_ON + OLED_ALL * share * f64::from(panel.brightness())
}

/// What modules take: the sensors, and the servo at rest.
const SENSOR: Ohm = Ohm(1_000.0);
/// The joint between two legs of the same metal.
const JOINT: Ohm = Ohm(0.01);

/// The resistance of each branch of a part a person sets by hand, or none when
/// it is not one, or is set to nonsense.
fn set_to(kind: Kind) -> Vec<Ohm> {
    let all = match kind {
        Kind::Switch { closed } => vec![if closed { CLOSED } else { OPEN }],
        // 100 kΩ in the dark, 1 kΩ in the sun.
        Kind::LightSensor { light } if (0.0..=1.0).contains(&light) => {
            vec![Ohm(1e5 * libm::pow(10.0, -2.0 * light))]
        }
        Kind::Potentiometer { ohms, turn } if (0.0..=1.0).contains(&turn) => {
            // The slider never quite gets to an end.
            vec![
                Ohm((ohms * turn).max(1.0)),
                Ohm((ohms * (1.0 - turn)).max(1.0)),
            ]
        }
        // 10 kΩ at 25 °C, with a B of 3950 K.
        Kind::TemperatureSensor { celsius } if (-55.0..=150.0).contains(&celsius) => {
            let kelvin = celsius + 273.15;
            vec![Ohm(1e4 * libm::exp(3_950.0 * (1.0 / kelvin - 1.0 / 298.15)))]
        }
        _ => Vec::new(),
    };
    let makes_sense = |r: &Ohm| r.0.is_finite() && r.0 > 0.0;
    if all.iter().all(makes_sense) {
        all
    } else {
        Vec::new()
    }
}

/// What a person sets on a module.
fn dialed(kind: Kind) -> Option<f64> {
    match kind {
        Kind::DistanceSensor { cm } => Some(cm),
        Kind::MotionSensor { moving } => Some(f64::from(u8::from(moving))),
        Kind::Dht11 { celsius, .. } | Kind::Dht22 { celsius, .. } => Some(celsius),
        _ => None,
    }
}

/// The second thing a person sets, on a module that has two.
fn dialed_too(kind: Kind) -> Option<f64> {
    match kind {
        Kind::Dht11 { humidity, .. } | Kind::Dht22 { humidity, .. } => Some(humidity),
        _ => None,
    }
}

const EMISSION: f64 = 2.0;
/// The current LEDs are rated at, in amperes.
const TEST: f64 = 0.020;

/// Typical LEDs of each color, fitted to their voltage at 20 mA.
fn led(color: LedColor) -> DiodeModel {
    let (volts, series) = match color {
        LedColor::Red => (1.8, 5.0),
        LedColor::Yellow => (2.0, 5.0),
        LedColor::Green => (2.1, 6.0),
        LedColor::Blue | LedColor::White => (3.0, 8.0),
    };
    let junction = volts - TEST * series;
    DiodeModel {
        saturation: Ampere(TEST * libm::exp(-junction / (EMISSION * 0.025_852))),
        emission: EMISSION,
        series: Ohm(series),
    }
}

/// Nets being joined as wires are read.
#[derive(Debug, Default)]
pub(crate) struct Joined {
    index: HashMap<Terminal, usize>,
    parent: Vec<usize>,
}

impl Joined {
    /// What stands for all that is joined to a terminal.
    pub(crate) fn of(&mut self, terminal: Terminal) -> usize {
        let next = self.parent.len();
        let mut at = *self.index.entry(strip(terminal)).or_insert(next);
        if at == next {
            self.parent.push(next);
        }
        while self.parent[at] != at {
            at = self.parent[at];
        }
        at
    }

    /// Joins two terminals, and all that is joined to each.
    pub(crate) fn join(&mut self, one: Terminal, other: Terminal) {
        let (a, b) = (self.of(one), self.of(other));
        self.parent[a] = b;
    }
}

/// Builds the bench of a project, with `program` in the chip's flash.
pub fn build(project: &Project, program: &[u16]) -> Result<Built, Problem> {
    build_on(Bench::new(), project, program)
}

/// The same on an empty bench of one's own, such as one with another solver.
pub fn build_on(mut bench: Bench, project: &Project, program: &[u16]) -> Result<Built, Problem> {
    project.check().map_err(Problem::Unsound)?;
    let mut joined = Joined::default();
    for terminal in [Terminal::Ground, Terminal::Five, Terminal::Digital(13)] {
        joined.of(terminal);
    }
    for wire in &project.wires {
        joined.join(wire.from, wire.to);
    }
    for leg in project.parts.iter().flat_map(|p| p.legs.iter().copied()) {
        joined.of(leg);
    }
    for (leg, twin) in project.parts.iter().flat_map(Part::joints) {
        joined.join(leg, twin);
    }
    let ends = project.generators.iter().map(|one| one.ends(project));
    let ends: Vec<Vec<(u16, Terminal)>> = ends.collect();
    for (_, to) in ends.iter().flatten() {
        joined.of(*to);
    }

    let mut made: HashMap<usize, NetId> = HashMap::new();
    let mut nets: HashMap<Terminal, NetId> = HashMap::new();
    // In order of name, so the same project always makes the same bench.
    let mut terminals: Vec<_> = joined.index.keys().copied().collect();
    terminals.sort_unstable();
    for &terminal in &terminals {
        let root = joined.of(terminal);
        let net = *made
            .entry(root)
            .or_insert_with(|| bench.net(terminal.to_string()));
        nets.insert(terminal, net);
    }
    let on = |terminal: Terminal| nets[&strip(terminal)];

    // 16 MHz is not zero.
    let clock = Hertz(std::num::NonZeroU64::new(CLOCK).unwrap_or(std::num::NonZeroU64::MIN));
    let avr = Atmega328p::new(program, clock, SUPPLY).map_err(Problem::Flash)?;
    let port = avr.serial();
    let chip = bench.add(avr);
    let mut rail = |terminal: Terminal, volts| {
        let rail = bench.add(Load::new(volts, RAIL));
        bench.connect(on(terminal), rail, Load::PIN).map(|()| rail)
    };
    rail(Terminal::Ground, Volt(0.0))?;
    let supply = rail(Terminal::Five, SUPPLY)?;
    let mut pins = Vec::new();
    for &terminal in &terminals {
        if let Some(pin) = chip_pin(terminal) {
            bench.connect(nets[&terminal], chip, pin)?;
            pins.push((terminal, pin));
        }
    }

    // The chip of the USB cable is on pins 0 and 1 of every board, whatever
    // else is.
    let serial = Line::new(move || {
        let setup = port.setup();
        Framing {
            bit: setup.bit,
            bits: setup.bits,
            odd: setup.odd,
            stops: setup.stops,
            sends: setup.sends,
            listens: setup.listens,
        }
    });
    let usb = bench.add(UsbSerial::new(serial.clone(), SUPPLY));
    for (n, pin) in [(1, UsbSerial::RX), (0, UsbSerial::TX)] {
        let terminal = Terminal::Digital(n);
        let net = if let Some(net) = nets.get(&terminal) {
            *net
        } else {
            let net = bench.net(terminal.to_string());
            bench.connect(net, chip, pd(u16::from(n)))?;
            net
        };
        bench.connect(net, usb, pin)?;
    }

    let between = bench.net("board LED");
    bench.part(
        resistor(BOARD_LED_RESISTOR),
        on(Terminal::Digital(13)),
        between,
    )?;
    let board_led = bench.part(diode(led(BOARD_LED)), between, on(Terminal::Ground))?;

    let mut heeds = Heeds::of_chip(&mut bench, chip, &pins, &nets, board_led);
    let mut parts = Vec::new();
    for part in &project.parts {
        let legs: Vec<NetId> = part.legs.iter().map(|leg| on(*leg)).collect();
        let made = make(&mut bench, part, &legs)?;
        heeds.part(&mut bench, part.kind, &made.branches, made.engine);
        parts.push(made);
    }
    // After all else, so that a bench with none is the one it always was.
    let mut generators = Vec::new();
    for (generator, ends) in project.generators.iter().zip(&ends) {
        let player = bench.add(generator.player());
        for (output, to) in ends {
            bench.connect(on(*to), player, PinId(*output))?;
        }
        generators.push(player);
    }
    let harms = Harms::new(project, pins.iter().map(|(terminal, _)| *terminal));
    Ok(Built {
        bench,
        chip,
        board_led,
        serial,
        parts,
        nets,
        pins,
        heeds,
        harms,
        supply,
        tape: None,
        log: None,
        generators,
    })
}

fn resistor(resistance: Ohm) -> Element {
    Element::Resistor {
        a: NodeId(0),
        b: NodeId(0),
        resistance,
    }
}

fn diode(model: DiodeModel) -> Element {
    Element::Diode {
        anode: NodeId(0),
        cathode: NodeId(0),
        model,
    }
}

/// Puts a part on the bench, its legs on these nets.
fn make(bench: &mut Bench, part: &Part, legs: &[NetId]) -> Result<Made, Problem> {
    let kind = part.kind;
    let mut dial = dialed(kind).map(Dial::new);
    let second = dialed_too(kind).map(Dial::new);
    let elements = match kind {
        Kind::Resistor { ohms } => vec![resistor(Ohm(ohms))],
        Kind::Led { color } => vec![diode(led(color))],
        Kind::RgbLed => [LedColor::Red, LedColor::Green, LedColor::Blue]
            .map(|color| diode(led(color)))
            .to_vec(),
        Kind::SevenSegment => {
            let mut all = vec![diode(led(LedColor::Red)); 8];
            all.push(resistor(JOINT));
            all
        }
        Kind::Diode => vec![diode(SMALL_SIGNAL)],
        Kind::Button => vec![resistor(OPEN)],
        Kind::Buzzer => vec![resistor(BUZZER)],
        Kind::PassiveBuzzer => vec![resistor(PASSIVE_BUZZER)],
        Kind::Capacitor { farads } | Kind::Electrolytic { farads } => {
            let capacitance = Farad(farads);
            vec![Element::Capacitor {
                a: NodeId(0),
                b: NodeId(0),
                capacitance,
            }]
        }
        Kind::Switch { .. }
        | Kind::LightSensor { .. }
        | Kind::Potentiometer { .. }
        | Kind::TemperatureSensor { .. } => set_to(kind).into_iter().map(resistor).collect(),
        Kind::DistanceSensor { .. } | Kind::MotionSensor { .. } => vec![resistor(SENSOR)],
        Kind::Dht11 { .. } => vec![resistor(DHT11)],
        Kind::Dht22 { .. } => vec![resistor(DHT22)],
        Kind::Encoder { .. } => vec![
            resistor(KNOB_PULL_UP),
            resistor(KNOB_PULL_UP),
            resistor(OPEN),
            resistor(OPEN),
            resistor(OPEN),
        ],
        Kind::Keypad => vec![resistor(OPEN); Keys::COUNT],
        // Dark, each of its chips still takes its own.
        Kind::Ws2812 => vec![resistor(Ohm(SUPPLY.0 / Pixels::new().amperes()))],
        Kind::Servo => vec![resistor(HOLDING)],
        Kind::Motor => vec![resistor(Ohm(WINDING))],
        Kind::Relay => vec![resistor(COIL), resistor(CLOSED), resistor(OPEN)],
        // The light behind it is on from when power comes.
        Kind::Lcd => vec![resistor(LCD_LIT), resistor(PULL_UP), resistor(PULL_UP)],
        Kind::ShiftRegister => vec![resistor(QUIESCENT)],
        Kind::Oled => vec![
            resistor(Ohm(SUPPLY.0 / OLED_ASLEEP)),
            resistor(PULL_UP),
            resistor(PULL_UP),
        ],
        Kind::Transistor => Vec::new(),
    };
    let mut branches = Vec::new();
    for (element, &(from, to)) in elements.into_iter().zip(kind.branches()) {
        branches.push(bench.part(element, legs[from], legs[to])?);
    }
    let screen = (kind == Kind::Lcd).then(Screen::new);
    let panel = (kind == Kind::Oled).then(Panel::new);
    let pixels = (kind == Kind::Ws2812).then(Pixels::new);
    let tone = (kind == Kind::PassiveBuzzer).then(Tone::new);
    let mut asked = None;
    let knob = match kind {
        Kind::Encoder { position } => Some(Knob::new(position)),
        _ => None,
    };
    let engine = match (kind, &dial) {
        (Kind::Transistor, _) => {
            branches.push(bench.transistor(NPN, [legs[0], legs[1], legs[2]])?);
            None
        }
        (Kind::DistanceSensor { .. }, Some(dial)) => Some(bench.add(Ranger::new(dial.clone()))),
        (Kind::MotionSensor { .. }, Some(dial)) => Some(bench.add(Motion::new(dial.clone()))),
        (Kind::Dht11 { .. } | Kind::Dht22 { .. }, Some(warm)) => second.as_ref().map(|damp| {
            let sort = if matches!(kind, Kind::Dht11 { .. }) {
                Sort::Dht11
            } else {
                Sort::Dht22
            };
            let dht = Dht::new(sort, warm.clone(), damp.clone());
            asked = Some(dht.asked());
            bench.add(dht)
        }),
        (Kind::Servo, _) => {
            let told = Dial::new(0.0);
            dial = Some(told.clone());
            Some(bench.add(ServoEar::new(told)))
        }
        (Kind::Lcd, _) => screen.clone().map(|screen| bench.add(Lcd::on_bus(screen))),
        (Kind::ShiftRegister, _) => Some(bench.add(ShiftRegister::new())),
        (Kind::Oled, _) => panel.clone().map(|panel| bench.add(Oled::on_bus(panel))),
        (Kind::Ws2812, _) => pixels.clone().map(|pixels| bench.add(Strip::new(pixels))),
        (Kind::PassiveBuzzer, _) => tone.clone().map(|tone| bench.add(Ear::new(tone))),
        _ => None,
    };
    if let Some(engine) = engine {
        // Its pins are its legs, in the same order: but for a module that
        // has its clock printed before its data.
        for (leg, net) in legs.iter().enumerate() {
            let pin = match (kind, leg) {
                (Kind::Oled, 2) => I2c::<Oled>::SCL,
                (Kind::Oled, 3) => I2c::<Oled>::SDA,
                _ => PinId(u16::try_from(leg).unwrap_or(u16::MAX)),
            };
            bench.connect(*net, engine, pin)?;
        }
    }
    Ok(Made {
        kind,
        branches,
        dial,
        second,
        asked,
        engine,
        moves: Moves {
            angle: knob.as_ref().map_or(0.0, Knob::degrees),
            ..Moves::default()
        },
        knob,
        keys: (kind == Kind::Keypad).then(Keys::default),
        is_held: false,
        is_burnt: false,
        legs: legs.to_vec(),
        screen: screen.map(|screen| (screen, true)),
        panel: panel.map(|panel| (panel, OLED_ASLEEP)),
        pixels: pixels.map(|pixels| {
            let takes = pixels.amperes();
            (pixels, takes)
        }),
        tone,
    })
}
