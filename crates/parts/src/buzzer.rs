//! What a buzzer with no oscillator of its own is given to sound with.
//!
//! A passive buzzer is a coil and a plate: the plate goes one way when the
//! voltage across it goes up and back when it comes down, and how often that
//! happens is the note. `Ear` sits across one and keeps count.

use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicU64, Ordering},
};

use protobench_contracts::{
    Descriptor, Engine, EngineError, Input, Output, PinId, Span, State, Stop, Time, Unfit, Value,
    snapshots, state,
};

use crate::modules::{describe, hear};

/// How the voltage across a buzzer goes up and down, for whoever sounds it
/// or tells of it.
#[derive(Debug, Clone, Default)]
pub struct Tone(Arc<Given>);

#[derive(Debug, Default)]
struct Given {
    /// How many times it went up.
    rises: AtomicU64,
    /// When it last did, and how long after the time before, in picoseconds.
    last: AtomicU64,
    period: AtomicU64,
    /// By how much it went up, in millivolts.
    swing: AtomicU32,
}

impl Tone {
    /// One that was never given anything.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many times the voltage went up since the start.
    pub fn rises(&self) -> u64 {
        self.0.rises.load(Ordering::Relaxed)
    }

    /// By how much it last went up, in volts.
    pub fn swing(&self) -> f64 {
        f64::from(self.0.swing.load(Ordering::Relaxed)) / 1e3
    }

    /// The note it is given at `now`, in hertz: by the time between the last
    /// two times it went up. None once it is late for the next by as long
    /// again, and for what is slower than 20 times a second, which is heard
    /// as ticks.
    pub fn hertz(&self, now: Time) -> Option<f64> {
        let period = self.0.period.load(Ordering::Relaxed);
        let last = Time::ZERO + Span::from_ps(self.0.last.load(Ordering::Relaxed));
        let slowest = Span::from_ms(50).as_ps();
        if self.rises() < 2 || period == 0 || period > slowest {
            return None;
        }
        let since = if now > last { (now - last).as_ps() } else { 0 };
        #[allow(clippy::cast_precision_loss)]
        (since <= period * 2).then_some(1e12 / period as f64)
    }

    fn rose(&self, at: Time, by: f64) {
        let at = (at - Time::ZERO).as_ps();
        let before = self.0.last.swap(at, Ordering::Relaxed);
        self.0.period.store(at - before, Ordering::Relaxed);
        self.0.rises.fetch_add(1, Ordering::Relaxed);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let millivolts = (by * 1e3).clamp(0.0, 1e6) as u32;
        self.0.swing.store(millivolts, Ordering::Relaxed);
    }

