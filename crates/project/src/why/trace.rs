//! Follows what a part needs, one thing after the other, and stops at the
//! first that is missing.

use protobench_contracts::{PinUse, Reads};
use protobench_core::Tally;
use protobench_library::Shows;

use super::{Answer, Check, Proof, State, Step, Stray, Wish};
use crate::{
    Asked, Built, Deed, Facts, Finding, Kind, Need, Panel, Pixels, Project, Record, Severity, Talk,
    Terminal, Trouble,
    findings::wiring::{How, Way, Wiring},
    lately::{Lately, share},
};

/// More than this often a second, a light that goes on and off looks as if it
/// stayed on.
const FLICKER: f64 = 25.0;
/// The pulses a servo takes, and the shortest that asks a sensor of distance,
/// in seconds.
const PLACES: std::ops::Range<f64> = 0.3e-3..3e-3;
const TRIGGER: f64 = 9e-6;
/// What is heard, in hertz.
const HEARD: std::ops::RangeInclusive<f64> = 20.0..=20_000.0;
/// A voltage over this is high for a chip, and an output that is loaded still
/// gives more than the other.
const HIGH: f64 = 2.5;
const RAISED: f64 = 1.0;
/// Less than this is no current.
const LEAKS: f64 = 1e-5;
/// With less than this its light opens nothing in an optocoupler.
const GLIMMER: f64 = 1e-4;
/// What lasts no longer than this in all, in seconds, is only what happens
/// between two instructions of a program that starts.
const GLIMPSE: f64 = 1e-6;
/// A capacitor with less than this across it is empty, in volts.
const EMPTY: f64 = 0.1;

/// `None` when the chain ended there.
type Goes = Option<()>;

/// Where a current comes from, or goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Five,
    Ground,
    Pin(Terminal),
    /// What a part drives by itself, by this leg.
    Part(usize, usize),
}

/// A way to one of them.
#[derive(Debug)]
struct Route {
    end: End,
    /// The ways through other parts, by index, from the end to the part.
    ways: Vec<usize>,
    /// Whether the end is a pin that the program only looks at.
    is_weak: bool,
}

impl Step {
    /// One that passed, about a part.
    fn of(check: Check, part: usize) -> Self {
        Self {
            check,
            state: State::Passed,
            proof: None,
            parts: vec![part],
            leg: None,
            at: Vec::new(),
            stray: None,
            finding: None,
        }
    }

    /// One about a pin.
    fn on(check: Check, pin: Terminal) -> Self {
        Self {
            parts: Vec::new(),
            at: vec![pin],
            ..Self::of(check, 0)
        }
    }

    fn proof(mut self, proof: Proof) -> Self {
        self.proof = Some(proof);
        self
    }

    fn at(mut self, at: Terminal) -> Self {
        self.at.push(at);
        self
    }

    fn known(mut self, finding: Option<Finding>) -> Self {
        self.finding = finding;
        self
    }

    fn stray(mut self, stray: Option<Stray>) -> Self {
        self.stray = stray;
        self
    }
}

/// Whether a leg of a part reaches a pin of the chip, by wires and resistors.
pub(super) fn is_on_a_pin(project: &Project, part: usize) -> bool {
    let wiring = Wiring::new(project, None);
    let legs = wiring.legs[part].iter();
    legs.copied()
        .any(|net| pin_from(&wiring, part, net).is_some())
}

/// The nearest pin of the chip to a net, by metal and through resistors.
fn pin_from(wiring: &Wiring, part: usize, net: usize) -> Option<Terminal> {
    let passes = |way: &Way, _| way.part != part && matches!(way.how, How::Metal | How::Resists);
    let nets = wiring.reach(net, |net| wiring.is_power(net), passes);
    nets.into_iter().find_map(|net| wiring.pins_on(net).next())
}

pub(super) struct Trace<'a> {
    project: &'a Project,
    built: &'a Built,
    record: &'a Record,
    facts: &'a Facts,
    found: &'a [Finding],
    wiring: Wiring<'a>,
    lately: Lately,
    steps: Vec<Step>,
    /// The parts being followed, for none to be followed from itself.
    inside: Vec<usize>,
    /// Whether it was measured that what is being followed works: then what
    /// is not understood of the way there is not told as a fault.
    is_proven: bool,
}

impl<'a> Trace<'a> {
    pub(super) fn new(
        project: &'a Project,
        built: &'a Built,
        record: &'a Record,
        facts: &'a Facts,
        found: &'a [Finding],
    ) -> Self {
        Self {
            project,
            built,
            record,
            facts,
            found,
            wiring: Wiring::new(project, Some(facts)),
            lately: record.history.lately(),
            steps: Vec::new(),
            inside: Vec::new(),
            is_proven: false,
        }
    }

    pub(super) fn answer(self, wish: Wish) -> Answer {
        Answer {
            wish,
            steps: self.steps,
            seconds: self.lately.seconds,
        }
    }

    pub(super) fn follow(&mut self, wish: Wish) -> Goes {
        if let Some(short) = self.known(|f| f.trouble == Trouble::Short) {
            let mut step = Step::of(Check::Supply, 0).known(Some(short));
            step.parts.clear();
            return self.stop(step);
        }
        if let Some(when) = wish.when {
            self.meet_all(when, Deed::IsHeard)?;
        }
        self.meet_all(wish.part, wish.deed)?;
        match wish.when {
            Some(when) => self.reacts(wish.part, when),
            None => Some(()),
        }
    }

    // How a step ends.

    // It answers as those that end the chain do, for what comes last to be
    // told in the same way.
    #[allow(clippy::unnecessary_wraps)]
    fn pass(&mut self, step: Step) -> Goes {
        // Two ways may go through the same pin.
        if !self.steps.contains(&step) {
            self.steps.push(step);
        }
        Some(())
    }

    fn stop(&mut self, step: Step) -> Goes {
        self.end(step, State::Broken)
    }

    fn end(&mut self, mut step: Step, state: State) -> Goes {
        if self.is_proven {
            return Some(());
        }
        step.state = state;
        self.steps.push(step);
        None
    }

