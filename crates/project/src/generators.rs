//! The generators on the bench: what drives a point of the circuit with no
//! program for it. They are of the project, as an instrument on its table is,
//! and not of the circuit: no shopping list or schematic has them.

use protobench_contracts::Ohm;
use protobench_instruments::{MOST_VOLTS, Player, Wave};
use serde::{Deserialize, Serialize};

use crate::{Built, Project, Terminal};

/// A generator: what it plays, and on which points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Generator {
    /// Its name, such as `G1`.
    pub id: String,
    /// What it plays.
    #[serde(flatten)]
    pub wave: Wave,
    /// Where each of its outputs goes, in the order of [`Wave::outputs`].
    /// `null` for one that goes nowhere.
    pub to: Vec<Option<Terminal>>,
    /// What a high level is, in volts.
    #[serde(default = "five")]
    pub volts: f64,
    /// The resistance of its outputs. A line of I²C it lets go of is pulled up
    /// by 4.7 kΩ instead.
    #[serde(default = "fifty")]
    pub ohms: f64,
    /// Whether it is on. Off, it lets go of everything.
    #[serde(default = "yes")]
    pub on: bool,
}

fn five() -> f64 {
    MOST_VOLTS
}

fn fifty() -> f64 {
    Generator::OHMS.0
}

fn yes() -> bool {
    true
}

impl Generator {
    /// The output resistance of nearly every generator on a real table.
    pub const OHMS: Ohm = Ohm(50.0);

    /// Says what of it could not be on a table.
    fn check(&self) -> Result<(), String> {
        let id = &self.id;
        self.wave.check().map_err(|why| format!("{id}: {why}"))?;
        let (has, needs) = (self.to.len(), self.wave.outputs());
        if has != needs.len() {
            return Err(format!(
                "{id}: `to` says where {} go, in this order, and has {has}: `null` is for one \
                 that goes nowhere",
                needs.join(", ")
            ));
        }
        if !(0.0..=MOST_VOLTS).contains(&self.volts) {
            let volts = self.volts;
            return Err(format!(
                "{id}: `volts` is from 0 to {MOST_VOLTS}, not {volts}: a pin of the chip burns \
                 above"
            ));
        }
        if !(1.0..=1e6).contains(&self.ohms) {
            let ohms = self.ohms;
            return Err(format!("{id}: `ohms` is from 1 to 1000000, not {ohms}"));
        }
        Ok(())
    }

    /// The points it is on, each with the output that goes there. One that
    /// went to the leg of a part that is there no more goes nowhere.
    pub(crate) fn ends(&self, project: &Project) -> Vec<(u16, Terminal)> {
        let is_there = |at: &Terminal| {
            let mut legs = project.parts.iter().flat_map(|part| &part.legs);
            !matches!(at, Terminal::Loose(_)) || legs.any(|leg| leg == at)
        };
        let ends = (0..).zip(&self.to);
        let ends = ends.filter_map(|(output, to)| Some((output, (*to)?)));
        ends.filter(|(_, to)| is_there(to)).collect()
    }

    /// The engine that is inside it.
    pub(crate) fn player(&self) -> Player {
        Player::new(&self.wave, self.volts, self.ohms, self.on)
    }
}

impl Project {
    /// Says what of the generators could not be on a table.
    pub(crate) fn check_generators(&self) -> Result<(), String> {
        for (n, generator) in self.generators.iter().enumerate() {
            let id = generator.id.as_str();
            let is_taken = self.generators[..n].iter().any(|other| other.id == id)
                || self.parts.iter().any(|part| part.id == id);
            if id.is_empty() || id.contains('.') || is_taken {
                return Err(format!(
                    "every generator needs an `id` of its own, a text with no dot such as \"G1\": \
                     one has {id:?}"
                ));
            }
            generator.check()?;
            for at in generator.to.iter().flatten() {
                self.check_clip(*at).map_err(|e| format!("{id}: {e}"))?;
            }
        }
        Ok(())
    }

