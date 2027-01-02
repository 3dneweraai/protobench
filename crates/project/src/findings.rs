//! What is wrong with a circuit, or will not work, while it is built and while
//! it runs: every reason for it not to do what whoever builds it expects.
//!
//! Most of it is in the wiring alone. Some takes knowing what the program does
//! with the pins, and some takes measuring: that is in the [`Facts`] of a run,
//! and with none of them only the wiring is looked at.

mod driven;
pub(crate) mod wiring;
pub(crate) mod words;

pub use words::{Pick, Words, fill, nominal, quantity};

use std::mem::discriminant;

use protobench_contracts::Reads;
use protobench_library::Element;

use crate::{Facts, Kind, PIN_VOLTS, Project, Reversed, SUPPLY_LIMIT, Terminal};
use wiring::{How, Way, Wiring};

/// From how many ohms on a light has its resistor in it.
const RESISTOR: f64 = 50.0;

/// How much a finding matters, the worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// On a real table it breaks something.
    Breaks,
    /// Nothing breaks, and it does not work.
    Fails,
    /// Worth knowing: it may be meant, or not be done yet.
    Note,
}

/// What is wrong. Currents are in amperes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trouble {
    /// 5 V joined straight to ground.
    Short,
    /// 3.3 V joined straight to ground, or to 5 V.
    LowShort {
        /// Which of the two.
        to: Terminal,
    },
    /// A button or a switch that joins 5 V to ground when it closes.
    ShortsWhenClosed {
        /// What went through it, once it closed.
        most: Option<f64>,
    },
    /// An LED with nothing that holds its current back.
    NoResistor {
        /// What went through it, when that was too much.
        most: Option<f64>,
    },
    /// A part with a + and a − the wrong way around.
    Backwards,
    /// Two outputs on the same row.
    Fight,
    /// A motor, a servo or a relay that takes its power from a pin.
    DrivenStraight {
        /// The pin.
        pin: Terminal,
        /// What it gave, when that was too much.
        most: Option<f64>,
    },
    /// More through a pin than it takes.
    PinOver {
        /// The pin.
        pin: Terminal,
        /// How much.
        most: f64,
    },
    /// More through all the pins together than the chip takes.
    ChipOver {
        /// How much.
        most: f64,
    },
    /// More through a part than it takes, or than the board gives.
    PartOver {
        /// How much.
        most: f64,
        /// How much it takes; `None` for a part that does not burn, and is a
        /// short circuit.
        limit: Option<f64>,
    },
    /// A part that burned, and nothing goes through any more.
    Burnt {
        /// The most that went through it, where that is what burned it.
        most: Option<f64>,
        /// The volts it was held at the wrong way around, where that is.
        reversed: Option<f64>,
    },
    /// Everything on 5 V takes more than the board gives.
    Sags {
        /// How much.
        most: f64,
    },
    /// Everything on 3.3 V takes more than the board gives there.
    LowSags {
        /// How much.
        most: f64,
        /// How much it gives.
        limit: f64,
    },
    /// Legs that have to be joined to something, and are not.
    LooseLegs {
        /// Which, a bit for each in the order of [`Kind::legs`].
        legs: u64,
    },
    /// A part no wire reaches yet.
    Unjoined,
    /// A part whose legs are all joined to each other.
    Bypassed,
    /// A button or a switch that leaves the pin it is read by to chance when
    /// it is open.
    NoPull {
        /// The pin.
        pin: Terminal,
        /// Whether it goes to ground when it closes, so that the pull-up of
        /// the chip is all it needs.
        to_ground: bool,
    },
    /// A pin the program reads and nothing holds.
    Floating {
        /// The pin.
        pin: Terminal,
    },
    /// Parts on pins the program does nothing with.
    Untouched,
    /// Pins the program uses with nothing on them, and no wire either.
    NothingOn,
    /// Pins the program uses with a wire that ends where nothing else is.
    WireToNothing,
    /// A part of the I²C bus that is not on its two pins.
    OffBus {
        /// Whether it is on them the other way around.
        is_swapped: bool,
    },
    /// More volts on a pin, or on what feeds a module, than it stands.
    TooManyVolts {
        /// The most there was.
        most: f64,
        /// The most it stands.
        limit: f64,
    },
    /// A supply of its own whose − does not get to the ground of the board.
    NoCommonGround,
    /// The coils of a motor are mixed up on what drives it: the two ends of one
    /// are not on the two legs that go together.
    CrossedCoils,
    /// A rail of the breadboard that is used and gets no voltage.
    UnfedRail {
        /// Whether it is a red one.
        plus: bool,
    },
    /// A generator on a point that something else drives.
    GeneratorFights {
        /// Which, by its index.
        generator: usize,
        /// Another one that is there too.
        other: Option<usize>,
    },
}

