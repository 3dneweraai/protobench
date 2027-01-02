//! Two hands on one project: what each did since they last had it alike, put
//! together. What only one of them touched stays as that one left it. Of what
//! both touched, the last one wins.

use serde::{Deserialize, Serialize};

use crate::{BENCH_NOTES, PART_NOTES, Part, Project, Terminal, Wire, note::both};

/// Which of the two did what it did last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Last {
    /// The one the merge is made for.
    Ours,
    /// The other one.
    Theirs,
}

/// Two versions of a project as one.
#[derive(Debug, Clone, PartialEq)]
pub struct Merged {
    /// With what each of the two did.
    pub project: Project,
    /// What of the one that was not the last had no place left, its holes
    /// being taken by now: parts by their names, wires by their ends.
    pub lost: Vec<String>,
}

/// What is different between two versions of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Changes {
    /// Parts that were not there, by their names.
    pub added: Vec<String>,
    /// Parts that are there no more.
    pub removed: Vec<String>,
    /// Parts with another setting, in another place, called something else,
    /// locked or unlocked.
    pub changed: Vec<String>,
    /// Wires that were not there, by their ends.
    pub wired: Vec<[Terminal; 2]>,
    /// Wires that are there no more.
    pub unwired: Vec<[Terminal; 2]>,
    /// Whether what is written on the bench is another thing.
    pub noted: bool,
    /// Whether it is on another board.
    pub boarded: bool,
}

impl Changes {
    /// Whether nothing is different.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Wire {
    /// Whether it goes between the same two ends, whichever comes first.
    pub fn is_along(&self, ends: [Terminal; 2]) -> bool {
        [self.from, self.to] == ends || [self.to, self.from] == ends
    }
}

/// Where a part is: the holes of its legs, its place on the desk, its turn.
type Place = (Vec<Terminal>, Option<[f64; 2]>, u8);

impl Part {
    fn place(&self) -> Place {
        (self.legs.clone(), self.stand, self.turn)
    }

    /// Whether it is where that one is, turned the same way.
    pub fn is_placed_as(&self, other: &Self) -> bool {
        self.legs == other.legs && self.stand == other.stand && self.turn == other.turn
    }

    /// Goes where that one is.
    pub fn place_as(&mut self, other: &Self) {
        (self.legs, self.stand, self.turn) = other.place();
    }
}

impl Project {
    /// The part of that name.
    pub fn part(&self, id: &str) -> Option<&Part> {
        self.parts.iter().find(|part| part.id == id)
    }

    /// The wire between two ends.
    pub fn wire(&self, ends: [Terminal; 2]) -> Option<&Wire> {
        self.wires.iter().find(|wire| wire.is_along(ends))
    }

    /// Whether the two are the same but for what their parts are called,
    /// which are locked and what is written on them: one that runs goes on as
    /// the other.
    pub fn runs_as(&self, other: &Self) -> bool {
        let plain = |project: &Self| {
            let mut project = project.clone().unnoted();
            for part in &mut project.parts {
                (part.name, part.locked) = (None, false);
            }
            project
        };
        plain(self) == plain(other)
    }

    /// What was done to this one to make it the other.
    pub fn changes(&self, after: &Self) -> Changes {
        let mut changes = Changes::default();
        for part in &after.parts {
            match self.part(&part.id) {
                None => changes.added.push(part.id.clone()),
                Some(was) if was != part => changes.changed.push(part.id.clone()),
                Some(_) => {}
            }
        }
        let gone = self
            .parts
            .iter()
            .filter(|part| after.part(&part.id).is_none());
        changes.removed = gone.map(|part| part.id.clone()).collect();
        let only = |one: &Self, other: &Self| {
            let ends = one.wires.iter().map(|wire| [wire.from, wire.to]);
            ends.filter(|ends| other.wire(*ends).is_none()).collect()
        };
        changes.wired = only(after, self);
        changes.unwired = only(self, after);
        changes.noted = self.notes != after.notes;
        changes.boarded = self.board != after.board;
        changes
    }

