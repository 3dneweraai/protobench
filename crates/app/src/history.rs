//! The versions of the project on the bench, read from where they are kept:
//! the ones on GitHub, and the ones on this computer from before it was there.
//! They are one list, with what changed from each to the next.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use protobench_project::{Project, Side, Story};
use protobench_publish::{
    Account, Fetch, Fetched, History, Leaf, Named, Naming, Problem, Repository, Response, Saves,
    Step, Version, names, read_names, read_versions, versions,
};

use crate::net::Net;

/// Of how many versions it is remembered how they were. One takes some tens
/// of kilobytes.
const KEPT: usize = 240;
/// How many versions of this computer are read in one frame: they are all in
/// one text, which is read for each.
const AT_ONCE: usize = 2;
/// How many pages of names are asked for, a hundred on each.
const PAGES: usize = 10;

/// Where a version is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Place {
    GitHub,
    Computer,
}

/// One version of the project, by its name where it is kept.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Which {
    pub(crate) place: Place,
    pub(crate) id: String,
}

/// The project the versions are of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Of {
    /// Its repository, when it has one.
    pub(crate) at: Option<Repository>,
    /// What those on this computer go by, when there may be any.
    pub(crate) key: Option<String>,
}

/// A line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) which: Which,
    pub(crate) when: Option<u64>,
    pub(crate) by: Option<String>,
    pub(crate) said: String,
    pub(crate) name: Option<String>,
    before: Option<Which>,
}

/// What is known of what changed in a version.
#[derive(Debug, PartialEq)]
pub(crate) enum About<'a> {
    /// It is being read.
    Coming,
    /// It could not be read this time.
    Failed,
    /// It is there, and is not a project this can open.
    Broken,
    /// There is none before it.
    First,
    /// The one before it cannot be opened, and nothing can be told.
    Unknown,
    Changed(&'a Story),
}

/// What changed in a version, once that is known.
#[derive(Debug)]
enum Told {
    First,
    Unknown,
    Changed(Story),
}

/// What happened, for the window to act on.
#[derive(Debug, PartialEq)]
pub(crate) enum Event {
    /// A version was read, or could not be.
    Read(Which, Option<Problem>),
    /// A version was given its name, or could not be.
    Named(Option<Problem>),
}

/// How a version was, as far as that is known.
#[derive(Debug)]
enum Read {
    Work(Box<Fetched>),
    /// There was no project there yet.
    Nothing,
    /// There is one that cannot be opened.
    Broken(Problem),
    /// The answer did not come. It is not asked for again until the person
    /// does.
    Failed(Problem),
}

/// What is asked of GitHub.
enum Ask {
    List(Leaf),
    Names(usize),
    Name(Box<Naming>),
    Sheet(String, Box<Fetch>),
}

struct Line {
    net: Box<dyn Net>,
    out: Option<Ask>,
    /// Whether what is out was signed.
    is_signed: bool,
}

/// Reads the versions of a project, and knows what it read.
pub(crate) struct Reader {
    lines: Vec<Line>,
    of: Option<Of>,
    there: Vec<Version>,
    next: Option<Leaf>,
    here: Vec<Version>,
    named: Vec<Named>,
    /// The names that came so far, while more of them are on their way.
    coming: Vec<Named>,
    /// Whether the first page came.
    is_known: bool,
    problem: Option<Problem>,
    asks: VecDeque<Ask>,
    /// Whether the account is not taken, and what is public is read with none.
    unsigned: bool,
    /// The version that is being named, and what it is to be called.
    naming: Option<(Which, String)>,
    read: BTreeMap<Which, Read>,
    stories: BTreeMap<Which, Told>,
    /// Whether something came that there is a story to tell of.
    has_news: bool,
    /// The versions that are looked at, the ones wanted first at the start.
    wanted: Vec<Which>,
}

/// The parts, the program and its source of a version, to tell it from
/// another.
pub(crate) fn side(work: &Fetched) -> Side<'_> {
    Side {
        project: &work.project,
        program: &work.program,
        source: work.source.as_deref(),
    }
}

