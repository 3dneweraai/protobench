//! A scenario going on, a millisecond at a time. With no window and in one it
//! is this that goes, and so they cannot tell two things of the same circuit.

use std::sync::Arc;

use protobench_project::{Did, Pick};

use crate::{Act, End, Outcome, Player, Scenario, View};

/// How much further it goes to see whether what was not true was only late,
/// in milliseconds.
const LATE: u64 = 2_000;

/// A bench that a scenario can be played on, just turned on.
pub trait Stage {
    /// It as it is now.
    fn view(&self) -> View<'_>;

    /// Does what a person would.
    fn act(&mut self, act: &Act) -> Result<(), String>;

    /// Goes on for a millisecond, and answers what went on in it and what the
    /// board said.
    fn pass(&mut self) -> Result<(Did, Vec<u8>), String>;
}

/// A scenario on its way through a bench.
#[derive(Debug, Clone)]
pub struct Play {
    player: Player,
    done: Vec<(u64, Act)>,
    /// When it ended, while it goes on to see whether that was only late.
    ended: Option<u64>,
    is_over: bool,
}

impl Play {
    /// One at the start. `pick` chooses the language it tells what is wrong
    /// in.
    pub fn new(scenario: Arc<Scenario>, pick: Pick) -> Self {
        Self {
            player: Player::new(scenario, pick),
            done: Vec::new(),
            ended: None,
            is_over: false,
        }
    }

    /// Goes on for a millisecond of the bench, or for less when it ends there.
    pub fn go(&mut self, stage: &mut impl Stage) {
        if self.is_over {
            return;
        }
        if let Err(why) = self.step(stage) {
            self.stop(why);
        }
    }

    fn step(&mut self, stage: &mut impl Stage) -> Result<(), String> {
        let ended = match self.ended {
            Some(ended) => ended,
            None => {
                // What is done last is done too, though no time goes by after
                // it.
                for act in self.player.turn(&stage.view()) {
                    stage.act(&act)?;
                    self.done.push((self.player.ms(), act));
                }
                if self.player.end().is_none() {
                    return self.pass(stage);
                }
                *self.ended.insert(self.player.ms())
            }
        };
        let late = self.player.ms() - ended;
        if late >= LATE {
            self.is_over = true;
            return Ok(());
        }
        match self.player.came_true(&stage.view()) {
            None => self.is_over = true,
            Some(true) => {
                self.player.tell_late(late);
                self.is_over = true;
            }
            // What breaks from here on is of nobody's scenario.
            Some(false) => self.is_over = self.pass(stage).is_err(),
        }
        Ok(())
    }

    fn pass(&mut self, stage: &mut impl Stage) -> Result<(), String> {
        let (did, said) = stage.pass()?;
        self.player.note(&stage.view(), &did, &said);
        Ok(())
    }

    /// Ends it where it is, for the bench could not go on. One that had ended
    /// keeps what it ended with.
    pub fn stop(&mut self, why: String) {
        if self.ended.is_none() {
            self.player.stop(why);
        }
        self.is_over = true;
    }

    /// Whether there is nothing left of it.
    pub fn is_over(&self) -> bool {
        self.is_over
    }

    /// Where it is.
    pub fn player(&self) -> &Player {
        &self.player
    }

    /// What came of it, as far as it went.
    pub fn outcome(&self) -> Outcome {
        let player = &self.player;
        let scenario = player.scenario();
        let steps = scenario.steps.iter().zip(player.marks());
        Outcome {
            name: scenario.name.clone(),
            line: scenario.line,
            steps: steps
                .map(|(step, mark)| (step.line, step.text.clone(), *mark))
                .collect(),
            ms: match player.end() {
                Some(End::Failed(failure)) => failure.ms,
                _ => player.ms(),
            },
            // It goes until there is one.
            end: player.end().cloned().unwrap_or(End::Passed),
            said: player.said(),
            done: self.done.clone(),
        }
    }
}
