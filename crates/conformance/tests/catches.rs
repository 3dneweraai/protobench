//! The checks are only worth something if a broken engine fails them.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Ohm, Output, PinId, PinInfo, Span,
    State, Stop, Time, Volt,
};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Bug {
    None,
    PassesTheDeadline,
    CountsCalls,
    SurvivesReset,
    HidesItsEvent,
    WrongPin,
    ShortCircuit,
    KeepsTooLittle,
}

/// Flips its pin every microsecond, with a bug of choice.
#[derive(Debug)]
struct Blinker {
    descriptor: Descriptor,
    bug: Bug,
    now: Time,
    flips: u64,
    calls: u64,
}

fn blinker(bug: Bug) -> Box<dyn Engine> {
    Box::new(Blinker {
        descriptor: Descriptor {
            name: "blinker".into(),
            fidelity: Fidelity::Behaviour,
            capabilities: vec![],
            pins: vec![PinInfo { name: "1".into() }],
        },
        bug,
        now: Time::ZERO,
        flips: 0,
        calls: 0,
    })
}

impl Blinker {
    fn due(&self) -> Time {
        Time::ZERO + Span::from_us(self.flips + 1)
    }
}

impl Engine for Blinker {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        (self.bug != Bug::HidesItsEvent).then(|| self.due())
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        self.calls += 1;
        if self.due() > deadline && self.bug != Bug::PassesTheDeadline {
            self.now = deadline;
            return Ok(Stop::Deadline);
        }
        self.now = self.due();
        self.flips += 1;
        let count = if self.bug == Bug::CountsCalls {
            self.calls
        } else {
            self.flips
        };
        out.push(Output::Drive {
            pin: PinId(u16::from(self.bug == Bug::WrongPin)),
            drive: Drive::Source {
                voltage: Volt(if count % 2 == 1 { 5.0 } else { 0.0 }),
                resistance: Ohm(if self.bug == Bug::ShortCircuit {
                    0.0
                } else {
                    25.0
                }),
            },
        });
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, _: Input) -> Result<(), EngineError> {
        self.now = at;
        Ok(())
    }

    fn reset(&mut self) {
        self.now = Time::ZERO;
        self.calls = 0;
        if self.bug != Bug::SurvivesReset {
            self.flips = 0;
        }
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        (self.now, self.calls).save(to);
        if self.bug != Bug::KeepsTooLittle {
            self.flips.save(to);
        }
        Ok(())
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        self.now.restore(from)?;
        self.calls.restore(from)?;
        if self.bug != Bug::KeepsTooLittle {
            self.flips.restore(from)?;
        }
        Ok(())
    }
}

fn verdict(bug: Bug) -> Result<(), &'static str> {
    let scenario = Scenario {
        length: Span::from_ps(20_500_000),
        inputs: vec![],
    };
    check(|| blinker(bug), &scenario).map_err(|v| v.rule)
}

#[test]
fn a_good_engine_passes() {
    assert_eq!(verdict(Bug::None), Ok(()));
}

#[test]
fn each_bug_breaks_its_rule() {
    for (bug, rule) in [
        (
            Bug::PassesTheDeadline,
            "advance stays between now and the deadline",
        ),
        (Bug::CountsCalls, "deadlines do not change the run"),
        (Bug::SurvivesReset, "reset forgets everything"),
        (Bug::HidesItsEvent, "next_event announces the output"),
        (Bug::WrongPin, "output only on declared pins"),
        (Bug::ShortCircuit, "a drive makes physical sense"),
        (Bug::KeepsTooLittle, "a state is gone back to exactly"),
    ] {
        assert_eq!(verdict(bug), Err(rule), "{bug:?}");
    }
}
