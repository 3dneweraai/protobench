//! The checks every engine has to pass, whatever it is made of.
//!
//! An engine that passes the same checks as the one it replaces can take its
//! place. Each check runs fresh engines, so nothing leaks between them.

use std::fmt;

use protobench_contracts::{Engine, EngineError, Input, Output, Span, Stop, Time};

/// A rule an engine broke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The rule.
    pub rule: &'static str,
    /// What happened instead.
    pub detail: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.rule, self.detail)
    }
}

impl std::error::Error for Violation {}

/// What to run an engine through.
#[derive(Debug, Clone)]
pub struct Scenario {
    /// How long to run.
    pub length: Span,
    /// Inputs, in order of time.
    pub inputs: Vec<(Time, Input)>,
}

/// Everything an engine did, instant by instant.
pub type Trace = Vec<(Time, Vec<Output>)>;

fn broke<T>(rule: &'static str, detail: impl Into<String>) -> Result<T, Violation> {
    Err(Violation {
        rule,
        detail: detail.into(),
    })
}

fn works<T>(result: Result<T, EngineError>) -> Result<T, Violation> {
    result.or_else(|e| broke("the scenario runs", e.to_string()))
}

/// Runs an engine through a scenario, never asking for more than `slice` at a
/// time, and checks the rules of a single run on the way.
pub fn trace(
    engine: &mut dyn Engine,
    scenario: &Scenario,
    slice: Span,
) -> Result<Trace, Violation> {
    let mut trace = Trace::new();
    let end = Time::ZERO + scenario.length;
    for &(at, input) in &scenario.inputs {
        run(engine, at.min(end), slice, &mut trace)?;
        if at > end {
            return Ok(trace);
        }
        works(engine.apply(at, input))?;
        if engine.now() != at {
            return broke("apply moves to its instant", format!("{:?}", engine.now()));
        }
    }
    run(engine, end, slice, &mut trace)?;
    Ok(trace)
}

fn run(
    engine: &mut dyn Engine,
    end: Time,
    slice: Span,
    trace: &mut Trace,
) -> Result<(), Violation> {
    let pins = engine.descriptor().pins.len();
    let mut out = Vec::new();
    // Zero-delay reactions may take a few rounds at `end` itself.
    while engine.now() < end || engine.next_event().is_some_and(|at| at <= end) {
        let before = engine.now();
        let due = engine.next_event();
        if due.is_some_and(|at| at < before) {
            return broke("next_event is not in the past", format!("{due:?}"));
        }
        let deadline = (before + slice).min(end);
        out.clear();
        let stop = works(engine.advance(deadline, &mut out))?;
        let now = engine.now();
        if now < before || now > deadline {
            let detail = format!("{before:?} to {now:?}, deadline {deadline:?}");
            return broke("advance stays between now and the deadline", detail);
        }
        match stop {
            Stop::Deadline if now != deadline => {
                return broke("Stop::Deadline is at the deadline", format!("{now:?}"));
            }
            Stop::Deadline if !out.is_empty() => {
                return broke("output comes with Stop::Output", format!("{out:?}"));
            }
            Stop::Output if out.is_empty() => {
                return broke("Stop::Output comes with output", format!("{now:?}"));
            }
            Stop::Output if due.is_none_or(|at| at > now) => {
                return broke("next_event announces the output", format!("{due:?}"));
            }
            _ => {}
        }
        for output in &out {
            if let Output::Drive { pin, drive } = output {
                if usize::from(pin.0) >= pins {
                    return broke("output only on declared pins", format!("{pin:?}"));
                }
                if !drive.is_valid() {
                    return broke("a drive makes physical sense", format!("{drive:?}"));
                }
            }
        }
        if !out.is_empty() {
            trace.push((now, out.clone()));
        }
    }
    Ok(())
}

/// Runs every check on engines made by `make`. The scenario should make the
/// engine produce output: a silent one proves little.
pub fn check(make: impl Fn() -> Box<dyn Engine>, scenario: &Scenario) -> Result<(), Violation> {
    let whole = scenario.length;
    let mut engine = make();
    if engine.now() != Time::ZERO {
        return broke("time starts at zero", format!("{:?}", engine.now()));
    }
    let reference = trace(engine.as_mut(), scenario, whole)?;
    if reference.is_empty() {
        return broke("the scenario shows something", "no output at all");
    }

    if trace(make().as_mut(), scenario, whole)? != reference {
        return broke("the same run gives the same output", "two runs differ");
    }

    engine.reset();
    if engine.now() != Time::ZERO {
        return broke("reset goes back to zero", format!("{:?}", engine.now()));
    }
    if trace(engine.as_mut(), scenario, whole)? != reference {
        return broke("reset forgets everything", "the run after it differs");
    }

    for tenth in [0, 3, 7] {
        let at = Time::ZERO + Span::from_ps(whole.as_ps() / 10 * tenth);
        goes_back(&make, scenario, at)?;
    }

    // Odd sizes on purpose, so the cuts fall in the middle of things.
    for parts in [7, 101, 1_009] {
        let slice = Span::from_ps((whole.as_ps() / parts).max(1));
        if trace(make().as_mut(), scenario, slice)? != reference {
            let detail = format!("differs when cut in {parts}");
            return broke("deadlines do not change the run", detail);
        }
    }
    Ok(())
}

/// Keeps the state of an engine at an instant and goes back to it, from later
/// on and in another engine: what it does from there is the same again. One
/// that does not give its state has nothing to hold to.
fn goes_back(
    make: &impl Fn() -> Box<dyn Engine>,
    scenario: &Scenario,
    at: Time,
) -> Result<(), Violation> {
    const RULE: &str = "a state is gone back to exactly";
    let whole = scenario.length;
    let inputs = scenario.inputs.iter().copied();
    let (before, after) = inputs.partition(|(when, _)| *when <= at);
    let before = Scenario {
        length: at - Time::ZERO,
        inputs: before,
    };
    let rest = Scenario {
        length: whole,
        inputs: after,
    };
    let mut engine = make();
    trace(engine.as_mut(), &before, whole)?;
    let mut kept = Vec::new();
    match engine.snapshot(&mut kept) {
        Err(EngineError::Unsupported(_)) => return Ok(()),
        taken => works(taken)?,
    }
    let once = trace(engine.as_mut(), &rest, whole)?;
    let mut end = Vec::new();
    works(engine.snapshot(&mut end))?;

    for (which, mut engine) in [("the same engine", engine), ("another engine", make())] {
        let mut from = &kept[..];
        works(engine.rewind(&mut from))?;
        if !from.is_empty() {
            return broke(RULE, format!("{} bytes too many", from.len()));
        }
        if engine.now() > at {
            return broke(RULE, format!("{which} is at {:?}", engine.now()));
        }
        let mut again = Vec::new();
        works(engine.snapshot(&mut again))?;
        if again != kept {
            return broke(RULE, format!("{which} is in another state at {at:?}"));
        }
        if trace(engine.as_mut(), &rest, whole)? != once {
            return broke(RULE, format!("{which} does something else from {at:?}"));
        }
        again.clear();
        works(engine.snapshot(&mut again))?;
        if again != end {
            return broke(RULE, format!("{which} ends in another state from {at:?}"));
        }
        // Cut short, it is refused.
        for part in 0..16 {
            if engine.rewind(&mut &kept[..kept.len() * part / 16]).is_ok() {
                return broke(RULE, format!("{which} takes a part of a state"));
            }
        }
    }
    Ok(())
}
