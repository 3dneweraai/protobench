//! Parts that show or sound what they are told.

use protobench_contracts::{Engine, EngineError, Span, State, Unfit, state};

use super::Works;
use crate::{Ear, Lcd, Oled, Panel, Pixels, Screen, Strip, Tone};

/// What feeds them, in volts.
const SUPPLY: f64 = 5.0;
/// What a display takes with the light behind it on, about 22 mA, and with it
/// off, 2 mA, in ohms.
const LCD_LIT: f64 = 230.0;
const LCD_DARK: f64 = 2_500.0;
/// What a display of dots that shine takes at 5 V, in amperes: asleep, on
/// with nothing lit, and for all its dots at their brightest on top of that.
const OLED_ASLEEP: f64 = 100e-6;
const OLED_ON: f64 = 1.5e-3;
const OLED_ALL: f64 = 22e-3;
/// Not for a hair of a change, in amperes: each one solves the circuit.
const HAIR: f64 = 20e-6;

/// A display of two lines of 16 characters.
#[derive(Debug)]
pub(super) struct Characters {
    /// The glass, which what listens on its bus keeps.
    screen: Screen,
    /// Whether the light behind it was on when last looked at.
    was_lit: bool,
}
state!(struct Characters { was_lit } leaves { screen });

impl Characters {
    pub(super) fn new() -> Self {
        // The light behind it is on from when power comes.
        Self {
            screen: Screen::new(),
            was_lit: true,
        }
    }
}

impl Works for Characters {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(Lcd::on_bus(self.screen.clone())))
    }

    fn is_restless(&self) -> bool {
        true
    }

    fn pass(&mut self, _: Span, _: f64, now: &mut Vec<(usize, f64)>) -> Result<(), EngineError> {
        let is_lit = self.screen.is_lit();
        if is_lit != std::mem::replace(&mut self.was_lit, is_lit) {
            now.push((0, if is_lit { LCD_LIT } else { LCD_DARK }));
        }
        Ok(())
    }

    fn screen(&self) -> Option<&Screen> {
        Some(&self.screen)
    }
}

/// A display of 128 by 64 dots that shine.
#[derive(Debug)]
pub(super) struct Dots {
    /// The glass, which what listens on its bus keeps.
    panel: Panel,
    /// What it took when last looked at.
    took: f64,
}
state!(struct Dots { took } leaves { panel });

impl Dots {
    pub(super) fn new() -> Self {
        Self {
            panel: Panel::new(),
            took: OLED_ASLEEP,
        }
    }

    /// What it takes now, in amperes at 5 V: more the more of its dots are
    /// lit, and the brighter.
    fn takes(&self) -> f64 {
        if !self.panel.is_on() {
            return OLED_ASLEEP;
        }
        #[allow(clippy::cast_precision_loss)]
        let share = f64::from(self.panel.count()) / (Panel::ACROSS * Panel::DOWN) as f64;
        OLED_ON + OLED_ALL * share * f64::from(self.panel.brightness())
    }
}

impl Works for Dots {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(Oled::on_bus(self.panel.clone())))
    }

    fn is_restless(&self) -> bool {
        true
    }

    fn pass(&mut self, _: Span, _: f64, now: &mut Vec<(usize, f64)>) -> Result<(), EngineError> {
        let takes = self.takes();
        if (takes - self.took).abs() >= HAIR {
            self.took = takes;
            now.push((0, SUPPLY / takes));
        }
        Ok(())
    }

    fn panel(&self) -> Option<&Panel> {
        Some(&self.panel)
    }
}

/// A strip of lights of any color.
#[derive(Debug)]
pub(super) struct Colors {
    /// Its lights, which what listens on its wire keeps.
    pixels: Pixels,
    /// What it took when last looked at.
    took: f64,
}
state!(struct Colors { took } leaves { pixels });

impl Colors {
    pub(super) fn new() -> Self {
        let pixels = Pixels::new();
        Self {
            // Dark, each of its chips still takes its own.
            took: pixels.amperes(),
            pixels,
        }
    }
}

impl Works for Colors {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(Strip::new(self.pixels.clone())))
    }

    fn is_restless(&self) -> bool {
        true
    }

    fn pass(&mut self, _: Span, _: f64, now: &mut Vec<(usize, f64)>) -> Result<(), EngineError> {
        let takes = self.pixels.amperes();
        if (takes - self.took).abs() >= HAIR {
            self.took = takes;
            now.push((0, SUPPLY / takes));
        }
        Ok(())
    }

    fn pixels(&self) -> Option<&Pixels> {
        Some(&self.pixels)
    }
}

/// A buzzer with no oscillator of its own.
#[derive(Debug, Default)]
pub(super) struct Sounds(Tone);

impl State for Sounds {
    fn save(&self, _: &mut Vec<u8>) {}

    fn restore(&mut self, _: &mut &[u8]) -> Result<(), Unfit> {
        Ok(())
    }
}

impl Works for Sounds {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(Ear::new(self.0.clone())))
    }

    fn tone(&self) -> Option<&Tone> {
        Some(&self.0)
    }
}