    /// A name no part of these has, for one called like this: `R3` for `R1`.
    pub fn free_id(id: &str, all: &[&Self]) -> String {
        let letter = id.trim_end_matches(|c: char| c.is_ascii_digit());
        let letter = if letter.is_empty() { "P" } else { letter };
        let is_free = |id: &String| all.iter().all(|project| project.part(id).is_none());
        // Among one name more than there are parts, one is free.
        let most = 1 + all.iter().map(|project| project.parts.len()).sum::<usize>();
        (1..=most)
            .map(|n| format!("{letter}{n}"))
            .find(is_free)
            .unwrap_or_default()
    }

    /// Puts together what two hands did to a project since it was `base`:
    /// ours and theirs.
    #[must_use]
    pub fn merge(base: &Self, ours: &Self, theirs: &Self, last: Last) -> Merged {
        let mut whole = theirs.clone();
        whole.name = pick(&base.name, &ours.name, &theirs.name, last);
        whole.license = pick(&base.license, &ours.license, &theirs.license, last);
        whole.author = pick(&base.author, &ours.author, &theirs.author, last);
        whole.firmware = pick(&base.firmware, &ours.firmware, &theirs.firmware, last);
        whole.source = pick(&base.source, &ours.source, &theirs.source, last);
        whole.repository = pick(&base.repository, &ours.repository, &theirs.repository, last);
        whole.apart = pick(&base.apart, &ours.apart, &theirs.apart, last);
        whole = whole.on(pick(&base.board, &ours.board, &theirs.board, last));
        whole.breadboard = pick(&base.breadboard, &ours.breadboard, &theirs.breadboard, last);
        whole.rest = pick(&base.rest, &ours.rest, &theirs.rest, last);
        let three = [base, ours, theirs];
        whole.generators = Self::merge_generators(three, |[base, ours, theirs]| {
            pick(&base, &ours, &theirs, last).cloned()
        });
        whole.network = pick(&base.network, &ours.network, &theirs.network, last);
        whole.notes = both(&base.notes, &ours.notes, &theirs.notes, BENCH_NOTES);
        let circuit = |project: &Self| (project.parts.clone(), project.wires.clone());
        let mut lost = Vec::new();
        if ours.board != theirs.board {
            // On another board everything is somewhere else, so the circuit is
            // that of whoever has the board that stays.
            let (kept, other) = if whole.board == ours.board {
                (ours, theirs)
            } else {
                (theirs, ours)
            };
            (whole.parts, whole.wires) = circuit(kept);
            let added = base.changes(other).added;
            lost = added;
            lost.retain(|id| kept.part(id).is_none());
        } else if circuit(ours) != circuit(base) {
            if circuit(theirs) == circuit(base) {
                (whole.parts, whole.wires) = circuit(ours);
            } else {
                lost = join(&mut whole, base, ours, theirs, last);
            }
        }
        whole.breadboard |= whole.uses_breadboard();
        whole.unclip();
        Merged {
            project: whole,
            lost,
        }
    }
}

/// The one of three that stays: what one side changed, or the last of two.
fn pick<T: PartialEq + Clone>(base: &T, ours: &T, theirs: &T, last: Last) -> T {
    let is_ours = theirs == base || ours != base && last == Last::Ours;
    if is_ours { ours } else { theirs }.clone()
}

/// Something of the circuit that is to be put in it, and where else it can go
/// when its place is taken.
struct Laid {
    part: Part,
    or: Option<Part>,
}

