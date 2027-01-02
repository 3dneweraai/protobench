//! What is different between two moments of a project, as whoever built it
//! would tell it: read from the parts, the wires and the program, and not
//! from the text of a file.
//!
//! Told is what was built. How a knob was left, or where the project is kept,
//! is no news.

use std::mem::discriminant;

use protobench_library::Unit;

use crate::{Board, Kind, License, Part, Pick, Project, Terminal, Wire};

/// How many edits of a program are counted one by one. One with more than
/// that is another program.
const EDITS: usize = 2_000;
/// How many parts are told by their names when the same was done to all. More
/// than that are counted.
const NAMED: usize = 3;

/// How many letters of a note are told.
const LETTERS: usize = 32;

/// A project as it was at one moment, with its program.
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    /// The parts and the wires.
    pub project: &'a Project,
    /// Its firmware, in 16-bit words.
    pub program: &'a [u16],
    /// What the firmware was made from, when that is known.
    pub source: Option<&'a str>,
}

/// How many lines of a program are new, and how many are gone. A line that
/// was changed is one of each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lines {
    /// Lines that were not there.
    pub added: usize,
    /// Lines that are there no more.
    pub removed: usize,
}

/// One thing that is different. A part is told as it is now, or as it was
/// when it is there no more.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// The project is called something else: this.
    Titled(String),
    /// It is under another license.
    Licensed(License),
    /// It says someone else made it, or nobody.
    Signed(Option<String>),
    /// It is on another board: this.
    Board(Board),
    /// There is a breadboard now, or there is none any more.
    Breadboard(bool),
    /// A part that was not there.
    Added(Part),
    /// A part that is there no more.
    Removed(Part),
    /// A part with another value, and what it was.
    Valued(Part, Kind),
    /// A part in another place, or turned.
    Moved(Part),
    /// A part that was given a name, another one, or none.
    Renamed(Part),
    /// A part that was locked, or unlocked.
    Locked(Part),
    /// A wire that was not there, and what its two ends are called.
    Wired(Wire, [String; 2]),
    /// A wire that is there no more.
    Unwired(Wire, [String; 2]),
    /// A wire of another color.
    Recolored(Wire, [String; 2]),
    /// Something written on the bench or on a part.
    Noted(String),
    /// Something that was written there, and is not any more.
    Unnoted(String),
    /// Another program, with how many lines of it are different when both
    /// are known.
    Program(Option<Lines>),
    /// A generator that was not there, is there no more, or plays another
    /// thing, elsewhere, or not at all.
    Generators,
    /// The Wi-Fi around the bench has another name or password, or its server
    /// answers something else.
    Network,
}

/// All that is different between two moments of a project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Story {
    /// One thing at a time: the parts, the wires, the program, and then what
    /// is said of the project.
    pub changes: Vec<Change>,
}

impl Kind {
    /// The value it was picked with, for one that has any.
    fn value(self, pick: Pick) -> Option<String> {
        let package = self.package();
        if let Some(color) = self.color() {
            let mut all = package.choices.iter().flat_map(|choice| &choice.of);
            let told = &all.find(|one| one.is == color.word())?.told;
            return Some(pick(&told[0], &told[1]).to_owned());
        }
        let mut settings = package.settings.iter().zip(self.settings());
        settings.find_map(|(range, (_, at))| match range.unit {
            Some(Unit::Ohm) => Some(resistance(at)),
            Some(Unit::Farad) => Some(capacitance(at)),
            Some(Unit::Henry) => Some(inductance(at)),
            Some(Unit::Volt) => Some(format!("{} V", plain(at))),
            _ => None,
        })
    }
}

/// A number with the digits it was written with, and none that only come of
/// counting in twos.
fn plain(value: f64) -> String {
    let text = format!("{value:.5e}");
    text.parse::<f64>().unwrap_or(value).to_string()
}

fn resistance(ohms: f64) -> String {
    match ohms {
        r if r < 1e3 => format!("{} Ω", plain(r)),
        r if r < 1e6 => format!("{} kΩ", plain(r / 1e3)),
        r => format!("{} MΩ", plain(r / 1e6)),
    }
}

fn inductance(henries: f64) -> String {
    match henries {
        h if h < 0.999e-3 => format!("{} µH", plain(h * 1e6)),
        h if h < 0.999 => format!("{} mH", plain(h * 1e3)),
        h => format!("{} H", plain(h)),
    }
}

fn capacitance(farads: f64) -> String {
    match farads {
        f if f < 0.999e-9 => format!("{} pF", plain(f * 1e12)),
        f if f < 0.999e-6 => format!("{} nF", plain(f * 1e9)),
        f => format!("{} µF", plain(f * 1e6)),
    }
}

