//! What is done with a real board on its port, from one end to the other: a
//! computer and a browser open a port each in its own way, and this is the
//! same for both.

use std::time::Duration;

use protobench_flash::{Image, Lost, Transport, send};
use protobench_selftest::{
    Heard, Plan,
    compare::{Levels, Lines},
    visit::{Stage, Visit, feel, watch},
};

use crate::board::{Trouble, start_over};

/// What a board may take to say its first word, on top of the time it is heard
/// for: its bootloader waits for a program first.
pub(super) const STARTS: Duration = Duration::from_secs(3);
/// How often what a board said is looked at.
pub(super) const HANDFUL: Duration = Duration::from_millis(16);

/// What a board is visited for. Each ends with the program `own` on it.
#[derive(Debug)]
pub(crate) enum Errand {
    /// To feel what is wired to its pins.
    Feel { plan: Plan, own: Image },
    /// To see the levels of its pins, by a program with its shadow.
    Watch {
        shadow: Image,
        own: Image,
        time: Duration,
    },
    /// To hear what its program says, at the rate it speaks at.
    Hear {
        own: Image,
        baud: u32,
        time: Duration,
    },
}

/// How far a visit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum At {
    Stage(Stage),
    /// It was heard for so long, of so long.
    Heard(Duration, Duration),
}

/// What a visit comes back with.
#[derive(Debug)]
pub(crate) enum Brought {
    Felt(Visit<Heard>),
    Seen(Visit<Levels>),
    Said(Lines),
}

/// What comes from a visit.
#[derive(Debug)]
pub(crate) enum Word {
    At(At),
    Over(Result<Brought, Trouble>),
}

/// What is left to do once the port is let go of.
#[derive(Debug)]
pub(crate) enum Next {
    Over(Brought),
    /// To open it again at this rate, and [`hear`] for so long.
    Hear {
        baud: u32,
        time: Duration,
    },
}

/// Does it, on a port that is open at the rate of the bootloader.
pub(crate) async fn run(
    port: &mut impl Transport,
    errand: &Errand,
    tell: &impl Fn(At),
) -> Result<Next, Trouble> {
    let stage = |stage| tell(At::Stage(stage));
    Ok(match errand {
        Errand::Feel { plan, own } => Next::Over(Brought::Felt(
            feel(port, own.way(), plan, Some(own), stage).await,
        )),
        Errand::Watch { shadow, own, time } => {
            let mut goes_on = patience(*time);
            let goes_on = |levels: &Levels| {
                tell(At::Heard(levels.time().min(*time), *time));
                goes_on(levels)
            };
            let seen = watch(port, shadow, Some(own), stage, goes_on).await;
            Next::Over(Brought::Seen(seen))
        }
        Errand::Hear { own, baud, time } => {
            let sent = send(port, own, |at| stage(Stage::Sending(at))).await;
            sent.map_err(Trouble::Failed)?;
            let (baud, time) = (*baud, *time);
            Next::Hear { baud, time }
        }
    })
}

/// Until the levels of the pins were told for so long. A board that tells
/// nothing is not waited for without an end: this is asked ten times a second.
pub(super) fn patience(time: Duration) -> impl FnMut(&Levels) -> bool {
    let mut left = (time + STARTS).as_millis() / 100;
    move |levels: &Levels| {
        left = left.saturating_sub(1);
        left > 0 && levels.time() < time
    }
}

/// Starts a board over and takes in what it prints, for so long from its first
/// word on.
pub(crate) async fn hear(
    port: &mut impl Transport,
    time: Duration,
    tell: impl Fn(At),
) -> Result<Lines, Lost> {
    start_over(port).await?;
    let start = port.clock();
    let mut lines = Lines::default();
    let mut first = None;
    let mut bytes = [0; 1024];
    loop {
        let now = port.clock();
        let left = (first.unwrap_or(start + STARTS) + time).saturating_sub(now);
        if left.is_zero() {
            return Ok(lines);
        }
        let since = first.map_or(Duration::ZERO, |first| now.saturating_sub(first));
        tell(At::Heard(since, time));
        let count = port.read(&mut bytes, left.min(HANDFUL)).await?;
        if count > 0 {
            let now = port.clock();
            let since = now.saturating_sub(*first.get_or_insert(now));
            lines.hear(since, bytes.get(..count).unwrap_or_default());
        }
    }
}
