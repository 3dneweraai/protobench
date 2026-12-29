//! The project file as text that is typed in.
//!
//! The text and the bench are two sides of one project. What is typed is read
//! as it changes: text that is not a project is said to be wrong, with its
//! line, and nothing is done with it; text that is one goes on the bench once
//! the typing stops for a moment, as one change that can be taken back. What
//! changes on the bench is written in the text at once.
//!
//! When both changed, the text with something typed that is not on the bench
//! and the bench by another hand, neither is written over by itself: the text
//! stays as it was typed, nothing of it goes on the bench, and whoever is
//! typing says which of the two stays.
//!
//! Nothing here draws or touches the bench: it is told what is typed, the
//! time and what is on the bench, and answers what to do.

use protobench_project::{Project, ReadError};

use crate::text::tr;

/// How long what was typed stays as it is before it goes on the bench, in
/// seconds: a value half typed is not built.
pub(crate) const QUIET: f64 = 0.4;

/// What is wrong with what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Flaw {
    /// The line it is on, counted from 1, when that is known.
    pub(crate) line: Option<usize>,
    /// What it is.
    pub(crate) text: String,
}

/// The project file as text, and how it stands with the bench.
#[derive(Debug, Default)]
pub(crate) struct Draft {
    pub(crate) text: String,
    /// The bench as the text last had it: what it was written from, or what
    /// went on the bench from it.
    agreed: Option<Project>,
    /// Since when the text has something typed that the bench has not, in
    /// seconds of the window.
    typed: Option<f64>,
    /// The project the text reads as, until the bench was asked to take it.
    wanted: Option<Project>,
    flaw: Option<Flaw>,
}

/// The first line that has something, counted from 1.
fn line_with(text: &str, what: &str) -> Option<usize> {
    let line = text.lines().position(|line| line.contains(what));
    line.map(|line| line + 1)
}

/// Reads what was typed as a project, or says what is wrong with it.
fn read(text: &str) -> Result<Project, Flaw> {
    Project::read(text).map_err(|error| {
        let said = error.to_string();
        let line = match &error {
            ReadError::Invalid(error) if error.line() > 0 => Some(error.line()),
            // Good JSON that is not a project: read straight into one, the
            // reader says where it stopped. One that could not be on a table
            // names what is wrong in it.
            ReadError::Invalid(_) => match serde_json::from_str::<Project>(text) {
                Ok(project) => line_of(text, &said, &project),
                Err(error) => Some(error.line()).filter(|line| *line > 0),
            },
            ReadError::NoLicense => line_with(text, "\"license\""),
            ReadError::Newer(_) => line_with(text, "\"format\""),
        };
        // The line is said beside it.
        let text = said.split(" at line ").next().unwrap_or(&said).to_owned();
        Flaw { line, text }
    })
}

/// The line of what the bench would not take, when it names a part or the
/// program.
fn line_of(text: &str, said: &str, project: &Project) -> Option<usize> {
    let parts = project.parts.iter().map(|part| part.id.as_str());
    let named = parts.chain([project.firmware.as_str()]);
    let named = named.filter(|name| !name.is_empty() && said.contains(name));
    let name = named.max_by_key(|name| name.len())?;
    line_with(text, &format!("\"{name}\""))
}

/// Where a place of a text is once the text was written again, both counted
/// in characters: what is before what changed stays where it was, what is
/// after it goes with what it was beside, and what was in it stays in it.
pub(crate) fn moved(old: &str, new: &str, at: usize) -> usize {
    let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let same = |a: (&char, &char)| a.0 == a.1;
    let before = old.iter().zip(&new).take_while(|a| same(*a)).count();
    let rest = old.len().min(new.len()) - before;
    let ends = old.iter().rev().zip(new.iter().rev());
    let after = ends.take(rest).take_while(|a| same(*a)).count();
    let at = at.min(old.len());
    if at <= before {
        at
    } else if at >= old.len() - after {
        new.len() - (old.len() - at)
    } else {
        at.min(new.len() - after)
    }
}

impl Draft {
    /// Writes the text from the bench, and answers the text it had.
    fn write(&mut self, bench: &Project) -> String {
        let text = bench.write().unwrap_or_default();
        self.agreed = Some(bench.clone());
        self.typed = None;
        self.wanted = None;
        self.flaw = None;
        std::mem::replace(&mut self.text, text)
    }

    /// Brings the text up to the bench, unless it has something typed that
    /// the bench has not. Answers the text it had when it was written again,
    /// for whoever keeps a place in it.
    pub(crate) fn follow(&mut self, bench: &Project) -> Option<String> {
        let is_behind = self.agreed.as_ref() != Some(bench);
        (is_behind && self.typed.is_none()).then(|| self.write(bench))
    }