/// A line of a program next to another program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit<'a> {
    /// It is in both.
    Same(&'a str),
    /// It was not there.
    Added(&'a str),
    /// It is there no more.
    Removed(&'a str),
}

/// The lines of two texts, with those that are alike at the start and at the
/// end apart: nothing has to be looked for there.
struct Apart<'a> {
    start: Vec<&'a str>,
    was: Vec<&'a str>,
    now: Vec<&'a str>,
    end: Vec<&'a str>,
}

impl<'a> Apart<'a> {
    fn new(was: &'a str, now: &'a str) -> Self {
        let (was, now): (Vec<&str>, Vec<&str>) = (was.lines().collect(), now.lines().collect());
        let pairs = was.iter().zip(&now);
        let alike = pairs.take_while(|(was, now)| was == now).count();
        let (was, (start, now)) = (&was[alike..], now.split_at(alike));
        let pairs = was.iter().rev().zip(now.iter().rev());
        let alike = pairs.take_while(|(was, now)| was == now).count();
        let (was, _) = was.split_at(was.len() - alike);
        let (now, end) = now.split_at(now.len() - alike);
        Self {
            start: start.to_vec(),
            was: was.to_vec(),
            now: now.to_vec(),
            end: end.to_vec(),
        }
    }
}

/// One program made into another, line by line, by the least that does it.
/// A line that was changed is taken away and put in again. Of two that have
/// little in common, all of the first goes and all of the second comes.
pub fn diff<'a>(was: &'a str, now: &'a str) -> Vec<Edit<'a>> {
    let Apart {
        start,
        was,
        now,
        end,
    } = Apart::new(was, now);
    let mut all: Vec<Edit<'a>> = start.into_iter().map(Edit::Same).collect();
    if let Some(rounds) = rounds(&was, &now) {
        // Found from the end, back to the start.
        let mut back = Vec::new();
        let (mut x, mut y) = (was.len(), now.len());
        for edits in (1..rounds.len()).rev() {
            let at = (edits + x - y) / 2;
            let before = &rounds[edits - 1];
            let puts_in = puts_in(before, at, edits);
            let from = if puts_in {
                before[at]
            } else {
                before[at - 1] + 1
            };
            while x > from {
                (x, y) = (x - 1, y - 1);
                back.push(Edit::Same(was[x]));
            }
            if puts_in {
                y -= 1;
                back.push(Edit::Added(now[y]));
            } else {
                x -= 1;
                back.push(Edit::Removed(was[x]));
            }
        }
        back.extend(was[..x].iter().rev().map(|line| Edit::Same(line)));
        all.extend(back.into_iter().rev());
    } else {
        all.extend(was.into_iter().map(Edit::Removed));
        all.extend(now.into_iter().map(Edit::Added));
    }
    all.extend(end.into_iter().map(Edit::Same));
    all
}

/// How many lines are different between two texts, counted by the least that
/// makes one of the other.
fn lines(was: &str, now: &str) -> Lines {
    let Apart { was, now, .. } = Apart::new(was, now);
    // As many are added as removed, and as many more as one is longer.
    let edits = rounds(&was, &now).map(|rounds| rounds.len() - 1);
    let added = edits.map(|edits| (edits + now.len()).saturating_sub(was.len()) / 2);
    let added = added.unwrap_or(now.len());
    Lines {
        added,
        removed: (was.len() + added).saturating_sub(now.len()),
    }
}

/// Whether the way that gets the farthest on a diagonal comes to it by
/// putting a line in, and not by taking one away.
fn puts_in(before: &[usize], at: usize, edits: usize) -> bool {
    at == 0 || at != edits && before[at - 1] < before[at]
}

/// The least lines to take away and to put in to make one text of another,
/// the way Myers finds them, or nothing when they are too many to look for.
/// There is a round for each, and the first is for none: how far into the
/// first text each diagonal got. In the round of `n` they go from `n` more
/// lines put in than taken away to `n` more taken away, two apart.
fn rounds(was: &[&str], now: &[&str]) -> Option<Vec<Vec<usize>>> {
    let most = (was.len() + now.len()).min(EDITS);
    let mut rounds: Vec<Vec<usize>> = Vec::new();
    for edits in 0..=most {
        let mut far = Vec::with_capacity(edits + 1);
        let mut is_there = false;
        for at in 0..=edits {
            let mut x = match rounds.last() {
                None => 0,
                Some(before) if puts_in(before, at, edits) => before[at],
                Some(before) => before[at - 1] + 1,
            };
            let mut y = x + edits - 2 * at;
            while x < was.len() && y < now.len() && was[x] == now[y] {
                (x, y) = (x + 1, y + 1);
            }
            far.push(x);
            if x >= was.len() && y >= now.len() {
                is_there = true;
                break;
            }
        }
        rounds.push(far);
        if is_there {
            return Some(rounds);
        }
    }
    None
}

/// The words with what they are about in the place of each `{}`.
fn fill(words: &str, about: &[&str]) -> String {
    let mut about = about.iter();
    let mut said = String::new();
    for (n, piece) in words.split("{}").enumerate() {
        if n > 0 {
            said.push_str(about.next().copied().unwrap_or_default());
        }
        said.push_str(piece);
    }
    said
}

/// So many of something, for a number that is one and for any other.
fn count(many: usize, one: &str, more: &str) -> String {
    fill(if many == 1 { one } else { more }, &[&many.to_string()])
}

impl Lines {
    /// How many, such as `12 lines added, 3 removed`.
    pub fn told(self, pick: Pick) -> String {
        let one = (
            pick("{} line added", "{} linha a mais"),
            pick("{} line removed", "{} linha a menos"),
        );
        let more = (
            pick("{} lines added", "{} linhas a mais"),
            pick("{} lines removed", "{} linhas a menos"),
        );
        match (self.added, self.removed) {
            (added, 0) => count(added, one.0, more.0),
            (0, removed) => count(removed, one.1, more.1),
            (added, removed) => {
                let fewer = pick("{} removed", "{} a menos");
                format!(
                    "{}, {}",
                    count(added, one.0, more.0),
                    count(removed, fewer, fewer)
                )
            }
        }
    }
}

/// What a change is told together with: the words for one, the words for the
/// few that are named, and the words for how many there are.
struct Alike {
    one: &'static str,
    few: &'static str,
    many: &'static str,
}

impl Change {
    /// The part it is about.
    pub fn part(&self) -> Option<&Part> {
        match self {
            Self::Added(part)
            | Self::Removed(part)
            | Self::Valued(part, _)
            | Self::Moved(part)
            | Self::Renamed(part)
            | Self::Locked(part) => Some(part),
            _ => None,
        }
    }

    /// Whether the same was done to something else of the same sort.
    fn is_like(&self, other: &Self) -> bool {
        let is_locked = |change: &Self| change.part().is_some_and(|part| part.locked);
        discriminant(self) == discriminant(other)
            && (!matches!(self, Self::Locked(_)) || is_locked(self) == is_locked(other))
    }

    /// How several like it are told, for what there can be several of.
    fn alike(&self, pick: Pick) -> Option<Alike> {
        let (one, few, many) = match self {
            Self::Added(_) => (
                pick("{} added", "entrou {}"),
                pick("{} added", "entraram {}"),
                pick("{} parts added", "{} peças a mais"),
            ),
            Self::Removed(_) => (
                pick("{} removed", "saiu {}"),
                pick("{} removed", "saíram {}"),
                pick("{} parts removed", "{} peças a menos"),
            ),
            Self::Moved(_) => (
                pick("{} moved", "{} mudou de lugar"),
                pick("{} moved", "{} mudaram de lugar"),
                pick("{} parts moved", "{} peças mudaram de lugar"),
            ),
            Self::Locked(part) if part.locked => (
                pick("{} locked", "{} com trava"),
                pick("{} locked", "{} com trava"),
                pick("{} parts locked", "{} peças com trava"),
            ),
            Self::Locked(_) => (
                pick("{} unlocked", "{} sem trava"),
                pick("{} unlocked", "{} sem trava"),
                pick("{} parts unlocked", "{} peças sem trava"),
            ),
            // These are never named together: each says what it is now.
            Self::Valued(..) => ("", "", pick("{} parts changed", "{} peças com outro valor")),
            Self::Renamed(_) => ("", "", pick("{} parts renamed", "{} peças com outro nome")),
            Self::Wired(..) => ("", "", pick("{} wires added", "{} fios a mais")),
            Self::Unwired(..) => ("", "", pick("{} wires removed", "{} fios a menos")),
            Self::Recolored(..) => ("", "", pick("{} wires recolored", "{} fios com outra cor")),
            Self::Noted(_) => ("", "", pick("{} notes written", "{} notas a mais")),
            Self::Unnoted(_) => ("", "", pick("{} notes taken away", "{} notas a menos")),
            _ => return None,
        };
        Some(Alike { one, few, many })
    }

    /// It in words, such as `R1 from 220 Ω to 1 kΩ`.
    pub fn told(&self, pick: Pick) -> String {
        match self {
            Self::Added(part) | Self::Removed(part) | Self::Moved(part) | Self::Locked(part) => {
                let words = self.alike(pick).map_or("{}", |alike| alike.one);
                fill(words, &[part.called()])
            }
            Self::Valued(part, was) => {
                let (was, now) = (was.value(pick), part.kind.value(pick));
                let (was, now) = (was.unwrap_or_default(), now.unwrap_or_default());
                let words = pick("{} from {} to {}", "{} de {} para {}");
                fill(words, &[part.called(), &was, &now])
            }
            Self::Renamed(part) => match &part.name {
                Some(name) => {
                    let words = pick("{} is now called “{}”", "{} agora se chama “{}”");
                    fill(words, &[&part.id, name])
                }
                None => fill(
                    pick("{} has no name any more", "{} ficou sem nome"),
                    &[&part.id],
                ),
            },
            Self::Wired(_, [from, to]) => fill(
                pick("a wire from {} to {} added", "entrou um fio entre {} e {}"),
                &[from, to],
            ),
            Self::Unwired(_, [from, to]) => fill(
                pick("the wire from {} to {} removed", "saiu o fio entre {} e {}"),
                &[from, to],
            ),
            Self::Recolored(_, [from, to]) => fill(
                pick(
                    "the wire from {} to {} has another color",
                    "o fio entre {} e {} mudou de cor",
                ),
                &[from, to],
            ),
            Self::Noted(text) => fill(
                pick("the note “{}” written", "entrou a nota “{}”"),
                &[&short(text)],
            ),
            Self::Unnoted(text) => fill(
                pick("the note “{}” taken away", "saiu a nota “{}”"),
                &[&short(text)],
            ),
            Self::Board(board) => fill(
                pick("the board is now {}", "a placa agora é {}"),
                &[pick(&board.package().name[0], &board.package().name[1])],
            ),
            Self::Breadboard(true) => pick("breadboard added", "entrou a protoboard").to_owned(),
            Self::Breadboard(false) => pick("breadboard removed", "saiu a protoboard").to_owned(),
            Self::Program(lines) => {
                let said = pick("the program changed", "o programa mudou");
                match lines {
                    Some(lines) => format!("{said} ({})", lines.told(pick)),
                    None => said.to_owned(),
                }
            }
            Self::Generators => pick("the generators changed", "os geradores mudaram").to_owned(),
            Self::Network => {
                pick("the Wi-Fi of the bench changed", "o Wi-Fi da bancada mudou").to_owned()
            }
            Self::Titled(name) => fill(
                pick(
                    "the project is now called “{}”",
                    "o projeto agora se chama “{}”",
                ),
                &[name],
            ),
            Self::Signed(Some(author)) => fill(pick("signed by {}", "assinado por {}"), &[author]),
            Self::Signed(None) => {
                pick("signed by nobody any more", "sem assinatura agora").to_owned()
            }
            Self::Licensed(license) => fill(
                pick("under the license {}", "sob a licença {}"),
                &[license.spdx()],
            ),
        }
    }
}

/// What was written, in one line and in few letters.
fn short(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    if line.chars().count() <= LETTERS {
        return line;
    }
    let start: String = line.chars().take(LETTERS).collect();
    format!("{}…", start.trim_end())
}

/// What the end of a wire is called: by the part, when it is on the leg of one
/// that lies on the desk.
fn end(project: &Project, at: Terminal) -> String {
    let leg = |part: &Part| part.legs.iter().position(|leg| *leg == at);
    let on = |part| Some((part, leg(part)?));
    match project.parts.iter().find_map(on) {
        Some((part, leg)) if matches!(at, Terminal::Loose(_)) => match part.kind.legs().get(leg) {
            Some(name) if !name.is_empty() => format!("{} ({name})", part.called()),
            _ => part.called().to_owned(),
        },
        _ => at.to_string(),
    }
}

/// An end that is the same in both moments: the ends of a part on the desk
/// are only numbers, and it may have been given others.
enum End<'a> {
    At(Terminal),
    /// Every leg there, by its part and which of its legs it is.
    Legs(Vec<(&'a str, usize)>),
}

impl End<'_> {
    fn is(&self, other: &End<'_>) -> bool {
        match (self, other) {
            (Self::At(one), End::At(two)) => one == two,
            (Self::Legs(some), End::Legs(others)) => some.iter().any(|leg| others.contains(leg)),
            _ => false,
        }
    }
}

fn ends<'a>(project: &'a Project, wire: &Wire) -> [End<'a>; 2] {
    [wire.from, wire.to].map(|at| {
        let on = |part: &'a Part| {
            let legs = part.legs.iter().enumerate();
            let there = legs.filter(move |(_, leg)| **leg == at);
            there.map(|(n, _)| (part.id.as_str(), n))
        };
        let is_loose = matches!(at, Terminal::Loose(_));
        let parts = project.parts.iter().filter(|_| is_loose);
        let legs: Vec<_> = parts.flat_map(on).collect();
        if legs.is_empty() {
            End::At(at)
        } else {
            End::Legs(legs)
        }
    })
}