impl Reader {
    pub(crate) fn new(lines: Vec<Box<dyn Net>>) -> Self {
        let line = |net| Line {
            net,
            out: None,
            is_signed: false,
        };
        Self {
            lines: lines.into_iter().map(line).collect(),
            of: None,
            there: Vec::new(),
            next: None,
            here: Vec::new(),
            named: Vec::new(),
            coming: Vec::new(),
            is_known: false,
            problem: None,
            asks: VecDeque::new(),
            unsigned: false,
            naming: None,
            read: BTreeMap::new(),
            stories: BTreeMap::new(),
            has_news: false,
            wanted: Vec::new(),
        }
    }

    /// Reads the versions of this project from now on.
    pub(crate) fn turn(&mut self, of: Of, saves: &Saves) {
        if self.of.as_ref() == Some(&of) {
            return;
        }
        let lines = std::mem::take(&mut self.lines);
        // What is on its way is of another project: nobody waits for it.
        *self = Self::new(lines.into_iter().map(|line| line.net).collect());
        self.of = Some(of);
        self.refresh(saves);
    }

    /// Asks again for the newest versions, and for whatever did not come.
    pub(crate) fn refresh(&mut self, saves: &Saves) {
        self.reread(saves);
        self.read.retain(|_, read| !matches!(read, Read::Failed(_)));
        self.problem = None;
        self.unsigned = false;
        let is_asked = |ask: &Ask| matches!(ask, Ask::List(leaf) if *leaf == Leaf::default());
        let out = self.lines.iter().filter_map(|line| line.out.as_ref());
        if self.at().is_none() {
            self.is_known = true;
        } else if !self.asks.iter().chain(out).any(is_asked) {
            self.asks.push_back(Ask::List(Leaf::default()));
            self.asks.push_back(Ask::Names(1));
        }
    }

    /// Reads again which versions this computer has.
    pub(crate) fn reread(&mut self, saves: &Saves) {
        let key = self.of.as_ref().and_then(|of| of.key.as_deref());
        self.here = key.map_or_else(Vec::new, |key| saves.versions(key).versions);
        // The one before a version may be there no more.
        self.stories
            .retain(|which, _| which.place != Place::Computer);
        self.has_news = true;
    }

    fn at(&self) -> Option<&Repository> {
        self.of.as_ref()?.at.as_ref()
    }

    /// Whether the versions are of a project with a repository.
    pub(crate) fn is_on_github(&self) -> bool {
        self.at().is_some()
    }

    /// Asks for the versions before the ones that are here.
    pub(crate) fn more(&mut self) {
        self.problem = None;
        if let Some(leaf) = self.next.clone().filter(|_| !self.is_listing()) {
            self.asks.push_back(Ask::List(leaf));
        }
    }

    /// Whether there are more to ask for.
    pub(crate) fn goes_on(&self) -> bool {
        self.next.is_some()
    }

    /// Whether versions are being asked for.
    pub(crate) fn is_listing(&self) -> bool {
        let out = self.lines.iter().filter_map(|line| line.out.as_ref());
        let mut all = self.asks.iter().chain(out);
        all.any(|ask| matches!(ask, Ask::List(_)))
    }

    /// Whether it is known what versions there are.
    pub(crate) fn is_known(&self) -> bool {
        self.is_known
    }

    /// Why the last page did not come.
    pub(crate) fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// Whether something is on its way.
    pub(crate) fn is_waiting(&self) -> bool {
        let is_out = self.lines.iter().any(|line| line.out.is_some());
        is_out || !self.asks.is_empty() || self.wanted.iter().any(|which| self.is_unread(which))
    }

    fn is_unread(&self, which: &Which) -> bool {
        !self.read.contains_key(which)
    }

    /// From here on, what is wanted is what is asked for after this.
    pub(crate) fn want_nothing(&mut self) {
        self.wanted.clear();
    }

    /// This version is to be read, before those asked for after it.
    pub(crate) fn want(&mut self, which: &Which) {
        if !self.wanted.contains(which) {
            self.wanted.push(which.clone());
        }
    }