    /// Whether both changed: the text has something typed that is not on the
    /// bench, and the bench is not what the text was typed over.
    pub(crate) fn is_split(&self, bench: &Project) -> bool {
        self.typed.is_some() && self.agreed.as_ref() != Some(bench)
    }

    /// Whether something typed waits to go on the bench.
    pub(crate) fn is_waiting(&self) -> bool {
        self.typed.is_some() && self.wanted.is_some()
    }

    /// Whether the text has something typed that the bench has not.
    pub(crate) fn is_typed(&self) -> bool {
        self.typed.is_some()
    }

    /// What is wrong with what was typed.
    pub(crate) fn flaw(&self) -> Option<&Flaw> {
        self.flaw.as_ref()
    }

    /// The text was typed in.
    pub(crate) fn typed(&mut self, now: f64) {
        self.typed = Some(now);
        match read(&self.text) {
            Ok(project) => {
                self.wanted = Some(project);
                self.flaw = None;
            }
            Err(flaw) => {
                self.wanted = None;
                self.flaw = Some(flaw);
            }
        }
    }

    /// The project to put on the bench now, if what was typed is one and the
    /// typing stopped. It is tried once: [`Self::applied`] is told how it
    /// went.
    pub(crate) fn due(&mut self, now: f64, bench: &Project) -> Option<Project> {
        let since = self.typed?;
        if now - since < QUIET || self.is_split(bench) {
            return None;
        }
        self.mine(bench)
    }

    /// What was typed, to put on the bench whatever is there: asked for when
    /// both changed, by whoever chose the text.
    pub(crate) fn mine(&mut self, bench: &Project) -> Option<Project> {
        let mut wanted = self.wanted.take()?;
        // Where it is kept on GitHub is known to the bench, and is not for
        // typing: it stays the same project, in the same repository.
        wanted.repository.clone_from(&bench.repository);
        wanted.source.clone_from(&bench.source);
        Some(wanted)
    }

    /// The bench was asked to take `sent`: `bench` is what is on it now, and
    /// `refused` what it said when it would not. Answers the text it had when
    /// it was written again.
    pub(crate) fn applied(
        &mut self,
        sent: &Project,
        bench: &Project,
        refused: Option<String>,
    ) -> Option<String> {
        if sent != bench {
            let said = tr("The bench did not take it.", "A bancada não aceitou.");
            let text = refused.unwrap_or_else(|| said.to_owned());
            let line = line_of(&self.text, &text, sent);
            self.flaw = Some(Flaw { line, text });
            return None;
        }
        self.agreed = Some(bench.clone());
        self.typed = None;
        self.flaw = None;
        // What was typed that the bench does not keep is not left there to
        // be read as if it did.
        let says = read(&self.text).ok();
        (says.as_ref() != Some(bench)).then(|| self.write(bench))
    }

    /// Lets go of what was typed, for what is on the bench. Answers the text
    /// it had.
    pub(crate) fn take_bench(&mut self, bench: &Project) -> String {
        self.write(bench)
    }
}

#[cfg(test)]
mod tests {
    use protobench_project::Kind;

    use super::*;
    use crate::EXAMPLES;

    fn blink() -> Project {
        let [.., blink] = &EXAMPLES;
        Project::read(blink.project).unwrap()
    }

    /// A draft that follows the blink, and the blink.
    fn following() -> (Draft, Project) {
        let bench = blink();
        let mut draft = Draft::default();
        assert_eq!(draft.follow(&bench), Some(String::new()));
        assert_eq!(draft.text, bench.write().unwrap());
        (draft, bench)
    }

    /// Types another value for the resistor.
    fn retype(draft: &mut Draft, from: &str, to: &str, now: f64) {
        assert!(draft.text.contains(from), "{}", draft.text);
        draft.text = draft.text.replacen(from, to, 1);
        draft.typed(now);
    }

