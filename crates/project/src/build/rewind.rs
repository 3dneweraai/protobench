//! The state of a project on the bench at an instant, as bytes, and the way
//! back to it.

use protobench_contracts::{State, Unfit, state};
use protobench_core::BenchError;

use super::{Built, Made, Moves};
use crate::Kind;

state!(value Moves { angle, spin, is_pulled });

/// What a hand sets on a part while it runs. All else was built.
impl State for Kind {
    fn save(&self, to: &mut Vec<u8>) {
        match *self {
            Self::Switch { closed } => closed.save(to),
            Self::MotionSensor { moving } => moving.save(to),
            Self::Encoder { position } => position.save(to),
            Self::LightSensor { light: value }
            | Self::Potentiometer {
                ohms: _,
                turn: value,
            }
            | Self::TemperatureSensor { celsius: value }
            | Self::DistanceSensor { cm: value } => value.save(to),
            Self::Dht11 { celsius, humidity } | Self::Dht22 { celsius, humidity } => {
                (celsius, humidity).save(to);
            }
            Self::Resistor { .. }
            | Self::Led { .. }
            | Self::Button
            | Self::Diode
            | Self::Buzzer
            | Self::Capacitor { .. }
            | Self::Electrolytic { .. }
            | Self::Transistor
            | Self::RgbLed
            | Self::SevenSegment
            | Self::Servo
            | Self::Motor
            | Self::Relay
            | Self::Lcd
            | Self::ShiftRegister
            | Self::Oled
            | Self::Keypad
            | Self::Ws2812
            | Self::PassiveBuzzer => {}
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        match self {
            Self::Switch { closed } => closed.restore(from),
            Self::MotionSensor { moving } => moving.restore(from),
            Self::Encoder { position } => position.restore(from),
            Self::LightSensor { light: value }
            | Self::Potentiometer {
                ohms: _,
                turn: value,
            }
            | Self::TemperatureSensor { celsius: value }
            | Self::DistanceSensor { cm: value } => value.restore(from),
            Self::Dht11 { celsius, humidity } | Self::Dht22 { celsius, humidity } => {
                celsius.restore(from)?;
                humidity.restore(from)
            }
            // What is put here and not above loses what a hand set: a test
            // goes through every kind.
            _ => Ok(()),
        }
    }
}

impl State for Made {
    fn save(&self, to: &mut Vec<u8>) {
        let Self {
            kind,
            branches: _,
            // The engine of the part has hold of all of these, and keeps them.
            dial: _,
            second: _,
            asked: _,
            tone: _,
            engine: _,
            // On what it is wired to for as long as there is a bench.
            legs: _,
            knob,
            keys,
            is_held,
            is_burnt,
            moves,
            screen,
            panel,
            pixels,
        } = self;
        kind.save(to);
        knob.save(to);
        keys.save(to);
        is_held.save(to);
        is_burnt.save(to);
        moves.save(to);
        if let Some((_, was_lit)) = screen {
            was_lit.save(to);
        }
        if let Some((_, took)) = panel {
            took.save(to);
        }
        if let Some((_, took)) = pixels {
            took.save(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.kind.restore(from)?;
        self.knob.restore(from)?;
        self.keys.restore(from)?;
        self.is_held.restore(from)?;
        self.is_burnt.restore(from)?;
        self.moves.restore(from)?;
        if let Some((_, was_lit)) = &mut self.screen {
            was_lit.restore(from)?;
        }
        if let Some((_, took)) = &mut self.panel {
            took.restore(from)?;
        }
        if let Some((_, took)) = &mut self.pixels {
            took.restore(from)?;
        }
        Ok(())
    }
}

impl Built {
    /// The state of everything on the bench now, the program and every part
    /// with it, appended to `to`: see [`Bench::snapshot`]. What was printed
    /// and not taken yet is not in it.
    ///
    /// [`Bench::snapshot`]: protobench_core::Bench::snapshot
    pub fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), BenchError> {
        State::save(&self.parts[..], to);
        self.harms.save(to);
        self.bench.snapshot(to)
    }

    /// Goes to a state [`Built::snapshot`] gave, of this project or of the
    /// same one built again with the same program, before or after now. From
    /// there, the same runs with the same done to it in between go the same,
    /// to the last bit.
    ///
    /// After an error it is fit for nothing but another state.
    pub fn rewind(&mut self, mut from: &[u8]) -> Result<(), BenchError> {
        State::restore(&mut self.parts[..], &mut from)?;
        self.harms.restore(&mut from)?;
        self.bench.rewind(&mut from)?;
        if from.is_empty() {
            Ok(())
        } else {
            Err(BenchError::Unfit)
        }
    }

    /// What a part is now, with what was last set on it by hand.
    pub fn kind(&self, part: usize) -> Option<Kind> {
        self.parts.get(part).map(|made| made.kind)
    }
}

#[cfg(test)]
mod tests;
