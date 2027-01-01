//! Going back to an instant of the run. The bench does that by itself, from
//! what it remembers: [`Built::seek`](protobench_project::Built::seek). What
//! the window made of the run goes back with it here: how bright the lamps
//! look, what the meters read, what the traces and the monitor show, what is
//! known to be wrong, and where the hand left each knob.

use std::collections::VecDeque;

use protobench_contracts::{Span, Time};
use protobench_core::BenchError;
use protobench_engine_avr::{Mark, Trail};
use protobench_project::{Did, Finding, Found, Look, Past, Record, Search, Sought, findings};
use protobench_view::Scene;
use web_time::Instant;

use super::{MEMORY, Sim, Terminal, Trace};

/// How much before an instant is looked at to say what it looks like: for the
/// eye, about a picture, and for a meter some more.
const EYE: Span = Span::from_ms(16);
const METER: Span = Span::from_ms(100);
/// How many times what the run told may change and be kept.
const TOLD: usize = 2_000;
/// How many problems have their first instant kept.
const MARKS: usize = 40;

/// See the module.
#[derive(Default)]
pub(super) struct Travel {
    /// In how many bytes the run is remembered, when it is.
    most: Option<usize>,
    /// When each of the steps of the traces ended.
    steps: VecDeque<Time>,
    /// What the run told, each time it was something else.
    told: VecDeque<(Time, Record)>,
    /// When each thing that is dangerous was first seen to be so, in order;
    /// with no instant, it was so before the recording began.
    marks: Vec<(Option<Time>, Finding)>,
    /// What there was at the end of the run, while an earlier instant is
    /// looked at.
    ahead: Option<Box<Ahead>>,
    /// Whether the seconds before the instant that is looked at are known, and
    /// not only what is left of them from the end of the run.
    recalled: bool,
}

struct Ahead {
    /// How many times what came after was dropped when it was put here.
    dropped: u32,
    /// The instant that is looked at.
    at: Time,
    steps: VecDeque<Time>,
    traces: Vec<VecDeque<f32>>,
    channels: Vec<(Terminal, Trace)>,
    record: Record,
    unsent: Vec<u8>,
}

impl Travel {
    /// A step of the traces is over.
    pub(super) fn step(&mut self, now: Time) {
        self.steps.push_back(now);
        if self.steps.len() > MEMORY {
            self.steps.pop_front();
        }
    }

    /// What the run told is something else since the last time.
    pub(super) fn told(&mut self, record: &Record, now: Time) {
        if self.most.is_none() {
            return;
        }
        self.told.push_back((now, record.in_short()));
        if self.told.len() > TOLD {
            self.told.pop_front();
        }
    }

    /// These are dangerous now: of each that was not yet, this is when it
    /// began.
    pub(super) fn mark<'a>(&mut self, dangers: impl Iterator<Item = &'a Finding>, now: Time) {
        if self.most.is_none() {
            return;
        }
        for danger in dangers {
            let is_known = self.marks.iter().any(|(_, known)| known.is_same(danger));
            if !is_known && self.marks.len() < MARKS {
                self.marks.push((Some(now), danger.clone()));
            }
        }
    }
}

/// So long before an instant, or the start.
fn before(at: Time, by: Span) -> Time {
    Time::from_ps(at.as_ps().saturating_sub(by.as_ps()))
}

impl Sim {
    /// Remembers the run from now on, in at most so many bytes, to be able to
    /// go back; or no longer, and what it remembered is gone.
    pub(crate) fn remember(&mut self, most: Option<usize>) {
        if most.is_none() && self.is_back() {
            // Where it is has nothing after it any more.
            self.built.go_on();
        }
        self.goes_on();
        self.travel.most = most;
        self.travel.told.clear();
        self.travel.marks.clear();
        match most {
            Some(most) => {
                self.built.remember(most);
                let now = self.built.bench.now();
                // What was wrong already did not begin here, but for what is
                // so from the moment the power comes.
                let since = (now == Time::ZERO).then_some(now);
                let dangers: Vec<_> = self.dangers().map(|it| (since, it.clone())).collect();
                self.travel.marks = dangers;
                self.travel.told(&self.record, self.built.bench.now());
            }
            None => self.built.forget(),
        }
    }

    /// In how many bytes the run is remembered, when it is.
    pub(crate) fn remembers(&self) -> Option<usize> {
        self.travel.most
    }

