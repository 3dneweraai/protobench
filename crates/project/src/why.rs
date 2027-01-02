//! Why a part does not do what was expected of it: what it needs, one thing
//! after the other from what drives it to what it shows, and the first of
//! them that is missing, each with what was measured of it.
//!
//! Nothing is read from the text of the program. What it does with a pin is
//! what the chip did as it ran, and the rest is what the wires join and what
//! the bench measured in the last seconds.

mod trace;
mod words;

use protobench_contracts::Time;

use crate::{Built, Deed, Finding, Found, Project, Record, Sought, Talk, Terminal, findings};
use trace::Trace;

pub use words::Told;

/// What is expected of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wish {
    /// Which, by index.
    pub part: usize,
    /// What it should do.
    pub deed: Deed,
    /// What it should do that with, by index: the button that turns it on.
    pub when: Option<usize>,
}

impl Wish {
    /// What a part is most likely expected to do, where it is. `None` for one
    /// that is not there.
    pub fn usual(project: &Project, part: usize) -> Option<Self> {
        let kind = project.parts.get(part)?.kind;
        let (first, _) = kind.deeds().first()?;
        let is_contact = kind.package().is_contact();
        let deed = if is_contact && !trace::is_on_a_pin(project, part) {
            Deed::LetsThrough
        } else {
            *first
        };
        Some(Self {
            part,
            deed,
            when: None,
        })
    }
}

/// One thing on the way from what drives a part to what it does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Check {
    /// 5 V and ground are not joined.
    Supply,
    /// It did not burn.
    Whole,
    /// Its legs are joined to something.
    Joined,
    /// It is the right way around.
    Faces,
    /// Something feeds it.
    Fed,
    /// The current has somewhere to go.
    Returns,
    /// It gets the voltage it works from, in volts.
    Powered {
        /// The least it takes.
        least: f64,
    },
    /// A leg of it is on a pin.
    OnPin,
    /// One of these legs of it, whichever, is on a pin.
    OneOnPin(&'static [usize]),
    /// The two legs that ask and answer are each on the pin of the other.
    Crossed,
    /// It is on the two pins of the I²C bus.
    OnBus,
    /// The program made the pin an output.
    Output,
    /// It went high.
    High,
    /// It went low.
    Low,
    /// A contact on the way closed.
    Closes,
    /// A transistor opened.
    Opens,
    /// Enough goes through it, in amperes.
    Carries {
        /// The least it takes.
        least: f64,
    },
    /// No more goes through it than it takes, or than what feeds it gives.
    Within,
    /// It goes on and off slowly enough to be seen.
    Visible,
    /// The program talks to it as it wants to be talked to.
    Told(Talk),
    /// It answers.
    Answers,
    /// Its voltage changes with what it feels.
    Divides {
        /// Whether what is missing goes to ground; if not, to 5 V.
        to_ground: bool,
    },
    /// The pin can measure a voltage.
    Measures,
    /// The program looks at the pin.
    Reads,
    /// Something holds the pin while nothing else does.
    Held,
    /// Somebody tried it.
    Tried,
    /// The pin changed with it.
    Changes,
    /// It did what it is for.
    Does(Deed),
    /// It did something else once the other part was closed.
    Reacts,
}

impl Check {
    /// What it is in a word, for a program to know it by.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Supply => "supply",
            Self::Whole => "whole",
            Self::Joined => "joined",
            Self::Faces => "faces",
            Self::Fed => "fed",
            Self::Returns => "returns",
            Self::Powered { .. } => "powered",
            Self::OnPin | Self::OneOnPin(_) => "on-pin",
            Self::Crossed => "crossed",
            Self::OnBus => "on-bus",
            Self::Output => "output",
            Self::High => "high",
            Self::Low => "low",
            Self::Closes => "closes",
            Self::Opens => "opens",
            Self::Carries { .. } => "carries",
            Self::Within => "within",
            Self::Visible => "visible",
            Self::Told(_) => "told",
            Self::Answers => "answers",
            Self::Divides { .. } => "divides",
            Self::Measures => "measures",
            Self::Reads => "reads",
            Self::Held => "held",
            Self::Tried => "tried",
            Self::Changes => "changes",
            Self::Does(_) => "does",
            Self::Reacts => "reacts",
        }
    }
}

/// How a step went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It is as it has to be.
    Passed,
    /// It is not, and nothing after it can be.
    Broken,
    /// Nobody did what tells: the button was not pressed.
    Untried,
}

