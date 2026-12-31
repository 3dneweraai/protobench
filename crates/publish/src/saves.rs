//! The versions of a project that is only on this computer, in the browser or
//! in a file: with nothing on GitHub to remember them, some are kept here.
//! They are listed, opened and gone back to as those on GitHub are.
//!
//! There is not room for all of them for ever. The newest are close together
//! and the old ones far apart: see [`Limits`].

use std::{collections::BTreeMap, fmt::Debug, fs::File};

use protobench_engine_avr::parse_hex;
use protobench_project::Project;
use serde::{Deserialize, Serialize};

use crate::{Fetched, History, Problem, Version, slug, tidy, write_hex};

/// The version of what is written in a drawer.
const BOOK: u32 = 1;

/// What became of a text that was to go in a drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    /// It is there now, whole.
    There,
    /// There is no room for it, and less in the drawer would help.
    NoRoom,
    /// It does not go in, whatever is taken out.
    Refused,
}

/// Where the versions are put: a folder on a desktop, the storage of a page
/// in a browser. Each project has one text in it, under a name of letters,
/// digits and hyphens.
pub trait Drawer: Debug {
    /// The names of all there is in it.
    fn names(&self) -> Vec<String>;
    /// What is under a name.
    fn read(&self, name: &str) -> Option<String>;
    /// Puts a text under a name, whole or not at all.
    fn write(&mut self, name: &str, text: &str) -> Put;
    /// Takes away what is under a name.
    fn remove(&mut self, name: &str);
    /// Keeps the drawer for this window alone until what comes back is
    /// dropped, where another could write between a reading and a writing.
    fn hold(&self) -> Option<File> {
        None
    }
}

/// A drawer that is gone when it is dropped: for a test, and for whoever has
/// nowhere to keep one.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    texts: BTreeMap<String, String>,
    /// How many bytes it takes in all, when there is an end to it.
    pub room: Option<usize>,
}

impl Drawer for Memory {
    fn names(&self) -> Vec<String> {
        self.texts.keys().cloned().collect()
    }

    fn read(&self, name: &str) -> Option<String> {
        self.texts.get(name).cloned()
    }

    fn write(&mut self, name: &str, text: &str) -> Put {
        let others = self.texts.iter().filter(|(other, _)| *other != name);
        let taken: usize = others.map(|(_, text)| text.len()).sum();
        let fits = self.room.is_none_or(|room| taken + text.len() <= room);
        if !fits {
            return Put::NoRoom;
        }
        self.texts.insert(name.to_owned(), text.to_owned());
        Put::There
    }

    fn remove(&mut self, name: &str) {
        self.texts.remove(name);
    }
}

/// How much is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// How many versions of a project. The first and the last always are
    /// among them, and of the others those go first that have others close
    /// by, for how long ago they are.
    pub versions: usize,
    /// How many bytes the versions of a project take.
    pub project: usize,
    /// How many those of all projects take. The project that was saved
    /// longest ago goes first, whole.
    pub all: usize,
}

/// What became of a version that was to be kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// It is there, as this one.
    New(Version),
    /// The last one is the same already.
    AsItWas,
    /// It could not be written.
    NotKept,
}

/// The versions of the projects of this computer. Each project goes by a
/// name of its own, whatever whoever holds this makes of it.
#[derive(Debug)]
pub struct Saves {
    drawer: Box<dyn Drawer>,
    limits: Limits,
}

/// One version, whole.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    id: u64,
    when: u64,
    said: String,
    name: Option<String>,
    project: String,
    program: String,
    source: Option<String>,
}

/// The versions of one project, the oldest first.
#[derive(Debug, Clone, Default)]
struct Trail {
    next: u64,
    entries: Vec<Entry>,
}

