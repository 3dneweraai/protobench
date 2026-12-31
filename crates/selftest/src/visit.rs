//! A visit to a real board, from its bootloader to the program it is left
//! with: a program of ours goes in, is listened to, and the person's own goes
//! back.

use std::time::Duration;

use protobench_flash::{Failure as Unsent, Image, Lost, Progress, Transport, Way, send};

use crate::{FIRMWARE, Failure, Heard, Plan, compare::Levels, run};

/// How often whoever watches is told of it.
const TELLS: Duration = Duration::from_millis(100);

/// How far a visit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stage {
    /// The program of ours is on its way.
    Sending(Progress),
    /// So many things were asked, of so many.
    Asking(usize, usize),
    /// The person's program is on its way back.
    Returning(Progress),
}

/// Why nothing, or not all, was heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stopped {
    /// The program of ours did not get there.
    Unsent(Unsent),
    /// It did, and the talk with it broke off.
    Unheard(Failure),
}

/// What the board was left with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum After {
    /// What it had: nothing was written.
    Untouched,
    /// The person's program.
    Returned,
    /// Ours: there was none to put back.
    Ours,
    /// The person's program did not get there: it has to be sent again.
    Unreturned(Unsent),
}

/// What came of a visit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit<T> {
    /// What was heard.
    pub heard: Result<T, Stopped>,
    /// What the board was left with.
    pub left: After,
}

/// Feels what is wired to a board: sends the test program, goes through a plan
/// with it, and puts `back` the program the person had there.
pub async fn feel(
    port: &mut impl Transport,
    way: Way,
    plan: &Plan,
    back: Option<&Image>,
    mut tell: impl FnMut(Stage),
) -> Visit<Heard> {
    let sent = match Image::from_hex(way, FIRMWARE) {
        Ok(image) => send(port, &image, |at| tell(Stage::Sending(at))).await,
        Err(problem) => Err(Unsent {
            problem,
            is_halfway: false,
        }),
    };
    let heard = match sent {
        Ok(_) => {
            let (mut done, of) = (0, plan.steps().len());
            let heard = run(port, plan, |_, _| {
                done += 1;
                tell(Stage::Asking(done, of));
            });
            heard.await.map_err(Stopped::Unheard)
        }
        Err(unsent) => Err(Stopped::Unsent(unsent)),
    };
    let left = give(port, &heard, back, tell).await;
    Visit { heard, left }
}

/// Listens to the levels of the pins: sends a program with its
/// [`shadow`](fn@crate::compare::shadow), hears it for as long as `goes_on`
/// says so, which is asked some times a second, and puts `back` the program
/// without it.
pub async fn watch(
    port: &mut impl Transport,
    shadow: &Image,
    back: Option<&Image>,
    mut tell: impl FnMut(Stage),
    goes_on: impl FnMut(&Levels) -> bool,
) -> Visit<Levels> {
    let sent = send(port, shadow, |at| tell(Stage::Sending(at))).await;
    let heard = match sent {
        Ok(_) => {
            let heard = listen(port, goes_on).await;
            heard.map_err(|Lost| Stopped::Unheard(Failure::Lost))
        }
        Err(unsent) => Err(Stopped::Unsent(unsent)),
    };
    let left = give(port, &heard, back, tell).await;
    Visit { heard, left }
}

async fn listen(
    port: &mut impl Transport,
    mut goes_on: impl FnMut(&Levels) -> bool,
) -> Result<Levels, Lost> {
    let mut levels = Levels::default();
    let mut next = port.clock();
    loop {
        let now = port.clock();
        if now >= next {
            if !goes_on(&levels) {
                return Ok(levels);
            }
            next = now + TELLS;
        }
        let mut some = [0; 256];
        let wait = next.saturating_sub(now);
        let count = port.read(&mut some, wait).await?;
        levels.hear(some.get(..count).unwrap_or_default());
    }
}