/// Puts the parts and the wires of both in `whole`. Answers what had no place.
fn join(
    whole: &mut Project,
    base: &Project,
    ours: &Project,
    theirs: &Project,
    last: Last,
) -> Vec<String> {
    let ours = &apart(base, ours, theirs);
    let ours_is_last = last == Last::Ours;
    // What the last one did, and what nobody touched, is where it is. What
    // the other one did goes where there is still room for it.
    let (mut firm, mut loose) = (Vec::new(), Vec::new());
    for part in &theirs.parts {
        let (was, own) = (base.part(&part.id), ours.part(&part.id));
        let Some(own) = own else {
            // We took it away, unless they did something to it after that.
            if was.is_none() || !ours_is_last && was != Some(part) {
                let laid = Laid {
                    part: part.clone(),
                    or: None,
                };
                let is_firm = was.is_some() || !ours_is_last;
                if is_firm { &mut firm } else { &mut loose }.push(laid);
            }
            continue;
        };
        let was = was.unwrap_or(part);
        let mut made = part.clone();
        made.kind = pick(&was.kind, &own.kind, &part.kind, last);
        made.name = pick(&was.name, &own.name, &part.name, last);
        made.locked = pick(&was.locked, &own.locked, &part.locked, last);
        let place = pick(&was.place(), &own.place(), &part.place(), last);
        (made.legs, made.stand, made.turn) = place;
        if made.legs.len() != made.kind.legs().len() {
            // One changed what it is and the other where it goes.
            made = if ours_is_last { own } else { part }.clone();
        }
        made.notes = both(&was.notes, &own.notes, &part.notes, PART_NOTES);
        // Moved by the one that was not the last: it can go back.
        let (first, second) = if ours_is_last {
            (part, own)
        } else {
            (own, part)
        };
        let is_loose = made.is_placed_as(first) && !made.is_placed_as(second);
        let or = is_loose.then(|| {
            let mut back = made.clone();
            back.place_as(second);
            back
        });
        if is_loose { &mut loose } else { &mut firm }.push(Laid { part: made, or });
    }
    for own in &ours.parts {
        if theirs.part(&own.id).is_some() {
            continue;
        }
        let was = base.part(&own.id);
        if was.is_none() || ours_is_last && was != Some(own) {
            let laid = Laid {
                part: own.clone(),
                or: None,
            };
            if ours_is_last { &mut firm } else { &mut loose }.push(laid);
        }
    }
    let (mut firm_wires, mut loose_wires) = (Vec::new(), Vec::new());
    for wire in &theirs.wires {
        let ends = [wire.from, wire.to];
        match (base.wire(ends), ours.wire(ends)) {
            // We took it away.
            (Some(_), None) => {}
            (Some(was), Some(own)) => {
                let mut wire = wire.clone();
                wire.color = pick(&was.color, &own.color, &wire.color, last);
                firm_wires.push(wire);
            }
            (None, None) if ours_is_last => loose_wires.push(wire.clone()),
            (None, _) => firm_wires.push(wire.clone()),
        }
    }
    for wire in &ours.wires {
        let ends = [wire.from, wire.to];
        if theirs.wire(ends).is_none() && base.wire(ends).is_none() {
            if ours_is_last {
                &mut firm_wires
            } else {
                &mut loose_wires
            }
            .push(wire.clone());
        }
    }

    let mut lost = Vec::new();
    whole.parts = firm.into_iter().map(|laid| laid.part).collect();
    whole.wires = firm_wires;
    for Laid { part, or } in loose {
        let fits = |part: &Part| whole.takes(part.kind, &part.legs, None).is_ok();
        let place = Some(&part).into_iter().chain(&or).find(|part| fits(part));
        match place.cloned() {
            Some(part) => whole.parts.push(part),
            // It was there before anybody moved it: two in one hole hold.
            None => match or {
                Some(back) => whole.parts.push(back),
                None => lost.push(part.id),
            },
        }
    }
    for mut wire in loose_wires {
        // Another hole of the same column is the same point.
        let free = |end| {
            let is_free = whole.allows(&[end], None).is_ok();
            if is_free {
                Some(end)
            } else {
                whole.beside(end)
            }
        };
        match (free(wire.from), free(wire.to)) {
            (Some(from), Some(to)) => {
                (wire.from, wire.to) = (from, to);
                whole.wires.push(wire);
            }
            _ => lost.push(format!("{} – {}", wire.from, wire.to)),
        }
    }
    // A leg that lay on the desk may have gone, with what was clipped to it.
    let legs: Vec<Terminal> = whole
        .parts
        .iter()
        .flat_map(|part| part.legs.clone())
        .collect();
    let is_there = |end: Terminal| !matches!(end, Terminal::Loose(_)) || legs.contains(&end);
    whole
        .wires
        .retain(|wire| is_there(wire.from) && is_there(wire.to));
    // In the order they have there, and what is only here after them.
    let order = |id: &str| {
        let at = |project: &Project| project.parts.iter().position(|part| part.id == id);
        at(theirs).unwrap_or_else(|| theirs.parts.len() + at(ours).unwrap_or_default())
    };
    whole.parts.sort_by_key(|part| order(&part.id));
    lost
}

