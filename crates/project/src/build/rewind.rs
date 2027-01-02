//! The state of a project on the bench at an instant, as bytes, and the way
//! back to it.

use protobench_contracts::{State, Unfit, Value};
use protobench_core::BenchError;

use super::{Built, Made};
use crate::Kind;

/// What a hand sets on a part while it runs. All else was built.
impl State for Kind {
    fn save(&self, to: &mut Vec<u8>) {
        let is_set = |name: &str| {
            let mut ranges = self.package().settings.iter();
            ranges.any(|range| range.name == name && range.rest.is_some())
        };
        let set = self.settings().into_iter();
        for (_, at) in set.filter(|(name, _)| is_set(name)) {
            at.save(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        let ranges = self.package().settings.iter();
        for range in ranges.filter(|range| range.rest.is_some()) {
            *self = self.with(&range.name, f64::from_state(from)?);
        }
        Ok(())
    }
}

impl State for Made {
    fn save(&self, to: &mut Vec<u8>) {
        let Self {
            kind,
            // The same for as long as there is a bench.
            branches: _,
            ways: _,
            engine: _,
            // On what it is wired to for as long as there is a bench.
            legs: _,
            works,
            keys,
            is_held,
            is_burnt,
        } = self;
        kind.save(to);
        if let Some(works) = works {
            works.save(to);
        }
        keys.save(to);
        is_held.save(to);
        is_burnt.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.kind.restore(from)?;
        if let Some(works) = &mut self.works {
            works.restore(from)?;
        }
        self.keys.restore(from)?;
        self.is_held.restore(from)?;
        self.is_burnt.restore(from)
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
        if self.board.is_usb_inside() {
            // What was typed and the chip has not: nothing on the bench has it.
            self.serial.save(to);
        }
        self.bench.snapshot(to)
    }

    /// Goes to a state [`Built::snapshot`] gave, of this project or of the
    /// same one built again with the same program, before or after now. From
    /// there, the same runs with the same done to it in between go the same,
    /// to the last bit.
    ///
    /// After an error it is fit for nothing but another state.
    pub fn rewind(&mut self, mut from: &[u8]) -> Result<(), BenchError> {
        let (parts, had_run) = (from, self.bench.is_wired());
        State::restore(&mut self.parts[..], &mut from)?;
        self.harms.restore(&mut from)?;
        if self.board.is_usb_inside() {
            self.serial.restore(&mut from)?;
        }
        self.bench.rewind(&mut from)?;
        if !had_run {
            // A bench that never ran was joined on the way, and its parts heard
            // of that.
            State::restore(&mut self.parts[..], &mut { parts })?;
        }
        // What a hand did just before it was kept is still to come of.
        let now = self.bench.now();
        for works in self.parts.iter_mut().filter_map(|made| made.works.as_mut()) {
            works.reach(now);
        }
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