    /// It goes on when that is so, and ends there when it is not.
    fn check(&mut self, is_so: bool, step: Step) -> Goes {
        if is_so {
            self.pass(step)
        } else {
            self.stop(step)
        }
    }

    // What is known.

    fn known(&self, is_it: impl Fn(&Finding) -> bool) -> Option<Finding> {
        self.found.iter().find(|finding| is_it(finding)).cloned()
    }

    fn kind(&self, part: usize) -> Kind {
        self.project.parts[part].kind
    }

    fn net(&self, part: usize, leg: usize) -> usize {
        self.wiring.legs[part][leg]
    }

    fn leg(&self, part: usize, leg: usize) -> Terminal {
        self.project.parts[part].legs[leg]
    }

    fn step(&self, check: Check, part: usize, leg: usize) -> Step {
        Step {
            leg: Some(leg),
            ..Step::of(check, part).at(self.leg(part, leg))
        }
    }

    fn does(&self, pin: Terminal) -> PinUse {
        self.facts.pin(pin)
    }

    fn drives(&self, pin: Terminal) -> bool {
        let does = self.does(pin);
        does.was_output || does.is_on_bus
    }

    fn looks(&self, pin: Terminal) -> bool {
        let does = self.does(pin);
        does.reads != Reads::No || does.is_measured || does.is_on_bus
    }

    /// Whether something else is on a leg, or on another that is the same metal.
    fn is_joined(&self, part: usize, leg: usize) -> bool {
        let net = self.net(part, leg);
        let own = |way: &&Way| way.part == part && way.how == How::Metal;
        let same = self.wiring.ways.iter().filter(own);
        let same = same.filter(|way| way.from == net || way.to == net);
        let mut nets = same.flat_map(|way| [way.from, way.to]).chain([net]);
        nets.any(|net| self.wiring.is_joined(part, net))
    }

    /// The nearest pin to a leg.
    fn pin_of(&self, part: usize, leg: usize) -> Option<Terminal> {
        pin_from(&self.wiring, part, self.net(part, leg))
    }

    /// A pin the program drives, or looks at, with no part on it: what it was
    /// meant for may be somewhere else. The one of the LED on the board comes
    /// last.
    fn astray(&self, drives: bool) -> Option<Stray> {
        let is_astray = |pin: &Terminal| {
            let does = self.does(*pin);
            let is_used = if drives {
                does.was_output
            } else {
                does.reads == Reads::Yes || does.is_measured
            };
            let mut nets = self.wiring.pins.iter().filter(|(at, _)| at == pin);
            is_used && !does.is_on_bus && nets.all(|(_, net)| self.wiring.parts_on(*net).is_empty())
        };
        let board = self.project.board;
        let own = board.light();
        let pins = board.pins().iter().map(|(at, _)| *at);
        let mut pins = pins.filter(|pin| *pin != own);
        let pin = pins.find(is_astray).or(Some(own).filter(is_astray))?;
        let hole = self.project.wires.iter().find_map(|wire| {
            let ends = [(wire.from, wire.to), (wire.to, wire.from)];
            ends.into_iter()
                .find_map(|(near, far)| (near == pin).then_some(far))
        });
        Some(Stray { pin, hole })
    }

    /// A rail that nothing feeds, on one of these nets.
    fn dead_rail(&self, nets: &[usize]) -> Option<Finding> {
        let rails = self.wiring.rails.iter();
        let on: Vec<Terminal> = rails
            .filter(|(_, net)| nets.contains(net))
            .map(|(at, _)| *at)
            .collect();
        self.known(|f| {
            matches!(f.trouble, Trouble::UnfedRail { .. }) && f.at.iter().any(|at| on.contains(at))
        })
    }

    // The needs of a part, one by one.

    fn meet_all(&mut self, part: usize, deed: Deed) -> Goes {
        let needs = self.kind(part).needs(deed).unwrap_or_default();
        self.meet_some(part, deed, needs, |_| true)
    }

    fn meet_some(
        &mut self,
        part: usize,
        deed: Deed,
        needs: &[Need],
        counts: impl Fn(&Need) -> bool,
    ) -> Goes {
        if self.inside.contains(&part) {
            return Some(());
        }
        self.inside.push(part);
        let mut needs = needs.iter().filter(|need| counts(need));
        let goes = needs.try_for_each(|need| self.meet(part, deed, *need));
        self.inside.pop();
        goes
    }

    fn meet(&mut self, part: usize, deed: Deed, need: Need) -> Goes {
        match need {
            Need::Joined => self.joined(part),
            Need::Power(least) => self.powered(part, least),
            Need::Current {
                ways,
                least,
                is_polar,
            } => self.current(part, deed, ways, least, is_polar),
            Need::Opens => self.opens(part),
            Need::Closes => self.closes(part, 0),
            Need::Pin(leg) => self.on_pin(part, leg, false).map(drop),
            Need::Pulled(leg) => self.pulled(part, leg),
            Need::Told(leg, how) => self.told(part, leg, how),
            Need::Driven(leg) => self.driven(part, leg),
            Need::Bus(data, clock) => self.bus(part, data, clock),
            Need::Tied { leg, high } => self.tied(part, leg, high),
            Need::Answers(leg) => self.answers(part, leg),
            Need::Read(leg) => match self.pin_of(part, leg) {
                Some(pin) => self.reads(pin),
                None => Some(()),
            },
            Need::Either(some) => self.either(part, some),
            Need::Contact => self.contact(part),
            Need::Divides(leg) => self.divides(part, leg),
            Need::Keys => self.keys(part),
            Need::Knob => self.knob(part),
            Need::Does => self.shows(part, deed),
        }
    }

    /// It did not burn. That it worked a moment ago says nothing of now.
    fn whole(&mut self, part: usize) -> Goes {
        if !self.built.is_burnt(part) {
            return Some(());
        }
        let known =
            self.known(|f| matches!(f.trouble, Trouble::Burnt { .. }) && f.parts.contains(&part));
        self.steps.push(Step {
            state: State::Broken,
            ..Step::of(Check::Whole, part).known(known)
        });
        None
    }

