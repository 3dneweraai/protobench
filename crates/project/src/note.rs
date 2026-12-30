//! Notes a person leaves on the bench, or on a part of it.
//!
//! A note of a part is kept in that part: it moves, is copied and goes away
//! with it. The others are the project's.

use serde::{Deserialize, Serialize};

use crate::{Part, Project, Terminal};

/// How long a note is at most, in letters.
pub const NOTE_LIMIT: usize = 280;
/// How many notes there are at most on the bench.
pub const BENCH_NOTES: usize = 64;
/// How many notes there are at most on one part.
pub const PART_NOTES: usize = 8;
/// How far something may say it is, in millimeters: farther than there is
/// desk.
pub(crate) const FAR: f64 = 10_000.0;

/// The paper a note is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    /// What a note is on when nobody says.
    #[default]
    Yellow,
    /// Blue.
    Blue,
    /// Green.
    Green,
    /// Pink.
    Pink,
}

impl Paper {
    /// Every one of them.
    pub const ALL: [Self; 4] = [Self::Yellow, Self::Blue, Self::Green, Self::Pink];
}

// Serde asks for a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_plain(paper: &Paper) -> bool {
    *paper == Paper::default()
}

/// A note.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// What it says, in one line or in a few.
    pub text: String,
    /// The paper it is on.
    #[serde(default, skip_serializing_if = "is_plain")]
    pub color: Paper,
    /// Where it is, to the right and to the front, in millimeters: on the
    /// desk, or from the middle of the part it is on. Without it, it takes a
    /// place by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    /// The hole, the pin or the leg an arrow goes to from a note of the bench.
    /// One of a part points at its part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Terminal>,
}

impl Note {
    /// What was typed, as it is kept: with nothing around it, no longer than a
    /// note is, and no mark that is not of a text. Nothing typed is no note.
    pub fn text_from(typed: &str) -> Option<String> {
        let plain = typed.replace("\r\n", "\n");
        let plain = plain.chars().map(|letter| match letter {
            '\n' => '\n',
            letter if letter.is_control() => ' ',
            letter => letter,
        });
        let plain: String = plain.collect();
        let short: String = plain.trim().chars().take(NOTE_LIMIT).collect();
        let short = short.trim_end();
        (!short.is_empty()).then(|| short.to_owned())
    }

    /// Whether it is one that can be shown. `of` says whose it is.
    fn check(&self, of: &str) -> Result<(), String> {
        let long = self.text.chars().count();
        if long > NOTE_LIMIT {
            return Err(format!(
                "a note of {of} is {NOTE_LIMIT} letters at most, and this one has {long}"
            ));
        }
        let is_odd = |letter: char| letter.is_control() && letter != '\n';
        if self.text.trim().is_empty() || self.text.chars().any(is_odd) {
            return Err(format!(
                "a note of {of} is a text, not {:?}: leave it out for none",
                self.text
            ));
        }
        let is_near = |at: &f64| at.abs() <= FAR;
        if !self.at.iter().flatten().all(is_near) {
            return Err(format!(
                "a note of {of} is `at` two numbers of millimeters from {} to {FAR}",
                -FAR
            ));
        }
        Ok(())
    }
}

impl Part {
    /// Its notes point at it, and at nothing else.
    pub(crate) fn tidy_notes(&mut self) {
        self.notes.iter_mut().for_each(|note| note.to = None);
    }
}

impl Project {
    /// Puts a note where another one `was`, or adds it, or takes that one away
    /// when there is none `now`. Each is on the part of that `id`, or on the
    /// bench. Answers whether there was room for it and it was put there.
    pub fn put_note(
        &mut self,
        was: Option<(Option<&str>, &Note)>,
        now: Option<(Option<&str>, Note)>,
    ) -> bool {
        let before = self.clone();
        let mut place = None;
        if let Some((on, was)) = was
            && let Some((notes, _)) = self.notes_on(on)
            && let Some(n) = notes.iter().position(|note| note == was)
        {
            notes.remove(n);
            place = Some((on, n));
        }
        let Some((on, note)) = now else {
            return true;
        };
        if let Some((notes, most)) = self.notes_on(on)
            && notes.len() < most
        {
            // In the place of the other, when it is still on the same thing.
            let place = place.filter(|(was, _)| *was == on).map(|(_, n)| n);
            notes.insert(place.unwrap_or(notes.len()), note);
            return true;
        }
        *self = before;
        false
    }

