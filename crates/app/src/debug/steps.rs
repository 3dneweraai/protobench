//! Where the program stops for a person to look, and how it goes on from
//! there: by an instruction, by a line, over a call or out of one.
//!
//! The chip only knows addresses to stop before. What a line is, and whether
//! getting to one is the end of a step, is told here.

use std::{collections::BTreeSet, sync::Arc};

use protobench_contracts::Span;
use protobench_core::BenchError;
use protobench_engine_avr::AnyAvr;

use super::{Held, Map};
use crate::sim::Sim;

/// The longest a step by one instruction waits for a chip that sleeps.
const ASLEEP: Span = Span::from_ms(1_000);
/// Functions that called one another, at most: the RAM has no room for more
/// that are not a program gone wrong.
const DEEP: usize = 32;

/// Why the program is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    Breakpoint,
    Step,
}

/// What a step is over by.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Goal {
    /// Getting to one of these addresses.
    stops: Vec<u32>,
    /// And not from inside a function called on the way: the way back is at
    /// least this high in the RAM.
    above: Option<u16>,
}

/// What a person wants of the program while they look inside it.
#[derive(Debug, Default)]
pub(crate) struct Debugger {
    /// The way back from the program to its source, when it is known.
    pub(crate) map: Option<Arc<Map>>,
    /// Lines of the source it stops before, counted from 1.
    pub(crate) lines: BTreeSet<u32>,
    /// Instructions it stops before, by their addresses in bytes.
    pub(crate) addresses: BTreeSet<u32>,
    goal: Option<Goal>,
    /// Why it is stopped, when a stop of these is what stopped it.
    pub(crate) why: Option<Why>,
    /// What is read again at every look.
    pub(crate) watched: Vec<String>,
}

/// A function the program is in, or that waits for one it called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Level {
    /// Where in it: the instruction it does next, or goes on from.
    pub(crate) at: u32,
    pub(crate) function: Option<String>,
    /// The line of the person's file, when it is in it.
    pub(crate) line: Option<u32>,
    scope: Option<usize>,
    /// Where its way back is in the RAM: the lower, the later it was called.
    above: u16,
}

/// Where the way back of what the chip does now is, as far as is known.
fn height(map: Option<&Map>, chip: &AnyAvr) -> u16 {
    let frame = map.and_then(|map| map.frame(chip.program_counter()));
    frame.map_or(chip.stack_pointer(), |frame| {
        let base = if frame.by_y {
            chip.word(28)
        } else {
            chip.stack_pointer()
        };
        base.wrapping_add(frame.above)
    })
}

/// The function the program is in, and those that wait for it, the last
/// called first.
pub(crate) fn levels(map: &Map, chip: &AnyAvr) -> Vec<Level> {
    let mut found = Vec::new();
    let (mut at, mut sp, mut y) = (chip.program_counter(), chip.stack_pointer(), chip.word(28));
    // Where it goes on is after the call, which may be of another line.
    let mut called = 0;
    while found.len() < DEEP {
        let place = map.place(at.wrapping_sub(called));
        let is_handler = map
            .function(at)
            .is_some_and(|name| name.starts_with("__vector"));
        let is_main = map.function(at) == Some("main");
        let frame = map.frame(at);
        let above = frame.map_or(sp, |frame| {
            (if frame.by_y { y } else { sp }).wrapping_add(frame.above)
        });
        found.push(Level {
            at,
            function: place.function,
            line: place.line,
            scope: place.scope,
            above,
        });
        // Nothing the person knows of called `main`.
        let Some(frame) = frame.filter(|_| !is_main) else {
            break;
        };
        // The high half of the way back is below the low one, and below it, on
        // a chip with more than 128 KB, what does not fit in the two.
        let is_far = chip.model().flash() > 0x2_0000;
        let back = |far: u16| chip.data(above.wrapping_sub(far));
        let far = if is_far { back(2) } else { Some(0) };
        let ways = (back(0), back(1), far, above >= chip.model().ram().start);
        let (Some(low), Some(high), Some(far), true) = ways else {
            break;
        };
        if let Some((low, high)) = frame.kept {
            let half = |far: u16| chip.data(above.wrapping_sub(far)).unwrap_or(0);
            y = u16::from_le_bytes([half(low), half(high)]);
        }
        at = u32::from_le_bytes([low, high, far, 0]) * 2;
        sp = above;
        called = if is_handler { 0 } else { 2 };
    }
    found
}