    fn joined(&mut self, part: usize) -> Goes {
        self.whole(part)?;
        let known = self.known(|f| {
            let is_loose = matches!(
                f.trouble,
                Trouble::LooseLegs { .. }
                    | Trouble::Unjoined
                    | Trouble::Bypassed
                    | Trouble::NoCommonGround
                    | Trouble::CrossedCoils
            );
            is_loose && f.parts.contains(&part)
        });
        let step = Step::of(Check::Joined, part);
        match known {
            Some(finding) => {
                let at = finding.at.clone();
                self.stop(Step {
                    at,
                    ..step.known(Some(finding))
                })
            }
            None => self.pass(step),
        }
    }

    // Currents: where they come from, and where they go.

    /// What a net is at by itself, or can be.
    fn ends(&self, net: usize, part: usize) -> Vec<(End, bool)> {
        if net == self.wiring.five {
            return vec![(End::Five, false)];
        }
        if net == self.wiring.ground {
            return vec![(End::Ground, false)];
        }
        let outputs = self.wiring.outputs.iter();
        let driven = outputs.filter(|(at, from, _)| *at == net && *from != part);
        let driven = driven.map(|(_, from, leg)| (End::Part(*from, *leg), false));
        let pins = self.wiring.pins_on(net).map(|pin| {
            let does = self.does(pin);
            let looks = does.reads == Reads::Yes || does.is_measured;
            (End::Pin(pin), looks && !self.drives(pin))
        });
        driven.chain(pins).collect()
    }

    /// Every way from a net to where a current can come from, going `up`
    /// against it, or to where it can go; and the nets that were passed. One
    /// that is `strict` goes through a diode only as the current does.
    fn routes(&self, from: usize, part: usize, up: bool, strict: bool) -> (Vec<Route>, Vec<usize>) {
        // Each net, and from which it was reached, by which way.
        let mut seen: Vec<(usize, Option<(usize, usize)>)> = vec![(from, None)];
        let mut routes = Vec::new();
        let mut next = 0;
        while let Some((net, _)) = seen.get(next).copied() {
            let here = next;
            next += 1;
            let ends = self.ends(net, part);
            for (end, is_weak) in &ends {
                let (mut ways, mut at) = (Vec::new(), here);
                while let Some((_, Some((before, way)))) = seen.get(at).copied() {
                    ways.push(way);
                    at = before;
                }
                routes.push(Route {
                    end: *end,
                    ways,
                    is_weak: *is_weak,
                });
            }
            if ends.iter().any(|(_, is_weak)| !is_weak) {
                continue;
            }
            for (n, way) in self.wiring.ways.iter().enumerate() {
                // The two legs of a part that are the same metal are one.
                let is_own = way.part == part && way.how != How::Metal;
                if is_own || way.how == How::Supply {
                    continue;
                }
                let (to, is_along) = if way.from == net {
                    (way.to, true)
                } else if way.to == net {
                    (way.from, false)
                } else {
                    continue;
                };
                let one_way = matches!(way.how, How::Diode | How::Light | How::Channel);
                if strict && one_way && is_along == up {
                    continue;
                }
                if seen.iter().all(|(known, _)| *known != to) {
                    seen.push((to, Some((here, n))));
                }
            }
        }
        (routes, seen.into_iter().map(|(net, _)| net).collect())
    }

    /// The one of them that is likely meant: the nearest, and a pin rather
    /// than the supply.
    fn nearest(&self, net: usize, part: usize, up: bool, strict: bool) -> Option<Route> {
        let (routes, _) = self.routes(net, part, up, strict);
        let not = if up { End::Ground } else { End::Five };
        let rank = |route: &Route| match (route.end, up) {
            (End::Pin(_), true) | (End::Ground, _) => 0,
            (End::Part(..), true) | (End::Pin(_), false) => 1,
            _ => 2,
        };
        let fit = routes.into_iter().filter(|route| route.end != not);
        fit.min_by_key(|route| (route.is_weak, route.ways.len(), rank(route)))
    }

    /// What sends current through a way of a part, from its first leg to the
    /// other, and where that goes.
    fn load(&mut self, part: usize, branch: usize, is_polar: bool) -> Goes {
        let Some((mut plus, mut minus)) = self.kind(part).branches().get(branch).copied() else {
            return Some(());
        };
        let sides = |trace: &Self, plus: usize, minus: usize| {
            let up = trace.nearest(trace.net(part, plus), part, true, true);
            let down = trace.nearest(trace.net(part, minus), part, false, true);
            (up, down)
        };
        let (mut up, mut down) = sides(self, plus, minus);
        if up.is_none() || down.is_none() {
            let turned = sides(self, minus, plus);
            let is_turned = turned.0.is_some() && turned.1.is_some();
            if is_turned && is_polar {
                // Two LEDs that share a side reach each other the wrong way
                // too: of those, the checker knows. Of a module it says
                // nothing, and its supply is simply swapped.
                let mut ways = self.wiring.ways.iter();
                let is_supply = ways
                    .any(|way| way.part == part && way.branch == branch && way.how == How::Supply);
                let step = self.backwards(part);
                if is_supply || step.finding.is_some() {
                    return self.stop(step);
                }
            } else if is_turned {
                (up, down) = turned;
                std::mem::swap(&mut plus, &mut minus);
            }
        }

        let Some(up) = up else {
            return self.nowhere(part, plus, true);
        };
        let step = self.step(Check::Fed, part, plus);
        self.pass(self.through(step, &up))?;
        self.source(up.end, true)?;
        for way in &up.ways {
            self.along(*way)?;
        }

        let Some(down) = down else {
            return self.nowhere(part, minus, false);
        };
        let step = self.step(Check::Returns, part, minus);
        self.pass(self.through(step, &down))?;
        for way in down.ways.iter().rev() {
            self.along(*way)?;
        }
        self.source(down.end, false)
    }