impl Trouble {
    /// What it is in a word, for a program to know it by.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::LowShort { .. } => "low-short",
            Self::ShortsWhenClosed { .. } => "shorts-when-closed",
            Self::NoResistor { .. } => "no-resistor",
            Self::Backwards => "backwards",
            Self::Fight => "fight",
            Self::DrivenStraight { .. } => "driven-straight",
            Self::PinOver { .. } => "pin-over",
            Self::ChipOver { .. } => "chip-over",
            Self::PartOver { .. } => "part-over",
            Self::Burnt { .. } => "burnt",
            Self::Sags { .. } => "sags",
            Self::LowSags { .. } => "low-sags",
            Self::LooseLegs { .. } => "loose-legs",
            Self::Unjoined => "unjoined",
            Self::Bypassed => "bypassed",
            Self::NoPull { .. } => "no-pull",
            Self::Floating { .. } => "floating",
            Self::Untouched => "untouched",
            Self::NothingOn => "nothing-on",
            Self::WireToNothing => "wire-to-nothing",
            Self::OffBus { .. } => "off-bus",
            Self::TooManyVolts { .. } => "too-many-volts",
            Self::NoCommonGround => "no-common-ground",
            Self::CrossedCoils => "crossed-coils",
            Self::UnfedRail { .. } => "unfed-rail",
            Self::GeneratorFights { .. } => "generator-fights",
        }
    }

    /// The most that went through what it is about, where that was too much.
    pub fn most(self) -> Option<f64> {
        match self {
            Self::ShortsWhenClosed { most }
            | Self::NoResistor { most }
            | Self::DrivenStraight { most, .. }
            | Self::Burnt { most, .. } => most,
            Self::PinOver { most, .. }
            | Self::ChipOver { most }
            | Self::PartOver { most, .. }
            | Self::LowSags { most, .. }
            | Self::Sags { most } => Some(most),
            _ => None,
        }
    }
}

/// One thing that is wrong, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// What it is.
    pub trouble: Trouble,
    /// How much it matters.
    pub severity: Severity,
    /// The parts it is about, by index.
    pub parts: Vec<usize>,
    /// The wires it is about, by index.
    pub wires: Vec<usize>,
    /// The pins and the holes it is about.
    pub at: Vec<Terminal>,
}

impl Finding {
    /// Whether another tells the same, of the same place: how much went
    /// through it, and what else is there, may be other.
    pub fn is_same(&self, other: &Self) -> bool {
        discriminant(&self.trouble) == discriminant(&other.trouble) && self.place() == other.place()
    }

    /// What tells it from another of its sort: the parts, or the points.
    fn place(&self) -> (&[usize], &[Terminal]) {
        match self.trouble {
            Trouble::Short
            | Trouble::LowShort { .. }
            | Trouble::ChipOver { .. }
            | Trouble::LowSags { .. }
            | Trouble::Sags { .. } => (&[], &[]),
            Trouble::ShortsWhenClosed { .. }
            | Trouble::NoResistor { .. }
            | Trouble::DrivenStraight { .. }
            | Trouble::Backwards
            | Trouble::PartOver { .. }
            | Trouble::Burnt { .. }
            | Trouble::LooseLegs { .. }
            | Trouble::Unjoined
            | Trouble::Bypassed
            | Trouble::NoCommonGround
            | Trouble::CrossedCoils
            | Trouble::OffBus { .. } => (&self.parts, &[]),
            _ => (&[], &self.at),
        }
    }

    /// A name for it that stays while it is wrong, whatever else changes:
    /// `no-resistor:D1`. Those that are [the same](Self::is_same) have the
    /// same one.
    pub fn id(&self, project: &Project) -> String {
        let (parts, at) = self.place();
        let parts = parts.iter().filter_map(|part| project.parts.get(*part));
        let parts = parts.map(|part| part.id.clone());
        let places: Vec<String> = parts.chain(at.iter().map(Terminal::to_string)).collect();
        let what = self.trouble.tag();
        if places.is_empty() {
            what.to_owned()
        } else {
            format!("{what}:{}", places.join("+"))
        }
    }
}

/// What is wrong with a project, the worst first: from its wiring alone, and
/// from what a run of it told, when there is one.
pub fn findings(project: &Project, facts: Option<&Facts>) -> Vec<Finding> {
    let mut search = Search {
        wiring: Wiring::new(project, facts),
        found: Vec::new(),
    };
    search.short();
    if let Some(facts) = facts {
        search.burnt(facts);
    }
    for part in 0..project.parts.len() {
        search.part(part);
    }
    search.fights();
    search.generators();
    search.rails();
    if let Some(facts) = facts {
        search.pins(facts);
        search.measured(facts);
    }
    let mut found = search.found;
    // Those that are as bad stay in the order they were looked for.
    found.sort_by_key(|finding| finding.severity);
    found
}

struct Search<'a> {
    wiring: Wiring<'a>,
    found: Vec<Finding>,
}