/// Which wire of before each one of now is, by where they go. There may be
/// several between the same two ends: each is one, of its own color first.
fn twins(before: &Project, after: &Project) -> Vec<Option<usize>> {
    let was: Vec<_> = before.wires.iter().map(|w| ends(before, w)).collect();
    let now: Vec<_> = after.wires.iter().map(|w| ends(after, w)).collect();
    let mut twins = vec![None; now.len()];
    let mut is_taken = vec![false; was.len()];
    for of_its_color in [true, false] {
        for ((twin, [from, to]), wire) in twins.iter_mut().zip(&now).zip(&after.wires) {
            if twin.is_some() {
                continue;
            }
            let mut others = was.iter().zip(&before.wires).zip(&mut is_taken).enumerate();
            let found = others.find(|(_, (([one, two], other), is_taken))| {
                !**is_taken
                    && (!of_its_color || other.color == wire.color)
                    && (from.is(one) && to.is(two) || from.is(two) && to.is(one))
            });
            if let Some((n, (_, is_taken))) = found {
                *is_taken = true;
                *twin = Some(n);
            }
        }
    }
    twins
}

fn parts(before: &Project, after: &Project, changes: &mut Vec<Change>) {
    // A part that became of another kind is another part, whatever it is
    // called.
    let same = |one: &Part, all: &Project| {
        let twin = all.part(&one.id)?;
        twin.kind.is_like(one.kind).then(|| twin.clone())
    };
    let new = after.parts.iter();
    let new = new.filter(|part| same(part, before).is_none());
    changes.extend(new.cloned().map(Change::Added));
    let gone = before.parts.iter();
    let gone = gone.filter(|part| same(part, after).is_none());
    changes.extend(gone.cloned().map(Change::Removed));

    let stayed = after.parts.iter();
    let stayed: Vec<(Part, &Part)> = stayed
        .filter_map(|now| Some((same(now, before)?, now)))
        .collect();
    for (was, now) in &stayed {
        if was.kind.at_rest() != now.kind.at_rest() {
            changes.push(Change::Valued((*now).clone(), was.kind));
        }
    }
    for (was, now) in &stayed {
        let is_there = was.is_loose() && now.is_loose() || was.legs == now.legs;
        if !is_there || was.stand != now.stand || was.turn != now.turn {
            changes.push(Change::Moved((*now).clone()));
        }
    }
    for (was, now) in &stayed {
        if was.name != now.name {
            changes.push(Change::Renamed((*now).clone()));
        }
    }
    for (was, now) in &stayed {
        if was.locked != now.locked {
            changes.push(Change::Locked((*now).clone()));
        }
    }
}