/// What was measured, or read from the chip.
#[derive(Debug, Clone, PartialEq)]
pub enum Proof {
    /// A voltage.
    Volts(f64),
    /// A current, in amperes.
    Amps(f64),
    /// How often a second.
    Hertz(f64),
    /// How long, in seconds.
    Seconds(f64),
    /// What the program wrote in the register that makes a pin an output.
    Direction {
        /// The pin.
        pin: Terminal,
        /// Whether it is one.
        is_output: bool,
    },
    /// How many.
    Count(u32),
    /// How much of all there could be, from 0 to 1.
    Share(f64),
    /// Where it turned to.
    Degrees(f64),
    /// What is written on it.
    Text(String),
}

/// A pin that the program uses and that goes nowhere: likely the one that was
/// meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stray {
    /// The pin.
    pub pin: Terminal,
    /// Where a wire takes it, if there is one.
    pub hole: Option<Terminal>,
}

/// A step of the chain, and how it went.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// What was looked at.
    pub check: Check,
    /// How it went.
    pub state: State,
    /// What tells.
    pub proof: Option<Proof>,
    /// The parts it is about, by index: the first is the one it is told of.
    pub parts: Vec<usize>,
    /// The leg of the first of them it is about.
    pub leg: Option<usize>,
    /// The pins and the holes it is about.
    pub at: Vec<Terminal>,
    /// The pin that may have been meant.
    pub stray: Option<Stray>,
    /// What is known to be wrong there, which may have a fix.
    pub finding: Option<Finding>,
}

/// The chain from what drives a part to what it does, as far as it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// What was expected.
    pub wish: Wish,
    /// Each step, in order. All but the last passed.
    pub steps: Vec<Step>,
    /// How far back was looked, in simulated seconds.
    pub seconds: f64,
}

impl Answer {
    /// Where the chain breaks. `None` when the part does what was expected.
    pub fn stop(&self) -> Option<&Step> {
        self.steps.last().filter(|step| step.state != State::Passed)
    }

    /// Whether the part does what was expected.
    pub fn works(&self) -> bool {
        self.stop().is_none()
    }

    /// What to look for in what the bench remembers, with
    /// [`Built::search`], to know until when it worked: the last change of the
    /// pin that is to blame. `None` when it is not a pin that stands still
    /// where it should not, and so nothing that stopped.
    pub fn sought(&self) -> Option<Sought> {
        let stop = self.stop().filter(|step| step.state == State::Broken)?;
        let is_still = match stop.check {
            Check::High | Check::Low | Check::Told(_) => true,
            // With how often it changes, it does.
            Check::Visible => stop.proof.is_none(),
            _ => false,
        };
        let mut at = self.steps.iter().rev().flat_map(|step| &step.at);
        let is_pin = |at: &&Terminal| matches!(at, Terminal::Digital(_) | Terminal::Analog(_));
        at.find(is_pin)
            .filter(|_| is_still)
            .map(|pin| Sought::Pins(vec![*pin]))
    }

    /// Until when the pin was as it has to be, by what was found. `None` when
    /// it never was, or when one change does not tell: of what has to go on
    /// and off, the last change is all that is known.
    pub fn worked_until(&self, found: &Found) -> Option<Time> {
        let Found::Pin { at, before, .. } = found else {
            return None;
        };
        let needed = match self.stop()?.check {
            Check::High => true,
            Check::Low => false,
            _ => return None,
        };
        (*before == Some(needed)).then_some(*at)
    }
}

/// Follows what a part needs to do what is expected of it, to the first thing
/// that is missing. `None` when there is no such part, when it does not do
/// such a thing, or when what it should follow is nothing a program hears.
pub fn why(project: &Project, built: &Built, record: &Record, wish: Wish) -> Option<Answer> {
    let does = |part: usize, deed| project.parts.get(part)?.kind.needs(deed);
    does(wish.part, wish.deed)?;
    if let Some(when) = wish.when {
        does(when, Deed::IsHeard)?;
        if when == wish.part {
            return None;
        }
    }
    let facts = record.facts();
    let found = findings(project, Some(&facts));
    let mut trace = Trace::new(project, built, record, &facts, &found);
    // Where it ends is told by the last of its steps.
    let _ = trace.follow(wish);
    Some(trace.answer(wish))
}