/// Puts the person's program back, when there is one and it was written over.
async fn give<T>(
    port: &mut impl Transport,
    heard: &Result<T, Stopped>,
    back: Option<&Image>,
    mut tell: impl FnMut(Stage),
) -> After {
    let is_untouched = match heard {
        Err(Stopped::Unsent(unsent)) => !unsent.is_halfway,
        _ => false,
    };
    match back {
        _ if is_untouched => After::Untouched,
        None => After::Ours,
        Some(back) => match send(port, back, |at| tell(Stage::Returning(at))).await {
            Ok(_) => After::Returned,
            Err(unsent) => After::Unreturned(unsent),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::{
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use protobench_engine_avr::parse_hex;
    use protobench_flash::fake::{Fake, Trouble};
    use protobench_project::{Project, Terminal};

    use super::*;
    use crate::{
        Fault, Judge, Table, Verdict,
        compare::{Likely, Twin, by_levels, pins, shadow},
        faults::with,
    };

    const PROGRAM: &str = include_str!("../../../examples/blink/blink.hex");

    fn done<T>(what: impl Future<Output = T>) -> T {
        match pin!(what).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(done) => done,
            Poll::Pending => panic!("nothing here waits"),
        }
    }

    fn blink() -> Project {
        Project::read(include_str!("../../../examples/blink/blink.json")).unwrap()
    }

    fn has(board: &Table, image: &Image) -> bool {
        board.flash().starts_with(image.bytes())
    }

    #[test]
    fn a_board_is_felt_and_has_its_program_back() {
        let project = blink();
        let plan = Plan::new(&project).unwrap();
        let fault = Fault::Backwards { part: 1 };
        let there = with(&project, &[fault]).unwrap();
        let mut board = Table::new(there, Fake::new());
        let own = Image::from_hex(Way::UNO, PROGRAM).unwrap();
        let mut stages = Vec::new();
        let visit = done(feel(&mut board, Way::UNO, &plan, Some(&own), |at| {
            stages.push(at);
        }));
        assert_eq!(visit.left, After::Returned);
        assert!(has(&board, &own));
        let judge = Judge::new(&project, &plan, visit.heard.unwrap()).unwrap();
        let Verdict::Wrong { found, .. } = judge.finish() else {
            panic!("it is the wrong way round");
        };
        assert_eq!(found[0].may_be[0], fault);
        // It tells of the way there, of each thing it asks, and of the way
        // back.
        let of = plan.steps().len();
        let asked = stages.iter().filter(|at| matches!(at, Stage::Asking(..)));
        assert_eq!(asked.count(), of);
        assert!(matches!(stages[0], Stage::Sending(Progress::Calling(1))));
        assert!(matches!(
            stages.last(),
            Some(Stage::Returning(Progress::Checking(..)))
        ));
    }

    #[test]
    fn a_board_that_does_not_talk_has_its_program_back_too() {
        let plan = Plan::new(&blink()).unwrap();
        let own = Image::from_hex(Way::UNO, PROGRAM).unwrap();
        let mut board = Table::new(blink(), Fake::new());
        board.is_deaf = true;
        let visit = done(feel(&mut board, Way::UNO, &plan, Some(&own), |_| {}));
        assert_eq!(visit.heard, Err(Stopped::Unheard(Failure::Silent)));
        assert_eq!(visit.left, After::Returned);
        assert!(has(&board, &own));
    }

    #[test]
    fn what_the_board_is_left_with_is_told() {
        let plan = Plan::new(&blink()).unwrap();
        let own = Image::from_hex(Way::UNO, PROGRAM).unwrap();
        let left = |boot: Fake, back: Option<&Image>| {
            let mut board = Table::new(blink(), boot);
            done(feel(&mut board, Way::UNO, &plan, back, |_| {})).left
        };
        assert_eq!(left(Fake::new(), None), After::Ours);
        // One that never answers was not written to.
        let silent = Fake::new().with(Trouble::Silent);
        assert_eq!(left(silent, Some(&own)), After::Untouched);
        // One whose cable is pulled half way has neither.
        let pulled = Fake::new().with(Trouble::Unplugged(900));
        assert!(matches!(left(pulled, Some(&own)), After::Unreturned(_)));
    }

    #[test]
    fn the_pins_of_a_board_are_watched_until_it_is_enough() {
        let project = blink();
        let program = parse_hex(PROGRAM).unwrap();
        let shadow = shadow(&project, &program).unwrap();
        let mut there = project.clone();
        let ground = Terminal::parse("GND2").unwrap();
        there.add_wire(Terminal::Digital(8), ground);
        let mut board = Table::new(there, Fake::new());
        let own = Image::from_words(Way::UNO, &program).unwrap();
        let image = Image::from_words(Way::UNO, &shadow.program).unwrap();
        let enough = Duration::from_secs(2);
        let goes_on = |levels: &Levels| levels.time() < enough;
        let visit = done(watch(&mut board, &image, Some(&own), |_| {}, goes_on));
        assert_eq!(visit.left, After::Returned);
        assert!(has(&board, &own));
        let real = visit.heard.unwrap();
        assert!(real.time() >= enough && real.time() < enough * 2);

        let mut twin = Twin::new(&project, &shadow.program).unwrap();
        let mut simulated = Levels::default();
        simulated.hear(&twin.go(enough).unwrap());
        let stuck = Likely::Stuck {
            pin: Terminal::Digital(8),
            high: false,
        };
        assert_eq!(by_levels(&pins(&real, &simulated, &shadow.used)), stuck);
    }
}