/// A trail as it is written: a text that several versions have is there once.
#[derive(Serialize, Deserialize)]
struct Book {
    format: u32,
    of: String,
    next: u64,
    versions: Vec<Line>,
    texts: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Line {
    id: u64,
    when: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    said: String,
    /// What a person called it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// Which of the texts is the project, and so on.
    project: usize,
    program: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<usize>,
}

/// What is under a name in the drawer.
enum Found {
    Nothing,
    Trail(Trail),
    /// A newer Protobench wrote it: it is not to be written over.
    Newer,
}

impl Trail {
    fn read(text: &str, of: &str) -> Found {
        #[derive(Deserialize)]
        struct Mark {
            format: u32,
        }
        let mark: Option<Mark> = serde_json::from_str(text).ok();
        if mark.is_some_and(|mark| mark.format > BOOK) {
            return Found::Newer;
        }
        let book: Option<Book> = serde_json::from_str(text).ok();
        let Some(book) = book.filter(|book| book.of == of) else {
            return Found::Nothing;
        };
        let text = |n: usize| book.texts.get(n).cloned();
        let entry = |line: &Line| {
            Some(Entry {
                id: line.id,
                when: line.when,
                said: line.said.clone(),
                name: line.name.clone(),
                project: text(line.project)?,
                program: text(line.program)?,
                source: line.source.and_then(text),
            })
        };
        Found::Trail(Self {
            next: book.next,
            entries: book.versions.iter().filter_map(entry).collect(),
        })
    }

    fn write(&self, of: &str) -> String {
        let mut texts: Vec<String> = Vec::new();
        let mut place = |text: &String| {
            let there = texts.iter().rposition(|there| there == text);
            there.unwrap_or_else(|| {
                texts.push(text.clone());
                texts.len() - 1
            })
        };
        let lines = self.entries.iter().map(|entry| Line {
            id: entry.id,
            when: entry.when,
            said: entry.said.clone(),
            name: entry.name.clone(),
            project: place(&entry.project),
            program: place(&entry.program),
            source: entry.source.as_ref().map(&mut place),
        });
        let versions = lines.collect();
        let book = Book {
            format: BOOK,
            of: of.to_owned(),
            next: self.next,
            versions,
            texts,
        };
        serde_json::to_string(&book).unwrap_or_default()
    }

    /// Takes one version away, the one that is missed least: with others
    /// close to it, for how long ago it is. So the last minutes are there
    /// step by step, and of last month a few days. One that has a name goes
    /// only when all of them have. Whether there was one to take.
    fn thin(&mut self, now: u64) -> bool {
        let count = self.entries.len();
        if count < 3 {
            // The last one stays.
            if count == 2 {
                self.entries.remove(0);
            }
            return count == 2;
        }
        let missed = |n: &usize| {
            let when = |n: usize| self.entries.get(n).map_or(0, |entry| entry.when);
            let gap = when(n + 1).saturating_sub(when(n - 1));
            let ago = now.saturating_sub(when(*n)).max(1);
            gap.saturating_mul(1_000_000) / ago
        };
        let is_named = |n: &usize| self.entries.get(*n).is_some_and(|e| e.name.is_some());
        let least = (1..count - 1).min_by_key(|n| (is_named(n), missed(n)));
        let least = least.unwrap_or(0);
        self.entries.remove(least);
        true
    }

    fn version(&self, n: usize) -> Option<Version> {
        let entry = self.entries.get(n)?;
        let before = n.checked_sub(1).and_then(|n| self.entries.get(n));
        Some(Version {
            id: entry.id.to_string(),
            when: Some(entry.when),
            by: None,
            said: entry.said.clone(),
            before: before.map(|entry| entry.id.to_string()),
            name: entry.name.clone(),
        })
    }
}

/// What is said of a version that is an older one again.
fn back(version: &str) -> String {
    format!("back to {version}")
}

/// Where the versions of a project are in the drawer. Its own name may have
/// anything in it, and two that differ only in that are two.
fn place(of: &str) -> String {
    let hash = of.bytes().fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    let start: String = slug(of).chars().take(40).collect();
    format!("{}-{hash:016x}", start.trim_end_matches('-'))
}

impl Saves {
    /// The versions that are in that drawer.
    pub fn new(drawer: Box<dyn Drawer>, limits: Limits) -> Self {
        Self { drawer, limits }
    }

    fn found(&self, of: &str) -> Found {
        let text = self.drawer.read(&place(of));
        text.map_or(Found::Nothing, |text| Trail::read(&text, of))
    }

    fn trail(&self, of: &str) -> Trail {
        match self.found(of) {
            Found::Trail(trail) => trail,
            Found::Nothing | Found::Newer => Trail::default(),
        }
    }

    /// The versions of a project, the newest first, all on one page.
    pub fn versions(&self, of: &str) -> History {
        let trail = self.trail(of);
        let newest_first = (0..trail.entries.len()).rev();
        History {
            versions: newest_first.filter_map(|n| trail.version(n)).collect(),
            next: None,
        }
    }

