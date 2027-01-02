//! What was seen of a project as it ran: what each part, each pin and the
//! board itself had to take lately, and what the program did with the pins.

use protobench_contracts::{PinUse, Time};
use protobench_core::{BenchError, Tally};

use crate::{
    Built, Did, Project, Reversed, SUPPLY_LIMIT, Terminal,
    lately::{BACK, History},
};

/// Over its limit for less than this share of a step, nothing warms: it is
/// the rush that fills a capacitor.
pub(crate) const RUSH: f64 = 0.02;
/// What has no limit of its own shorts the supply when it does for as good
/// as all of a step.
pub(crate) const SHORTS: f64 = 0.9;
/// How long the most something took is told, in simulated seconds.
const HELD: f64 = 1.0;
/// The board gives more than it can only when it does for this many steps in
/// a row: what fills a capacitor is over before.
const HEAVY: u32 = 5;
/// An electrolytic capacitor takes this much the wrong way, in volts.
pub(crate) const REVERSED: f64 = 0.8;
/// How long a program is given to get to a pin before it is said that it does
/// not use it, in simulated seconds: some wait for a sensor to wake first.
const AWAKE: f64 = 3.0;

/// The current that would warm a resistor as much as what went through it did.
/// For one that goes on and off it is exact, and that is what pins make.
pub(crate) fn steady(did: &Tally) -> f64 {
    let seconds = did.span.as_secs_f64();
    if seconds > 0.0 {
        (did.most * did.sum / seconds).sqrt()
    } else {
        0.0
    }
}

/// The most something took while it was over its limit, and when.
#[derive(Debug, Clone, Copy, Default)]
struct Worst(Option<(f64, f64)>);

impl Worst {
    /// Takes note of what there was up to `now`, when it was over a limit.
    fn hold(&mut self, over: Option<f64>, now: f64) {
        let kept = self.0.filter(|(_, at)| now - at < HELD);
        self.0 = match (kept, over) {
            (Some((most, _)), Some(new)) if most > new => kept,
            (_, Some(new)) => Some((new, now)),
            (_, None) => kept,
        };
    }

    /// The same of a step that ended `now`, when it was over its limit for
    /// more than `share` of it.
    fn note(&mut self, step: &Tally, share: f64, now: f64) {
        let is_over = step.over.as_secs_f64() > step.span.as_secs_f64() * share;
        self.hold(is_over.then_some(step.most), now);
    }

    fn most(self) -> Option<f64> {
        self.0.map(|(most, _)| most)
    }
}

/// How fast something gets warm, in seconds: what fills a capacitor does not
/// warm a regulator, and what goes on for a second does.
const WARMS: f64 = 0.5;

/// What something turns into heat.
#[derive(Debug, Clone, Copy, Default)]
struct Warmth {
    /// How many joules it had taken, and when.
    was: Option<(f64, f64)>,
    /// How many watts that is lately.
    watts: f64,
}

impl Warmth {
    /// Takes note of how many joules it took up to `now`.
    fn note(&mut self, joules: f64, now: f64) {
        let was = self.was.replace((joules, now));
        // There is none to begin with, and the time goes back too.
        let Some((before, since)) = was.filter(|(_, since)| *since < now) else {
            return;
        };
        let seconds = now - since;
        let watts = (joules - before) / seconds;
        self.watts += (watts - self.watts) * seconds / (seconds + WARMS);
    }
}

/// What is kept of a run, step by step. A look at it at any time is
/// [`Record::facts`].
#[derive(Debug, Clone, Default)]
pub struct Record {
    /// How long it ran, in simulated seconds.
    now: f64,
    parts: Vec<Worst>,
    /// How far each electrolytic capacitor went the wrong way.
    reversed: Vec<Worst>,
    /// The volts each module was fed with, and each pin was at, over what they
    /// stand.
    fed: Vec<Worst>,
    /// The heat of each part that has a limit for it, and what went over that.
    warm: Vec<Warmth>,
    hot: Vec<Worst>,
    volts: Vec<(Terminal, Worst)>,
    pins: Vec<(Terminal, Worst)>,
    chip: Worst,
    supply: Worst,
    /// What burned each part that did.
    burnt: Vec<Option<f64>>,
    /// Steps in a row in which the board gave more than it can.
    heavy: u32,
    /// What the program does with each pin of the board that is one of the
    /// chip.
    uses: Vec<(Terminal, PinUse)>,
    /// The last seconds, as they went.
    pub(crate) history: History,
}