    /// This one and the one before it, to tell what changed.
    pub(crate) fn want_story(&mut self, row: &Row) {
        if !self.stories.contains_key(&row.which) {
            self.want(&row.which);
            if let Some(before) = &row.before {
                self.want(before);
            }
        }
    }

    /// This version is wanted now, though it did not come before.
    pub(crate) fn insist(&mut self, which: &Which) {
        if matches!(self.read.get(which), Some(Read::Failed(_))) {
            self.read.remove(which);
        }
        self.wanted.retain(|other| other != which);
        self.wanted.insert(0, which.clone());
    }

    /// How the project was at a version, once that was read.
    pub(crate) fn work(&self, which: &Which) -> Option<Result<&Fetched, &Problem>> {
        match self.read.get(which)? {
            Read::Work(work) => Some(Ok(work)),
            Read::Broken(problem) | Read::Failed(problem) => Some(Err(problem)),
            Read::Nothing => None,
        }
    }

    /// Every project that was read, as it was then.
    pub(crate) fn projects(&self) -> impl Iterator<Item = &Project> {
        self.read.values().filter_map(|read| match read {
            Read::Work(work) => Some(&work.project),
            _ => None,
        })
    }

    /// What people wrote of the versions, and who they are.
    pub(crate) fn said(&self) -> impl Iterator<Item = String> {
        let versions = self.there.iter().chain(&self.here);
        let of = |version: &Version| {
            let said = Some(version.said.clone());
            [said, version.by.clone(), version.name.clone()]
        };
        let named = self.named.iter().map(|named| named.name.clone());
        versions.flat_map(of).flatten().chain(named)
    }