    /// A project as it was at one version.
    pub fn open(&self, of: &str, version: &str) -> Result<Fetched, Problem> {
        let trail = self.trail(of);
        let is_it = |entry: &&Entry| entry.id.to_string() == version;
        let entry = trail.entries.iter().find(is_it).ok_or_else(|| {
            let asked: String = version.chars().take(20).collect();
            Problem::NotFound(format!("version {asked}"))
        })?;
        let wrong = |why: String| Problem::NotAProject(why);
        let project = Project::read(&entry.project).map_err(|e| wrong(e.to_string()))?;
        let program = parse_hex(&entry.program);
        let program = program.map_err(|e| wrong(format!("{}: {e}", project.firmware)))?;
        Ok(Fetched {
            project,
            program,
            source: entry.source.clone(),
        })
    }

    /// Keeps a project as it is now, `when` being that moment in seconds
    /// since 1970, unless the last version is the same.
    pub fn save(&mut self, of: &str, work: &Fetched, when: u64) -> Saved {
        let _held = self.drawer.hold();
        self.add(of, work, when, String::new())
    }

    /// The same, for a project that just went back to one of its versions.
    pub fn save_back(&mut self, of: &str, work: &Fetched, when: u64, version: &str) -> Saved {
        self.add(of, work, when, back(version))
    }

    /// Gives a version a name, in place of the one it has. An empty one takes
    /// the name away.
    pub fn name(&mut self, of: &str, version: &str, name: &str) -> Result<(), Problem> {
        let name = tidy(name);
        let _held = self.drawer.hold();
        let Found::Trail(mut trail) = self.found(of) else {
            return Err(Problem::NotFound(of.to_owned()));
        };
        let is_it = |entry: &Entry| entry.id.to_string() == version;
        let has_it = |entry: &Entry| entry.name.as_ref() == Some(&name) && !is_it(entry);
        if trail.entries.iter().any(has_it) {
            return Err(Problem::Taken(name));
        }
        let Some(entry) = trail.entries.iter_mut().find(|entry| is_it(entry)) else {
            return Err(Problem::NotFound(of.to_owned()));
        };
        entry.name = Some(name).filter(|name| !name.is_empty());
        match self.drawer.write(&place(of), &trail.write(of)) {
            Put::There => Ok(()),
            Put::NoRoom | Put::Refused => Err(Problem::NoRoom),
        }
    }

    /// Goes back to a version: it is kept again, a new one after the last.
    /// What the project is called, its license and its author stay as they
    /// are in the last one.
    pub fn restore(
        &mut self,
        of: &str,
        version: &str,
        when: u64,
    ) -> Result<(Fetched, Saved), Problem> {
        let _held = self.drawer.hold();
        let mut work = self.open(of, version)?;
        let last = self.trail(of).entries.pop();
        // The last one may be the broken one, and the reason to go back.
        if let Some(last) = last.and_then(|last| Project::read(&last.project).ok()) {
            work.project.name = last.name;
            work.project.license = last.license;
            work.project.author = last.author;
        }
        work.project.format = work.project.format_now();
        let saved = self.add(of, &work, when, back(version));
        Ok((work, saved))
    }

    fn add(&mut self, of: &str, work: &Fetched, when: u64, said: String) -> Saved {
        let mut trail = match self.found(of) {
            Found::Trail(trail) => trail,
            Found::Nothing => Trail::default(),
            Found::Newer => return Saved::NotKept,
        };
        let Ok(project) = work.project.write() else {
            return Saved::NotKept;
        };
        let entry = Entry {
            id: trail.next,
            when,
            said,
            name: None,
            project,
            program: write_hex(&work.program),
            source: work.source.clone(),
        };
        let is_same = |last: &Entry| {
            last.project == entry.project
                && last.program == entry.program
                && last.source == entry.source
        };
        if trail.entries.last().is_some_and(is_same) {
            return Saved::AsItWas;
        }
        trail.next = trail.next.saturating_add(1);
        trail.entries.push(entry);
        while trail.entries.len() > self.limits.versions && trail.thin(when) {}
        if !self.put(of, &mut trail, when) {
            return Saved::NotKept;
        }
        let last = trail.entries.len().checked_sub(1);
        last.and_then(|last| trail.version(last))
            .map_or(Saved::NotKept, Saved::New)
    }