    fn forget(&self) {
        for kept in [&self.0.rises, &self.0.last, &self.0.period] {
            kept.store(0, Ordering::Relaxed);
        }
        self.0.swing.store(0, Ordering::Relaxed);
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Tone {
    fn save(&self, to: &mut Vec<u8>) {
        for kept in [&self.0.rises, &self.0.last, &self.0.period] {
            kept.load(Ordering::Relaxed).to_state(to);
        }
        self.0.swing.load(Ordering::Relaxed).to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for kept in [&self.0.rises, &self.0.last, &self.0.period] {
            kept.store(u64::from_state(from)?, Ordering::Relaxed);
        }
        self.0
            .swing
            .store(u32::from_state(from)?, Ordering::Relaxed);
        Ok(())
    }
}

/// What listens across a passive buzzer. It takes nothing and gives nothing:
/// the coil is a resistor of its own on the bench.
#[derive(Debug)]
pub struct Ear {
    descriptor: Descriptor,
    tone: Tone,
    volts: [f64; 2],
    /// The voltage across it before the last change, and whether that
    /// change was up.
    was: f64,
    is_up: bool,
    now: Time,
}
state!(struct Ear {
    tone, volts, was, is_up, now,
} leaves { descriptor });

impl Ear {
    /// The leg marked with a plus.
    pub const PLUS: PinId = PinId(0);
    /// The other leg.
    pub const MINUS: PinId = PinId(1);
    /// A change smaller than this, in volts, moves the plate too little to
    /// count.
    pub const LEAST: f64 = 0.05;

    /// An ear that tells `tone` what it hears.
    pub fn new(tone: Tone) -> Self {
        Self {
            descriptor: describe("passive buzzer", &["+", "-"]),
            tone,
            volts: [0.0; 2],
            was: 0.0,
            is_up: false,
            now: Time::ZERO,
        }
    }
}

impl Engine for Ear {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        None
    }

    fn advance(&mut self, deadline: Time, _: &mut Vec<Output>) -> Result<Stop, EngineError> {
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        let across = self.volts[0] - self.volts[1];
        let by = across - self.was;
        if by.abs() < Self::LEAST {
            return Ok(());
        }
        // Up after down is one more turn of the note: a step up on top of
        // another is the same push going on.
        if by > 0.0 && !self.is_up {
            self.tone.rose(at, by);
        }
        (self.was, self.is_up) = (across, by > 0.0);
        Ok(())
    }

    fn reset(&mut self) {
        let tone = self.tone.clone();
        tone.forget();
        *self = Self::new(tone);
    }

    snapshots!();
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Volt;

    use super::*;

    fn us(us: u64) -> Time {
        Time::ZERO + Span::from_us(us)
    }

    fn pin(ear: &mut Ear, pin: PinId, at: Time, volts: f64) {
        let voltage = Some(Volt(volts));
        ear.apply(at, Input::Pin { pin, voltage }).unwrap();
    }

    /// A square wave on the plus leg from `from`, `half` microseconds up and
    /// as long down, `turns` times.
    fn square(ear: &mut Ear, from: u64, half: u64, turns: u64, volts: f64) {
        for turn in 0..turns {
            pin(ear, Ear::PLUS, us(from + turn * half * 2), volts);
            pin(ear, Ear::PLUS, us(from + turn * half * 2 + half), 0.0);
        }
    }

    #[test]
    fn the_note_is_how_often_the_voltage_goes_up() {
        let tone = Tone::new();
        let mut ear = Ear::new(tone.clone());
        assert_eq!((tone.rises(), tone.hertz(us(0))), (0, None));
        // The A above middle C: 440 times a second, 2272.7 µs a turn.
        square(&mut ear, 1_000, 1_136, 10, 1.9);
        assert_eq!(tone.rises(), 10);
        let end = us(1_000 + 20 * 1_136);
        let hertz = tone.hertz(end).unwrap();
        assert!((hertz - 440.14).abs() < 0.01, "{hertz}");
        assert!((tone.swing() - 1.9).abs() < 1e-9);
        // Once the next turn is late by as long again, it is silent.
        assert!(tone.hertz(end + Span::from_us(2_272)).is_some());
        assert_eq!(tone.hertz(end + Span::from_us(2_274)), None);
        // An octave up, right from its second turn.
        square(&mut ear, 100_000, 568, 2, 1.9);
        let hertz = tone.hertz(us(102_000)).unwrap();
        assert!((hertz - 880.28).abs() < 0.01, "{hertz}");
    }

    #[test]
    fn one_push_is_no_note_and_neither_is_what_ticks() {
        let tone = Tone::new();
        let mut ear = Ear::new(tone.clone());
        // Held up and let down, once: a click.
        square(&mut ear, 0, 500_000, 1, 5.0);
        assert_eq!((tone.rises(), tone.hertz(us(500_000))), (1, None));
        // Ten times a second is ticks, not a note.
        square(&mut ear, 1_000_000, 50_000, 5, 5.0);
        assert_eq!((tone.rises(), tone.hertz(us(1_450_000))), (6, None));
        // Twenty-five is the lowest of notes.
        square(&mut ear, 2_000_000, 20_000, 3, 5.0);
        let hertz = tone.hertz(us(2_100_000)).unwrap();
        assert!((hertz - 25.0).abs() < 1e-6, "{hertz}");
    }

    #[test]
    fn what_barely_moves_does_not_count_and_either_leg_may_move() {
        let tone = Tone::new();
        let mut ear = Ear::new(tone.clone());
        // A ripple of 40 mV.
        square(&mut ear, 0, 500, 20, 0.04);
        assert_eq!(tone.rises(), 0);
        // The plus on 5 V and the minus pulled down and let go, as with a
        // transistor under it: it goes up when the minus goes down.
        pin(&mut ear, Ear::PLUS, us(20_000), 5.0);
        pin(&mut ear, Ear::MINUS, us(20_000), 5.0);
        let before = tone.rises();
        for turn in 0..4 {
            pin(&mut ear, Ear::MINUS, us(21_000 + turn * 1_000), 0.2);
            pin(&mut ear, Ear::MINUS, us(21_500 + turn * 1_000), 5.0);
        }
        assert_eq!(tone.rises() - before, 4);
        assert!((tone.swing() - 4.8).abs() < 1e-9);
        assert!((tone.hertz(us(25_000)).unwrap() - 1_000.0).abs() < 1e-6);
        // It rises in two steps: still one turn.
        pin(&mut ear, Ear::MINUS, us(30_000), 2.5);
        pin(&mut ear, Ear::MINUS, us(30_010), 0.2);
        assert_eq!(tone.rises() - before, 5);
        ear.reset();
        assert_eq!((tone.rises(), tone.swing()), (0, 0.0));
    }
}