    /// The notes of a part, or of the bench, and how many there can be.
    fn notes_on(&mut self, on: Option<&str>) -> Option<(&mut Vec<Note>, usize)> {
        let Some(id) = on else {
            return Some((&mut self.notes, BENCH_NOTES));
        };
        let part = self.parts.iter_mut().find(|part| part.id == id)?;
        Some((&mut part.notes, PART_NOTES))
    }

    /// Every note, and the part it is on if it is on one: those of the bench
    /// come first.
    pub fn all_notes(&self) -> impl Iterator<Item = (Option<&Part>, &Note)> {
        let bench = self.notes.iter().map(|note| (None, note));
        let parts = self.parts.iter();
        bench.chain(parts.flat_map(|part| part.notes.iter().map(move |note| (Some(part), note))))
    }

    /// The same without its notes.
    #[must_use]
    pub(crate) fn unnoted(mut self) -> Self {
        self.notes.clear();
        self.parts.iter_mut().for_each(|part| part.notes.clear());
        self
    }

    /// Whether every note is one that can be shown, and there are not too many.
    pub(crate) fn check_notes(&self) -> Result<(), String> {
        let few = |of: &str, many: usize, most: usize| {
            if many <= most {
                Ok(())
            } else {
                Err(format!("{of} has {most} notes at most, not {many}"))
            }
        };
        few("the bench", self.notes.len(), BENCH_NOTES)?;
        for part in &self.parts {
            few(&part.id, part.notes.len(), PART_NOTES)?;
        }
        for (part, note) in self.all_notes() {
            note.check(part.map_or("the bench", |part| &part.id))?;
        }
        Ok(())
    }
}