impl Search<'_> {
    fn add(&mut self, severity: Severity, trouble: Trouble, parts: Vec<usize>, at: Vec<Terminal>) {
        self.found.push(Finding {
            trouble,
            severity,
            parts,
            wires: Vec::new(),
            at,
        });
    }

    fn legs_of(&self, part: usize) -> Vec<Terminal> {
        self.wiring.project.parts[part].legs.clone()
    }

    fn is_shorted(&self) -> bool {
        self.wiring.five == self.wiring.ground
    }

    /// 5 V joined to ground, or 3.3 V to either, and by which wires.
    fn short(&mut self) {
        let project = self.wiring.project;
        let (trouble, wires) = if self.is_shorted() {
            (Trouble::Short, shorting(project))
        } else if let Some(to) = self.wiring.low_to() {
            let wires = joining(project, Terminal::Three, to);
            (Trouble::LowShort { to }, wires.unwrap_or_default())
        } else {
            return;
        };
        let ends = wires.iter().map(|n| &self.wiring.project.wires[*n]);
        let at = ends.flat_map(|wire| [wire.from, wire.to]).collect();
        self.found.push(Finding {
            trouble,
            severity: Severity::Breaks,
            parts: Vec::new(),
            wires,
            at,
        });
    }

    /// The parts that burned, wherever they are.
    fn burnt(&mut self, facts: &Facts) {
        for (n, part) in self.wiring.project.parts.iter().enumerate() {
            let Some(by) = facts.burnt(n) else { continue };
            let by = (by > 0.0).then_some(by);
            let trouble = if part.kind.package().reversed == Some(Reversed::Bursts) {
                Trouble::Burnt {
                    most: None,
                    reversed: by,
                }
            } else {
                Trouble::Burnt {
                    most: by,
                    reversed: None,
                }
            };
            self.add(Severity::Breaks, trouble, vec![n], part.legs.clone());
        }
    }

    /// What is wrong with a part where it is.
    fn part(&mut self, part: usize) {
        if self.loose(part) || self.bypassed(part) {
            return;
        }
        let package = self.wiring.project.parts[part].kind.package();
        if package.reversed.is_some() {
            self.backwards(part);
        }
        if package.lights > 0 {
            self.bare(part);
        }
        if package.is_contact() {
            self.shorts(part);
        }
        self.straight(part, &package.heavy);
        if let Some((_, minus)) = package.feeds() {
            self.grounded(part, minus);
        }
        self.coils(part, &package.bridges());
        if let Some(bus) = &package.i2c {
            self.bus(part, bus.sda, bus.scl);
        }
    }

    /// Legs joined to nothing. Answers whether there are any.
    fn loose(&mut self, part: usize) -> bool {
        let legs = &self.wiring.legs[part];
        let joined: Vec<bool> = legs
            .iter()
            .map(|net| self.wiring.is_joined(part, *net))
            .collect();
        let kind = self.wiring.project.parts[part].kind;
        if !joined.contains(&true) {
            let at = self.legs_of(part);
            self.add(Severity::Note, Trouble::Unjoined, vec![part], at);
            return true;
        }
        let missing = missing(kind, &joined, legs);
        if missing.is_empty() {
            return false;
        }
        let legs = missing.iter().fold(0_u64, |all, leg| all | 1_u64 << *leg);
        let all = self.legs_of(part);
        let at = missing.iter().filter_map(|leg| all.get(*leg).copied());
        let at = at.collect();
        let trouble = Trouble::LooseLegs { legs };
        self.add(Severity::Fails, trouble, vec![part], at);
        true
    }

    /// All its legs joined to each other by the wires around it.
    fn bypassed(&mut self, part: usize) -> bool {
        let legs = &self.wiring.legs[part];
        let Some(first) = legs.first().copied() else {
            return true;
        };
        let is_bypassed = legs.iter().all(|net| *net == first);
        // With 5 V joined to ground, that is what there is to say.
        if is_bypassed && !(self.is_shorted() && self.wiring.is_power(first)) {
            let at = self.legs_of(part);
            self.add(Severity::Fails, Trouble::Bypassed, vec![part], at);
        }
        is_bypassed
    }

    /// The ways through a part from its + to its −, of those asked for.
    fn polar(&self, part: usize, is_asked: impl Fn(&Way) -> bool) -> Vec<(usize, usize)> {
        let package = self.wiring.project.parts[part].kind.package();
        if package.is_store() {
            let legs = &self.wiring.legs[part];
            return legs
                .first()
                .copied()
                .zip(legs.get(1).copied())
                .into_iter()
                .collect();
        }
        let ways = self.wiring.ways.iter();
        let own = ways.filter(|way| way.part == part && matches!(way.how, How::Light | How::Diode));
        let own = own.filter(|way| is_asked(way));
        own.map(|way| (way.from, way.to)).collect()
    }

    /// Whether a light of a part comes with its resistor, as those of a module
    /// do: no LED has as many ohms of its own.
    fn is_held_back(&self, way: &Way) -> bool {
        let kind = self.wiring.project.parts[way.part].kind;
        let branch = kind.package().branches.get(way.branch);
        let Some(Element::Junction(junction)) = branch.map(|branch| &branch.is) else {
            return false;
        };
        let diode = junction.of(|name| kind.chosen(name));
        diode.is_some_and(|diode| diode.model().ohms >= RESISTOR)
    }

    /// A part the wrong way around: nothing but ground can be reached from its
    /// +, or nothing but 5 V from its −, and the other side is at something
    /// else.
    fn backwards(&mut self, part: usize) {
        let wiring = &self.wiring;
        let kind = wiring.project.parts[part].kind;
        let ends = |net: usize| -> Ends {
            let passes = |way: &Way, _| way.part != part && way.how != How::Supply;
            Ends::of(wiring, &wiring.reach(net, |net| wiring.is_end(net), passes))
        };
        let is_wrong = |(plus, minus): &(usize, usize)| {
            let (plus, minus) = (ends(*plus), ends(*minus));
            plus.is_only_ground() && (minus.five || minus.fed)
                || minus.is_only_five() && (plus.ground || plus.fed)
        };
        let reversed = kind.package().reversed;
        let is_diode = reversed == Some(Reversed::Blocks);
        let is_electrolytic = reversed == Some(Reversed::Bursts);
        let polar = self.polar(part, |_| true);
        // A diode is put against the current on purpose, to protect what is
        // beside it. Only one that is all there is on the way blocks it.
        let is_told = polar.iter().any(is_wrong) && (!is_diode || self.is_in_line(part));
        let is_measured = wiring.facts.is_some_and(|facts| facts.is_reversed(part));
        // The run only tells of what bursts.
        let severity = match (is_electrolytic, is_told || is_measured) {
            (true, true) => Severity::Breaks,
            (false, _) if is_told => Severity::Fails,
            _ => return,
        };
        let at = self.legs_of(part);
        self.add(severity, Trouble::Backwards, vec![part], at);
    }

    /// Whether a part of two legs is in line with one other thing: a leg of it
    /// is joined to a leg of another part and to nothing else.
    fn is_in_line(&self, part: usize) -> bool {
        let wiring = &self.wiring;
        wiring.legs[part].iter().any(|net| {
            let all = wiring.legs.iter().flatten();
            let is_plain = !wiring.is_power(*net) && wiring.pins_on(*net).next().is_none();
            is_plain && all.filter(|other| *other == net).count() == 2
        })
    }

    /// An LED with nothing that holds its current back between what feeds it
    /// and where it goes.
    fn bare(&mut self, part: usize) {
        let wiring = &self.wiring;
        let is_end = |net| wiring.is_end(net);
        // Along a contact either way, and along a diode only with the
        // current: against it, on the way back to what feeds the LED.
        let lets = |way: &Way, is_with: bool| match way.how {
            How::Metal | How::Contact => true,
            How::Channel | How::Diode => is_with,
            How::Light | How::Resists | How::Supply | How::Holds | How::Pushes => false,
        };
        let mut pins: Vec<Terminal> = Vec::new();
        let mut is_bare = false;
        for (plus, minus) in self.polar(part, |way| !self.is_held_back(way)) {
            let up = wiring.reach(plus, is_end, |way, along| lets(way, !along));
            let down = wiring.reach(minus, is_end, lets);
            let is_bare_end = |net: usize| is_end(net) && !wiring.is_held_back(net);
            let feeds = up
                .iter()
                .filter(|net| is_bare_end(**net) && **net != wiring.ground);
            let takes = down
                .iter()
                .filter(|net| is_bare_end(**net) && **net != wiring.five);
            let takes: Vec<usize> = takes.copied().collect();
            if feeds.clone().any(|net| takes.iter().any(|to| to != net)) {
                is_bare = true;
                let ends = feeds.chain(&takes);
                let on = ends.flat_map(|net| wiring.pins_on(*net));
                pins.extend(on.filter(|pin| wiring.feeds(*pin)));
            }
        }
        if !is_bare {
            return;
        }
        pins.sort_unstable();
        pins.dedup();
        let most = wiring.facts.and_then(|facts| facts.part(part));
        let mut at = self.legs_of(part);
        at.extend(pins);
        self.add(
            Severity::Breaks,
            Trouble::NoResistor { most },
            vec![part],
            at,
        );
    }

    /// A button or a switch between 5 V and ground.
    fn shorts(&mut self, part: usize) {
        let wiring = &self.wiring;
        let legs = &wiring.legs[part];
        let is_between = legs.contains(&wiring.five) && legs.contains(&wiring.ground);
        if !is_between || self.is_shorted() {
            return;
        }
        let most = wiring.facts.and_then(|facts| facts.part(part));
        let at = self.legs_of(part);
        let trouble = Trouble::ShortsWhenClosed { most };
        self.add(Severity::Breaks, trouble, vec![part], at);
    }

    /// Something strong that takes its power by these legs, and one of them is
    /// on a pin.
    fn straight(&mut self, part: usize, legs: &[usize]) {
        let wiring = &self.wiring;
        let nets = legs.iter().filter_map(|leg| wiring.legs[part].get(*leg));
        let mut nets = nets.filter(|net| !wiring.is_power(**net));
        let fed = |net: &usize| wiring.pins_on(*net).find(|pin| wiring.feeds(*pin));
        let Some(pin) = nets.find_map(fed) else {
            return;
        };
        let most = wiring.facts.and_then(|facts| facts.over(pin));
        let trouble = Trouble::DrivenStraight { pin, most };
        self.add(Severity::Breaks, trouble, vec![part], vec![pin]);
    }

    /// What feeds others, whose − has to get to the ground of the board.
    fn grounded(&mut self, part: usize, minus: usize) {
        let wiring = &self.wiring;
        let passes = |way: &Way, _| matches!(way.how, How::Metal | How::Contact | How::Channel);
        let from = wiring.legs[part][minus];
        if wiring
            .reach(from, |net| wiring.is_end(net), passes)
            .contains(&wiring.ground)
        {
            return;
        }
        let at = vec![wiring.project.parts[part].legs[minus]];
        self.add(Severity::Fails, Trouble::NoCommonGround, vec![part], at);
    }

    /// The coils on what gives each of them its current by two legs of its own.
    fn coils(&mut self, driver: usize, bridges: &[(usize, usize)]) {
        let own = |leg: usize| self.wiring.legs[driver][leg];
        let ends: Vec<(usize, usize)> = bridges.iter().map(|(a, b)| (own(*a), own(*b))).collect();
        let on = |net: usize| ends.iter().position(|(a, b)| *a == net || *b == net);
        let is_mixed = |way: &&Way| {
            let ends = on(way.from).zip(on(way.to));
            way.how == How::Resists && ends.is_some_and(|(one, other)| one != other)
        };
        let mixed = self.wiring.ways.iter().filter(is_mixed);
        let mut motors: Vec<usize> = mixed.map(|way| way.part).collect();
        motors.dedup();
        for motor in motors {
            let at = self.legs_of(motor);
            let parts = vec![motor, driver];
            self.add(Severity::Fails, Trouble::CrossedCoils, parts, at);
        }
    }

    /// A part of the I²C bus, which the board has on two pins of its own.
    fn bus(&mut self, part: usize, sda: usize, scl: usize) {
        let wiring = &self.wiring;
        let legs = &wiring.legs[part];
        let (Some(data), Some(clock)) = (legs.get(sda).copied(), legs.get(scl).copied()) else {
            return;
        };
        // A resistor in line does no harm.
        let on = |net: usize, pin: Terminal| {
            let passes = |way: &Way, _| way.part != part && way.how == How::Resists;
            let nets = wiring.reach(net, |net| wiring.is_power(net), passes);
            wiring
                .pins
                .iter()
                .any(|(p, at)| *p == pin && nets.contains(at))
        };
        let [its_data, its_clock] = wiring.project.board.two_wire();
        if on(data, its_data) && on(clock, its_clock) {
            return;
        }
        // A program may make the bus by itself, on any two pins.
        let is_moved = |net: usize| {
            let does = |pin| wiring.facts.map(|facts| facts.pin(pin));
            let mut pins = wiring.pins_on(net).filter_map(does);
            pins.any(|does| does.is_used() && !does.is_on_bus)
        };
        if is_moved(data) && is_moved(clock) {
            return;
        }
        let is_swapped = on(data, its_clock) && on(clock, its_data);
        let legs = self.legs_of(part);
        let at = [sda, scl]
            .into_iter()
            .filter_map(|leg| legs.get(leg).copied());
        let at = at.chain([its_data, its_clock]).collect();
        self.add(
            Severity::Fails,
            Trouble::OffBus { is_swapped },
            vec![part],
            at,
        );
    }

    /// Rows that more than one output pushes.
    fn fights(&mut self) {
        let wiring = &self.wiring;
        let does = |pin: Terminal| wiring.facts.map(|facts| facts.pin(pin)).unwrap_or_default();
        let pushes = |pin: &Terminal| does(*pin).is_output;
        let mut nets: Vec<usize> = wiring.outputs.iter().map(|(net, ..)| *net).collect();
        nets.extend(wiring.pins.iter().map(|(_, net)| *net));
        nets.sort_unstable();
        nets.dedup();
        let mut found = Vec::new();
        for net in nets {
            let own = wiring.outputs.iter().filter(|(at, ..)| *at == net);
            let own: Vec<(usize, usize)> = own.map(|(_, part, leg)| (*part, *leg)).collect();
            let mut pins: Vec<Terminal> = wiring.pins_on(net).filter(pushes).collect();
            if !own.is_empty() {
                // One pin that asks and listens in turns, as a sensor of
                // distance can be used with.
                pins.retain(|pin| does(*pin).reads != Reads::Yes);
            }
            let is_held = wiring.is_power(net) && !own.is_empty();
            if own.len() + pins.len() + usize::from(is_held) < 2 {
                continue;
            }
            let mut parts: Vec<usize> = own.iter().map(|(part, _)| *part).collect();
            parts.dedup();
            let legs = own
                .iter()
                .filter_map(|(part, leg)| wiring.project.parts[*part].legs.get(*leg).copied());
            let mut at = pins;
            at.extend(legs);
            at.extend(wiring.power_at(net).filter(|_| is_held));
            found.push((parts, at));
        }
        for (parts, at) in found {
            self.add(Severity::Breaks, Trouble::Fight, parts, at);
        }
    }

    /// Rails of the breadboard that something is on and nothing feeds.
    fn rails(&mut self) {
        let wiring = &self.wiring;
        let mut nets: Vec<usize> = wiring.rails.iter().map(|(_, net)| *net).collect();
        nets.sort_unstable();
        nets.dedup();
        let mut found = Vec::new();
        for net in nets {
            let parts = wiring.parts_on(net);
            let is_fed = wiring.is_power(net)
                || wiring.is_driven(net)
                || wiring.pins_on(net).next().is_some();
            if is_fed || parts.is_empty() {
                continue;
            }
            let on = wiring.rails.iter().filter(|(_, at)| *at == net);
            let at: Vec<Terminal> = on.map(|(hole, _)| *hole).collect();
            let plus = at
                .iter()
                .any(|hole| matches!(hole, Terminal::Rail { plus: true, .. }));
            // By a switch, or by what else opens and closes.
            let wanted = if plus { wiring.five } else { wiring.ground };
            let passes = |way: &Way, _| {
                matches!(
                    way.how,
                    How::Metal | How::Contact | How::Channel | How::Diode
                )
            };
            let reached = wiring.reach(net, |net| wiring.is_end(net), passes);
            if reached.contains(&wanted) || plus && wiring.has_volts(&reached) {
                continue;
            }
            found.push((plus, parts, at));
        }
        for (plus, parts, at) in found {
            self.add(Severity::Fails, Trouble::UnfedRail { plus }, parts, at);
        }
    }

    /// What the program does with the pins against what is on them.
    fn pins(&mut self, facts: &Facts) {
        let (mut bare, mut led) = (Vec::new(), Vec::new());
        let (mut untouched, mut parts_untouched) = (Vec::new(), Vec::new());
        let board = self.wiring.project.board;
        for &(pin, _) in board.pins() {
            let does = facts.pin(pin);
            let net = self.wiring.pins.iter().find(|(at, _)| *at == pin);
            let net = net.map(|(_, net)| *net);
            let others = net.map_or(Vec::new(), |net| self.wiring.parts_on(net));
            let is_tied = net.is_some_and(|net| self.wiring.is_power(net));
            if others.is_empty() && !is_tied {
                let joins = net.is_some_and(|net| {
                    self.wiring.pins_on(net).count() > 1 || self.wiring.has_generator(net)
                });
                let uses = does.was_output || does.reads == Reads::Yes || does.is_measured;
                // The board has an LED on one. The SPI takes four pins and most
                // of what is on it needs fewer.
                let is_own = pin == board.light() || does.is_on_bus;
                let is_wire = matches!(pin, Terminal::Analog(4 | 5)) && does.is_on_bus;
                let ends = net.filter(|_| !joins);
                let ends = ends.map_or(Vec::new(), |net| self.wiring.dead_ends(net));
                if !ends.is_empty() {
                    // Somebody took a wire from it, whichever pin it is.
                    if uses || does.is_on_bus {
                        led.push(pin);
                        led.extend(ends);
                    }
                } else if uses && !is_own && !joins || is_wire {
                    bare.push(pin);
                }
                continue;
            }
            let Some(net) = net.filter(|_| !is_tied) else {
                continue;
            };
            if !does.is_used() {
                // Another pin on the same row may be the one that is used.
                let mut same = self.wiring.pins_on(net);
                if facts.is_awake && !same.any(|pin| facts.pin(pin).is_used()) {
                    untouched.push(pin);
                    parts_untouched.extend(others);
                }
            } else if !does.is_output
                && !does.is_pulled_up
                && !does.is_on_bus
                && (does.reads == Reads::Yes || does.is_measured)
            {
                self.floats(facts, pin, net, others);
            }
        }
        if !untouched.is_empty() {
            parts_untouched.sort_unstable();
            parts_untouched.dedup();
            let trouble = Trouble::Untouched;
            self.add(Severity::Fails, trouble, parts_untouched, untouched);
        }
        if !bare.is_empty() {
            self.add(Severity::Note, Trouble::NothingOn, Vec::new(), bare);
        }
        if !led.is_empty() {
            self.add(Severity::Note, Trouble::WireToNothing, Vec::new(), led);
        }
    }

    /// A pin the program reads, on this net, if nothing holds it.
    fn floats(&mut self, facts: &Facts, pin: Terminal, net: usize, others: Vec<usize>) {
        let wiring = &self.wiring;
        let holds = |at: usize| {
            let mut pins = wiring.pins_on(at).filter(|other| *other != pin);
            wiring.is_power(at)
                || wiring.is_driven(at)
                || pins.any(|pin| facts.pin(pin).was_output || facts.pin(pin).is_pulled_up)
        };
        let passes =
            |way: &Way, _| matches!(way.how, How::Metal | How::Resists | How::Diode | How::Light);
        let near = wiring.reach(net, holds, passes);
        if near.iter().any(|net| holds(*net)) {
            return;
        }
        // What it is left to chance by: a contact that opens.
        let contacts = wiring.ways.iter().filter(|way| way.how == How::Contact);
        let contacts = contacts.filter_map(|way| {
            let beyond = match (near.contains(&way.from), near.contains(&way.to)) {
                (true, false) => way.to,
                (false, true) => way.from,
                _ => return None,
            };
            let far = wiring.reach(beyond, holds, passes);
            let to_ground = far.contains(&wiring.ground);
            (to_ground || wiring.has_volts(&far)).then_some((way, to_ground))
        });
        let contacts: Vec<(&Way, bool)> = contacts.collect();
        // Of a part that takes one leg to either of two others, one contact
        // closes as the other opens: with both at something, it holds the pin.
        let is_held = contacts.iter().any(|(way, _)| {
            let own = contacts.iter().filter(|(other, _)| other.part == way.part);
            let own: Vec<usize> = own.map(|(other, _)| other.branch).collect();
            self.takes_turns(way.part, &own)
        });
        if is_held {
            return;
        }
        let contact = contacts
            .iter()
            .map(|(way, to_ground)| (way.part, *to_ground));
        let (trouble, parts) = match contact.min_by_key(|(part, to_ground)| (!to_ground, *part)) {
            Some((part, to_ground)) => (Trouble::NoPull { pin, to_ground }, vec![part]),
            None => (Trouble::Floating { pin }, others),
        };
        self.add(Severity::Fails, trouble, parts, vec![pin]);
    }

    /// Whether one of these two contacts of a part closes as the other opens:
    /// they share a leg, and as the part is, one of them is closed.
    fn takes_turns(&self, part: usize, contacts: &[usize]) -> bool {
        let [one, other] = contacts else {
            return false;
        };
        let kind = self.wiring.project.parts[part].kind;
        let (package, settings) = (kind.package(), kind.settings());
        let ends = [one, other].map(|n| package.ends[*n]);
        let [(a, b), (c, d)] = ends;
        let is_closed = |n: &usize| package.branches[*n].closed.holds(&settings);
        (a == c || a == d || b == c || b == d) && is_closed(one) != is_closed(other)
    }

    /// What was measured over a limit, where what makes it so was not found
    /// in the wiring already.
    fn measured(&mut self, facts: &Facts) {
        // Nothing measured on a bench with its supply shorted means anything.
        if self.is_shorted() || self.wiring.low_to().is_some() {
            return;
        }
        let known = |found: &[Finding], is_it: &dyn Fn(&Finding) -> bool| {
            found
                .iter()
                .any(|f| f.severity == Severity::Breaks && is_it(f))
        };
        let mut is_short = false;
        let apart = self.wiring.fed_apart();
        for (n, part) in self.wiring.project.parts.iter().enumerate() {
            let Some(most) = facts.part(n) else { continue };
            // A resistor that takes more than the board gives is a short
            // circuit first of all.
            let is_all = part.kind.package().limits.by_heat && most > SUPPLY_LIMIT;
            let limit = part.kind.limit().filter(|_| !is_all);
            // What a supply of its own gives too much of is told of it.
            if limit.is_none() && apart.iter().any(|(fed, _)| *fed == n) {
                continue;
            }
            is_short |= limit.is_none();
            let is_told = |f: &Finding| {
                let takes_it = matches!(
                    f.trouble,
                    Trouble::NoResistor { .. }
                        | Trouble::ShortsWhenClosed { .. }
                        | Trouble::Burnt { .. }
                );
                takes_it && f.parts.contains(&n)
            };
            if known(&self.found, &is_told) {
                continue;
            }
            self.found.push(Finding {
                trouble: Trouble::PartOver { most, limit },
                severity: Severity::Breaks,
                parts: vec![n],
                wires: Vec::new(),
                at: part.legs.clone(),
            });
        }
        for &(pin, most) in &facts.pins {
            if known(&self.found, &|f| f.at.contains(&pin)) {
                continue;
            }
            let on = self.wiring.pins.iter().find(|(at, _)| *at == pin);
            let parts = on.map_or(Vec::new(), |(_, net)| self.wiring.parts_on(*net));
            let trouble = Trouble::PinOver { pin, most };
            self.add(Severity::Breaks, trouble, parts, vec![pin]);
        }
        for &(pin, most) in &facts.volts {
            let on = self.wiring.pins.iter().find(|(at, _)| *at == pin);
            let parts = on.map_or(Vec::new(), |(_, net)| self.wiring.parts_on(*net));
            let limit = self.wiring.project.board.chip().stands();
            let trouble = Trouble::TooManyVolts { most, limit };
            self.add(Severity::Breaks, trouble, parts, vec![pin]);
        }
        for (part, most) in facts.overfed() {
            let kind = self.wiring.project.parts[part].kind;
            let limit = kind.package().most_volts().unwrap_or(PIN_VOLTS);
            let trouble = Trouble::TooManyVolts { most, limit };
            let at = self.legs_of(part);
            self.add(Severity::Breaks, trouble, vec![part], at);
        }
        // Each pin within its limit, and all of them over that of the chip.
        if let Some(most) = facts.chip.filter(|_| facts.pins.is_empty()) {
            let pins: Vec<Terminal> = self.wiring.pins.iter().map(|(pin, _)| *pin).collect();
            let gives = pins.into_iter().filter(|pin| facts.pin(*pin).is_output);
            let at = gives.collect();
            self.add(Severity::Breaks, Trouble::ChipOver { most }, Vec::new(), at);
        }
        if let Some(most) = facts.supply.filter(|_| !is_short) {
            let trouble = Trouble::Sags { most };
            let at = vec![Terminal::Five];
            let parts = self.wiring.parts_on(self.wiring.five);
            self.add(Severity::Fails, trouble, parts, at);
        }
        let limit = self.wiring.project.board.most_from(Terminal::Three);
        let low = facts.low.zip(limit).zip(self.wiring.low);
        if let Some(((most, limit), net)) = low.filter(|_| !is_short) {
            let trouble = Trouble::LowSags { most, limit };
            let parts = self.wiring.parts_on(net);
            self.add(Severity::Fails, trouble, parts, vec![Terminal::Three]);
        }
    }
}