    /// What there is to go back to.
    pub(crate) fn past(&self) -> Option<Past> {
        self.built.past()
    }

    /// Whether an instant before the end of the run is looked at.
    pub(crate) fn is_back(&self) -> bool {
        self.travel.ahead.is_some() && self.built.is_behind()
    }

    /// Goes to an instant of the run, before now or after, or to the nearest
    /// there is a way to, and stands still there. What came after is still
    /// there, until the run goes on from where it is or something is done to
    /// the bench. Whether the scene is another one now.
    pub(crate) fn go_to(&mut self, to: Time) -> bool {
        self.goes_on();
        let Some(past) = self.past() else {
            return false;
        };
        if self.running {
            self.run_or_pause();
        }
        self.debug.why = None;
        // What stopped it had not happened then.
        self.error = None;
        (self.owed, self.fine) = (0.0, 0.0);
        let mut ahead = self.travel.ahead.take().unwrap_or_else(|| {
            Box::new(Ahead {
                dropped: past.dropped,
                at: past.now,
                steps: self.travel.steps.clone(),
                traces: self.traces.clone(),
                channels: self
                    .channels
                    .iter()
                    .map(|channel| (channel.at, channel.trace.clone()))
                    .collect(),
                record: self.record.clone(),
                unsent: self.unsent.clone(),
            })
        });
        let first = if past.from == Time::ZERO {
            past.from
        } else {
            // What went just before the first instant is not known.
            past.from + EYE
        };
        let to = to.max(first).min(past.to);
        if let Err(error) = self.come_to(to) {
            self.error = Some(error.to_string());
            return false;
        }
        let now = self.built.bench.now();
        ahead.at = now;
        self.recall(&ahead, now);
        let is_other = self.follow_the_hand();
        self.facts = self.record.facts();
        self.findings = findings(&self.opened.project, Some(&self.facts));
        self.travel.ahead = self.built.is_behind().then_some(ahead);
        is_other
    }

    /// Goes on with a search for something that happened before now, for so
    /// many seconds of this computer. The bench is where it was after it, or
    /// where that happened, when it was found: [`Self::go_to`] shows it then.
    pub(crate) fn look_back(&mut self, search: &mut Search, budget: f64) -> Option<Look> {
        let started = Instant::now();
        let looked = loop {
            match self.built.look(search) {
                Ok(Look::Further(_)) if started.elapsed().as_secs_f64() < budget => {}
                Ok(Look::Further(at)) => {
                    let back = self.built.seek(search.from());
                    break back.map(|()| Look::Further(at));
                }
                looked => break looked,
            }
        };
        // What the points that are watched did meanwhile is of the past.
        for probe in self.channels.iter().filter_map(|channel| channel.probe) {
            self.built.bench.seen(probe);
        }
        match looked {
            Ok(look) => Some(look),
            Err(error) => {
                self.error = Some(error.to_string());
                None
            }
        }
    }

    /// The instruction the program was at just before now. The bench is there
    /// after it.
    pub(crate) fn instruction_before(&mut self) -> Option<Mark<u32>> {
        let mut search = self.built.search(Sought::Chip(Trail::Step));
        // One that sleeps for long was at none.
        match self.look_back(&mut search, 0.1)? {
            Look::Found(Found::Chip(mark)) => Some(mark),
            _ => None,
        }
    }

    /// When each thing that was dangerous in the run began to be so, in order,
    /// of what there is still a way back to.
    pub(crate) fn marks(&self) -> impl Iterator<Item = (Time, &Finding)> {
        let from = self.past().map(|past| past.from);
        let marks = self.travel.marks.iter();
        let marks = marks.filter_map(|(at, finding)| Some(((*at)?, finding)));
        marks.filter(move |(at, _)| from.is_some_and(|from| from <= *at))
    }

    /// Makes sure that the last seconds are known, of an earlier instant that
    /// is looked at too. They are done again for it, so it is for who asks
    /// about them, and not for every place the hand goes by.
    pub(crate) fn recall_the_last_seconds(&mut self) {
        if !self.is_back() || std::mem::replace(&mut self.travel.recalled, true) {
            return;
        }
        let project = &self.opened.project;
        if let Err(error) = self.record.recall(project, &mut self.built) {
            self.error = Some(error.to_string());
        }
        for channel in &self.channels {
            // What it did meanwhile was seen when it was so.
            if let Some(probe) = channel.probe {
                self.built.bench.seen(probe);
            }
        }
    }

