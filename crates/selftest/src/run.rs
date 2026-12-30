//! Going through a plan with a board on a port, real or simulated.

use std::time::Duration;

use protobench_flash::{Lost, Transport};

use crate::{
    Answer, Plan, Step,
    protocol::{leave, line, read},
};

/// For the program to start: the bootloader waits a second or two for another
/// one first.
const STARTS: Duration = Duration::from_secs(6);
/// Between two times it is asked who it is.
const AGAIN: Duration = Duration::from_millis(300);
/// For an answer, which takes 30 ms with the cable.
const ANSWERS: Duration = Duration::from_millis(600);
/// How often a step is asked for before it is given up.
const TRIES: u32 = 3;
/// More than any line has.
const LONGEST: usize = 256;

/// Why a test did not get to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Failure {
    /// The port is gone.
    Lost,
    /// The test program does not answer: it did not start, or something on the
    /// board stopped it.
    Silent,
    /// What it answers makes no sense, however often it is asked.
    Garbled,
}

impl From<Lost> for Failure {
    fn from(_: Lost) -> Self {
        Self::Lost
    }
}

/// What a board said in each step of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Heard {
    pub(crate) answers: Vec<(Step, Answer)>,
}

impl Heard {
    /// Each step, and what it was answered.
    pub fn answers(&self) -> &[(Step, Answer)] {
        &self.answers
    }
}

/// Goes through a plan. The test program is on the board already. `tell` hears
/// each answer as it comes.
pub async fn run(
    port: &mut impl Transport,
    plan: &Plan,
    mut tell: impl FnMut(Step, &Answer),
) -> Result<Heard, Failure> {
    let mut talk = Talk {
        port,
        come: Vec::new(),
    };
    talk.greet().await?;
    let set = talk.ask(&leave(plan.pull, plan.low, 0)).await?;
    if set != Answer::Set {
        return Err(Failure::Garbled);
    }
    let mut heard = Heard::default();
    for step in plan.steps() {
        let answer = talk.ask(&step.body()).await?;
        let is_of_it = match step {
            Step::Rest => matches!(answer, Answer::Rest(_)),
            _ => matches!(answer, Answer::Seen(_) | Answer::Strong(_)),
        };
        if !is_of_it {
            return Err(Failure::Garbled);
        }
        tell(*step, &answer);
        heard.answers.push((*step, answer));
        if !plan.pause.is_zero() {
            talk.port.pause(plan.pause).await;
        }
    }
    talk.ask(&Step::Rest.body()).await?;
    Ok(heard)
}

struct Talk<'a, T> {
    port: &'a mut T,
    /// What came and is not a whole line yet.
    come: Vec<u8>,
}

impl<T: Transport> Talk<'_, T> {
    async fn greet(&mut self) -> Result<(), Failure> {
        let until = self.port.clock() + STARTS;
        while self.port.clock() < until {
            self.port.write(&line("?")).await?;
            // What the bootloader or another program says is passed over.
            while let Some((_, answer)) = self.next(AGAIN).await? {
                if matches!(answer, Answer::Hello(_)) {
                    return Ok(());
                }
            }
        }
        Err(Failure::Silent)
    }

    /// Asks for something until it is understood, both ways.
    async fn ask(&mut self, body: &str) -> Result<Answer, Failure> {
        // An answer starts as what was asked: one that came late, to a step
        // that was asked for twice, is not taken for that of the next.
        let same = body
            .split(' ')
            .take(if body.starts_with('m') { 1 } else { 2 });
        let same = same.collect::<Vec<_>>().join(" ");
        let mut is_silent = true;
        for _ in 0..TRIES {
            self.port.write(&line(body)).await?;
            loop {
                match self.next(ANSWERS).await? {
                    Some((_, Answer::Wrong)) => {
                        is_silent = false;
                        break;
                    }
                    Some((said, answer)) if said.starts_with(&same) => return Ok(answer),
                    Some(_) => is_silent = false,
                    None => break,
                }
            }
        }
        Err(if is_silent {
            Failure::Silent
        } else {
            Failure::Garbled
        })
    }

    /// The next line that is whole, within `wait`, and what it says.
    async fn next(&mut self, wait: Duration) -> Result<Option<(String, Answer)>, Failure> {
        let until = self.port.clock() + wait;
        loop {
            while let Some(end) = self.come.iter().position(|byte| *byte == b'\n') {
                let whole: Vec<u8> = self.come.drain(..=end).collect();
                let said = String::from_utf8_lossy(&whole);
                let said = said.trim_end();
                if let Some(answer) = read(said) {
                    return Ok(Some((said.to_owned(), answer)));
                }
            }
            if self.come.len() > LONGEST {
                self.come.clear();
            }
            let left = until.saturating_sub(self.port.clock());
            if left.is_zero() {
                return Ok(None);
            }
            let mut some = [0; 64];
            let count = self.port.read(&mut some, left).await?;
            self.come.extend(some.iter().take(count));
        }
    }
}