fn wires(before: &Project, after: &Project, changes: &mut Vec<Change>) {
    let called = |project: &Project, wire: &Wire| [wire.from, wire.to].map(|at| end(project, at));
    let twins = twins(before, after);
    for (wire, twin) in after.wires.iter().zip(&twins) {
        if twin.is_none() {
            changes.push(Change::Wired(wire.clone(), called(after, wire)));
        }
    }
    for (n, wire) in before.wires.iter().enumerate() {
        if !twins.contains(&Some(n)) {
            changes.push(Change::Unwired(wire.clone(), called(before, wire)));
        }
    }
    for (wire, twin) in after.wires.iter().zip(&twins) {
        let was = twin.and_then(|n| before.wires.get(n));
        if was.is_some_and(|was| was.color != wire.color) {
            changes.push(Change::Recolored(wire.clone(), called(after, wire)));
        }
    }
}

fn notes(before: &Project, after: &Project, changes: &mut Vec<Change>) {
    let all = |project: &Project| -> Vec<String> {
        let notes = project.all_notes();
        notes.map(|(_, note)| note.text.clone()).collect()
    };
    let (was, now) = (all(before), all(after));
    let only = |some: &[String], others: &[String]| -> Vec<String> {
        let mut others = others.to_vec();
        let mut left = some.to_vec();
        left.retain(|text| {
            let there = others.iter().position(|other| other == text);
            there.map(|n| others.swap_remove(n)).is_none()
        });
        left
    };
    changes.extend(only(&now, &was).into_iter().map(Change::Noted));
    changes.extend(only(&was, &now).into_iter().map(Change::Unnoted));
}