    /// Names where a route ends, and the parts it goes through.
    fn through(&self, mut step: Step, route: &Route) -> Step {
        let end = match route.end {
            End::Five => Terminal::Five,
            End::Ground => Terminal::Ground,
            End::Pin(pin) => pin,
            End::Part(part, leg) => self.leg(part, leg),
        };
        // Where it comes from is told before the leg.
        step.at.insert(0, end);
        let own = step.parts.first().copied();
        let mut via: Vec<usize> = Vec::new();
        if let End::Part(part, _) = route.end {
            via.push(part);
        }
        via.extend(route.ways.iter().map(|way| self.wiring.ways[*way].part));
        via.dedup();
        step.parts
            .extend(via.into_iter().filter(|part| Some(*part) != own));
        step
    }

    fn backwards(&self, part: usize) -> Step {
        let known = self.known(|f| f.trouble == Trouble::Backwards && f.parts.contains(&part));
        Step {
            at: self.project.parts[part].legs.clone(),
            ..Step::of(Check::Faces, part).known(known)
        }
    }

    /// A leg that nothing feeds, or from which the current goes nowhere.
    fn nowhere(&mut self, part: usize, leg: usize, up: bool) -> Goes {
        let net = self.net(part, leg);
        // A diode in the way, the wrong way around.
        if let Some(route) = self.nearest(net, part, up, false) {
            let strict = self.routes(net, part, up, true).1;
            let blocks = |way: &&Way| {
                matches!(way.how, How::Diode | How::Light | How::Channel)
                    && strict.contains(&way.from) != strict.contains(&way.to)
            };
            let ways = route.ways.iter().map(|way| &self.wiring.ways[*way]);
            let blocker = ways.rev().find(blocks).map(|way| way.part);
            // Two LEDs that share a side reach each other the wrong way too.
            let turned = blocker.map(|part| self.backwards(part));
            if let Some(turned) = turned.filter(|step| step.finding.is_some()) {
                return self.stop(turned);
            }
        }
        let check = if up { Check::Fed } else { Check::Returns };
        let nets = self.routes(net, part, up, true).1;
        let stray = self.astray(true).filter(|_| up);
        let step = self.step(check, part, leg);
        self.stop(step.known(self.dead_rail(&nets)).stray(stray))
    }

    /// What is at the end of a route, being high or low.
    fn source(&mut self, end: End, high: bool) -> Goes {
        match end {
            End::Five | End::Ground => Some(()),
            End::Pin(pin) => {
                self.output(pin)?;
                self.level(pin, high)
            }
            End::Part(part, leg) => {
                let Some((deed, needs)) = self.kind(part).deeds().first() else {
                    return Some(());
                };
                let deed = *deed;
                let bridges = self.kind(part).package().bridges();
                let is_bridge = bridges.iter().any(|(a, b)| *a == leg || *b == leg);
                // A coil with its current is only held: to turn, what gives it
                // has to be told.
                let before = self.is_proven;
                self.is_proven &= !is_bridge;
                // What it takes for its outputs to say anything.
                let goes = self.meet_some(part, deed, needs, |need| {
                    matches!(
                        need,
                        Need::Joined
                            | Need::Power(_)
                            | Need::Tied { .. }
                            | Need::Driven(_)
                            | Need::Told(..)
                    )
                });
                self.is_proven = before;
                if !self.is_proven || is_bridge {
                    goes?;
                }
                // Each end of a coil is high and low by turns, and by little:
                // it is its current that is held.
                if is_bridge {
                    return Some(());
                }
                let range = self.lately.leg(part, leg);
                let (is_so, volts) = if high {
                    (range.high > RAISED, range.high)
                } else {
                    (range.low < HIGH, range.low)
                };
                let check = if high { Check::High } else { Check::Low };
                let mut step = self.step(check, part, leg);
                step.proof = Some(volts).filter(|v| v.is_finite()).map(Proof::Volts);
                if !is_so && self.kind(part).package().waits() {
                    return self.end(Step::of(Check::Tried, part), State::Untried);
                }
                self.check(is_so, step)
            }
        }
    }

    fn output(&mut self, pin: Terminal) -> Goes {
        let is_so = self.drives(pin);
        let mut step = Step::on(Check::Output, pin);
        // One the serial port or a bus has is not told by its register.
        if !self.does(pin).is_on_bus {
            let is_output = self.does(pin).is_output;
            step = step.proof(Proof::Direction { pin, is_output });
        }
        if !is_so {
            step = step.stray(self.astray(true));
        }
        self.check(is_so, step)
    }

    fn level(&mut self, pin: Terminal, high: bool) -> Goes {
        let volts = self.lately.pin(pin);
        let step = |check| Step::on(check, pin);
        if high {
            let is_so = volts.on.as_secs_f64() > GLIMPSE || volts.most > RAISED;
            return self.check(is_so, step(Check::High).proof(Proof::Volts(volts.most)));
        }
        if share(&volts) < 0.999 {
            return self.pass(step(Check::Low));
        }
        self.stop(step(Check::Low).proof(Proof::Volts(average(&volts))))
    }

    /// A way through another part, on the way of the current.
    fn along(&mut self, way: usize) -> Goes {
        let way = self.wiring.ways[way];
        self.whole(way.part)?;
        match way.how {
            How::Contact => self.closes(way.part, way.branch),
            // What opens it is what goes through the first way of the part: the
            // light of an optocoupler.
            How::Channel if self.is_steered(way) => {
                self.current(way.part, Deed::LetsThrough, 1, GLIMMER, true)
            }
            How::Channel => self.opens(way.part),
            _ => Some(()),
        }
    }

    fn is_steered(&self, way: Way) -> bool {
        let branches = &self.kind(way.part).package().branches;
        branches
            .get(way.branch)
            .is_some_and(|way| way.is.is_steered())
    }