    fn ohms(project: &Project) -> f64 {
        match project.parts[0].kind {
            Kind::Resistor { ohms } => ohms,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_is_typed_goes_on_the_bench_once_the_typing_stops() {
        let (mut draft, mut bench) = following();
        retype(&mut draft, "\"ohms\": 220.0", "\"ohms\": 4", 10.0);
        assert_eq!(draft.flaw(), None);
        assert!(draft.is_waiting());
        // Half typed, it is not built.
        assert_eq!(draft.due(10.2, &bench), None);
        retype(&mut draft, "\"ohms\": 4", "\"ohms\": 470", 10.3);
        assert_eq!(draft.due(10.5, &bench), None);
        let wanted = draft.due(10.8, &bench).unwrap();
        assert!((ohms(&wanted) - 470.0).abs() < 1e-9);
        // It is asked for once.
        assert_eq!(draft.due(11.0, &bench), None);

        // The bench took it: the text stays as it was typed, and follows the
        // bench again.
        let typed = draft.text.clone();
        bench = wanted.clone();
        assert_eq!(draft.applied(&wanted, &bench, None), None);
        assert_eq!(draft.text, typed);
        assert!(!draft.is_typed() && !draft.is_split(&bench));
        assert_eq!(draft.follow(&bench), None);
        bench.remove_part(2);
        assert_eq!(draft.follow(&bench), Some(typed));
        assert_eq!(draft.text, bench.write().unwrap());
    }

    #[test]
    fn what_is_not_a_project_is_said_with_its_line_and_nothing_is_applied() {
        let (mut draft, bench) = following();
        let whole = draft.text.clone();
        let line = |what: &str| line_with(&whole, what).unwrap();

        // A comma too many, on the line after the resistance.
        retype(&mut draft, "\"ohms\": 220.0,", "\"ohms\": 220.0,,", 1.0);
        let flaw = draft.flaw().unwrap().clone();
        assert_eq!(flaw.line, Some(line("\"ohms\"")));
        assert!(!flaw.text.contains(" at line "), "{}", flaw.text);
        assert!(!draft.is_waiting());
        assert_eq!(draft.due(9.0, &bench), None);

        // Good JSON that is not a project: a resistance that is a word.
        draft.text.clone_from(&whole);
        retype(&mut draft, "\"ohms\": 220.0", "\"ohms\": \"big\"", 2.0);
        let flaw = draft.flaw().unwrap().clone();
        let part = line("\"R1\"")..=line("\"R1\"") + 8;
        assert!(part.contains(&flaw.line.unwrap()), "{flaw:?}");
        assert_eq!(draft.due(9.0, &bench), None);

        // No license, and a format from the future.
        draft.text.clone_from(&whole);
        retype(
            &mut draft,
            "\"license\": \"CERN-OHL-P-2.0\"",
            "\"license\": null",
            3.0,
        );
        let flaw = draft.flaw().unwrap().clone();
        assert_eq!(flaw.line, Some(line("\"license\"")));
        assert!(flaw.text.contains("license"), "{}", flaw.text);
        draft.text.clone_from(&whole);
        retype(&mut draft, "\"format\": 1", "\"format\": 99", 4.0);
        assert_eq!(draft.flaw().unwrap().line, Some(line("\"format\"")));
        assert_eq!(draft.due(9.0, &bench), None);

        // Mended, there is nothing wrong and nothing to apply that is not
        // there already.
        draft.text.clone_from(&whole);
        draft.typed(5.0);
        assert_eq!(draft.flaw(), None);
        let wanted = draft.due(9.0, &bench).unwrap();
        assert_eq!(wanted, bench);
        assert_eq!(draft.applied(&wanted, &bench, None), None);
        assert!(!draft.is_typed());
    }

    #[test]
    fn what_the_bench_does_not_take_is_said_on_the_line_of_what_it_names() {
        let (mut draft, bench) = following();
        retype(&mut draft, "\"ohms\": 220.0", "\"ohms\": -5", 1.0);
        let flaw = draft.flaw().unwrap().clone();
        assert!(flaw.text.starts_with("R1: `ohms` is"), "{}", flaw.text);
        assert_eq!(flaw.line, line_with(&draft.text, "\"R1\""));
        assert_eq!(draft.due(2.0, &bench), None);

        // What reads well, and the bench still does not take.
        let (mut draft, bench) = following();
        retype(&mut draft, "\"ohms\": 220.0", "\"ohms\": 5", 1.0);
        let wanted = draft.due(2.0, &bench).unwrap();
        let said = "R1 is not to its taste".to_owned();
        assert_eq!(draft.applied(&wanted, &bench, Some(said.clone())), None);
        let flaw = draft.flaw().unwrap().clone();
        assert_eq!(flaw.text, said);
        assert_eq!(flaw.line, line_with(&draft.text, "\"R1\""));
        // It is not tried again until something else is typed, and what was
        // typed is still there.
        assert_eq!(draft.due(9.0, &bench), None);
        assert!(draft.text.contains("\"ohms\": 5") && draft.is_typed());

        // A program that is not here, by the line that names it.
        let (mut draft, bench) = following();
        retype(&mut draft, "blink.hex", "other.hex", 1.0);
        let wanted = draft.due(2.0, &bench).unwrap();
        let said = "the program of this project is not here: other.hex".to_owned();
        draft.applied(&wanted, &bench, Some(said));
        let line = line_with(&draft.text, "\"firmware\"");
        assert_eq!(draft.flaw().unwrap().line, line);
    }

    #[test]
    fn when_both_changed_neither_is_written_over_until_one_is_chosen() {
        // Something typed that is broken, and the bench changes meanwhile.
        let (mut draft, mut bench) = following();
        retype(&mut draft, "\"ohms\": 220.0,", "\"ohms\": 220.0,,", 1.0);
        let typed = draft.text.clone();
        bench.remove_part(2);
        assert_eq!(draft.follow(&bench), None);
        assert!(draft.is_split(&bench));
        assert_eq!(draft.text, typed);

        // Mended while it is so, it still does not go on the bench by itself.
        retype(&mut draft, "\"ohms\": 220.0,,", "\"ohms\": 330.0,", 2.0);
        assert_eq!(draft.flaw(), None);
        assert_eq!(draft.due(9.0, &bench), None);
        assert!(draft.is_split(&bench) && draft.is_waiting());

        // The text is chosen: it goes on the bench whole, over what was there.
        let wanted = draft.mine(&bench).unwrap();
        assert!((ohms(&wanted) - 330.0).abs() < 1e-9);
        assert_eq!(wanted.parts.len(), 3);
        let before = bench.clone();
        bench = wanted.clone();
        assert_eq!(draft.applied(&wanted, &bench, None), None);
        assert!(!draft.is_split(&bench) && !draft.is_typed());

        // The bench is chosen: what was typed is let go.
        retype(&mut draft, "\"ohms\": 330.0", "\"ohms\": 1", 20.0);
        let typed = draft.text.clone();
        bench = before;
        assert!(draft.is_split(&bench));
        assert_eq!(draft.take_bench(&bench), typed);
        assert_eq!(draft.text, bench.write().unwrap());
        assert!(!draft.is_split(&bench) && !draft.is_typed());
        assert_eq!(draft.due(99.0, &bench), None);

        // A bench that comes back to what the text was typed over is not
        // another any more.
        retype(&mut draft, "\"ohms\": 220.0", "\"ohms\": 2", 30.0);
        let mut other = bench.clone();
        other.remove_part(1);
        assert!(draft.is_split(&other));
        assert!(!draft.is_split(&bench));
        assert!(draft.due(31.0, &bench).is_some());
    }

    #[test]
    fn where_a_project_is_kept_is_not_changed_by_typing() {
        let mut bench = blink();
        bench.repository = Some("ada/blink".to_owned());
        bench.source = Some("blink.c".to_owned());
        let mut draft = Draft::default();
        draft.follow(&bench);
        retype(&mut draft, "ada/blink", "grace/other", 1.0);
        retype(&mut draft, "\"ohms\": 220.0", "\"ohms\": 330.0", 1.0);
        let wanted = draft.due(2.0, &bench).unwrap();
        assert_eq!(wanted.repository.as_deref(), Some("ada/blink"));
        assert_eq!(wanted.source.as_deref(), Some("blink.c"));
        // The text says again where it is, and keeps what else was typed.
        bench = wanted.clone();
        assert!(draft.applied(&wanted, &bench, None).is_some());
        assert_eq!(draft.text, bench.write().unwrap());
        assert!(draft.text.contains("ada/blink") && draft.text.contains("330.0"));
    }

    #[test]
    fn a_place_in_the_text_stays_by_what_it_was_beside() {
        let old = "{\n  \"ohms\": 220.0,\n  \"legs\": []\n}";
        let new = "{\n  \"ohms\": 4700.0,\n  \"legs\": []\n}";
        let place = |text: &str, what: &str| text.find(what).unwrap();
        // Before what changed, it does not move.
        assert_eq!(moved(old, new, 3), 3);
        assert_eq!(moved(old, new, place(old, "220")), place(new, "4700"));
        // After it, it goes along with what follows.
        assert_eq!(
            moved(old, new, place(old, "\"legs\"")),
            place(new, "\"legs\"")
        );
        assert_eq!(moved(old, new, old.len()), new.len());
        // In it, it stays in it.
        let inside = moved(old, new, place(old, "220") + 2);
        assert!((place(new, "4700")..=place(new, ".0,")).contains(&inside));
        // Characters are counted, not bytes, and a text that shrinks holds it.
        assert_eq!(moved("ção: 1", "ção: 22", 6), 7);
        assert_eq!(moved("abcdef", "ab", 5), 2);
        assert_eq!(moved("abc", "abc", 2), 2);
        assert_eq!(moved("", "abc", 0), 0);
        assert_eq!(moved("abc", "", 3), 0);
        assert_eq!(moved("aaa", "aaaa", 9), 3);
    }
}