/// What can be reached from a point of the circuit.
#[derive(Debug, Clone, Copy)]
struct Ends {
    five: bool,
    ground: bool,
    /// A pin, or what a part drives.
    fed: bool,
}

impl Ends {
    fn of(wiring: &Wiring, nets: &[usize]) -> Self {
        // The 3.3 V of the board feeds too, and is neither of the two.
        let is_one = |net: usize| net == wiring.five || net == wiring.ground;
        let is_fed = |net: &usize| wiring.is_end(*net) && !is_one(*net);
        Self {
            five: nets.contains(&wiring.five),
            ground: nets.contains(&wiring.ground),
            fed: nets.iter().any(is_fed),
        }
    }

    fn is_only_ground(self) -> bool {
        self.ground && !self.five && !self.fed
    }

    fn is_only_five(self) -> bool {
        self.five && !self.ground && !self.fed
    }
}

/// The legs that a part needs joined to do anything, of those that are not.
/// Of some it takes any one: with none of them, all are told.
fn missing(kind: Kind, joined: &[bool], nets: &[usize]) -> Vec<usize> {
    let groups = kind.package().must_join.iter();
    groups
        .flat_map(|group| {
            let is_same = |leg: usize, own: usize| leg != own && nets.get(leg) == nets.get(own);
            group.missing(|leg| {
                joined.get(leg).copied().unwrap_or(false)
                    || group.or_to.iter().any(|own| is_same(leg, *own))
            })
        })
        .collect()
}