    fn closes(&mut self, part: usize, branch: usize) -> Goes {
        let history = &self.record.history;
        let step = Step::of(Check::Closes, part);
        let kind = self.kind(part);
        if kind.needs(Deed::Pulls).is_some() {
            // The one it rests on is closed while nothing pulls it.
            let rests = &kind.package().branches[branch].closed;
            let is_pulled = !rests.holds(&kind.settings());
            if history.was_closed(part, is_pulled) {
                return self.pass(step);
            }
            if is_pulled {
                self.meet_all(part, Deed::Pulls)?;
            }
            return self.stop(step);
        }
        if history.was_closed(part, true) {
            self.pass(step)
        } else {
            self.end(step, State::Untried)
        }
    }

    fn opens(&mut self, part: usize) -> Goes {
        self.load(part, 1, true)?;
        if let Some((gate, source, threshold)) = self.kind(part).package().gate() {
            let (gate, source) = (self.lately.leg(part, gate), self.lately.leg(part, source));
            let volts = gate.high - source.low;
            let mut step = Step::of(Check::Opens, part);
            step.proof = Some(volts).filter(|v| v.is_finite()).map(Proof::Volts);
            return self.check(volts > threshold, step);
        }
        let base = self.lately.base(part);
        let is_open = base > LEAKS || self.lately.way(part, 0).on.as_secs_f64() > GLIMPSE;
        let step = Step::of(Check::Opens, part).proof(Proof::Amps(base));
        self.check(is_open, step)
    }

    fn current(
        &mut self,
        part: usize,
        deed: Deed,
        ways: usize,
        least: f64,
        is_polar: bool,
    ) -> Goes {
        let from = self.steps.len();
        // The first that fails, and whether that is what the program chose.
        let mut failed: Option<(bool, Vec<Step>)> = None;
        for branch in 0..ways {
            let Some((plus, minus)) = self.kind(part).branches().get(branch).copied() else {
                continue;
            };
            let is_joined = |leg| self.is_joined(part, leg);
            if ways > 1 && !(is_joined(plus) && is_joined(minus)) {
                continue;
            }
            let goes = self.one_way(part, deed, branch, least, is_polar);
            let steps = self.steps.split_off(from);
            if goes.is_some() {
                // One light of several is enough: the others may be off
                // because that is what it shows.
                self.steps.extend(steps);
                return Some(());
            }
            let last = steps.last().map(|step| step.check);
            let is_choice = matches!(last, Some(Check::Output | Check::High | Check::Low));
            if failed.as_ref().is_none_or(|(was, _)| *was && !is_choice) {
                failed = Some((is_choice, steps));
            }
        }
        match failed {
            Some((_, steps)) => {
                self.steps.extend(steps);
                None
            }
            None => self.stop(Step::of(Check::Fed, part)),
        }
    }

    fn one_way(
        &mut self,
        part: usize,
        deed: Deed,
        branch: usize,
        least: f64,
        is_polar: bool,
    ) -> Goes {
        let tally = self.lately.way(part, branch);
        let is_enough = tally.on.as_secs_f64() > GLIMPSE && tally.most >= least;
        let before = self.is_proven;
        self.is_proven |= is_enough;
        let goes = self.load(part, branch, is_polar);
        self.is_proven = before;
        goes?;
        let step = Step::of(Check::Carries { least }, part).proof(Proof::Amps(tally.most));
        self.check(is_enough, step)?;
        self.within(part)?;
        if deed == Deed::Blinks {
            return self.visible(part, branch, &tally);
        }
        Some(())
    }

    /// More than it takes goes through it, or through what feeds it.
    fn within(&mut self, part: usize) -> Goes {
        let known = self.known(|f| {
            let is_over = matches!(
                f.trouble,
                Trouble::NoResistor { .. }
                    | Trouble::PartOver { .. }
                    | Trouble::ShortsWhenClosed { .. }
                    | Trouble::DrivenStraight { .. }
            );
            is_over && f.severity == Severity::Breaks && f.parts.contains(&part)
        });
        let Some(finding) = known else {
            return Some(());
        };
        let mut step = Step::of(Check::Within, part);
        step.proof = finding.trouble.most().map(Proof::Amps);
        self.stop(step.known(Some(finding)))
    }

    fn visible(&mut self, part: usize, branch: usize, tally: &Tally) -> Goes {
        let step = Step::of(Check::Visible, part);
        let hertz = tally.hertz();
        let is_slow = hertz.is_none_or(|hertz| hertz <= FLICKER);
        let changes = tally.rises > 0 && tally.falls > 0;
        if changes && is_slow {
            return self.pass(match hertz {
                Some(hertz) => step.proof(Proof::Hertz(hertz)),
                None => step,
            });
        }
        // Dimmed by pulses too fast to see, it may still come and go.
        if self.record.history.swings(part, branch) >= 2 {
            return self.pass(step);
        }
        self.stop(match hertz.filter(|_| changes) {
            Some(hertz) => step.proof(Proof::Hertz(hertz)),
            None => step,
        })
    }

    // Modules: their supply, and what is said on their legs.

    fn powered(&mut self, part: usize, least: f64) -> Goes {
        let most = self.lately.across(part).high;
        let is_so = most >= least;
        let before = self.is_proven;
        self.is_proven |= is_so;
        let goes = self.load(part, 0, true);
        self.is_proven = before;
        goes?;
        let mut step = Step::of(Check::Powered { least }, part);
        step.proof = Some(most).filter(|v| v.is_finite()).map(Proof::Volts);
        self.check(is_so, step)
    }

    /// The pin a leg is on, or the end of the chain. One that `drives` it is
    /// looked for among the outputs of the program.
    fn on_pin(&mut self, part: usize, leg: usize, drives: bool) -> Option<Terminal> {
        let step = self.step(Check::OnPin, part, leg);
        let Some(pin) = self.pin_of(part, leg) else {
            let stray = self.astray(drives);
            self.stop(step.stray(stray))?;
            return None;
        };
        let mut step = step;
        step.at.insert(0, pin);
        self.pass(step)?;
        Some(pin)
    }