impl Story {
    /// What was done to a project between two moments of it.
    pub fn between(was: Side<'_>, now: Side<'_>) -> Self {
        let (before, after) = (was.project, now.project);
        let mut changes = Vec::new();
        parts(before, after, &mut changes);
        wires(before, after, &mut changes);
        notes(before, after, &mut changes);
        if before.board != after.board {
            changes.push(Change::Board(after.board));
        }
        if before.breadboard != after.breadboard {
            changes.push(Change::Breadboard(after.breadboard));
        }
        if before.generators != after.generators {
            changes.push(Change::Generators);
        }
        if before.network != after.network {
            changes.push(Change::Network);
        }
        let counted = was.source.zip(now.source);
        let counted = counted.map(|(was, now)| lines(was, now));
        let counted = counted.filter(|lines| *lines != Lines::default());
        if was.program != now.program || counted.is_some() {
            changes.push(Change::Program(counted));
        }
        if before.name != after.name {
            changes.push(Change::Titled(after.name.clone()));
        }
        if before.author != after.author {
            changes.push(Change::Signed(after.author.clone()));
        }
        if before.license != after.license {
            changes.push(Change::Licensed(after.license));
        }
        Self { changes }
    }

    /// Whether nothing is different.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// All of it in a few words, such as `D2 and D3 added`, `R1 from 220 Ω to
    /// 1 kΩ` and `5 wires added`: what there is much of is counted and not
    /// named. Nothing when nothing is different.
    pub fn told(&self, pick: Pick) -> Vec<String> {
        let mut said = Vec::new();
        let mut rest = self.changes.as_slice();
        // What is alike is together, as it was put there.
        while let Some(first) = rest.first() {
            let many = rest.iter().take_while(|other| first.is_like(other)).count();
            let (these, others) = rest.split_at(many);
            rest = others;
            let names: Vec<&str> = these
                .iter()
                .filter_map(|change| Some(change.part()?.called()))
                .collect();
            match (first.alike(pick), names.as_slice()) {
                (Some(alike), [most @ .., last])
                    if !most.is_empty() && many <= NAMED && !alike.few.is_empty() =>
                {
                    let and = pick("{} and {}", "{} e {}");
                    let names = fill(and, &[&most.join(", "), last]);
                    said.push(fill(alike.few, &[&names]));
                }
                (Some(alike), _) if many > 1 && (many > NAMED || names.is_empty()) => {
                    said.push(count(many, alike.many, alike.many));
                }
                _ => said.extend(these.iter().map(|change| change.told(pick))),
            }
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LedColor;

    const ENGLISH: Pick = |english, _| english;
    const PORTUGUESE: Pick = |_, portuguese| portuguese;

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    /// A light with its resistor.
    fn blink() -> Project {
        let mut project = Project::empty("Blink", "blink.hex");
        project.add_part(
            Kind::ours("resistor").with("ohms", 220.0),
            vec![at("a5"), at("a9")],
        );
        let color = LedColor::Red;
        project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            vec![at("b9"), at("b10")],
        );
        project.add_wire(at("D13"), at("c5"));
        project.add_wire(at("GND"), at("c10"));
        project
    }

    fn side(project: &Project) -> Side<'_> {
        Side {
            project,
            program: &[],
            source: None,
        }
    }

