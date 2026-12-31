//! What is inside a generator: an engine on the bench that drives its lines by
//! a wave.

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Output, PinId, PinInfo, Span, Stop,
    Time, snapshots, state,
};

use crate::{Wave, wave::Plan};

/// Drives up to three lines by a [`Wave`], each through its own resistance: a
/// pin that drives the same line pushes against it, as it would against a real
/// one.
#[derive(Debug)]
pub struct Player {
    descriptor: Descriptor,
    plan: Plan,
    is_on: bool,
    /// When it was turned on, or off, last.
    since: Time,
    /// Whether it still has to do so on its lines.
    is_fresh: bool,
    /// How often the wave began again, and what comes next of it.
    turn: u64,
    next: usize,
    drives: [Drive; Self::OUTPUTS],
    now: Time,
}
// The wave too: a person may have set another while it runs.
state!(struct Player {
    plan, is_on, since, is_fresh, turn, next, drives, now,
} leaves { descriptor });

impl Player {
    /// How many lines it has. A wave that needs fewer leaves the last alone.
    pub const OUTPUTS: usize = 3;

    /// One that begins when power comes, if it is on, with a high level of so
    /// many volts behind so many ohms.
    pub fn new(wave: &Wave, volts: f64, ohms: f64, is_on: bool) -> Self {
        let pins = (1..=Self::OUTPUTS).map(|n| PinInfo {
            name: n.to_string(),
        });
        Self {
            descriptor: Descriptor {
                name: "generator".into(),
                fidelity: Fidelity::Cycle,
                capabilities: Vec::new(),
                pins: pins.collect(),
            },
            plan: wave.plan(volts, ohms),
            is_on,
            since: Time::ZERO,
            is_fresh: true,
            turn: 0,
            next: 0,
            drives: [Drive::HighZ; Self::OUTPUTS],
            now: Time::ZERO,
        }
    }

    /// Another wave from an instant on, from its beginning, or none when it is
    /// off: then it lets go of its lines. The instant is that of the bench.
    pub fn set(&mut self, wave: &Wave, volts: f64, ohms: f64, is_on: bool, at: Time) {
        self.plan = wave.plan(volts, ohms);
        self.is_on = is_on;
        self.begin(at);
    }

    /// Whether it is on.
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    fn begin(&mut self, at: Time) {
        (self.since, self.is_fresh) = (at, true);
        (self.turn, self.next) = (0, 0);
    }

    /// When what comes next of the wave is to be done.
    fn due(&self) -> Option<Time> {
        let step = self.plan.steps.get(self.next).filter(|_| self.is_on)?;
        let turns = self.plan.every.unwrap_or(0).saturating_mul(self.turn);
        let after = turns.saturating_add(step.at);
        // At the end of time nothing comes next.
        Some(self.since + Span::from_ps(after)).filter(|at| *at < Time::MAX)
    }

    fn pass(&mut self) {
        self.next += 1;
        if self.next == self.plan.steps.len() && self.plan.every.is_some() {
            (self.turn, self.next) = (self.turn + 1, 0);
        }
    }
}

impl Engine for Player {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        if self.is_fresh {
            Some(self.since)
        } else {
            self.due()
        }
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while let Some(at) = self.next_event().filter(|at| *at <= deadline) {
            self.now = at;
            let mut drives = self.drives;
            if std::mem::take(&mut self.is_fresh) {
                drives = [Drive::HighZ; Self::OUTPUTS];
            }
            while self.due() == Some(at) {
                let step = self.plan.steps[self.next];
                drives[step.output] = step.drive;
                self.pass();
            }
            let was = std::mem::replace(&mut self.drives, drives);
            if was == drives {
                continue;
            }
            for (pin, (was, drive)) in (0..).zip(was.into_iter().zip(drives)) {
                if was != drive {
                    let pin = PinId(pin);
                    out.push(Output::Drive { pin, drive });
                }
            }
            return Ok(Stop::Output);
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, _: Input) -> Result<(), EngineError> {
        self.now = at;
        Ok(())
    }

    fn reset(&mut self) {
        self.now = Time::ZERO;
        self.drives = [Drive::HighZ; Self::OUTPUTS];
        self.begin(Time::ZERO);
    }

    snapshots!();
}