    /// One of these legs is on a pin that the program looks at. With more than
    /// one on a pin, it is the one that is looked at.
    fn either(&mut self, part: usize, some: &'static [usize]) -> Goes {
        let pins = some.iter().map(|leg| (*leg, self.pin_of(part, *leg)));
        let on: Vec<(usize, Terminal)> = pins.filter_map(|(leg, pin)| Some((leg, pin?))).collect();
        let heard = on.iter().find(|(_, pin)| self.looks(*pin));
        let Some(&(leg, pin)) = heard.or(on.first()) else {
            let stray = self.astray(false);
            return self.stop(Step::of(Check::OneOnPin(some), part).stray(stray));
        };
        self.on_pin(part, leg, false)?;
        self.reads(pin)
    }

    fn driven(&mut self, part: usize, leg: usize) -> Goes {
        let net = self.net(part, leg);
        if self.wiring.is_power(net) || self.wiring.is_driven(net) {
            return Some(());
        }
        let pin = self.on_pin(part, leg, true)?;
        self.output(pin)
    }

    fn told(&mut self, part: usize, leg: usize, how: Talk) -> Goes {
        if how == Talk::Trigger {
            // The other leg that is told of with it is the one that answers.
            let pins = self.pin_of(part, leg).zip(self.pin_of(part, leg + 1));
            let is_crossed =
                |(asks, hears): (Terminal, Terminal)| !self.drives(asks) && self.drives(hears);
            if let Some((asks, hears)) = pins.filter(|pins| is_crossed(*pins)) {
                let step = self.step(Check::Crossed, part, leg);
                return self.stop(Step {
                    at: vec![asks, hears],
                    ..step
                });
            }
        }
        let pin = self.on_pin(part, leg, true)?;
        self.output(pin)?;
        let volts = self.lately.pin(pin);
        let pulse = (volts.rises > 0).then(|| volts.on.as_secs_f64() / f64::from(volts.rises));
        let is_so = match how {
            Talk::Place => pulse.is_some_and(|pulse| PLACES.contains(&pulse)),
            Talk::Trigger => pulse.is_some_and(|pulse| pulse >= TRIGGER),
            Talk::Bits => volts.rises > 0,
            Talk::Question => self.answered(part) > 0,
        };
        let mut step = self.step(Check::Told(how), part, leg);
        step.at.insert(0, pin);
        step.proof = match how {
            Talk::Place | Talk::Trigger if volts.falls > 0 => pulse.map(Proof::Seconds),
            Talk::Place | Talk::Trigger => Some(Proof::Volts(average(&volts))),
            Talk::Bits | Talk::Question => None,
        };
        self.check(is_so, step)
    }

    /// How many times a sensor that is asked answered.
    fn answered(&self, part: usize) -> u32 {
        self.built.asked(part).map_or(0, Asked::answered)
    }

    fn pulled(&mut self, part: usize, leg: usize) -> Goes {
        let volts = self.lately.leg(part, leg).high;
        let mut step = self.step(Check::Held, part, leg);
        if let Some(pin) = self.pin_of(part, leg) {
            step.at.insert(0, pin);
        }
        step.proof = Some(volts).filter(|v| v.is_finite()).map(Proof::Volts);
        self.check(volts > HIGH, step)
    }

    fn tied(&mut self, part: usize, leg: usize, high: bool) -> Goes {
        let range = self.lately.leg(part, leg);
        let (is_so, volts) = if high {
            (range.high > HIGH, range.high)
        } else {
            (range.low < HIGH, range.low)
        };
        let check = if high { Check::High } else { Check::Low };
        let mut step = self.step(check, part, leg);
        step.proof = Some(volts).filter(|v| v.is_finite()).map(Proof::Volts);
        self.check(is_so, step)
    }

    fn bus(&mut self, part: usize, data: usize, clock: usize) -> Goes {
        let known =
            self.known(|f| matches!(f.trouble, Trouble::OffBus { .. }) && f.parts.contains(&part));
        let mut step = self.step(Check::OnBus, part, data);
        step.at = [data, clock]
            .into_iter()
            .filter_map(|leg| self.pin_of(part, leg))
            .collect();
        if known.is_some() {
            return self.stop(step.known(known));
        }
        self.pass(step)?;
        let mut step = self.step(Check::Told(Talk::Bits), part, clock);
        let Some(pin) = self.pin_of(part, clock) else {
            return self.stop(step);
        };
        step.at.insert(0, pin);
        // The two resistors on the module hold it high: talking is going
        // down.
        self.check(self.lately.pin(pin).falls > 0, step)
    }

    fn answers(&mut self, part: usize, leg: usize) -> Goes {
        let mut step = self.step(Check::Answers, part, leg);
        if self.built.asked(part).is_some() {
            let count = self.answered(part);
            return self.check(count > 0, step.proof(Proof::Count(count)));
        }
        let Some(pin) = self.pin_of(part, leg) else {
            return Some(());
        };
        step.at.insert(0, pin);
        let volts = self.lately.pin(pin);
        if self.kind(part).package().waits() {
            if volts.on.as_ps() == 0 {
                return self.end(Step::of(Check::Tried, part), State::Untried);
            }
            return self.pass(step.proof(Proof::Volts(volts.most)));
        }
        if volts.rises == 0 {
            return self.stop(step);
        }
        let pulse = volts.on.as_secs_f64() / f64::from(volts.rises);
        self.pass(step.proof(Proof::Seconds(pulse)))
    }

    // Pins the program looks at.

    fn reads(&mut self, pin: Terminal) -> Goes {
        let step = Step::on(Check::Reads, pin);
        if self.looks(pin) {
            return self.pass(step);
        }
        let stray = self.astray(false);
        self.stop(step.stray(stray))
    }

    fn held(&mut self, pin: Terminal) -> Goes {
        let known = self.known(|f| match f.trouble {
            Trouble::NoPull { pin: at, .. } | Trouble::Floating { pin: at } => at == pin,
            _ => false,
        });
        let step = Step::on(Check::Held, pin);
        match known {
            Some(finding) => self.stop(step.known(Some(finding))),
            None => self.pass(step),
        }
    }