/// What we have, with a name and loose ends of its own for each part we added
/// while they added another one called the same.
fn apart(base: &Project, ours: &Project, theirs: &Project) -> Project {
    let mut own = ours.clone();
    for n in 0..own.parts.len() {
        let id = own.parts[n].id.clone();
        let twin = theirs.part(&id).filter(|_| base.part(&id).is_none());
        if twin.is_some_and(|twin| *twin != own.parts[n]) {
            own.parts[n].id = Project::free_id(&id, &[base, &own, theirs]);
        }
    }
    let ends = |project: &Project| -> Vec<u16> {
        let legs = project.parts.iter().flat_map(|part| part.legs.clone());
        legs.filter_map(|leg| match leg {
            Terminal::Loose(n) => Some(n),
            _ => None,
        })
        .collect()
    };
    let (known, used) = (ends(base), ends(theirs));
    let every = known.iter().chain(&used).copied().chain(ends(ours));
    let mut next = every.max().unwrap_or(0);
    let mut moved: Vec<(Terminal, Terminal)> = Vec::new();
    for part in &mut own.parts {
        let same = theirs
            .part(&part.id)
            .is_some_and(|twin| twin.legs == part.legs);
        for leg in &mut part.legs {
            if let Terminal::Loose(n) = *leg
                && !same
                && !known.contains(&n)
                && used.contains(&n)
            {
                next = next.saturating_add(1);
                moved.push((*leg, Terminal::Loose(next)));
                *leg = Terminal::Loose(next);
            }
        }
    }
    let ends = own.wires.iter_mut();
    let ends = ends.flat_map(|wire| [&mut wire.from, &mut wire.to]);
    let arrows = own.notes.iter_mut().filter_map(|note| note.to.as_mut());
    for end in ends.chain(arrows) {
        if let Some((_, to)) = moved.iter().find(|(from, _)| from == end) {
            *end = *to;
        }
    }
    own
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    fn end(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn legs(names: [&str; 2]) -> Vec<Terminal> {
        names.map(end).to_vec()
    }

    static LED: std::sync::LazyLock<Kind> =
        std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));

    fn ohms(ohms: f64) -> Kind {
        Kind::ours("resistor").with("ohms", ohms)
    }

    /// An *LED with its resistor, on D9.
    fn lamp() -> Project {
        let mut project = Project::empty("Lamp", "lamp.hex");
        project.add_part(ohms(220.0), legs(["b5", "b9"]));
        project.add_part(*LED, legs(["c9", "c10"]));
        project.add_wire(end("D9"), end("a5"));
        project.add_wire(end("GND"), end("a10"));
        project
    }

    fn merge(ours: &Project, theirs: &Project, last: Last) -> Project {
        let merged = Project::merge(&lamp(), ours, theirs, last);
        assert_eq!(merged.lost, [""; 0]);
        merged.project.check().unwrap();
        merged.project
    }

    #[test]
    fn what_each_did_to_different_things_stays() {
        let (mut ours, mut theirs) = (lamp(), lamp());
        ours.add_part(Kind::ours("button"), legs(["e20", "e22"]));
        ours.parts[0].kind = ohms(330.0);
        ours.wires.remove(1);
        theirs.name = "Night light".to_owned();
        theirs.parts[1].legs = legs(["c9", "c12"]);
        theirs.add_part(Kind::ours("buzzer"), legs(["a25", "a28"]));
        theirs.add_wire(end("D3"), end("b25"));
        for last in [Last::Ours, Last::Theirs] {
            let whole = merge(&ours, &theirs, last);
            assert_eq!(whole.name, "Night light");
            assert_eq!(whole.parts[0].kind, ohms(330.0));
            assert_eq!(whole.parts[1].legs, legs(["c9", "c12"]));
            assert_eq!(whole.parts.len(), 4);
            // The wire we took away is gone, and the one they laid is there.
            assert!(whole.wire([end("a10"), end("GND")]).is_none());
            assert!(whole.wire([end("b25"), end("D3")]).is_some());
            assert_eq!(whole.wires.len(), 2);
        }
    }

    #[test]
    fn of_what_both_touched_the_last_one_wins() {
        let (mut ours, mut theirs) = (lamp(), lamp());
        ours.parts[0].kind = ohms(330.0);
        theirs.parts[0].kind = ohms(470.0);
        assert_eq!(merge(&ours, &theirs, Last::Ours).parts[0].kind, ohms(330.0));
        assert_eq!(
            merge(&ours, &theirs, Last::Theirs).parts[0].kind,
            ohms(470.0)
        );
        // One took away what the other changed.
        ours.remove_part(0);
        assert!(merge(&ours, &theirs, Last::Ours).part("R1").is_none());
        assert!(merge(&ours, &theirs, Last::Theirs).part("R1").is_some());
        assert!(merge(&theirs, &ours, Last::Ours).part("R1").is_some());
        assert!(merge(&theirs, &ours, Last::Theirs).part("R1").is_none());
        // One moved it, and the other gave it another value: both stay.
        let mut ours = lamp();
        ours.parts[0].legs = legs(["d5", "d9"]);
        let whole = merge(&ours, &theirs, Last::Theirs);
        assert_eq!(whole.parts[0].kind, ohms(470.0));
        assert_eq!(whole.parts[0].legs, legs(["d5", "d9"]));
    }

    #[test]
    fn what_a_part_is_called_and_whether_it_is_locked_are_changes_like_any_other() {
        let (mut ours, mut theirs) = (lamp(), lamp());
        ours.parts[1].name = Some("Red light of the roof".to_owned());
        ours.parts[0].locked = true;
        theirs.parts[1].legs = legs(["c9", "c12"]);
        theirs.parts[0].kind = ohms(330.0);
        assert_eq!(lamp().changes(&ours).changed, ["R1", "D1"]);
        for last in [Last::Ours, Last::Theirs] {
            for (one, other) in [(&ours, &theirs), (&theirs, &ours)] {
                let whole = merge(one, other, last);
                let light = whole.part("D1").unwrap();
                assert_eq!(light.called(), "Red light of the roof");
                assert_eq!(light.legs, legs(["c9", "c12"]));
                let resistor = whole.part("R1").unwrap();
                assert!(resistor.locked);
                assert_eq!(resistor.kind, ohms(330.0));
            }
        }
        // Of two names, the last one.
        theirs.parts[1].name = Some("Lamp".to_owned());
        let called = |last| merge(&ours, &theirs, last).parts[1].called().to_owned();
        assert_eq!(called(Last::Ours), "Red light of the roof");
        assert_eq!(called(Last::Theirs), "Lamp");
        // Unlocked by one, and not touched by the other.
        let (base, mut open) = (ours.clone(), ours.clone());
        open.parts[0].locked = false;
        let whole = Project::merge(&base, &open, &base, Last::Theirs).project;
        assert!(!whole.parts[0].locked);
        // None of it changes what the circuit does.
        assert!(base.runs_as(&lamp()));
        assert!(!theirs.runs_as(&lamp()));
    }

    #[test]
    fn two_parts_called_the_same_are_two_parts() {
        let (mut ours, mut theirs) = (lamp(), lamp());
        ours.add_part(*LED, legs(["c20", "c21"]));
        theirs.add_part(*LED, legs(["c25", "c26"]));
        let whole = merge(&ours, &theirs, Last::Theirs);
        // Theirs keeps the name they know it by.
        assert_eq!(whole.part("D2").unwrap().legs, legs(["c25", "c26"]));
        assert_eq!(whole.part("D3").unwrap().legs, legs(["c20", "c21"]));

        // On the desk, each has legs of its own, and its wires go along.
        let (mut ours, mut theirs) = (lamp(), lamp());
        for (project, pin, kind) in [
            (&mut ours, "D3", Kind::ours("buzzer")),
            (&mut theirs, "D4", Kind::ours("passive_buzzer")),
        ] {
            let ends = project.loose(2);
            project.add_wire(end(pin), ends[0]);
            project.add_part(kind, ends);
        }
        let whole = merge(&ours, &theirs, Last::Ours);
        assert_eq!(whole.parts.len(), 4);
        for (id, pin) in [("B1", "D4"), ("B2", "D3")] {
            let part = whole
                .part(id)
                .unwrap_or_else(|| panic!("{:?}", whole.parts));
            assert!(whole.wire([end(pin), part.legs[0]]).is_some(), "{id}");
        }
        // The same thing done by both is done once.
        assert_eq!(merge(&ours, &ours, Last::Ours), ours);
    }

    #[test]
    fn what_has_no_place_left_gives_way_to_the_last_one() {
        let (mut ours, mut theirs) = (lamp(), lamp());
        ours.add_part(*LED, legs(["c20", "c21"]));
        ours.add_wire(end("D3"), end("a25"));
        theirs.add_part(Kind::ours("button"), legs(["c20", "c22"]));
        theirs.add_wire(end("D4"), end("a25"));
        let merged = Project::merge(&lamp(), &ours, &theirs, Last::Theirs);
        assert_eq!(merged.lost, ["D2"]);
        assert!(merged.project.part("S1").is_some());
        // A wire goes to a hole beside, which is the same point.
        assert!(merged.project.wire([end("D3"), end("b25")]).is_some());
        assert!(merged.project.wire([end("D4"), end("a25")]).is_some());
        merged.project.check().unwrap();
        let merged = Project::merge(&lamp(), &ours, &theirs, Last::Ours);
        assert_eq!(merged.lost, ["S1"]);
        assert!(merged.project.part("D2").is_some());

        // One that was only moved goes back to where it was.
        let (mut ours, mut theirs) = (lamp(), lamp());
        ours.parts[1].legs = legs(["c20", "c21"]);
        theirs.add_part(Kind::ours("button"), legs(["c20", "c22"]));
        let whole = merge(&ours, &theirs, Last::Theirs);
        assert_eq!(whole.part("D1").unwrap().legs, legs(["c9", "c10"]));
    }

    #[test]
    fn what_changed_is_told_by_name() {
        let (was, mut now) = (lamp(), lamp());
        assert!(was.changes(&now).is_empty());
        now.parts[0].kind = ohms(1.0);
        now.remove_part(1);
        now.add_part(Kind::ours("button"), legs(["c20", "c22"]));
        now.wires.remove(0);
        now.add_wire(end("D2"), end("a20"));
        let changes = was.changes(&now);
        assert_eq!(changes.added, ["S1"]);
        assert_eq!(changes.removed, ["D1"]);
        assert_eq!(changes.changed, ["R1"]);
        assert_eq!(changes.wired, [[end("D2"), end("a20")]]);
        assert_eq!(changes.unwired, [[end("D9"), end("a5")]]);
    }
}