    /// What it is known a version changed.
    pub(crate) fn about(&self, row: &Row) -> About<'_> {
        if let Some(story) = self.stories.get(&row.which) {
            return match story {
                Told::First => About::First,
                Told::Unknown => About::Unknown,
                Told::Changed(story) => About::Changed(story),
            };
        }
        match self.read.get(&row.which) {
            Some(Read::Broken(_)) => return About::Broken,
            Some(Read::Failed(_)) => return About::Failed,
            _ => {}
        }
        let before = row.before.as_ref().and_then(|which| self.read.get(which));
        match before {
            Some(Read::Failed(_)) => About::Failed,
            _ => About::Coming,
        }
    }

    /// The versions, the newest first. One that has no project in it is none:
    /// GitHub begins a repository with a license and nothing else.
    pub(crate) fn rows(&self) -> Vec<Row> {
        let row = |place, version: &Version| {
            let which = |id: &String| Which {
                place,
                id: id.clone(),
            };
            Row {
                which: which(&version.id),
                when: version.when,
                by: version.by.clone(),
                said: version.said.clone(),
                name: self.name_of(place, version),
                before: version.before.as_ref().map(which),
            }
        };
        let there = self.there.iter().map(|v| row(Place::GitHub, v));
        let mut rows: Vec<Row> = there
            .filter(|row| match self.read.get(&row.which) {
                Some(Read::Nothing) => false,
                // Until it is read, the first one may be nothing.
                None => row.before.is_some(),
                Some(_) => true,
            })
            .collect();
        // With more to come from GitHub, those of this computer from before
        // that wait for their turn.
        let until = self.there.last().and_then(|last| last.when);
        let until = until.filter(|_| self.next.is_some() || !self.is_known);
        let here = self.here.iter().map(|v| row(Place::Computer, v));
        let here = here.filter(|row| until.is_none_or(|until| row.when >= Some(until)));
        // And they all wait to see whether GitHub answers at all.
        let is_time = self.is_known || self.problem.is_some();
        rows.extend(here.filter(|_| is_time));
        rows.sort_by_key(|row| std::cmp::Reverse(row.when));
        // The first one on GitHub was made from the last one here.
        let older = rows.iter().skip(1).map(|row| Some(row.which.clone()));
        let older: Vec<Option<Which>> = older.chain([None]).collect();
        let is_nothing = |which: &Which| matches!(self.read.get(which), Some(Read::Nothing));
        for (row, older) in rows.iter_mut().zip(older) {
            let begins = row.before.as_ref().is_none_or(is_nothing);
            if row.which.place == Place::GitHub && begins {
                row.before = older;
            }
        }
        rows
    }

    fn name_of(&self, place: Place, version: &Version) -> Option<String> {
        if let Some((which, name)) = &self.naming
            && which.place == place
            && which.id == version.id
        {
            // It is called that already, for whoever is looking.
            return Some(name.clone()).filter(|name| !name.is_empty());
        }
        if place == Place::Computer {
            return version.name.clone();
        }
        let named = self.named.iter().find(|named| named.version == version.id);
        named.map(|named| named.name.clone())
    }

    /// The versions that have to be read for the list to be right: the first
    /// one there is, which may be nothing.
    pub(crate) fn want_the_first(&mut self) {
        let first = self.there.iter().find(|version| version.before.is_none());
        if let Some(first) = first {
            let which = Which {
                place: Place::GitHub,
                id: first.id.clone(),
            };
            self.want(&which);
        }
    }

    /// Whether another version has that name.
    pub(crate) fn is_taken(&self, name: &str, but: &Which) -> bool {
        let there = self
            .named
            .iter()
            .map(|n| (Place::GitHub, &n.version, &n.name));
        let here = self.here.iter();
        let here = here.filter_map(|v| Some((Place::Computer, &v.id, v.name.as_ref()?)));
        let mut all = there.chain(here);
        all.any(|(place, id, called)| {
            place == but.place && *id != but.id && called.eq_ignore_ascii_case(name)
        })
    }

    /// Gives a version a name, or takes it away with an empty one. One on
    /// this computer has it at once.
    pub(crate) fn name(
        &mut self,
        which: &Which,
        name: &str,
        account: Option<&Account>,
        saves: &mut Saves,
    ) -> Result<(), Problem> {
        let of = self.of.as_ref();
        if which.place == Place::Computer {
            let key = of.and_then(|of| of.key.clone()).unwrap_or_default();
            saves.name(&key, &which.id, name)?;
            self.reread(saves);
            return Ok(());
        }
        let at = of.and_then(|of| of.at.clone());
        let (Some(at), Some(account)) = (at, account) else {
            return Err(Problem::Refused);
        };
        let was = self.named.iter().find(|named| named.version == which.id);
        if let Some(naming) = Naming::new(account, at, &which.id, was, name)? {
            self.naming = Some((which.clone(), protobench_publish::tidy(name)));
            self.asks.push_front(Ask::Name(Box::new(naming)));
        }
        Ok(())
    }

    /// Whether a name is on its way: one at a time.
    pub(crate) fn is_naming(&self) -> bool {
        self.naming.is_some()
    }

    /// Takes the answers that came, and sends for more.
    pub(crate) fn gather(&mut self, account: Option<&Account>, saves: &Saves) -> Vec<Event> {
        let mut events = Vec::new();
        for n in 0..self.lines.len() {
            if let Some(answer) = self.lines[n].net.take()
                && let Some(ask) = self.lines[n].out.take()
            {
                self.answered(n, ask, answer, &mut events);
            }
        }
        self.read_here(saves, &mut events);
        for n in 0..self.lines.len() {
            if self.lines[n].out.is_none()
                && let Some(ask) = self.next_ask()
            {
                self.send(n, ask, account);
            }
        }
        self.tell();
        if self.read.len() > KEPT {
            let wanted: BTreeSet<&Which> = self.wanted.iter().collect();
            self.read.retain(|which, _| wanted.contains(which));
        }
        events
    }

    /// Reads some of the wanted versions that are on this computer.
    fn read_here(&mut self, saves: &Saves, events: &mut Vec<Event>) {
        let Some(key) = self.of.as_ref().and_then(|of| of.key.clone()) else {
            return;
        };
        let wanted = self.wanted.iter().filter(|which| self.is_unread(which));
        let here = wanted.filter(|which| which.place == Place::Computer);
        let some: Vec<Which> = here.take(AT_ONCE).cloned().collect();
        for which in some {
            let work = saves.open(&key, &which.id);
            self.came(which, work, events);
        }
    }

    fn came(&mut self, which: Which, work: Result<Fetched, Problem>, events: &mut Vec<Event>) {
        let problem = work.as_ref().err().cloned();
        let read = match work {
            Ok(work) => Read::Work(Box::new(work)),
            Err(Problem::NotFound(_)) => Read::Nothing,
            Err(problem @ Problem::NotAProject(_)) => Read::Broken(problem),
            Err(problem) => Read::Failed(problem),
        };
        self.read.insert(which.clone(), read);
        self.has_news = true;
        events.push(Event::Read(which, problem));
    }

    /// What there is to ask for next.
    fn next_ask(&mut self) -> Option<Ask> {
        if let Some(ask) = self.asks.pop_front() {
            return Some(ask);
        }
        let at = self.at()?.clone();
        let is_out = |which: &Which| {
            let mut out = self.lines.iter().filter_map(|line| line.out.as_ref());
            out.any(|ask| matches!(ask, Ask::Sheet(id, _) if *id == which.id))
        };
        let mut wanted = self.wanted.iter().filter(|which| self.is_unread(which));
        let which = wanted.find(|which| which.place == Place::GitHub && !is_out(which))?;
        let which = which.clone();
        // The files of a version are public, and the same for ever. Nobody
        // signs for them, and they count nothing.
        match Fetch::at(at, &which.id, None) {
            Ok(fetch) => Some(Ask::Sheet(which.id, Box::new(fetch))),
            Err(problem) => {
                self.read.insert(which, Read::Failed(problem));
                None
            }
        }
    }

    fn send(&mut self, n: usize, mut ask: Ask, account: Option<&Account>) {
        let Some(at) = self.at().cloned() else {
            return;
        };
        let account = account.filter(|_| !self.unsigned);
        self.lines[n].is_signed = account.is_some();
        let request = match &mut ask {
            Ask::List(leaf) => versions(&at, account, leaf),
            Ask::Names(page) => names(&at, account, *page),
            Ask::Name(flow) => flow.start(),
            Ask::Sheet(_, fetch) => fetch.start(),
        };
        self.lines[n].net.send(request);
        self.lines[n].out = Some(ask);
    }

    fn answered(
        &mut self,
        n: usize,
        ask: Ask,
        answer: Result<Response, String>,
        events: &mut Vec<Event>,
    ) {
        let Some(at) = self.at().cloned() else {
            return;
        };
        self.has_news = true;
        let is_signed = self.lines[n].is_signed;
        let answer = answer.map_err(Problem::Offline);
        match ask {
            Ask::List(leaf) => match answer.and_then(|a| read_versions(&a, &at, &leaf)) {
                Ok(page) if leaf == Leaf::default() => self.began(page),
                Ok(page) => {
                    self.there.extend(page.versions);
                    self.next = page.next;
                }
                Err(Problem::Refused) if is_signed => {
                    self.unsigned = true;
                    self.asks.push_front(Ask::List(leaf));
                }
                Err(problem) => self.problem = Some(problem),
            },
            Ask::Names(page) => match answer.and_then(|answer| read_names(&answer)) {
                Ok((names, more)) => {
                    if page == 1 {
                        self.coming.clear();
                    }
                    self.coming.extend(names);
                    if more && page < PAGES {
                        self.asks.push_back(Ask::Names(page + 1));
                    } else {
                        self.named = std::mem::take(&mut self.coming);
                    }
                }
                Err(Problem::Refused) if is_signed => {
                    self.unsigned = true;
                    self.asks.push_front(Ask::Names(page));
                }
                // The versions are there with no names on them.
                Err(_) => {}
            },
            Ask::Name(mut flow) => match answer.and_then(|answer| flow.answer(&answer)) {
                Ok(Step::Send(request) | Step::Wait(_, request)) => {
                    self.lines[n].net.send(request);
                    self.lines[n].out = Some(Ask::Name(flow));
                }
                Ok(Step::Done(named)) => {
                    if let Some((which, _)) = self.naming.take() {
                        self.named.retain(|named| named.version != which.id);
                    }
                    self.named.extend(named);
                    events.push(Event::Named(None));
                }
                Err(problem) => {
                    self.naming = None;
                    events.push(Event::Named(Some(problem)));
                }
            },
            Ask::Sheet(id, mut fetch) => {
                let work = match answer.and_then(|answer| fetch.answer(&answer)) {
                    Ok(Step::Send(request) | Step::Wait(_, request)) => {
                        self.lines[n].net.send(request);
                        self.lines[n].out = Some(Ask::Sheet(id, fetch));
                        return;
                    }
                    Ok(Step::Done(work)) => Ok(work),
                    Err(problem) => Err(problem),
                };
                let place = Place::GitHub;
                self.came(Which { place, id }, work, events);
            }
        }
    }

    /// The first page came. What was known from before and goes on from it
    /// stays.
    fn began(&mut self, page: History) {
        self.is_known = true;
        let last = page.versions.last().map(|version| version.id.clone());
        let joint = last.and_then(|last| self.there.iter().position(|v| v.id == last));
        let rest = joint.map(|joint| self.there.split_off(joint + 1));
        self.there = page.versions;
        match rest.filter(|rest| !rest.is_empty()) {
            Some(rest) => self.there.extend(rest),
            None => self.next = page.next,
        }
    }

    /// Tells what changed in the versions that were read together with the
    /// one before.
    fn tell(&mut self) {
        if !std::mem::take(&mut self.has_news) {
            return;
        }
        for row in self.rows() {
            if self.stories.contains_key(&row.which) {
                continue;
            }
            let Some(Read::Work(now)) = self.read.get(&row.which) else {
                continue;
            };
            let Some(before) = &row.before else {
                // Only once the list has an end is there a first one.
                let is_all = self.next.is_none() && self.is_known;
                if is_all || row.which.place == Place::Computer {
                    self.stories.insert(row.which, Told::First);
                }
                continue;
            };
            let story = match self.read.get(before) {
                Some(Read::Work(was)) => Told::Changed(Story::between(side(was), side(now))),
                Some(Read::Nothing | Read::Broken(_)) => Told::Unknown,
                _ => continue,
            };
            self.stories.insert(row.which, story);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use protobench_project::Kind;
    use protobench_publish::{Memory, Publish, Work, fake::GitHub};

    use super::*;
    use crate::{Opened, net::pretend::Pretend, store, text::tr};

    const AT: &str = "ada/blink-with-a-button";
    const KEY: &str = "at:ada/blink-with-a-button";

    /// A reader of the versions of one project, and who it reads them from.
    struct World {
        github: Rc<RefCell<GitHub>>,
        offline: Rc<RefCell<bool>>,
        account: Account,
        saves: Saves,
        reader: Reader,
    }

    /// The blink, with that resistor in it.
    fn work(ohms: f64) -> Fetched {
        let Opened {
            mut project,
            program,
        } = Opened::blink().unwrap();
        project.parts[0].kind = Kind::ours("resistor").with("ohms", ohms);
        Fetched {
            project,
            program,
            source: None,
        }
    }

    impl World {
        fn new() -> Self {
            let github = Rc::new(RefCell::new(GitHub::new()));
            let offline = Rc::new(RefCell::new(false));
            let account = Account {
                login: "ada".to_owned(),
                token: github.borrow_mut().connect("ada"),
                refresh: None,
                expires: None,
            };
            let line = |_| Box::new(Pretend::on(&github, &offline)) as Box<dyn Net>;
            let reader = Reader::new((0..3).map(line).collect());
            let (_, limits) = store::drawer();
            Self {
                saves: Saves::new(Box::new(Memory::default()), limits),
                github,
                offline,
                account,
                reader,
            }
        }

        fn publish(&self, ohms: f64, clock: u64) {
            let Fetched {
                mut project,
                program,
                ..
            } = work(ohms);
            let mut github = self.github.borrow_mut();
            github.clock = clock;
            project.repository = github.files(AT).map(|_| AT.to_owned());
            let work = Work {
                project,
                program,
                source: None,
                picture: None,
            };
            let mut publish = Publish::new(&self.account, work);
            let first = publish.start();
            let (done, _) = github.run(first, |answer| publish.answer(answer));
            assert_eq!(done.unwrap().repository.to_string(), AT);
        }

        fn turn(&mut self) {
            let of = Of {
                at: Some(Repository::parse(AT).unwrap()),
                key: Some(KEY.to_owned()),
            };
            self.reader.turn(of, &self.saves);
        }

        /// Looks at the list for a while. What happened meanwhile.
        fn pass(&mut self) -> Vec<Event> {
            let mut events = Vec::new();
            for _ in 0..80 {
                self.reader.want_nothing();
                for row in self.reader.rows() {
                    self.reader.want_story(&row);
                }
                self.reader.want_the_first();
                let account = Some(&self.account);
                events.extend(self.reader.gather(account, &self.saves));
            }
            events
        }

        /// Where each version is, and what is told of it.
        fn told(&self) -> Vec<(Place, String)> {
            let told = |row: Row| {
                let about = match self.reader.about(&row) {
                    About::Changed(story) => story.told(tr).join(", "),
                    other => format!("{other:?}"),
                };
                (row.which.place, about)
            };
            self.reader.rows().into_iter().map(told).collect()
        }
    }

    #[test]
    fn what_is_on_github_and_what_was_only_here_are_one_history() {
        let mut world = World::new();
        world.saves.save(KEY, &work(100.0), 1_000);
        world.saves.save(KEY, &work(200.0), 2_000);
        world.publish(300.0, 3_000);
        world.publish(400.0, 4_000);
        world.turn();
        world.pass();
        let told = world.told();
        let places: Vec<Place> = told.iter().map(|(place, _)| *place).collect();
        // The commit GitHub begins a repository with is no version.
        assert_eq!(
            places,
            [
                Place::GitHub,
                Place::GitHub,
                Place::Computer,
                Place::Computer
            ]
        );
        for ((_, told), ohms) in told
            .iter()
            .zip([["300", "400"], ["200", "300"], ["100", "200"]])
        {
            assert!(ohms.iter().all(|ohms| told.contains(ohms)), "{told}");
        }
        assert_eq!(told[3].1, "First");
        assert!(!world.reader.goes_on() && !world.reader.is_waiting());
        let newest = &world.reader.rows()[0];
        assert_eq!(newest.when, Some(4_000));
        let kind = world.reader.work(&newest.which).unwrap().unwrap();
        assert_eq!(
            kind.project.parts[0].kind,
            Kind::ours("resistor").with("ohms", 400.0)
        );
    }

    #[test]
    fn with_no_network_what_is_here_shows_and_the_rest_comes_later() {
        let mut world = World::new();
        world.saves.save(KEY, &work(100.0), 1_000);
        world.publish(300.0, 3_000);
        *world.offline.borrow_mut() = true;
        world.turn();
        world.pass();
        assert_eq!(world.told(), [(Place::Computer, "First".to_owned())]);
        assert!(matches!(world.reader.problem(), Some(Problem::Offline(_))));
        *world.offline.borrow_mut() = false;
        world.reader.refresh(&world.saves);
        world.pass();
        assert_eq!(world.told().len(), 2);
        assert_eq!(world.reader.problem(), None);
    }

    #[test]
    fn a_version_that_did_not_come_is_asked_for_again_when_somebody_insists() {
        let mut world = World::new();
        world.publish(300.0, 3_000);
        world.publish(400.0, 4_000);
        world.turn();
        world.pass();
        let which = world.reader.rows()[0].which.clone();
        world.reader.read.clear();
        *world.offline.borrow_mut() = true;
        world.reader.want_nothing();
        world.reader.want(&which);
        let events: Vec<Event> = (0..4)
            .flat_map(|_| world.reader.gather(None, &world.saves))
            .collect();
        let failed = |event: &Event| matches!(event, Event::Read(_, Some(Problem::Offline(_))));
        assert_eq!(events.iter().filter(|event| failed(event)).count(), 1);
        *world.offline.borrow_mut() = false;
        world.reader.insist(&which);
        for _ in 0..8 {
            world.reader.gather(None, &world.saves);
        }
        assert!(matches!(world.reader.work(&which), Some(Ok(_))));
    }

    #[test]
    fn an_account_that_is_not_taken_does_not_hide_what_anyone_may_see() {
        let mut world = World::new();
        world.publish(300.0, 3_000);
        world.github.borrow_mut().revoke(&world.account.token);
        world.turn();
        world.pass();
        assert_eq!(world.told(), [(Place::GitHub, "First".to_owned())]);
        assert_eq!(world.reader.problem(), None);
    }

    #[test]
    fn a_long_history_comes_by_pages_and_stays_when_it_is_asked_for_again() {
        let mut world = World::new();
        world.publish(300.0, 1_000);
        for n in 0..40 {
            let mut github = world.github.borrow_mut();
            github.clock += 60;
            github.push(AT, "notes.txt", &format!("{n}"));
        }
        // One that was only here, from before all of them.
        world.saves.save(KEY, &work(100.0), 500);
        world.turn();
        world.pass();
        assert_eq!(world.reader.rows().len(), protobench_publish::VERSIONS);
        assert!(world.reader.goes_on());
        world.reader.more();
        world.pass();
        assert_eq!(world.reader.rows().len(), 42);
        assert!(!world.reader.goes_on());
        // Something is saved meanwhile.
        world.publish(400.0, 9_000);
        world.reader.refresh(&world.saves);
        world.pass();
        let rows = world.reader.rows();
        assert_eq!(rows.len(), 43);
        assert_eq!(rows[0].when, Some(9_000));
        assert_eq!(rows[42].which.place, Place::Computer);
    }

    #[test]
    fn a_version_is_given_a_name_wherever_it_is() {
        let mut world = World::new();
        world.saves.save(KEY, &work(100.0), 1_000);
        world.publish(300.0, 3_000);
        world.turn();
        world.pass();
        let name = |world: &mut World, n: usize, name: &str| {
            let which = world.reader.rows()[n].which.clone();
            let account = Some(&world.account);
            let done = world.reader.name(&which, name, account, &mut world.saves);
            done.unwrap();
        };
        let names = |world: &World| -> Vec<Option<String>> {
            world
                .reader
                .rows()
                .into_iter()
                .map(|row| row.name)
                .collect()
        };
        name(&mut world, 0, "works with the sensor");
        // It is called that at once, and is once GitHub says so.
        let sensor = Some("works with the sensor".to_owned());
        assert_eq!(names(&world), [sensor.clone(), None]);
        assert!(world.reader.is_naming());
        assert!(world.pass().contains(&Event::Named(None)));
        assert!(!world.reader.is_naming());
        name(&mut world, 1, "before");
        assert_eq!(names(&world), [sensor.clone(), Some("before".to_owned())]);
        let rows = world.reader.rows();
        assert!(
            !world
                .reader
                .is_taken("Works with the sensor", &rows[0].which)
        );
        // Whoever reads it next finds the names.
        let line = Box::new(Pretend::on(&world.github, &world.offline));
        world.reader = Reader::new(vec![line]);
        world.turn();
        world.pass();
        assert_eq!(names(&world), [sensor.clone(), Some("before".to_owned())]);
        // One that did not get there is not called that.
        *world.offline.borrow_mut() = true;
        name(&mut world, 0, "another");
        let events = world.pass();
        let failed = |event: &Event| matches!(event, Event::Named(Some(Problem::Offline(_))));
        assert!(events.iter().any(failed));
        assert_eq!(names(&world)[0], sensor);
    }
}