    fn contact(&mut self, part: usize) -> Goes {
        let pins = [0, 1].map(|leg| self.pin_of(part, leg));
        // Between two pins, one of them asks and the other hears.
        let side = match pins {
            [Some(one), Some(other)] => usize::from(!self.looks(one) && self.looks(other)),
            [None, Some(_)] => 1,
            _ => 0,
        };
        let pin = self.on_pin(part, side, false)?;
        let other = 1 - side;
        let passes = |way: &Way, _| {
            way.part != part && matches!(way.how, How::Metal | How::Resists | How::Contact)
        };
        let from = self.net(part, other);
        let is_held = |net: usize| {
            self.wiring.is_power(net) || self.wiring.pins_on(net).any(|pin| self.drives(pin))
        };
        let nets = self.wiring.reach(from, is_held, passes);
        let end = nets.iter().copied().find(|net| is_held(*net));
        let mut step = self.step(Check::Returns, part, other);
        let Some(end) = end else {
            let known = self.dead_rail(&nets);
            return self.stop(step.known(known));
        };
        let end = if end == self.wiring.five {
            Some(Terminal::Five)
        } else if end == self.wiring.ground {
            Some(Terminal::Ground)
        } else {
            self.wiring.pins_on(end).next()
        };
        if let Some(end) = end {
            step.at.insert(0, end);
        }
        self.pass(step)?;
        self.reads(pin)?;
        self.held(pin)?;

        let history = &self.record.history;
        let was_both = history.was_closed(part, true) && history.was_closed(part, false);
        let tried = Step::of(Check::Tried, part);
        if !was_both {
            return self.end(tried, State::Untried);
        }
        let closed = share(&history.while_closed(part, true).pin(pin));
        let open = share(&history.while_closed(part, false).pin(pin));
        let volts = average(&self.lately.pin(pin));
        self.pass(tried)?;
        let step = Step {
            at: vec![pin],
            ..Step::of(Check::Changes, part)
        };
        if (closed - open).abs() > 0.5 {
            self.pass(step)
        } else {
            self.stop(step.proof(Proof::Volts(volts)))
        }
    }

    fn divides(&mut self, part: usize, slide: Option<usize>) -> Goes {
        let mut legs = 0..self.kind(part).legs().len();
        let leg = slide.or_else(|| legs.find(|leg| self.pin_of(part, *leg).is_some()));
        let pin = self.on_pin(part, leg.unwrap_or(0), false)?;
        let on = self.wiring.pins.iter().find(|(at, _)| *at == pin);
        let Some(net) = on.map(|(_, net)| *net) else {
            return Some(());
        };
        let passes = |way: &Way, _| matches!(way.how, How::Metal | How::Resists);
        let nets = self
            .wiring
            .reach(net, |net| self.wiring.is_power(net), passes);
        let has_five = nets.contains(&self.wiring.five) || self.does(pin).is_pulled_up;
        let has_ground = nets.contains(&self.wiring.ground);
        let step = Step {
            at: vec![pin],
            ..Step::of(
                Check::Divides {
                    to_ground: !has_ground,
                },
                part,
            )
        };
        self.check(has_five && has_ground, step)?;
        let does = self.does(pin);
        let volts = Proof::Volts(average(&self.lately.pin(pin)));
        if matches!(pin, Terminal::Digital(_)) && does.reads == Reads::No {
            return self.stop(Step::on(Check::Measures, pin).proof(volts));
        }
        if self.looks(pin) {
            return self.pass(Step::on(Check::Reads, pin).proof(volts));
        }
        self.reads(pin)
    }

    /// The pins some legs are on, of those that are joined to something.
    fn pins_of(&mut self, part: usize, legs: &[usize]) -> Option<Vec<Terminal>> {
        let mut pins = Vec::new();
        for leg in legs {
            if self.wiring.is_joined(part, self.net(part, *leg)) {
                pins.push(self.on_pin(part, *leg, false)?);
            }
        }
        Some(pins)
    }

    fn keys(&mut self, part: usize) -> Goes {
        let rows = self.pins_of(part, &[0, 1, 2, 3])?;
        let columns = self.pins_of(part, &[4, 5, 6, 7])?;
        let reads = |pins: &[Terminal]| {
            let does = |pin: &&Terminal| self.does(**pin).reads == Reads::Yes;
            pins.iter().filter(does).count()
        };
        let (heard, asks) = if reads(&rows) > reads(&columns) {
            (rows, columns)
        } else {
            (columns, rows)
        };
        for pin in &heard {
            self.reads(*pin)?;
        }
        for pin in &asks {
            self.output(*pin)?;
        }
        for pin in &heard {
            self.held(*pin)?;
        }
        self.tried_on(part, &heard)
    }

    fn knob(&mut self, part: usize) -> Goes {
        let pins = self.pins_of(part, &[4, 3, 2])?;
        for pin in &pins {
            self.reads(*pin)?;
        }
        for pin in &pins {
            self.held(*pin)?;
        }
        self.tried_on(part, &pins)
    }

    /// Whether somebody pressed or turned it, and any of its pins changed.
    fn tried_on(&mut self, part: usize, pins: &[Terminal]) -> Goes {
        let is_keypad = !self.kind(part).package().keys.is_empty();
        let while_held = self.record.history.while_closed(part, true);
        let seen = if is_keypad { &while_held } else { &self.lately };
        let changed = pins.iter().copied().find(|pin| seen.pin(*pin).falls > 0);
        let was_tried = if is_keypad {
            while_held.seconds > 0.0
        } else {
            changed.is_some()
        };
        let tried = Step::of(Check::Tried, part);
        if !was_tried {
            return self.end(tried, State::Untried);
        }
        self.pass(tried)?;
        let step = Step::of(Check::Changes, part);
        match changed {
            Some(pin) => self.pass(step.at(pin)),
            None => self.stop(step),
        }
    }

    // What a part shows for itself.

