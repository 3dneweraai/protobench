//! What a part does in time, where it is more than a circuit: it drives its
//! legs, moves, or takes more or less current as it goes.
//!
//! The bench asks every part the same things, and names none.

use std::fmt;

use protobench_contracts::{Engine, EngineError, Span, State, Time};
use protobench_library::Package;

use crate::{Asked, Disk, Hours, Knob, Panel, Picture, Pixels, Screen, Steps, Tone, code::Coded};

/// A setting of a part and what it is at. One that is on or off is 1 or 0, and
/// a choice is the place of what was chosen, from 0: those come after the rest.
pub type Setting = (&'static str, f64);

/// The code of a part.
///
/// Its [`State`] is what is not kept by what drives its legs.
pub trait Works: State + fmt::Debug + Send {
    /// What drives its legs: its pins are the legs, in their order, or those
    /// of a bus. Asked once, before the part is on the bench.
    fn engine(&self) -> Option<Box<dyn Engine>> {
        None
    }

    /// A hand set it.
    ///
    /// # Errors
    ///
    /// Returns why it goes no further.
    fn set(&mut self, settings: &[Setting]) -> Result<(), EngineError> {
        let _ = settings;
        Ok(())
    }

    /// What time it is on the bench, before a hand does something to it: what has
    /// nothing to do is not told of time that goes by.
    fn reach(&mut self, at: Time) {
        let _ = at;
    }

    /// A hand holds down a key its code hears, by its place among them, or lets
    /// go of it.
    ///
    /// # Errors
    ///
    /// Returns why it goes no further.
    fn press(&mut self, at: Time, key: usize, is_down: bool) -> Result<(), EngineError> {
        let _ = (at, key, is_down);
        Ok(())
    }

    /// Whether [`Works::pass`] has anything to do.
    fn is_restless(&self) -> bool {
        false
    }

    /// Time passes, with so many volts across its first branch. What it takes
    /// from here on goes in `now`: a branch, and its ohms.
    ///
    /// # Errors
    ///
    /// Returns why it goes no further.
    fn pass(
        &mut self,
        span: Span,
        volts: f64,
        now: &mut Vec<(usize, f64)>,
    ) -> Result<(), EngineError> {
        let _ = (span, volts, now);
        Ok(())
    }

    /// What moves in it.
    fn moves(&self) -> Moves {
        Moves::default()
    }

    /// The glass of a display of characters.
    fn screen(&self) -> Option<&Screen> {
        None
    }

    /// The glass of a display of dots that shine.
    fn panel(&self) -> Option<&Panel> {
        None
    }

    /// The glass of a display in colours, as it is now.
    fn picture(&self) -> Option<Picture> {
        None
    }

    /// The memory card of one with a slot, whether it is in it or not.
    fn disk(&self) -> Option<&Disk> {
        None
    }

    /// The lights of a strip.
    fn pixels(&self) -> Option<&Pixels> {
        None
    }

    /// What it is given to sound with.
    fn tone(&self) -> Option<&Tone> {
        None
    }

    /// What went on on its wire, where it is asked.
    fn asked(&self) -> Option<&Asked> {
        None
    }

    /// The knob a hand turns.
    fn knob(&self) -> Option<Knob> {
        None
    }

    /// How its steps go, where it goes by steps.
    fn steps(&self) -> Option<Steps> {
        None
    }

    /// The time it keeps, and how often it was read.
    fn clock(&self) -> Option<&Hours> {
        None
    }
}

/// What moves in a part, for whoever draws it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Moves {
    /// Where a servo, a propeller or the knob of an encoder is, in degrees.
    /// A propeller goes around, and so does the knob, clockwise.
    pub angle: f64,
    speed: f64,
    /// Whether a relay is pulled.
    pub is_pulled: bool,
}

impl Moves {
    pub(crate) fn new(angle: f64, speed: f64, is_pulled: bool) -> Self {
        Self {
            angle,
            speed,
            is_pulled,
        }
    }

    /// How fast a motor turns, from 0, stopped, to 1.
    pub fn speed(&self) -> f64 {
        self.speed
    }
}

/// The code of a part. `None` for one that is a circuit and nothing else.
///
/// # Errors
///
/// Returns what is wrong with it.
pub fn works(
    package: &'static Package,
    settings: &[Setting],
) -> Result<Option<Box<dyn Works>>, String> {
    if let Some(code) = &package.code {
        let coded = Coded::new(package, code, settings)?;
        return Ok(Some(Box::new(coded)));
    }
    Ok(None)
}