    /// What was done to the blink, in both languages.
    fn told(change: impl FnOnce(&mut Project)) -> [String; 2] {
        let (was, mut now) = (blink(), blink());
        change(&mut now);
        let story = Story::between(side(&was), side(&now));
        assert_eq!(story.is_empty(), story.changes.is_empty());
        [ENGLISH, PORTUGUESE].map(|pick| story.told(pick).join(", "))
    }

    fn led(project: &mut Project, column: u8) {
        let legs = [column, column + 1].map(|column| Terminal::Hole { row: 7, column });
        let color = LedColor::Green;
        project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            legs.to_vec(),
        );
    }

    #[test]
    fn nothing_done_is_nothing_told() {
        assert_eq!(told(|_| {}), ["", ""]);
        // Where it is kept is not what was built.
        let kept = |project: &mut Project| {
            project.repository = Some("ada/blink".to_owned());
            project.firmware = "firmware.hex".to_owned();
            project.format = 1;
        };
        assert_eq!(told(kept), ["", ""]);
    }

    #[test]
    fn a_value_is_told_with_what_it_was() {
        let said = told(|project| project.parts[0].kind = Kind::ours("resistor").with("ohms", 1e3));
        assert_eq!(said, ["R1 from 220 Ω to 1 kΩ", "R1 de 220 Ω para 1 kΩ"]);
        let blue = Kind::ours("led").with_chosen("color", "blue");
        let said = told(|project| project.parts[1].kind = blue);
        assert_eq!(said, ["D1 from red to blue", "D1 de vermelho para azul"]);
    }

    #[test]
    fn values_are_written_the_way_people_write_them() {
        for (ohms, said) in [
            (0.001, "0.001 Ω"),
            (0.002, "0.002 Ω"),
            (4.7, "4.7 Ω"),
            (1_234.0, "1.234 kΩ"),
            (999.0, "999 Ω"),
            (4_700.0, "4.7 kΩ"),
            (10e3, "10 kΩ"),
            (2.2e6, "2.2 MΩ"),
        ] {
            assert_eq!(resistance(ohms), said);
        }
        for (farads, said) in [
            (0.001e-12, "0.001 pF"),
            (22e-12, "22 pF"),
            (100e-9, "100 nF"),
            (1e-6, "1 µF"),
            (470e-6, "470 µF"),
        ] {
            assert_eq!(capacitance(farads), said);
        }
    }

    #[test]
    fn a_few_parts_are_named_and_many_are_counted() {
        let some = |many: u8| {
            move |project: &mut Project| {
                for n in 0..many {
                    led(project, 12 + 2 * n);
                }
            }
        };
        assert_eq!(told(some(1)), ["D2 added", "entrou D2"]);
        let two = ["D2 and D3 added", "entraram D2 e D3"];
        assert_eq!(told(some(2)), two);
        let three = ["D2, D3 and D4 added", "entraram D2, D3 e D4"];
        assert_eq!(told(some(3)), three);
        assert_eq!(told(some(5)), ["5 parts added", "5 peças a mais"]);
        let gone = told(|project| project.remove_part(1));
        assert_eq!(gone, ["D1 removed", "saiu D1"]);
        let gone = told(|project| project.parts.clear());
        assert_eq!(gone, ["R1 and D1 removed", "saíram R1 e D1"]);
    }

    #[test]
    fn a_part_of_another_kind_under_the_same_name_is_another_part() {
        let said = told(|project| project.parts[0].kind = Kind::ours("button"));
        assert_eq!(said, ["R1 added, R1 removed", "entrou R1, saiu R1"]);
    }

    #[test]
    fn a_part_is_told_by_the_name_it_was_given() {
        let named = |project: &mut Project| project.parts[1].name = Some("Roof".to_owned());
        let said = ["D1 is now called “Roof”", "D1 agora se chama “Roof”"];
        assert_eq!(told(named), said);
        let said = told(|project| {
            named(project);
            project.parts[1].locked = true;
            project.move_part(1, vec![at("b9"), at("b11")]);
        });
        let english = "Roof moved, D1 is now called “Roof”, Roof locked";
        assert_eq!(said[0], english);
        // A name that looks like the place of another is only a name.
        assert_eq!(fill("{} from {}", &["{}", "a"]), "{} from a");
    }

    #[test]
    fn how_a_knob_was_left_is_no_news_but_the_knob_is() {
        let knob = |ohms, turn| {
            let mut project = Project::empty("Dimmer", "dimmer.hex");
            let legs = vec![at("a5"), at("a6"), at("a7")];
            project.add_part(
                Kind::ours("potentiometer")
                    .with("ohms", ohms)
                    .with("turn", turn),
                legs,
            );
            project
        };
        let was = knob(10e3, 0.2);
        let turned = Story::between(side(&was), side(&knob(10e3, 0.9)));
        assert!(turned.is_empty(), "{turned:?}");
        let other = Story::between(side(&was), side(&knob(100e3, 0.9)));
        assert_eq!(other.told(ENGLISH), ["R1 from 10 kΩ to 100 kΩ"]);
    }

    #[test]
    fn one_wire_is_told_by_its_ends_and_more_are_counted() {
        let one = told(|project| {
            project.add_wire(at("D2"), at("d9"));
        });
        let said = ["a wire from D2 to d9 added", "entrou um fio entre D2 e d9"];
        assert_eq!(one, said);
        let both = told(|project| project.wires.clear());
        assert_eq!(both, ["2 wires removed", "2 fios a menos"]);
        let turned = told(|project| {
            let wire = &mut project.wires[0];
            (wire.from, wire.to) = (wire.to, wire.from);
        });
        assert_eq!(turned, ["", ""]);
        let blue = told(|project| project.wires[0].color = "#123456".to_owned());
        assert_eq!(blue[0], "the wire from D13 to c5 has another color");
    }

    #[test]
    fn the_numbers_of_the_loose_ends_of_a_part_are_no_news() {
        let desk = |first: u16| {
            let mut project = Project::empty("Beep", "beep.hex");
            let legs = vec![Terminal::Loose(first), Terminal::Loose(first + 1)];
            project.add_part(Kind::ours("buzzer"), legs);
            project.add_wire(at("D8"), Terminal::Loose(first));
            project
        };
        let was = desk(1);
        let same = Story::between(side(&was), side(&desk(7)));
        assert!(same.is_empty(), "{same:?}");
        let mut now = desk(7);
        now.add_wire(Terminal::Loose(8), at("GND"));
        now.parts[0].stand = Some([10.0, 20.0]);
        let said = Story::between(side(&was), side(&now)).told(ENGLISH);
        assert_eq!(said, ["B1 moved", "a wire from B1 (-) to GND added"]);
    }

    #[test]
    fn two_wires_between_the_same_ends_are_two() {
        let mut was = blink();
        for color in ["#ff0000", "#0000ff"] {
            was.add_wire(at("D2"), at("D3"));
            was.wires.last_mut().unwrap().color = color.to_owned();
        }
        let told = |now: &Project| Story::between(side(&was), side(now)).told(ENGLISH);
        assert_eq!(told(&was), [""; 0]);
        let mut now = was.clone();
        now.wires.swap(2, 3);
        assert_eq!(told(&now), [""; 0]);
        now.wires.pop();
        assert_eq!(told(&now), ["the wire from D2 to D3 removed"]);
        let mut now = was.clone();
        now.wires[3].color = "#00ff00".to_owned();
        assert_eq!(told(&now), ["the wire from D2 to D3 has another color"]);
    }

    #[test]
    fn an_end_that_two_parts_share_is_the_same_in_any_order() {
        let mut was = Project::empty("Two", "two.hex");
        for other in [2, 3] {
            let legs = vec![Terminal::Loose(1), Terminal::Loose(other)];
            was.add_part(Kind::ours("buzzer"), legs);
        }
        was.add_wire(at("D2"), Terminal::Loose(1));
        let mut now = was.clone();
        now.parts.reverse();
        let story = Story::between(side(&was), side(&now));
        assert!(story.is_empty(), "{story:?}");
    }

    #[test]
    fn a_program_is_told_by_its_lines() {
        let project = blink();
        let told = |was: Option<&str>, now: Option<&str>, word: u16| {
            let was = Side {
                source: was,
                program: &[1],
                ..side(&project)
            };
            let now = Side {
                source: now,
                program: &[word],
                ..side(&project)
            };
            Story::between(was, now).told(ENGLISH).join(", ")
        };
        let was = Some("a\nb\nc\nd\n");
        assert_eq!(told(was, was, 1), "");
        assert_eq!(told(was, Some("a\r\nb\r\nc\r\nd"), 1), "");
        let one = told(was, Some("a\nb\nx\nc\nd\n"), 2);
        assert_eq!(one, "the program changed (1 line added)");
        let some = told(was, Some("a\nx\ny\nz\nd\n"), 2);
        assert_eq!(some, "the program changed (3 lines added, 2 removed)");
        let fewer = told(was, Some("b\nc\n"), 2);
        assert_eq!(fewer, "the program changed (2 lines removed)");
        // Only what was compiled is known, or it was compiled otherwise.
        assert_eq!(told(None, was, 2), "the program changed");
        assert_eq!(told(was, was, 2), "the program changed");
        assert_eq!(told(None, was, 1), "");
    }

    #[test]
    fn lines_are_counted_by_the_least_that_changed() {
        let count = |was: &str, now: &str| {
            let split = |text: &str| -> String { text.chars().flat_map(|c| [c, '\n']).collect() };
            let lines = lines(&split(was), &split(now));
            (lines.added, lines.removed)
        };
        assert_eq!(count("", ""), (0, 0));
        assert_eq!(count("", "abc"), (3, 0));
        assert_eq!(count("abc", ""), (0, 3));
        assert_eq!(count("abc", "xyz"), (3, 3));
        // The one Myers tells it with.
        assert_eq!(count("abcabba", "cbabac"), (2, 3));
        assert_eq!(count("aab", "ab"), (0, 1));
        // A line that was moved is out of one place and in another.
        assert_eq!(count("abcdef", "bcdeaf"), (1, 1));
    }

    /// The lines of a letter each, `+` before one that came and `-` before
    /// one that went.
    fn beside(was: &str, now: &str) -> String {
        let split = |text: &str| -> String { text.chars().flat_map(|c| [c, '\n']).collect() };
        let (was, now) = (split(was), split(now));
        let lines = diff(&was, &now);
        // Each side is whole in it.
        let side = |is_now: bool| -> String {
            let text = |line: &Edit<'_>| match *line {
                Edit::Added(_) if !is_now => None,
                Edit::Removed(_) if is_now => None,
                Edit::Same(text) | Edit::Added(text) | Edit::Removed(text) => {
                    Some(format!("{text}\n"))
                }
            };
            lines.iter().filter_map(text).collect()
        };
        assert_eq!((side(false), side(true)), (was.clone(), now.clone()));
        let told = lines.iter().map(|line| match *line {
            Edit::Same(text) => text.to_owned(),
            Edit::Added(text) => format!("+{text}"),
            Edit::Removed(text) => format!("-{text}"),
        });
        told.collect()
    }

    #[test]
    fn two_programs_are_told_line_by_line() {
        assert_eq!(beside("", ""), "");
        assert_eq!(beside("", "ab"), "+a+b");
        assert_eq!(beside("ab", ""), "-a-b");
        assert_eq!(beside("abc", "abc"), "abc");
        assert_eq!(beside("abc", "axc"), "a-b+xc");
        assert_eq!(beside("abcdef", "bcdeaf"), "-abcde+af");
        assert_eq!(beside("abc", "xabcy"), "+xabc+y");
        // Whatever the two are, each is whole in what is told of both.
        for (was, now) in [
            ("abcabba", "cbabac"),
            ("aaaa", "aa"),
            ("xaxbxc", "abc"),
            ("abab", "baba"),
            ("abcdefgh", "hgfedcba"),
        ] {
            let told = beside(was, now);
            let count = |sign: char| told.chars().filter(|c| *c == sign).count();
            let split = |text: &str| -> String { text.chars().flat_map(|c| [c, '\n']).collect() };
            let lines = lines(&split(was), &split(now));
            assert_eq!((count('+'), count('-')), (lines.added, lines.removed));
        }
    }

    #[test]
    fn a_program_that_has_little_of_the_other_is_counted_whole() {
        let many = |letter: char| -> String {
            let lines: Vec<String> = (0..EDITS).map(|n| format!("{letter}{n}")).collect();
            lines.join("\n")
        };
        let lines = lines(&many('a'), &many('b'));
        assert_eq!((lines.added, lines.removed), (EDITS, EDITS));
    }

    #[test]
    fn what_is_said_of_the_project_comes_last() {
        let said = told(|project| {
            project.name = "Lamp".to_owned();
            project.author = Some("Ada".to_owned());
            project.license = License::Mit;
            project.breadboard = false;
        });
        let english = "breadboard removed, the project is now called “Lamp”, signed by Ada, \
                       under the license MIT";
        assert_eq!(said[0], english);
        let portuguese = "saiu a protoboard, o projeto agora se chama “Lamp”, assinado por Ada, \
                          sob a licença MIT";
        assert_eq!(said[1], portuguese);
    }

    #[test]
    fn what_was_written_is_told() {
        let note = |text: &str| crate::Note {
            text: text.to_owned(),
            ..crate::Note::default()
        };
        let long = "This light is\non while it listens, and off when it sleeps";
        let said = told(|project| project.parts[1].notes = vec![note(long)]);
        assert_eq!(
            said,
            [
                "the note “This light is on while it listen…” written",
                "entrou a nota “This light is on while it listen…”"
            ]
        );
        let said = told(|project| project.notes = vec![note("a"), note("a")]);
        assert_eq!(said, ["2 notes written", "2 notas a mais"]);
        let (was, mut now) = (blink(), blink());
        now.notes.push(note("Mine"));
        let story = Story::between(side(&now), side(&was));
        assert_eq!(story.told(ENGLISH), ["the note “Mine” taken away"]);
        // From the bench to a part, it is the same one.
        let mut on_part = blink();
        on_part.parts[0].notes = std::mem::take(&mut now.notes);
        now.notes = on_part.parts[0].notes.clone();
        assert!(Story::between(side(&now), side(&on_part)).is_empty());
    }

    #[test]
    fn no_kind_of_change_is_without_words() {
        let mut project = blink();
        for kind in crate::kind::every() {
            let part = Part {
                kind,
                ..project.parts[0].clone()
            };
            assert_eq!(kind.at_rest().at_rest(), kind.at_rest());
            // What has a value says it.
            let differs = kind.is("resistor")
                || kind.is("led")
                || kind.is("potentiometer")
                || kind.is("capacitor")
                || kind.is("electrolytic")
                || kind.is("supply");
            assert_eq!(kind.value(ENGLISH).is_some(), differs, "{kind:?}");
            assert_eq!(Change::Added(part).told(PORTUGUESE), "entrou R1");
        }
        project.parts[0].locked = true;
        let locked = Change::Locked(project.parts[0].clone());
        assert_eq!(locked.told(PORTUGUESE), "R1 com trava");
    }
}