impl Record {
    /// Takes note of a step that went by: `did` is what was counted in it.
    pub fn note(&mut self, project: &Project, built: &Built, did: &Did) {
        self.now = (built.bench.now() - Time::ZERO).as_secs_f64();
        let now = self.now;
        self.history.note(built, did, now);
        self.note_now(built);
        self.parts.resize(project.parts.len(), Worst::default());
        self.reversed.resize(project.parts.len(), Worst::default());
        self.fed.resize(project.parts.len(), Worst::default());
        for (n, (part, fed)) in project.parts.iter().zip(&mut self.fed).enumerate() {
            if let Some(limit) = part.kind.package().most_volts() {
                let volts = built.voltage(n);
                fed.hold((volts > limit).then_some(volts), now);
            }
        }
        self.warm.resize(project.parts.len(), Warmth::default());
        self.hot.resize(project.parts.len(), Worst::default());
        let hot = self.warm.iter_mut().zip(&mut self.hot);
        for (n, (part, (warm, hot))) in project.parts.iter().zip(hot).enumerate() {
            if let Some(limit) = part.kind.package().limits.watts {
                warm.note(built.heat(n), now);
                hot.hold((warm.watts > limit).then_some(warm.watts), now);
            }
        }
        let worst = self.parts.iter_mut().zip(&mut self.reversed);
        for (n, (part, (worst, reversed))) in project.parts.iter().zip(worst).enumerate() {
            let has_limit = part.kind.limit().is_some();
            // What feeds the others gives a rush too, and goes on.
            let is_rush = has_limit && part.kind.package().feeds().is_none();
            let share = if is_rush { RUSH } else { SHORTS };
            for way in did.parts.get(n).into_iter().flat_map(|did| &did.ways) {
                if part.kind.package().limits.by_heat {
                    let steady = steady(way);
                    let is_over = part.kind.limit().is_some_and(|limit| steady > limit);
                    worst.hold(is_over.then_some(steady), now);
                } else {
                    worst.note(way, share, now);
                }
            }
            if part.kind.package().reversed == Some(Reversed::Bursts) {
                let volts = -built.voltage(n);
                reversed.hold((volts > REVERSED).then_some(volts), now);
            }
        }

        let chip = project.board.chip();
        let nothing = (Terminal::Ground, Worst::default());
        self.pins.resize(did.pins.len(), nothing);
        self.volts.resize(did.pins.len(), nothing);
        let (mut given, mut taken) = (0.0, 0.0);
        let worst = self.pins.iter_mut().zip(&mut self.volts);
        for (((pin, worst), volts), did) in worst.zip(&did.pins) {
            *pin = did.pin;
            worst.note(&did.current, RUSH, now);
            let most = did.volts.most;
            *volts = (did.pin, volts.1);
            volts.1.hold((most > chip.stands()).then_some(most), now);
            let seconds = did.current.span.as_secs_f64();
            if seconds > 0.0 {
                // The chip has a limit for what its pins give and another
                // for what they take.
                let gives = built.given_by(did.pin) >= 0.0;
                let all = if gives { &mut given } else { &mut taken };
                *all += did.current.sum / seconds;
            }
        }
        let most = f64::max(given, taken);
        self.chip.hold((most > chip.gives()).then_some(most), now);

        let supplied = built.supplied();
        let is_heavy = supplied > SUPPLY_LIMIT;
        self.heavy = if is_heavy { self.heavy + 1 } else { 0 };
        let over = (self.heavy >= HEAVY).then_some(supplied);
        self.supply.hold(over, now);
    }

    /// Takes note of what a bench itself knows at any instant, with nothing
    /// having run: which parts are burnt and what burned them, and what the
    /// program did with each pin so far.
    pub fn note_now(&mut self, built: &Built) {
        self.burnt.clear();
        self.burnt
            .extend((0..built.count_parts()).map(|part| built.burnt_by(part)));
        let pins = built.board.pins().iter();
        self.uses.clear();
        self.uses
            .extend(pins.map(|(at, pin)| (*at, built.pin_use(*pin))));
    }

    /// Knows again how the last seconds before where the bench is went, which
    /// it does again for this: of an instant it went back to, there may be
    /// nothing of them left. The bench stays where it is.
    pub fn recall(&mut self, project: &Project, built: &mut Built) -> Result<(), BenchError> {
        let mut again: Option<Self> = None;
        built.retrace(BACK, |built, from, did| {
            let again = again.get_or_insert_with(|| Self {
                history: History::since((from - Time::ZERO).as_secs_f64()),
                ..Self::default()
            });
            again.note(project, built, did);
        })?;
        if let Some(again) = again {
            self.history = again.history;
        }
        Ok(())
    }

    /// The same with nothing of how the last seconds went, which is most of
    /// what it holds: to be kept, and gone back to with [`Record::again`].
    #[must_use]
    pub fn in_short(&self) -> Self {
        Self {
            now: self.now,
            parts: self.parts.clone(),
            reversed: self.reversed.clone(),
            fed: self.fed.clone(),
            warm: self.warm.clone(),
            hot: self.hot.clone(),
            volts: self.volts.clone(),
            pins: self.pins.clone(),
            chip: self.chip,
            supply: self.supply,
            heavy: self.heavy,
            uses: self.uses.clone(),
            burnt: self.burnt.clone(),
            history: History::default(),
        }
    }