/// The notes of two hands that had these: what one wrote or took away, the
/// other has too. One that both changed is there as each of them left it.
pub(crate) fn both(base: &[Note], ours: &[Note], theirs: &[Note], most: usize) -> Vec<Note> {
    let kept = theirs.iter();
    let kept = kept.filter(|note| ours.contains(note) || !base.contains(note));
    let new = ours.iter();
    let new = new.filter(|note| !base.contains(note) && !theirs.contains(note));
    kept.chain(new).take(most).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Last, LedColor, License, Refusal, Wire};

    fn yes() -> bool {
        true
    }

    /// A part and a project as they were read before there were notes.
    #[derive(Deserialize)]
    struct OldPart {
        id: String,
        #[serde(flatten)]
        kind: Kind,
        legs: Vec<Terminal>,
        #[serde(default)]
        stand: Option<[f64; 2]>,
        #[serde(default, rename = "quarters")]
        turn: u8,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        locked: bool,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct OldProject {
        format: u32,
        name: String,
        license: License,
        #[serde(default)]
        author: Option<String>,
        firmware: String,
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        repository: Option<String>,
        #[serde(default)]
        apart: bool,
        #[serde(default = "yes")]
        breadboard: bool,
        parts: Vec<OldPart>,
        wires: Vec<Wire>,
    }

    impl From<OldProject> for Project {
        fn from(old: OldProject) -> Self {
            let parts = old.parts.into_iter().map(|old| Part {
                id: old.id,
                kind: old.kind,
                legs: old.legs,
                stand: old.stand,
                turn: old.turn,
                name: old.name,
                locked: old.locked,
                notes: Vec::new(),
            });
            Self {
                parts: parts.collect(),
                format: old.format,
                name: old.name,
                license: old.license,
                author: old.author,
                firmware: old.firmware,
                source: old.source,
                repository: old.repository,
                apart: old.apart,
                breadboard: old.breadboard,
                wires: old.wires,
                notes: Vec::new(),
            }
        }
    }

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn note(text: &str) -> Note {
        Note {
            text: text.to_owned(),
            ..Note::default()
        }
    }

    /// A light, a button and a knob that lies on the desk, with a note on two
    /// of them and two on the bench.
    fn noted() -> Project {
        let mut project = Project::empty("Noted", "blink.hex");
        let color = LedColor::Red;
        project.add_part(Kind::Button, vec![at("e4"), at("f4")]);
        project.add_part(Kind::Led { color }, vec![at("c8"), at("c9")]);
        let ends = project.loose(3);
        let knob = Kind::Potentiometer {
            ohms: 10_000.0,
            turn: 0.25,
        };
        project.add_part(knob, ends.clone());
        project.parts[2].stand = Some([12.5, 90.0]);
        project.parts[2].turn = 1;
        project.add_wire(at("D8"), at("a8"));
        project.add_wire(ends[1], at("A0"));
        project.parts[1].notes = vec![Note {
            color: Paper::Pink,
            at: Some([14.0, -6.5]),
            ..note("The long leg is +")
        }];
        project.parts[2].notes = vec![note("Volume"), note("Loud\nto the right")];
        project.notes = vec![
            note("Built on a Sunday"),
            Note {
                color: Paper::Blue,
                at: Some([90.0, 70.0]),
                to: Some(at("D8")),
                ..note("PWM goes here")
            },
        ];
        project
    }

    #[test]
    fn notes_are_kept_in_the_file() {
        let project = noted();
        let text = project.write().unwrap();
        assert_eq!(Project::read(&text).unwrap(), project);
        // With no part to keep them, they are the project's in the file too.
        let mut bare = project.clone();
        bare.parts.clear();
        bare.wires.clear();
        let text = bare.write().unwrap();
        assert_eq!(Project::read(&text).unwrap(), bare);
        // One without notes is written as it always was.
        let text = project.unnoted().write().unwrap();
        assert!(!text.contains("note"), "{text}");
    }

    #[test]
    fn a_version_from_before_there_were_notes_opens_all_the_rest() {
        let project = noted();
        let text = project.write().unwrap();
        let old: OldProject = serde_json::from_str(&text).unwrap();
        assert_eq!(Project::from(old), project.clone().unnoted());
        // What it writes, without them, opens here.
        let text = project.clone().unnoted().write().unwrap();
        let old: OldProject = serde_json::from_str(&text).unwrap();
        assert_eq!(Project::from(old), Project::read(&text).unwrap());
        // The reader of before is one that knows what it does not know.
        let odd = text.replacen("\"format\"", "\"notes\": [], \"format\"", 1);
        assert!(serde_json::from_str::<OldProject>(&odd).is_err());
    }

    #[test]
    fn every_example_is_written_as_it_was() {
        for text in [
            include_str!("../../../examples/blink/blink.json"),
            include_str!("../../../examples/loose/loose.json"),
            include_str!("../../../examples/volume/volume.json"),
        ] {
            let project = Project::read(text).unwrap();
            let old: OldProject = serde_json::from_str(text).unwrap();
            assert_eq!(Project::from(old), project);
            let again = Project::read(&project.write().unwrap()).unwrap();
            assert_eq!(again, project);
        }
    }

    #[test]
    fn a_note_that_cannot_be_shown_is_refused_with_the_reason() {
        let refused = |change: &dyn Fn(&mut Project), says: &str| {
            let mut project = noted();
            change(&mut project);
            let why = project.check().unwrap_err();
            assert!(why.contains(says), "{why}");
            let text = project.write().unwrap();
            assert!(Project::read(&text).is_err());
        };
        let long = "a".repeat(NOTE_LIMIT + 1);
        refused(&|p| p.parts[1].notes[0].text.clone_from(&long), "D1");
        refused(&|p| p.notes[0].text.clear(), "the bench");
        refused(&|p| "\u{7}".clone_into(&mut p.notes[0].text), "the bench");
        refused(&|p| p.notes[0].at = Some([0.0, 1e9]), "millimeters");
        let many = |most: usize| vec![note("a"); most + 1];
        refused(&|p| p.notes = many(BENCH_NOTES), "64 notes");
        refused(&|p| p.parts[0].notes = many(PART_NOTES), "8 notes");
        let mut nowhere = noted();
        nowhere.notes[0].at = Some([f64::NAN, 0.0]);
        assert!(nowhere.check().is_err());
    }

    #[test]
    fn what_is_typed_is_kept_as_a_note() {
        let kept = |typed| Note::text_from(typed);
        assert_eq!(kept("  \n\t "), None);
        assert_eq!(kept(" one\r\ntwo\t3 \n"), Some("one\ntwo 3".to_owned()));
        let long = kept(&"é".repeat(NOTE_LIMIT + 50)).unwrap();
        assert_eq!(long.chars().count(), NOTE_LIMIT);
        let mut project = Project::empty("Typed", "blink.hex");
        project.notes = vec![note(&long)];
        assert_eq!(project.check(), Ok(()));
    }

    #[test]
    fn a_note_is_put_changed_moved_and_taken_away() {
        let mut project = noted();
        let first = project.notes[0].clone();
        // Changed, in the place it had.
        let now = note("Built on a Monday");
        assert!(project.put_note(Some((None, &first)), Some((None, now.clone()))));
        assert_eq!(project.notes[0], now);
        // From the bench to a part, and off it.
        assert!(project.put_note(Some((None, &now)), Some((Some("S1"), now.clone()))));
        assert_eq!((project.notes.len(), project.parts[0].notes.len()), (1, 1));
        assert!(project.put_note(Some((Some("S1"), &now)), None));
        assert_eq!(project.parts[0].notes, []);
        // One that somebody else took away meanwhile is there again.
        assert!(project.put_note(Some((None, &now)), Some((None, now.clone()))));
        assert_eq!(project.notes.last(), Some(&now));
        // With no room, or on nothing, all stays as it was.
        project.parts[0].notes = vec![note("a"); PART_NOTES];
        let before = project.clone();
        let from = Some((None, &now));
        assert!(!project.put_note(from, Some((Some("S1"), now.clone()))));
        assert!(!project.put_note(from, Some((Some("Z9"), now.clone()))));
        assert_eq!(project, before);
        assert_eq!(project.check(), Ok(()));
    }

    #[test]
    fn a_note_goes_with_its_part() {
        let project = noted();
        // Copied with it, and not with the others.
        let copied = project.copied(&[1], |_| None).unwrap();
        let text = copied.write().unwrap();
        let copied = crate::Copied::read(&text).unwrap();
        let pasted = project.paste(&copied, &[vec![at("h20"), at("h21")]]);
        assert_eq!(pasted.refused, None::<Refusal>);
        let project = pasted.project;
        assert_eq!(project.parts[3].id, "D2");
        assert_eq!(project.parts[3].notes, project.parts[1].notes);
        assert_eq!(project.notes, noted().notes);
        // Too long, it is no copy at all.
        let long = "a".repeat(NOTE_LIMIT + 1);
        let odd = text.replace("The long leg is +", &long);
        assert_eq!(crate::Copied::read(&odd), None);
        // Gone with it, and an arrow to a leg of it is gone too.
        let mut project = noted();
        project.notes[1].to = Some(project.parts[2].legs[1]);
        project.remove_part(2);
        let said: Vec<_> = project.all_notes().map(|(_, note)| &*note.text).collect();
        assert_eq!(
            said,
            ["Built on a Sunday", "PWM goes here", "The long leg is +"]
        );
        assert_eq!(project.notes[1].to, None);
    }

    #[test]
    fn a_note_changes_nothing_of_what_runs() {
        let project = noted();
        let plain = project.clone().unnoted();
        assert!(project.runs_as(&plain));
        let changes = plain.changes(&project);
        assert_eq!(changes.changed, ["D1", "R1"]);
        assert!(changes.noted && !changes.is_empty());
        assert!(project.changes(&project.clone()).is_empty());
    }

    #[test]
    fn the_notes_of_two_hands_are_all_there() {
        let base = noted();
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        ours.notes.push(note("Ours"));
        ours.notes.remove(0);
        ours.parts[0].notes.push(note("Press me"));
        theirs.notes.push(note("Theirs"));
        theirs.parts[0].notes.push(note("Do not press me"));
        theirs.parts[2].notes.clear();
        for last in [Last::Ours, Last::Theirs] {
            let merged = Project::merge(&base, &ours, &theirs, last);
            assert_eq!(merged.lost, [] as [String; 0]);
            let said = merged.project.all_notes();
            let mut said: Vec<_> = said.map(|(_, note)| &*note.text).collect();
            said.sort_unstable();
            let all = [
                "Do not press me",
                "Ours",
                "PWM goes here",
                "Press me",
                "The long leg is +",
                "Theirs",
            ];
            assert_eq!(said, all);
            assert_eq!(merged.project.check(), Ok(()));
        }
    }
}