    /// Writes the versions of a project, with fewer of them, and of other
    /// projects, when there is not the room.
    fn put(&mut self, of: &str, trail: &mut Trail, now: u64) -> bool {
        let mut text = trail.write(of);
        while text.len() > self.limits.project && trail.thin(now) {
            text = trail.write(of);
        }
        if text.len() > self.limits.project {
            return false;
        }
        let own = place(of);
        self.make_room(&own, text.len());
        loop {
            match self.drawer.write(&own, &text) {
                Put::There => return true,
                Put::Refused => return false,
                Put::NoRoom => {}
            }
            // Whoever keeps the drawer has less room than it was thought:
            // another project gives way, and then the old versions of this.
            if !self.drop_oldest(&own) {
                if !trail.thin(now) {
                    return false;
                }
                text = trail.write(of);
            }
        }
    }

    /// Takes away the projects saved longest ago, until this many bytes more
    /// are within the limit.
    fn make_room(&mut self, own: &str, more: usize) {
        loop {
            let names = self.drawer.names();
            let others = names.iter().filter(|name| *name != own);
            let sizes = others.filter_map(|name| Some(self.drawer.read(name)?.len()));
            let taken: usize = sizes.sum();
            if taken + more <= self.limits.all || !self.drop_oldest(own) {
                return;
            }
        }
    }

    /// Takes away the project, other than this one, that was saved longest
    /// ago. Whether there was one.
    fn drop_oldest(&mut self, own: &str) -> bool {
        #[derive(Deserialize)]
        struct Glance {
            #[serde(default)]
            versions: Vec<Saw>,
        }
        #[derive(Deserialize)]
        struct Saw {
            when: u64,
        }
        let last = |text: &str| {
            let glance: Glance = serde_json::from_str(text).ok()?;
            glance.versions.last().map(|saw| saw.when)
        };
        let names = self.drawer.names();
        // What cannot be read is nothing of Protobench's.
        let others = names.into_iter().filter(|name| name != own);
        let others = others.filter_map(|name| Some((last(&self.drawer.read(&name)?), name)));
        let Some((_, oldest)) = others.min() else {
            return false;
        };
        self.drawer.remove(&oldest);
        // One that does not go would be found again for ever.
        self.drawer.read(&oldest).is_none()
    }

    /// The project goes by another name from now on, and its versions with
    /// it. The ones of whatever had that name are put aside. When it cannot
    /// be done all stays as it was, and this answers so.
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        let _held = self.drawer.hold();
        self.carry(from, to)
    }