/// The most current there is for each part, in amperes, for those that have no
/// limit of their own: what the board gives, or what a supply that feeds them
/// does.
pub(crate) fn given(project: &Project) -> Vec<f64> {
    let mut all = vec![SUPPLY_LIMIT; project.parts.len()];
    let is_there = |part: &crate::Part| part.kind.package().feeds().is_some();
    if project.parts.iter().any(is_there) {
        for (part, gives) in Wiring::new(project, None).fed_apart() {
            all[part] = all[part].max(gives);
        }
    }
    all
}

/// The wires that take 5 V to ground, by the shortest way.
pub(crate) fn shorting(project: &Project) -> Vec<usize> {
    joining(project, Terminal::Five, Terminal::Ground).unwrap_or_default()
}

/// The wires from one point to another, by the shortest way. `None` when they
/// do not get there.
pub(crate) fn joining(project: &Project, from: Terminal, to: Terminal) -> Option<Vec<usize>> {
    let (start, end) = (from.strip(), to.strip());
    // Each strip that was reached, from which, and by which wire.
    let mut came: Vec<(Terminal, Option<(usize, usize)>)> = vec![(start, None)];
    let mut next = 0;
    while let Some((at, _)) = came.get(next).copied() {
        if at == end {
            let (mut wires, mut on) = (Vec::new(), next);
            while let Some((_, Some((before, wire)))) = came.get(on).copied() {
                wires.push(wire);
                on = before;
            }
            wires.reverse();
            return Some(wires);
        }
        for (n, wire) in project.wires.iter().enumerate() {
            let (from, to) = (wire.from.strip(), wire.to.strip());
            let to = if from == at {
                to
            } else if to == at {
                from
            } else {
                continue;
            };
            if came.iter().all(|(known, _)| *known != to) {
                came.push((to, Some((next, n))));
            }
        }
        next += 1;
    }
    None
}