impl Debugger {
    /// What is left of it once a program is put on the bench: all but where
    /// it was, when it is the `same`.
    pub(crate) fn kept(self, same: bool) -> Self {
        if !same {
            return Self::default();
        }
        Self {
            goal: None,
            why: None,
            ..self
        }
    }

    /// Every address the chip is to stop before.
    fn stops(&self) -> Vec<u32> {
        let mut stops = self.breakpoints();
        stops.extend(self.goal.iter().flat_map(|goal| &goal.stops));
        stops.sort_unstable();
        stops.dedup();
        stops
    }

    /// The addresses of what a person set to stop at.
    pub(crate) fn breakpoints(&self) -> Vec<u32> {
        let map = self.map.as_deref();
        let lines = self.lines.iter();
        let of_lines = lines.filter_map(|line| Some(map?.stops_of(*line)?.1));
        let mut all: Vec<u32> = of_lines.flatten().collect();
        all.extend(&self.addresses);
        all
    }

    /// The chip got to an address it was to stop before. Whether that ends
    /// what was going on.
    fn is_there(&mut self, chip: &AnyAvr) -> bool {
        let at = chip.program_counter();
        self.why = if self.breakpoints().contains(&at) {
            Some(Why::Breakpoint)
        } else {
            let ends = self.goal.as_ref().is_some_and(|goal| {
                let above = height(self.map.as_deref(), chip);
                goal.stops.contains(&at) && goal.above.is_none_or(|least| above >= least)
            });
            ends.then_some(Why::Step)
        };
        self.why.is_some()
    }
}

impl Sim {
    /// The chip, to look inside it.
    pub(crate) fn chip(&self) -> Option<&AnyAvr> {
        self.built.avr()
    }

    /// Tells the chip where to stop, after any of that changed.
    pub(crate) fn arm(&mut self) {
        let stops = self.debug.stops();
        if let Some(chip) = self.built.avr_mut() {
            chip.stop_at(&stops);
        }
    }

    /// Goes on from where it is, or stops there, by hand.
    pub(crate) fn run_or_pause(&mut self) {
        let runs = !self.running;
        self.forget_goal();
        self.running = runs;
        if runs {
            self.leave();
        }
    }

    /// The step under way, if there is one, is no longer wanted.
    fn forget_goal(&mut self) {
        self.debug.why = None;
        if self.debug.goal.take().is_some() {
            self.arm();
        }
    }

    /// The program leaves where it is: a stop there was already seen.
    fn leave(&mut self) {
        self.debug.why = None;
        if let Some(chip) = self.built.avr_mut() {
            chip.pass_stop();
        }
    }

    /// Runs until `goal`, at the pace of the bench.
    fn go(&mut self, goal: Goal) {
        self.debug.goal = Some(goal);
        self.arm();
        self.leave();
        self.running = true;
    }

    /// The chip got to where it was asked to stop. Answers whether the bench
    /// stops with it.
    pub(crate) fn halts(&mut self) -> bool {
        let Some(chip) = self.built.avr() else {
            return true;
        };
        if !self.debug.is_there(chip) {
            return false;
        }
        self.running = false;
        if self.debug.goal.take().is_some() {
            self.arm();
        }
        true
    }