    fn carry(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return true;
        }
        let mut trail = match self.found(from) {
            Found::Nothing => return true,
            Found::Newer => return false,
            Found::Trail(trail) => trail,
        };
        if !self.put_aside(to) {
            return false;
        }
        let (old, new) = (place(from), place(to));
        match self.drawer.write(&new, &trail.write(to)) {
            Put::There => {
                self.drawer.remove(&old);
                true
            }
            Put::Refused => false,
            // There is none for both: it takes the place of itself.
            Put::NoRoom => {
                let was = self.drawer.read(&old).unwrap_or_default();
                self.drawer.remove(&old);
                let now = trail.entries.last().map_or(0, |entry| entry.when);
                let is_there = self.put(to, &mut trail, now);
                if !is_there {
                    self.drawer.write(&old, &was);
                }
                is_there
            }
        }
    }

    /// Another project begins under the name of one that was here. The
    /// versions of that one are not its own: they stay, under a name with
    /// the moment of the last of them, until the room is needed. Whether
    /// the name is free.
    pub fn aside(&mut self, of: &str) -> bool {
        let _held = self.drawer.hold();
        self.put_aside(of)
    }

    fn put_aside(&mut self, of: &str) -> bool {
        let trail = match self.found(of) {
            Found::Nothing => return true,
            Found::Newer => return false,
            Found::Trail(trail) => trail,
        };
        trail.entries.last().is_none_or(|last| {
            let to = format!("{of} ({}, {})", last.when, last.id);
            self.carry(of, &to)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use super::*;

    const WIDE: Limits = Limits {
        versions: 50,
        project: 8 * 1024 * 1024,
        all: 64 * 1024 * 1024,
    };

    fn blink() -> Fetched {
        let project = include_str!("../../../examples/blink/blink.json");
        let hex = include_str!("../../../examples/blink/blink.hex");
        Fetched {
            project: Project::read(project).unwrap(),
            program: parse_hex(hex).unwrap(),
            source: Some(include_str!("../../../examples/blink/blink.c").to_owned()),
        }
    }

    /// The blink with a resistor of that many ohms.
    fn with(ohms: u32) -> Fetched {
        let mut work = blink();
        work.project.parts[0].kind =
            protobench_project::Kind::ours("resistor").with("ohms", ohms.into());
        work
    }

    /// A drawer that can be shut, with something in it that is no text.
    #[derive(Debug, Default)]
    struct Shut {
        inside: Memory,
        refuses: Rc<Cell<bool>>,
        odd: Option<&'static str>,
    }

    impl Drawer for Shut {
        fn names(&self) -> Vec<String> {
            let odd = self.odd.map(str::to_owned);
            odd.into_iter().chain(self.inside.names()).collect()
        }

        fn read(&self, name: &str) -> Option<String> {
            self.inside.read(name)
        }

        fn write(&mut self, name: &str, text: &str) -> Put {
            if self.refuses.get() {
                return Put::Refused;
            }
            self.inside.write(name, text)
        }

        fn remove(&mut self, name: &str) {
            self.inside.remove(name);
        }
    }

    fn saves(limits: Limits) -> Saves {
        Saves::new(Box::new(Memory::default()), limits)
    }

    fn ids(saves: &Saves, of: &str) -> Vec<String> {
        let versions = saves.versions(of).versions;
        versions.into_iter().map(|version| version.id).collect()
    }

    #[test]
    fn what_is_saved_is_listed_newest_first_and_opens_as_it_was() {
        let mut saves = saves(WIDE);
        assert_eq!(saves.versions("lamp"), History::default());
        for (n, ohms) in [220, 330, 470].into_iter().enumerate() {
            let when = 1_000 + n as u64;
            let Saved::New(version) = saves.save("lamp", &with(ohms), when) else {
                panic!("{ohms} was not kept");
            };
            assert_eq!((version.id, version.when), (n.to_string(), Some(when)));
        }
        // The same again is no version.
        assert_eq!(saves.save("lamp", &with(470), 2_000), Saved::AsItWas);
        let history = saves.versions("lamp");
        assert_eq!(history.next, None);
        assert_eq!(ids(&saves, "lamp"), ["2", "1", "0"]);
        assert_eq!(history.versions[0].before.as_deref(), Some("1"));
        assert_eq!(history.versions[2].before, None);
        assert_eq!(saves.open("lamp", "1"), Ok(with(330)));
        // Another project has versions of its own.
        assert_eq!(ids(&saves, "Lamp"), [""; 0]);
        for wrong in ["3", "", "-1", "01", "one"] {
            let missing = saves.open("lamp", wrong);
            assert!(matches!(missing, Err(Problem::NotFound(_))), "{wrong}");
        }
    }

    #[test]
    fn a_program_alone_is_a_version_and_is_written_once_for_many() {
        let mut saves = saves(WIDE);
        let mut work = with(220);
        saves.save("lamp", &work, 1);
        work.source = Some("// Faster\n".to_owned());
        assert!(matches!(saves.save("lamp", &work, 2), Saved::New(_)));
        work.program[0] ^= 1;
        assert!(matches!(saves.save("lamp", &work, 3), Saved::New(_)));
        for ohms in 1..30 {
            work.project.parts[0].kind = with(ohms).project.parts[0].kind;
            saves.save("lamp", &work, 3 + u64::from(ohms));
        }
        assert_eq!(ids(&saves, "lamp").len(), 32);
        let text = saves.drawer.read(&place("lamp")).unwrap();
        assert_eq!(text.matches("// Faster").count(), 1);
        assert_eq!(saves.open("lamp", "0").unwrap().source, blink().source);
        assert_eq!(saves.open("lamp", "31").unwrap(), work);
    }

    #[test]
    fn going_back_saves_again_on_top_and_takes_nothing_away() {
        let mut saves = saves(WIDE);
        saves.save("lamp", &with(220), 1);
        let mut now = with(330);
        now.project.name = "Night light".to_owned();
        saves.save("lamp", &now, 2);
        let (work, saved) = saves.restore("lamp", "0", 3).unwrap();
        // It is as it was, and is still called what it is called now.
        assert_eq!(work.project.parts, with(220).project.parts);
        assert_eq!(work.project.name, "Night light");
        let Saved::New(version) = saved else {
            panic!("{saved:?}");
        };
        assert_eq!(version.said, "back to 0");
        assert_eq!(ids(&saves, "lamp"), ["2", "1", "0"]);
        assert_eq!(saves.open("lamp", "1"), Ok(now));
        assert_eq!(saves.open("lamp", "2"), Ok(work));
        // To where it is already, there is nothing to do.
        assert_eq!(saves.restore("lamp", "2", 4).unwrap().1, Saved::AsItWas);
        assert!(saves.restore("lamp", "9", 4).is_err());
        assert_eq!(ids(&saves, "lamp").len(), 3);
    }

    #[test]
    fn a_version_keeps_the_name_it_was_given_and_is_not_thinned() {
        let limits = Limits {
            versions: 5,
            ..WIDE
        };
        let mut saves = saves(limits);
        for n in 1..=3 {
            saves.save("lamp", &with(n), u64::from(n));
        }
        assert_eq!(saves.name("lamp", "1", " works with\nthe sensor "), Ok(()));
        // A name is of one version, and only of one there is.
        let again = saves.name("lamp", "2", "works with the sensor");
        assert_eq!(
            again,
            Err(Problem::Taken("works with the sensor".to_owned()))
        );
        assert!(saves.name("lamp", "9", "ghost").is_err());
        assert!(saves.name("other", "1", "ghost").is_err());
        for n in 4..=60 {
            saves.save_back("lamp", &with(n), u64::from(n), "0");
        }
        let versions = saves.versions("lamp").versions;
        assert_eq!(versions.len(), 5);
        assert_eq!(versions[0].said, "back to 0");
        let names: Vec<(&str, &str)> = versions
            .iter()
            .filter_map(|version| Some((version.id.as_str(), version.name.as_deref()?)))
            .collect();
        assert_eq!(names, [("1", "works with the sensor")]);
        // It follows the project, and is taken away by an empty one.
        saves.moved("lamp", "night");
        assert_eq!(saves.name("night", "1", ""), Ok(()));
        let versions = saves.versions("night").versions;
        assert!(
            versions.iter().all(|version| version.name.is_none()),
            "{versions:?}"
        );
        // With no room to write it, the version is called what it was.
        let mut full = Saves::new(Box::new(Memory::default()), WIDE);
        full.save("lamp", &with(1), 1);
        let taken = full.drawer.read(&place("lamp")).unwrap();
        let mut small = Memory {
            room: Some(taken.len()),
            ..Memory::default()
        };
        assert_eq!(small.write(&place("lamp"), &taken), Put::There);
        let mut full = Saves::new(Box::new(small), WIDE);
        assert_eq!(full.name("lamp", "0", "a name"), Err(Problem::NoRoom));
        assert_eq!(full.versions("lamp").versions[0].name, None);
    }

    #[test]
    fn of_long_ago_a_few_are_left_and_of_just_now_almost_all() {
        let mut saves = saves(WIDE);
        // A save every two minutes, for a whole day.
        for n in 0..720 {
            saves.save("lamp", &with(n + 1), u64::from(n) * 120);
        }
        let last = 719 * 120;
        let versions = saves.versions("lamp").versions;
        assert_eq!(versions.len(), 50);
        let whens: Vec<u64> = versions.iter().filter_map(|version| version.when).collect();
        assert!(whens.is_sorted_by(|newer, older| newer > older));
        assert_eq!((whens[0], whens[49]), (last, 0));
        let within = |minutes: u64| whens.iter().filter(|w| last - **w <= minutes * 60).count();
        assert!(within(20) >= 8, "{whens:?}");
        assert!(within(120) >= 20, "{whens:?}");
        // And no hole of more than a third of how long ago it is.
        for pair in whens.windows(2) {
            let (gap, ago) = (pair[0] - pair[1], last - pair[1]);
            assert!(gap <= 240 || gap * 3 <= ago, "{gap} of {ago}: {whens:?}");
        }
        // Each still opens as the one it is.
        for version in &versions {
            let ohms = u32::try_from(version.when.unwrap() / 120 + 1).unwrap();
            assert_eq!(saves.open("lamp", &version.id), Ok(with(ohms)));
        }
    }

    #[test]
    fn what_takes_too_much_room_gives_way_the_oldest_first() {
        let one = {
            let mut saves = saves(WIDE);
            saves.save("lamp", &with(1), 1);
            saves.drawer.read(&place("lamp")).unwrap().len()
        };
        // Room for about two and a half projects, in all.
        let mut saves = saves(Limits {
            versions: 50,
            project: one * 5 / 4,
            all: one * 5 / 2,
        });
        for (n, of) in ["first", "second", "third"].into_iter().enumerate() {
            saves.save(of, &with(1), n as u64);
        }
        assert_eq!(ids(&saves, "first"), [""; 0]);
        assert_eq!(ids(&saves, "second").len(), 1);
        // One project with many versions keeps to its own room.
        for n in 2..40 {
            let saved = saves.save("third", &with(n), 100 + u64::from(n));
            assert!(matches!(saved, Saved::New(_)), "{n}");
        }
        assert!(saves.drawer.read(&place("third")).unwrap().len() <= one * 5 / 4);
        assert_eq!(saves.open("third", "38"), Ok(with(39)));
        assert_eq!(ids(&saves, "second").len(), 1);
    }

    #[test]
    fn a_drawer_with_less_room_than_was_thought_keeps_the_newest() {
        let mut work = with(1);
        // Each version with a program of its own, so that none is small.
        let mut different = |n: u16| {
            work.program = vec![n; 2_000];
            work.clone()
        };
        let drawer = Memory {
            room: Some(60_000),
            ..Memory::default()
        };
        let mut saves = Saves::new(Box::new(drawer), WIDE);
        saves.save("other", &different(1), 1);
        for n in 2..20 {
            let saved = saves.save("lamp", &different(n), u64::from(n));
            assert!(matches!(saved, Saved::New(_)), "{n}: {saved:?}");
        }
        assert_eq!(ids(&saves, "other"), [""; 0]);
        let versions = saves.versions("lamp").versions;
        assert!((2..18).contains(&versions.len()), "{}", versions.len());
        assert_eq!(saves.open("lamp", &versions[0].id), Ok(different(19)));
        // And one with none at all says so, and breaks nothing.
        let full = Memory {
            room: Some(10),
            ..Memory::default()
        };
        let mut saves = Saves::new(Box::new(full), WIDE);
        assert_eq!(saves.save("lamp", &different(1), 1), Saved::NotKept);
        assert_eq!(saves.versions("lamp"), History::default());
    }

    #[test]
    fn a_drawer_that_refuses_costs_no_versions() {
        let is_shut = Rc::new(Cell::new(false));
        let drawer = Shut {
            refuses: is_shut.clone(),
            ..Shut::default()
        };
        let mut saves = Saves::new(Box::new(drawer), WIDE);
        saves.save("other", &with(1), 1);
        saves.save("lamp", &with(2), 2);
        is_shut.set(true);
        assert_eq!(saves.save("lamp", &with(3), 3), Saved::NotKept);
        assert!(!saves.moved("lamp", "night light"));
        assert!(!saves.moved("lamp", "other"));
        assert!(!saves.aside("lamp"));
        is_shut.set(false);
        assert_eq!(saves.open("other", "0"), Ok(with(1)));
        assert_eq!(saves.open("lamp", "0"), Ok(with(2)));
        assert_eq!(ids(&saves, "night light"), [""; 0]);
        assert!(saves.moved("lamp", "night light"));
        assert_eq!(saves.open("night light", "0"), Ok(with(2)));
    }

    #[test]
    fn what_cannot_be_read_does_not_stand_in_the_way_of_the_oldest() {
        let drawer = Shut {
            odd: Some("folder"),
            ..Shut::default()
        };
        let one = {
            let mut saves = saves(WIDE);
            saves.save("lamp", &with(1), 1);
            saves.drawer.read(&place("lamp")).unwrap().len()
        };
        let limits = Limits {
            all: one + one / 2,
            ..WIDE
        };
        let mut saves = Saves::new(Box::new(drawer), limits);
        saves.save("lamp", &with(1), 1);
        assert!(matches!(saves.save("fan", &with(2), 2), Saved::New(_)));
        assert_eq!(ids(&saves, "lamp"), [""; 0]);
        assert_eq!(ids(&saves, "fan"), ["0"]);
    }

    #[test]
    fn versions_with_no_room_for_two_of_them_still_follow_a_new_name() {
        let work = with(1);
        let mut wide = saves(WIDE);
        wide.save("lamp", &work, 1);
        let size = wide.drawer.read(&place("lamp")).unwrap().len();
        let drawer = Memory {
            room: Some(size + size / 2),
            ..Memory::default()
        };
        let mut saves = Saves::new(Box::new(drawer), WIDE);
        assert!(matches!(saves.save("lamp", &work, 1), Saved::New(_)));
        assert!(saves.moved("lamp", "fan"));
        assert_eq!(ids(&saves, "lamp"), [""; 0]);
        assert_eq!(saves.open("fan", "0"), Ok(work));
    }

    #[test]
    fn versions_follow_a_new_name_and_do_not_mix_with_those_of_another() {
        let mut saves = saves(WIDE);
        saves.save("lamp", &with(1), 1);
        saves.save("night light", &with(2), 2);
        saves.moved("lamp", "night light");
        assert_eq!(ids(&saves, "lamp"), [""; 0]);
        assert_eq!(ids(&saves, "night light"), ["0"]);
        assert_eq!(saves.open("night light", "0"), Ok(with(1)));
        // The ones that had that name are put aside, not lost.
        assert_eq!(saves.open("night light (2, 0)", "0"), Ok(with(2)));
        saves.moved("nothing", "night light");
        assert_eq!(ids(&saves, "night light"), ["0"]);
        saves.aside("night light");
        assert_eq!(ids(&saves, "night light"), [""; 0]);
        assert_eq!(saves.open("night light (1, 0)", "0"), Ok(with(1)));
    }

    #[test]
    fn what_was_written_otherwise_is_not_a_reason_to_stop() {
        let old = |format: u32, texts: &str, line: &str| {
            format!(
                r#"{{"format":{format},"of":"lamp","next":7,"versions":[{line}],"texts":{texts}}}"#
            )
        };
        let line = r#"{"id":6,"when":5,"project":0,"program":1}"#;
        let first = include_str!("../../../examples/blink/blink.json");
        assert!(first.contains("\"format\": 1,"));
        let texts = |project: &str| {
            let hex = include_str!("../../../examples/blink/blink.hex");
            serde_json::to_string(&[project, hex]).unwrap()
        };
        let mut saves = saves(WIDE);
        let place = place("lamp");
        // A project of an older format opens, and goes back as one of now.
        saves.drawer.write(&place, &old(1, &texts(first), line));
        assert_eq!(saves.open("lamp", "6").unwrap().program, blink().program);
        assert!(matches!(saves.save("lamp", &with(1), 8), Saved::New(_)));
        let (work, _) = saves.restore("lamp", "6", 9).unwrap();
        assert_eq!((work.project.format, protobench_project::FORMAT), (2, 2));
        // One that is broken is listed and says why it does not open.
        saves.drawer.write(&place, &old(1, &texts("{"), line));
        assert_eq!(ids(&saves, "lamp"), ["6"]);
        assert!(matches!(
            saves.open("lamp", "6"),
            Err(Problem::NotAProject(_))
        ));
        // One that points at nothing is passed over.
        saves.drawer.write(&place, &old(1, "[]", line));
        assert_eq!(ids(&saves, "lamp"), [""; 0]);
        assert!(matches!(saves.save("lamp", &with(1), 9), Saved::New(_)));
        // What is not a history begins again.
        saves.drawer.write(&place, "not json");
        assert!(matches!(saves.save("lamp", &with(1), 9), Saved::New(_)));
        // What a newer Protobench wrote is left for it.
        let newer = old(2, "[]", "");
        saves.drawer.write(&place, &newer);
        assert_eq!(saves.save("lamp", &with(1), 9), Saved::NotKept);
        assert_eq!(saves.drawer.read(&place), Some(newer.clone()));
        saves.save("fan", &with(1), 9);
        assert!(!saves.moved("fan", "lamp"));
        assert!(!saves.moved("lamp", "fan"));
        assert_eq!(saves.drawer.read(&place), Some(newer));
        assert_eq!(ids(&saves, "fan"), ["0"]);
    }
}