    /// Goes there by way of a little before: the eye and the meters take that
    /// long to read what there is.
    fn come_to(&mut self, to: Time) -> Result<(), BenchError> {
        self.built.seek(before(to, METER))?;
        self.counted.clear();
        self.counted.push_back(self.count());
        self.built.seek(before(to, EYE))?;
        let (charges, passed, from) = (self.charges(), self.passed(), self.seconds());
        self.built.seek(to)?;
        let seconds = self.seconds() - from;
        if seconds > 0.0 {
            self.look(&charges, seconds);
            // As if it had been so for long; the dots stay where they are.
            let moved = self.moved.clone();
            self.follow(&passed, seconds, 1.0);
            self.moved = moved;
            self.meter();
        } else {
            // The power came just now.
            self.lamps.fill(0.0);
            self.flow.fill(0.0);
            for (n, read) in self.read.iter_mut().enumerate() {
                *read = (self.built.currents(n), self.built.voltage(n));
            }
        }
        Ok(())
    }

    /// What the window knew of the run at that instant.
    fn recall(&mut self, ahead: &Ahead, now: Time) {
        let steps = ahead.steps.partition_point(|at| *at <= now);
        self.travel.steps = ahead.steps.range(..steps).copied().collect();
        for (trace, all) in self.traces.iter_mut().zip(&ahead.traces) {
            *trace = all.range(..steps.min(all.len())).copied().collect();
        }
        for channel in &mut self.channels {
            // What it did on the way there is of the past.
            let seen = channel.probe.map(|probe| self.built.bench.seen(probe));
            let volts = seen
                .as_ref()
                .and_then(|seen| Some(Trace::after(seen.last()?)));
            let known = ahead.channels.iter().find(|(at, _)| *at == channel.at);
            channel.trace = known.map_or_else(
                || Trace::default().up_to(now, volts),
                |(_, trace)| trace.up_to(now, volts),
            );
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(count) = &mut channel.count {
                *count = count.afresh();
            }
        }
        let told = self.travel.told.partition_point(|(at, _)| *at <= now);
        let none = Record::default();
        let short = told.checked_sub(1).map(|last| &self.travel.told[last].1);
        let short = short.unwrap_or(&none);
        self.record = ahead.record.again(short, self.seconds());
        // Which parts are burnt, and what the program did with each pin, is of
        // the bench, that is there already.
        self.record.note_now(&self.built);
        self.travel.recalled = false;
        self.did = Did::default();
        self.heard.go_to(now.as_ps());
        self.unsent = if self.built.is_behind() {
            Vec::new()
        } else {
            ahead.unsent.clone()
        };
    }

    /// The buttons that were held, and where each knob and switch was. Whether
    /// a lever moved in the scene.
    fn follow_the_hand(&mut self) -> bool {
        for (part, first) in self.button_of.iter().enumerate() {
            let Some(first) = *first else { continue };
            if let Some(keys) = self.built.keys(part) {
                let count = self.keys_of(part);
                self.pressed[first..first + count].fill(false);
                for key in keys.held() {
                    self.pressed[first + key] = true;
                }
            } else {
                self.pressed[first] = self.built.is_held(part);
            }
        }
        let mut is_other = false;
        for (n, part) in self.opened.project.parts.iter_mut().enumerate() {
            let Some(kind) = self.built.kind(n).filter(|kind| *kind != part.kind) else {
                continue;
            };
            is_other |= !kind.looks_like(part.kind);
            part.kind = kind;
        }
        if is_other {
            self.scene = Scene::new(&self.opened.project);
        }
        is_other
    }

    /// Once the run went on from an earlier instant, what was known of what
    /// came after it never was.
    pub(super) fn goes_on(&mut self) {
        let dropped = self.built.dropped();
        let Some(ahead) = &self.travel.ahead else {
            return;
        };
        if dropped != Some(ahead.dropped) {
            let at = ahead.at;
            self.travel.ahead = None;
            self.travel.told.retain(|(told, _)| *told <= at);
            let marks = &mut self.travel.marks;
            marks.retain(|(began, _)| began.is_none_or(|began| began <= at));
            self.heard.go_on();
            // What it took note of was done to a run that is no more.
            self.recorder = None;
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