    fn shows(&mut self, part: usize, deed: Deed) -> Goes {
        let step = Step::of(Check::Does(deed), part);
        let package = self.kind(part).package();
        if package.is_store() {
            return self.holds(part, package.reversed.is_some());
        }
        // The last of what it shows is what tells the most.
        let (is_so, proof) = match package.shows.last() {
            Some(Shows::Note) => {
                let gaps = self.lately.way(part, 0).gaps;
                let hertz = gaps.map(|(short, _)| 1.0 / short.as_secs_f64());
                let is_heard = hertz.is_some_and(|hertz| HEARD.contains(&hertz));
                (is_heard, hertz.map(Proof::Hertz))
            }
            Some(Shows::Speed) => {
                let speed = self.built.moves(part).speed();
                (true, (speed > 0.01).then_some(Proof::Share(speed)))
            }
            Some(Shows::Angle) => {
                let steps = self.built.steps(part).unwrap_or_default();
                let is_there = steps.lost.abs() < 1.0 && !steps.is_clashing;
                let angle = self.built.moves(part).angle;
                (is_there, Some(Proof::Degrees(angle)))
            }
            Some(Shows::Pull) => {
                let is_pulled = self.record.history.was_closed(part, true);
                (is_pulled, Some(Proof::Volts(self.volts_across(part))))
            }
            Some(Shows::Text) if package.has_screen() => {
                let screen = self.built.screen(part);
                let lines = screen.map(|screen| screen.lines().map(|l| l.trim().to_owned()));
                let line = lines.into_iter().flatten().find(|line| !line.is_empty());
                let has_dots = screen.is_some_and(|s| s.dots().iter().any(|dots| *dots != 0));
                (line.is_some() || has_dots, line.map(Proof::Text))
            }
            Some(Shows::Text) if self.built.written(part).is_some() => {
                let text = self.built.written(part).unwrap_or_default();
                let text = text.trim();
                (!text.is_empty(), Some(Proof::Text(text.to_owned())))
            }
            Some(Shows::Dots) => {
                let panel = self.built.panel(part);
                let lit = panel.filter(|panel| panel.is_on()).map_or(0, Panel::count);
                (lit > 0, Some(Proof::Count(lit)))
            }
            Some(Shows::Colors) => {
                let colors = self.built.pixels(part).map(Pixels::colors);
                let lit = colors.into_iter().flatten().filter(|c| *c != [0; 3]);
                let lit = u32::try_from(lit.count()).unwrap_or(u32::MAX);
                (lit > 0, Some(Proof::Count(lit)))
            }
            Some(Shows::Outputs) => {
                let outputs = package.bits.iter();
                let high = outputs.filter(|leg| self.lately.leg(part, **leg).high > HIGH);
                let high = u32::try_from(high.count()).unwrap_or(u32::MAX);
                (high > 0, Some(Proof::Count(high)))
            }
            // The rest shows it by the current that goes through it.
            _ => return Some(()),
        };
        self.check(is_so, Step { proof, ..step })
    }

    /// The most there was across a part, whichever way.
    fn volts_across(&self, part: usize) -> f64 {
        let across = self.lately.across(part);
        let most = across.high.max(-across.low);
        if most.is_finite() { most } else { 0.0 }
    }

    /// A capacitor that got a charge.
    fn holds(&mut self, part: usize, is_polar: bool) -> Goes {
        let known = self.known(|f| f.trouble == Trouble::Backwards && f.parts.contains(&part));
        if known.is_some() {
            return self.stop(self.backwards(part));
        }
        let volts = self.volts_across(part);
        let is_so = volts > EMPTY;
        let before = self.is_proven;
        self.is_proven |= is_so;
        let goes = self.load(part, 0, is_polar);
        self.is_proven = before;
        goes?;
        let step = Step::of(Check::Does(Deed::Charges), part);
        self.check(is_so, step.proof(Proof::Volts(volts)))
    }

    /// Whether a part did something else once another was closed.
    fn reacts(&mut self, part: usize, when: usize) -> Goes {
        let history = &self.record.history;
        let lights = self.kind(part).lights().max(1);
        let deeds = self.kind(part).deeds().iter();
        let mut needs = deeds.flat_map(|(_, needs)| needs.iter());
        let is_counted = needs.any(|need| matches!(need, Need::Current { .. }));
        if !is_counted || !history.was_closed(when, true) || !history.was_closed(when, false) {
            // What has no contact, or does not show by its current.
            return Some(());
        }
        let closed = history.while_closed(when, true);
        let open = history.while_closed(when, false);
        let mut step = Step::of(Check::Reacts, part);
        step.parts.push(when);
        // One that goes on and off by itself has to be looked at for a while.
        let mut is_brief = false;
        for way in 0..lights {
            let all = self.lately.way(part, way);
            let (with, without) = (closed.way(part, way), open.way(part, way));
            let differs = (share(&with) - share(&without)).abs();
            let hertz = all.hertz().filter(|hertz| *hertz <= FLICKER);
            let turns = hertz.map(|hertz| hertz * closed.seconds.min(open.seconds));
            let is_seen = turns.is_none_or(|turns| turns >= 1.0);
            // At another pace, counted over a few times at least.
            let pace = |tally: &Tally, seconds: f64| f64::from(tally.rises) / seconds;
            let paces = [pace(&with, closed.seconds), pace(&without, open.seconds)];
            let (slow, fast) = (paces[0].min(paces[1]), paces[0].max(paces[1]));
            let is_paced = with.rises.max(without.rises) >= 3 && fast > 1.5 * slow;
            if differs > 0.8
                || is_seen && (differs > 0.1 || is_paced)
                || history.switches(part, way, when)
            {
                return self.pass(step);
            }
            is_brief |= !is_seen;
        }
        let state = if is_brief {
            State::Untried
        } else {
            State::Broken
        };
        self.end(step, state)
    }
}

/// The voltage as a meter reads it.
fn average(volts: &Tally) -> f64 {
    let seconds = volts.span.as_secs_f64();
    if seconds > 0.0 {
        volts.sum / seconds
    } else {
        0.0
    }
}