    /// What it was at an instant before now, in simulated seconds: `short` is
    /// how it was the last time it changed before that.
    #[must_use]
    pub fn again(&self, short: &Self, now: f64) -> Self {
        let mut then = Self {
            now,
            history: self.history.up_to(now),
            ..short.in_short()
        };
        // What was over its limit is not told of for ever.
        let both = then.parts.iter_mut().chain(&mut then.reversed);
        let both = both.chain(&mut then.fed).chain(&mut then.hot);
        let pins = then.pins.iter_mut().chain(&mut then.volts);
        let pins = pins.map(|(_, worst)| worst);
        let all = both.chain(pins).chain([&mut then.chip, &mut then.supply]);
        for worst in all {
            worst.hold(None, now);
        }
        then
    }

    /// Whether a part took more than it takes, or than the board gives, in the
    /// last moments.
    pub fn burns(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|w| w.most().is_some())
    }

    /// What there is to say of the run up to now. Two that are the same find
    /// the same.
    pub fn facts(&self) -> Facts {
        let most = |all: &[Worst]| all.iter().map(|worst| worst.most()).collect();
        let over = |all: &[(Terminal, Worst)]| {
            let all = all.iter();
            all.filter_map(|(at, worst)| Some((*at, worst.most()?)))
                .collect()
        };
        Facts {
            is_awake: self.now >= AWAKE,
            uses: self.uses.clone(),
            parts: most(&self.parts),
            reversed: most(&self.reversed),
            fed: most(&self.fed),
            hot: most(&self.hot),
            volts: over(&self.volts),
            pins: over(&self.pins),
            chip: self.chip.most(),
            supply: self.supply.most(),
            burnt: self.burnt.clone(),
        }
    }
}

/// What a run told, as [`findings`](crate::findings()) takes it: only what was
/// over a limit, in amperes, and what the program did with the pins.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    /// Whether the program ran for long enough to have got to every pin.
    pub(crate) is_awake: bool,
    /// What the program does with each pin of the board that is one of the
    /// chip.
    uses: Vec<(Terminal, PinUse)>,
    parts: Vec<Option<f64>>,
    reversed: Vec<Option<f64>>,
    fed: Vec<Option<f64>>,
    hot: Vec<Option<f64>>,
    /// Each pin that was at more than it stands, and at how much.
    pub(crate) volts: Vec<(Terminal, f64)>,
    /// Each pin that gave or took too much, and how much.
    pub(crate) pins: Vec<(Terminal, f64)>,
    /// What all the pins gave, or took, together.
    pub(crate) chip: Option<f64>,
    /// What everything on 5 V took together.
    pub(crate) supply: Option<f64>,
    burnt: Vec<Option<f64>>,
}

impl Facts {
    /// What the program does with a pin of the board.
    pub fn pin(&self, pin: Terminal) -> PinUse {
        let place = self.uses.iter().find(|(at, _)| *at == pin);
        place.map(|(_, does)| *does).unwrap_or_default()
    }

    /// Only what the program does with the pins, and nothing that was measured:
    /// what is still known once the circuit is another.
    #[must_use]
    pub fn of_the_program(&self) -> Self {
        Self {
            is_awake: self.is_awake,
            uses: self.uses.clone(),
            parts: Vec::new(),
            reversed: Vec::new(),
            fed: Vec::new(),
            hot: Vec::new(),
            volts: Vec::new(),
            pins: Vec::new(),
            chip: None,
            supply: None,
            burnt: Vec::new(),
        }
    }

    /// The most a part took, when that was too much.
    pub(crate) fn part(&self, part: usize) -> Option<f64> {
        self.parts.get(part).copied().flatten()
    }

    /// What burned a part, when it is burnt: see [`Built::burnt_by`].
    pub(crate) fn burnt(&self, part: usize) -> Option<f64> {
        self.burnt.get(part).copied().flatten()
    }

    /// The modules that were fed with more volts than they stand, and with how
    /// many.
    pub(crate) fn overfed(&self) -> impl Iterator<Item = (usize, f64)> {
        let all = self.fed.iter().enumerate();
        all.filter_map(|(part, most)| Some((part, (*most)?)))
    }

    /// The parts that turned more into heat than they stand, and how many
    /// watts.
    pub(crate) fn hot(&self) -> impl Iterator<Item = (usize, f64)> {
        let all = self.hot.iter().enumerate();
        all.filter_map(|(part, most)| Some((part, (*most)?)))
    }

    /// Whether a capacitor was held the wrong way.
    pub(crate) fn is_reversed(&self, part: usize) -> bool {
        self.reversed.get(part).copied().flatten().is_some()
    }

    /// The most a pin gave or took, when that was too much.
    pub(crate) fn over(&self, pin: Terminal) -> Option<f64> {
        let found = self.pins.iter().find(|(known, _)| *known == pin);
        found.map(|(_, most)| *most)
    }
}
