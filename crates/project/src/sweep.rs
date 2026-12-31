//! What a circuit does to each frequency, found as on a real table: a
//! generator steps through them, and what comes out is compared with what goes
//! in.

use protobench_contracts::Span;
use protobench_core::{Moment, ProbeId};
use protobench_instruments::{MOST_VOLTS, Response, Through, Wave};

use crate::{Built, Generator, Problem, Project, Terminal, build};

/// `ldi r16, 5`, `out SMCR, r16`, `sleep`, `rjmp .-4`: a chip that leaves its
/// pins alone and goes into its deepest sleep, where a slow sine costs no more
/// to simulate than a fast one.
const ASLEEP: [u16; 4] = [0xE005, 0xBF03, 0x9588, 0xCFFE];
/// Turns waited for at most until what comes out is the same as before.
const PATIENCE: u32 = 60;
/// How long the circuit is given to settle before the first sine, in seconds.
const SETTLES: f64 = 20.0;

/// Which frequencies to go through, and between which points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sweep {
    /// Where the generator is.
    pub into: Terminal,
    /// Where it is looked at.
    pub out: Terminal,
    /// The lowest frequency, in hertz.
    pub from: f64,
    /// The highest.
    pub to: f64,
    /// How many for each ten times.
    pub per_decade: u32,
}

impl Sweep {
    /// From 1 Hz to 100 kHz, ten for each ten times.
    pub fn new(into: Terminal, out: Terminal) -> Self {
        Self {
            into,
            out,
            from: 1.0,
            to: 100_000.0,
            per_decade: 10,
        }
    }

    /// Says what of it no generator can do.
    pub fn check(&self) -> Result<(), String> {
        let is_fine = |hertz: &f64| (0.1..=1e6).contains(hertz);
        if !is_fine(&self.from) || !is_fine(&self.to) || self.from >= self.to {
            return Err(format!(
                "a sweep goes from a frequency up to another, both from 0.1 Hz to 1 MHz, and not \
                 from {} to {}",
                self.from, self.to
            ));
        }
        if !(1..=100).contains(&self.per_decade) {
            return Err(format!(
                "a sweep has from 1 to 100 frequencies for each ten times, not {}",
                self.per_decade
            ));
        }
        Ok(())
    }

    /// The frequencies, the lowest first, both ends among them.
    fn frequencies(&self) -> Vec<f64> {
        let decades = libm::log10(self.to / self.from);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (decades * f64::from(self.per_decade)).ceil().max(1.0) as u32;
        let at = |n: u32| self.from * libm::pow(10.0, decades * f64::from(n) / f64::from(steps));
        (0..=steps).map(|n| at(n).min(self.to)).collect()
    }
}

/// A sweep on its way. It has a bench of its own: the one the person looks at
/// is left alone.
#[derive(Debug)]
pub struct Sweeping {
    built: Built,
    generator: Generator,
    probes: [ProbeId; 2],
    seen: [Vec<Moment>; 2],
    /// The frequencies still to go through, the next one last.
    left: Vec<f64>,
    count: usize,
    /// Whether the corners were measured too.
    is_refined: bool,
    response: Response,
}

impl Sweeping {
    /// Takes the circuit of a project to a table, with the chip still and no
    /// other generator on it.
    pub fn new(project: &Project, sweep: &Sweep) -> Result<Self, Problem> {
        sweep.check().map_err(Problem::Unsound)?;
        let mut project = project.clone();
        project.generators.clear();
        let middle = Wave::Table {
            steps: vec![(0.0, Some(MOST_VOLTS / 2.0))],
            every: None,
        };
        project.add_generator(middle, vec![Some(sweep.into)]);
        let mut built = build(&project, &ASLEEP)?;
        let mut watch = |at: Terminal| {
            let probe = built.watch(at);
            probe.ok_or_else(|| Problem::Unsound(format!("nothing is plugged in at {at}")))
        };
        let probes = [watch(sweep.into)?, watch(sweep.out)?];
        let mut left = sweep.frequencies();
        left.reverse();
        let mut sweeping = Self {
            built,
            generator: project.generators.remove(0),
            probes,
            seen: [Vec::new(), Vec::new()],
            count: left.len(),
            left,
            is_refined: false,
            response: Response::default(),
        };
        sweeping.settle(1.0 / sweep.from)?;
        Ok(sweeping)
    }

    /// What was measured so far.
    pub fn response(&self) -> &Response {
        &self.response
    }

    /// How much of it is done, from 0 to 1.
    #[allow(clippy::cast_precision_loss)]
    pub fn progress(&self) -> f64 {
        1.0 - self.left.len() as f64 / self.count.max(1) as f64
    }

    /// Measures one more frequency. Answers whether there are more.
    pub fn step(&mut self) -> Result<bool, Problem> {
        if self.left.is_empty() && !self.is_refined {
            self.is_refined = true;
            // Between two points a corner is only where a line crosses: with
            // one more right there, it is where it is.
            let corners = self.response.corners();
            self.left = corners.iter().map(|corner| corner.at.hertz).collect();
            self.count += self.left.len();
        }
        let Some(hertz) = self.left.pop() else {
            return Ok(false);
        };
        if let Some(point) = self.measure(hertz)? {
            self.response.add(point);
        }
        Ok(!self.left.is_empty() || !self.is_refined)
    }

    /// All that is left of it, at once.
    pub fn finish(mut self) -> Result<Response, Problem> {
        while self.step()? {}
        Ok(self.response)
    }

    /// Runs for a time, and keeps what was seen in it, and the moment before.
    fn run(&mut self, span: Span) -> Result<(), Problem> {
        self.built.run_until(self.built.bench.now() + span)?;
        for (probe, seen) in self.probes.iter().zip(&mut self.seen) {
            let last = seen.pop();
            seen.clear();
            seen.extend(last);
            seen.extend(self.built.bench.seen(*probe));
        }
        Ok(())
    }

    /// Waits for what the generator holds still to hold all else still, each
    /// time for twice as long.
    fn settle(&mut self, first: f64) -> Result<(), Problem> {
        let (mut span, mut waited) = (first.max(1e-3), 0.0);
        let mut was = None;
        while waited < SETTLES {
            self.run(seconds(span))?;
            let now = self.seen[1].last().and_then(|moment| moment.after);
            let now = now.map_or(0.0, |volts| volts.0);
            if was.is_some_and(|was: f64| (was - now).abs() < 1e-3) {
                break;
            }
            was = Some(now);
            waited += span;
            span *= 2.0;
        }
        Ok(())
    }

    /// A sine of one frequency, turn after turn, until one comes out as the
    /// one before.
    fn measure(&mut self, hertz: f64) -> Result<Option<Through>, Problem> {
        self.generator.wave = Wave::Sine {
            hertz,
            low: 0.0,
            high: MOST_VOLTS,
        };
        self.built.set_generator(0, &self.generator);
        let turn = seconds(1.0 / hertz);
        let mut last: Option<Through> = None;
        for n in 0..PATIENCE {
            let from = self.built.bench.now().as_ps();
            self.run(turn)?;
            let until = self.built.bench.now().as_ps();
            let [before, after] = &self.seen;
            let Some(now) = Through::of(before, after, from, until) else {
                return Ok(None);
            };
            let is_same = last.is_some_and(|last| last.is_near(&now));
            last = Some(now);
            if n >= 2 && is_same {
                break;
            }
        }
        Ok(last)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn seconds(seconds: f64) -> Span {
    Span::from_ps((seconds * 1e12).round() as u64)
}