    /// Goes on from where it is, to stop before one of these instructions
    /// and nowhere else.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn run_to(&mut self, stops: &[u32]) {
        self.debug.lines.clear();
        self.debug.addresses = stops.iter().copied().collect();
        self.debug.goal = None;
        self.arm();
        self.leave();
        self.running = true;
    }

    /// Whether the source is known, to go by its lines.
    pub(crate) fn has_lines(&self) -> bool {
        let map = self.debug.map.as_ref();
        map.is_some_and(|map| !map.runs.is_empty())
    }

    /// Does one instruction, or goes into the interrupt that comes before it.
    pub(crate) fn step_instruction(&mut self) {
        if self.error.is_some() || self.waits() {
            return;
        }
        self.forget_goal();
        self.running = false;
        self.show_after(|sim| match sim.built.step(ASLEEP) {
            Ok(()) | Err(BenchError::Paused) => {}
            Err(error) => sim.error = Some(error.to_string()),
        });
        self.debug.why = Some(Why::Step);
    }

    /// Goes to where another line begins: `into` the functions called on the
    /// way, or over them. With no lines, by instructions.
    pub(crate) fn step_line(&mut self, into: bool) {
        if self.error.is_some() {
            return;
        }
        let Some(map) = self.debug.map.clone().filter(|map| !map.runs.is_empty()) else {
            if into {
                self.step_instruction();
            } else {
                self.step_over_call();
            }
            return;
        };
        let Some(chip) = self.built.avr() else {
            return;
        };
        let mine = levels(&map, chip).into_iter().find(|l| l.line.is_some());
        let goal = match mine {
            Some(mine) => Goal {
                stops: map.stops_but(mine.scope, mine.line, into),
                above: (!into).then_some(mine.above),
            },
            // Nothing of the person's is under way: the first of it.
            None => Goal {
                stops: map.stops_but(None, None, true),
                above: None,
            },
        };
        self.go(goal);
    }

    /// Does one instruction, and all of the function when it is a call.
    fn step_over_call(&mut self) {
        let Some(chip) = self.built.avr() else {
            return;
        };
        let at = chip.program_counter();
        let (text, size) = chip.instruction(at);
        if ["call", "rcall", "icall"].contains(&text.split(' ').next().unwrap_or_default()) {
            self.go(Goal {
                stops: vec![at + u32::from(size)],
                above: Some(chip.stack_pointer()),
            });
        } else {
            self.step_instruction();
        }
    }

    /// Whether what the program is in is known to have been called by
    /// something it can go back to.
    pub(crate) fn can_step_out(&self) -> bool {
        self.way_out().is_some()
    }

    /// Goes back to what called the function the program is in.
    pub(crate) fn step_out(&mut self) {
        if let Some(goal) = self.way_out().filter(|_| self.error.is_none()) {
            self.go(goal);
        }
    }

    fn way_out(&self) -> Option<Goal> {
        let map = self.debug.map.as_deref()?;
        let levels = levels(map, self.built.avr()?);
        let first = levels.iter().position(|level| level.line.is_some())?;
        let level = &levels[first];
        // Put inside what called it, it has no way back: it is over where a
        // line of another begins.
        let scope = level.scope?;
        if map.scopes[scope].inside.is_some_and(|n| map.scopes[n].mine) {
            return Some(Goal {
                stops: map.stops_outside(scope),
                above: Some(level.above),
            });
        }
        let back = levels.get(first + 1)?;
        Some(Goal {
            stops: vec![back.at],
            above: Some(level.above),
        })
    }

    /// Where the program is, for a person: the line of theirs it is at, and
    /// the function of a library that is under way in it, if one is.
    pub(crate) fn standing(&self) -> Option<(Level, Option<String>)> {
        let map = self.debug.map.as_deref()?;
        let mut levels = levels(map, self.built.avr()?);
        let mine = levels.iter().position(|level| level.line.is_some());
        let within = mine.filter(|n| *n > 0);
        let within = within.and_then(|_| levels[0].function.clone());
        Some((levels.swap_remove(mine.unwrap_or(0)), within))
    }
}