    /// Puts a generator on the bench, on, and answers its index. Its name is
    /// the first one free.
    pub fn add_generator(&mut self, wave: Wave, to: Vec<Option<Terminal>>) -> usize {
        let is_free = |id: &String| {
            let mut ids = self.parts.iter().map(|part| &part.id);
            let mut others = self.generators.iter().map(|other| &other.id);
            ids.all(|other| other != id) && others.all(|other| other != id)
        };
        // Among one name more than there are of both, one is free.
        let most = self.parts.len() + self.generators.len() + 1;
        let mut names = (1..=most).map(|n| format!("G{n}"));
        let id = names.find(is_free).unwrap_or_default();
        self.generators.push(Generator {
            id,
            wave,
            to,
            volts: MOST_VOLTS,
            ohms: Generator::OHMS.0,
            on: true,
        });
        self.generators.len() - 1
    }

    /// Generators clipped to legs that went somewhere else go along, and let
    /// go of those that are there no more.
    pub(crate) fn lead_generators(&mut self, before: &[Terminal], after: &[Terminal]) {
        let ends = self.generators.iter_mut().flat_map(|one| &mut one.to);
        for end in ends {
            let leg = end.and_then(|at| before.iter().position(|leg| *leg == at));
            if let Some(leg) = leg.filter(|_| matches!(end, Some(Terminal::Loose(_)))) {
                *end = after.get(leg).copied();
            }
        }
    }

    /// Puts the generators back on what they were on in a project whose parts
    /// were laid anew: those on a pin of the board stay, and those on a leg go
    /// to the same leg of the same part. What they were on may not be there any
    /// more, and then they are on nothing.
    pub fn refit_generators(&mut self, was: &Self) {
        let refit = |at: Terminal, now: &Self| {
            if at.is_on_board() {
                return Some(at);
            }
            let mut legs = was.parts.iter().flat_map(|part| {
                let legs = part.legs.iter().enumerate();
                legs.map(move |(leg, own)| (part, leg, *own))
            });
            let (part, leg, _) = legs.find(|(.., own)| own.strip() == at.strip())?;
            now.part(&part.id)?.legs.get(leg).copied()
        };
        let mut all = std::mem::take(&mut self.generators);
        for to in all.iter_mut().flat_map(|one| &mut one.to) {
            *to = to.and_then(|at| refit(at, self));
        }
        self.generators = all;
    }

    /// The generators that play something else in this project than in the
    /// other, when there is no other difference that a bench which runs would
    /// have to be built again for: they are told by [`Built::set_generator`].
    pub fn tuned(&self, was: &Self) -> Option<Vec<usize>> {
        let ends = |project: &Self| -> Vec<(String, Vec<Option<Terminal>>)> {
            let all = project.generators.iter();
            all.map(|one| (one.id.clone(), one.to.clone())).collect()
        };
        if ends(self) != ends(was) || self.check().is_err() {
            return None;
        }
        let mut other = was.clone();
        other.generators.clone_from(&self.generators);
        let both = self.generators.iter().zip(&was.generators).enumerate();
        let changed = both.filter(|(_, (now, was))| now != was);
        let changed = changed.map(|(n, _)| n).collect();
        self.runs_as(&other).then_some(changed)
    }

    /// The generators of two hands put together, by their names: `pick` says
    /// whose stays of one both have.
    pub(crate) fn merge_generators<'a>(
        [base, ours, theirs]: [&'a Self; 3],
        pick: impl Fn([Option<&'a Generator>; 3]) -> Option<Generator>,
    ) -> Vec<Generator> {
        let mut ids: Vec<&str> = Vec::new();
        for generator in theirs.generators.iter().chain(&ours.generators) {
            if !ids.contains(&generator.id.as_str()) {
                ids.push(&generator.id);
            }
        }
        let all = ids.into_iter().filter_map(|id| {
            let own = |project: &'a Self| project.generators.iter().find(|one| one.id == id);
            pick([base, ours, theirs].map(own))
        });
        all.collect()
    }
}

impl Built {
    /// See [`Built::set_generator`], which writes it down too.
    pub(crate) fn generate(&mut self, generator: usize, now: &Generator) {
        let at = self.bench.now();
        let player = self.generators.get(generator).copied();
        let player = player.and_then(|id| self.bench.engine_mut::<Player>(id));
        if let Some(player) = player {
            player.set(&now.wave, now.volts, now.ohms, now.on, at);
        }
    }
}
