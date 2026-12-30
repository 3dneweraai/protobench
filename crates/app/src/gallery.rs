//! The published projects the window knows of, for its browser to show: the
//! lists GitHub gave, page by page, what each project is, and its picture.
//! What was fetched stays for as long as the window is open.
//!
//! GitHub lists whatever carries the topic of Protobench, and anyone may put
//! that on anything. So each one is read before it is shown, and what holds
//! no project is left out.
//!
//! Nothing here draws. It is told what is wanted, and hands out what to ask.

use std::collections::{HashMap, VecDeque};

use protobench_project::Project;
use protobench_publish::{
    Found, Listing, Problem, Repository, Response, Search, Sheet, preview, read_preview,
    read_sheet, sheet,
};

use crate::net::Net;

/// How many pictures of other projects are kept at hand.
const THUMBS: usize = 96;
/// For how long GitHub may go on serving a file as it was, in seconds.
const BEHIND: u64 = 300;

/// Whose published projects are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    /// Those of the account that is connected.
    Mine,
    /// Those of anyone.
    Everyone,
}

/// Which of them come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sort {
    /// The ones last changed.
    Recent,
    /// By name, from A to Z.
    Name,
    /// The ones most people starred.
    Stars,
}

/// The picture of a published project, for a list to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Thumb<'a> {
    /// It was asked for, and is on its way.
    Coming,
    /// The project has none, or it could not be read.
    No,
    /// A PNG, as it came: whatever the owner of the repository put there.
    Png(&'a [u8]),
}

/// One list GitHub is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) whose: Whose,
    words: String,
    by_stars: bool,
}

/// As much of a list as was asked for.
#[derive(Debug)]
struct List {
    key: Key,
    found: Vec<String>,
    /// The page that comes after the ones that are here.
    next: Option<u32>,
    /// Why the last page asked for did not come.
    problem: Option<Problem>,
    /// Whether any page came.
    came: bool,
}

/// What is known of what a repository holds.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Read {
    /// It was not read yet.
    Not,
    /// It could not be read this time.
    Failed,
    /// It holds no project of Protobench.
    Nothing,
    Project(Sheet),
}

#[derive(Debug)]
struct Entry {
    found: Found,
    read: Read,
    /// Whether it changed since it was read.
    stale: bool,
}

/// What a line is out for.
#[derive(Debug, PartialEq, Eq)]
enum Errand {
    Sheet(String),
    Picture(String),
}

struct Line {
    net: Box<dyn Net>,
    out: Option<Errand>,
}

/// A project to show, or, with no sheet, one that is still being read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) found: Found,
    pub(crate) sheet: Option<Sheet>,
}

/// What a list has to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct View {
    pub(crate) cards: Vec<Card>,
    /// Whether GitHub was asked for more of it, and did not answer yet.
    pub(crate) is_asking: bool,
    /// Whether there is more of it to ask for.
    pub(crate) goes_on: bool,
    /// Whether GitHub answered for it at all, if only to say no.
    pub(crate) is_known: bool,
    /// Why the last that was asked for did not come.
    pub(crate) problem: Option<Problem>,
    /// How many could not be read, and are not shown.
    pub(crate) unread: usize,
}

#[derive(Default)]
pub(crate) struct Shelf {
    lists: Vec<List>,
    known: HashMap<String, Entry>,
    /// The pages to ask for, and the one being asked for.
    wanted: VecDeque<(Key, u32)>,
    asking: Option<(Key, u32)>,
    /// The ones published since the window opened. GitHub's search takes a
    /// while to learn of them, and they are shown at once.
    own: Vec<String>,
    /// The ones that were let go, or left for another address. GitHub goes
    /// on listing them for a while, and they are not shown.
    hidden: Vec<String>,
    /// Whose list is on screen: it is read first.
    first: Option<Whose>,
    /// What carries what is read of other projects, apart from everything
    /// else: none of that is signed.
    lines: Vec<Line>,
    /// The pictures that came, by where they are from.
    thumbs: Vec<(String, Option<Vec<u8>>)>,
    wanted_thumbs: Vec<String>,
}

impl std::fmt::Debug for Shelf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shelf")
            .field("lists", &self.lists)
            .finish_non_exhaustive()
    }
}

fn name_of(repository: &Repository) -> String {
    repository.to_string().to_lowercase()
}

/// A small letter without its accent.
pub(crate) fn bare(letter: char) -> char {
    match letter {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    }
}

/// Text as it is looked for: with no capitals and no accents.
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(bare)
        .collect()
}

/// What was typed, as it is sent and compared.
fn words(query: &str) -> String {
    let words: Vec<&str> = query.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

impl Entry {
    /// Whether every word is somewhere in its name, its owner's, or what it
    /// says it is.
    fn has(&self, words: &str) -> bool {
        let name = match &self.read {
            Read::Project(sheet) => sheet.name.as_str(),
            _ => "",
        };
        let all = plain(&format!(
            "{name} {} {}",
            self.found.repository,
            self.found.words().unwrap_or_default()
        ));
        plain(words)
            .split_whitespace()
            .all(|word| all.contains(word))
    }
}

impl Shelf {
    /// Gives it one more line to read other projects by: with none, no list
    /// shows a picture.
    pub(crate) fn add_line(&mut self, net: Box<dyn Net>) {
        self.lines.push(Line { net, out: None });
    }

    /// Forgets every list: another account is connected, or none.
    pub(crate) fn forget(&mut self) {
        self.lists.clear();
        self.wanted.clear();
        self.asking = None;
        self.own.clear();
        self.hidden.clear();
    }

    fn list(&self, key: &Key) -> Option<&List> {
        self.lists.iter().find(|list| list.key == *key)
    }

    /// The list a search is answered from. When all there is came already it
    /// is looked for here, and GitHub is not asked again for each letter.
    pub(crate) fn key(&self, whose: Whose, query: &str, sort: Sort) -> Key {
        let all = Key {
            whose,
            words: String::new(),
            by_stars: false,
        };
        let has_all = |list: &List| list.came && list.next.is_none();
        if self.list(&all).is_some_and(has_all) {
            return all;
        }
        Key {
            whose,
            words: words(query),
            by_stars: sort == Sort::Stars,
        }
    }

    fn is_asking(&self, key: &Key) -> bool {
        let is_it = |(asked, _): &(Key, u32)| asked == key;
        self.asking.as_ref().is_some_and(is_it) || self.wanted.iter().any(is_it)
    }

    /// Asks for a list, the first time it is wanted.
    pub(crate) fn want(&mut self, key: Key) {
        if self.list(&key).is_none() && !self.is_asking(&key) {
            self.wanted.push_back((key, 1));
        }
    }

    /// Asks for what comes after the end of a list, or again for what did
    /// not come.
    pub(crate) fn more(&mut self, key: &Key) {
        let next = self.list(key).map_or(Some(1), |list| list.next);
        if let Some(next) = next
            && !self.is_asking(key)
        {
            self.wanted.push_back((key.clone(), next));
        }
    }

    /// The browser shows the projects of these: both lists are asked for,
    /// this one first.
    pub(crate) fn show(&mut self, whose: Whose) {
        self.first = Some(whose);
        for whose in [whose, Whose::Mine, Whose::Everyone] {
            let key = self.key(whose, "", Sort::Recent);
            self.want(key);
        }
    }

    /// Asks for everything again. What is there stays in sight until the
    /// answer comes.
    pub(crate) fn refresh(&mut self, on_screen: &Key) {
        self.lists
            .retain(|list| list.key.words.is_empty() || list.key == *on_screen);
        // What was never asked for goes on being wanted, and so does the one
        // on screen.
        let mut keys: Vec<Key> = self.wanted.drain(..).map(|(key, _)| key).collect();
        keys.push(on_screen.clone());
        keys.extend(self.lists.iter().map(|list| list.key.clone()));
        keys.sort_by_key(|key| key != on_screen);
        for key in keys {
            if !self.is_asking(&key) {
                self.wanted.push_back((key, 1));
            }
        }
        self.read_again();
    }

    /// Reads again what could not be read, pictures too.
    pub(crate) fn read_again(&mut self) {
        for entry in self.known.values_mut() {
            if entry.read == Read::Failed {
                entry.read = Read::Not;
            }
        }
        self.thumbs.retain(|(_, picture)| picture.is_some());
    }

    /// The next page to ask GitHub for, for the account of that name.
    pub(crate) fn next(&mut self, login: &str) -> Option<Search> {
        let (key, page) = self.wanted.pop_front()?;
        let search = Search {
            of: (key.whose == Whose::Mine).then(|| login.to_owned()),
            words: key.words.clone(),
            by_stars: key.by_stars,
            page,
        };
        self.asking = Some((key, page));
        Some(search)
    }

    /// Takes the page that was asked for.
    pub(crate) fn answered(&mut self, answer: Result<Listing, Problem>) {
        let Some((key, page)) = self.asking.take() else {
            return;
        };
        let at = self.lists.iter().position(|list| list.key == key);
        let at = at.unwrap_or_else(|| {
            self.lists.push(List {
                key: key.clone(),
                found: Vec::new(),
                next: Some(1),
                problem: None,
                came: false,
            });
            self.lists.len() - 1
        });
        let listing = match answer {
            Ok(listing) => listing,
            Err(problem) => {
                // What came before stays.
                self.lists[at].problem = Some(problem);
                return;
            }
        };
        let list = &mut self.lists[at];
        (list.problem, list.came) = (None, true);
        list.next = listing.goes_on(page).then_some(page + 1);
        if page == 1 {
            list.found.clear();
            if key.words.is_empty() {
                list.found.extend(self.own.iter().cloned());
            }
        }
        for found in listing.found {
            let name = name_of(&found.repository);
            if !list.found.contains(&name) {
                list.found.push(name.clone());
            }
            let Some(entry) = self.known.get_mut(&name) else {
                let entry = Entry {
                    found,
                    read: Read::Not,
                    stale: false,
                };
                self.known.insert(name, entry);
                continue;
            };
            // The search may know less of it than this window, which put it
            // there a moment ago: and so may what serves its files.
            let put = entry.found.changed.map(|put| put + BEHIND);
            if self.own.contains(&name) && found.changed <= put {
                (entry.found.stars, entry.found.about) = (found.stars, found.about);
            } else {
                entry.stale |= found.changed != entry.found.changed;
                entry.found = found;
            }
        }
    }

    /// The page that was asked for did not come, and is still wanted.
    pub(crate) fn unanswered(&mut self) {
        self.wanted.extend(self.asking.take());
    }

    /// A project went to GitHub from here, just now: the lists have it at
    /// once, and no longer the address it had before.
    pub(crate) fn put(
        &mut self,
        at: &Repository,
        project: &Project,
        from: Option<&str>,
        clock: u64,
    ) {
        let name = name_of(at);
        let before = from.map(str::to_lowercase);
        let before = before.filter(|before| *before != name);
        let known = self.known.get(before.as_ref().unwrap_or(&name));
        let found = Found {
            repository: at.clone(),
            about: known.map_or_else(String::new, |known| known.found.about.clone()),
            stars: known.map_or(0, |known| known.found.stars),
            changed: Some(clock),
        };
        let entry = Entry {
            found,
            read: Read::Project(Sheet::of(project)),
            stale: false,
        };
        self.known.insert(name.clone(), entry);
        self.hidden.retain(|hidden| *hidden != name);
        if let Some(before) = before {
            // The picture went along to the new address.
            for (of, _) in &mut self.thumbs {
                if *of == before {
                    of.clone_from(&name);
                }
            }
            // One of someone else, copied, is still where it was.
            if at.is_of(before.split('/').next().unwrap_or_default()) {
                self.hide(&before);
            }
        }
        if !self.own.contains(&name) {
            self.own.push(name.clone());
        }
        for list in &mut self.lists {
            if list.key.words.is_empty() && list.came && !list.found.contains(&name) {
                list.found.push(name.clone());
            }
        }
    }

    /// A repository is not to be listed any more.
    pub(crate) fn hide(&mut self, name: &str) {
        let name = name.to_lowercase();
        self.own.retain(|own| *own != name);
        if !self.hidden.contains(&name) {
            self.hidden.push(name);
        }
    }

    /// The picture of a project is not the one that is at hand any more.
    pub(crate) fn drop_picture(&mut self, at: &str) {
        self.thumbs.retain(|(of, _)| !of.eq_ignore_ascii_case(at));
    }

    /// Everything a list has to show, of what was looked for.
    pub(crate) fn view(&self, whose: Whose, query: &str, sort: Sort) -> View {
        let key = self.key(whose, query, sort);
        let words = words(query);
        let mut names: Vec<&String> = Vec::new();
        for list in &self.lists {
            if list.key.whose == whose && (list.key.words.is_empty() || list.key.words == words) {
                names.extend(&list.found);
            }
        }
        names.sort_unstable();
        names.dedup();
        let mut unread = 0;
        let mut cards = Vec::new();
        for name in names {
            let Some(entry) = self.known.get(name) else {
                continue;
            };
            if self.hidden.contains(name) || !entry.has(&words) {
                continue;
            }
            let sheet = match &entry.read {
                Read::Nothing => continue,
                // With nothing to read it by, it never will be.
                Read::Not if !self.lines.is_empty() => None,
                Read::Failed | Read::Not => {
                    unread += 1;
                    continue;
                }
                Read::Project(sheet) => Some(sheet.clone()),
            };
            cards.push(Card {
                found: entry.found.clone(),
                sheet,
            });
        }
        let called = |card: &Card| {
            let name = card.sheet.as_ref().map(|sheet| plain(&sheet.name));
            name.unwrap_or_else(|| card.found.repository.name.to_lowercase())
        };
        // The last changed first, wherever the rest is the same.
        cards.sort_by_key(|card| std::cmp::Reverse(card.found.changed));
        match sort {
            Sort::Recent => {}
            Sort::Name => cards.sort_by_cached_key(called),
            Sort::Stars => cards.sort_by_key(|card| std::cmp::Reverse(card.found.stars)),
        }
        let list = self.list(&key);
        View {
            cards,
            is_asking: self.is_asking(&key),
            is_known: list.is_some(),
            goes_on: list.is_some_and(|list| list.next.is_some()),
            problem: list.and_then(|list| list.problem.clone()),
            unread,
        }
    }

    /// How many projects there are of these, and whether there are more that
    /// were not asked for. Nothing until that is known.
    pub(crate) fn count(&self, whose: Whose) -> Option<(usize, bool)> {
        let all = self.view(whose, "", Sort::Recent);
        let key = Key {
            whose,
            words: String::new(),
            by_stars: false,
        };
        let is_known = self.list(&key).is_some_and(|list| list.came);
        let is_read = all.cards.iter().all(|card| card.sheet.is_some());
        (is_known && is_read).then_some((all.cards.len(), all.goes_on || all.unread > 0))
    }

    /// The picture of a published project, asked for the first time it is
    /// wanted and kept after that.
    pub(crate) fn thumb(&mut self, at: &Repository) -> Thumb<'_> {
        let name = name_of(at);
        if let Some(n) = self.thumbs.iter().position(|(of, _)| *of == name) {
            return match &self.thumbs[n].1 {
                Some(picture) => Thumb::Png(picture),
                None => Thumb::No,
            };
        }
        if self.lines.is_empty() {
            return Thumb::No;
        }
        let errand = Errand::Picture(name.clone());
        let is_out = self.lines.iter().any(|l| l.out.as_ref() == Some(&errand));
        if !is_out && !self.wanted_thumbs.contains(&name) {
            self.wanted_thumbs.push(name);
        }
        Thumb::Coming
    }

    /// The next one of a list that was not read, of those it is told.
    fn to_read(&self, of: impl Fn(Whose) -> bool) -> Option<String> {
        let lists = self.lists.iter().filter(|list| of(list.key.whose));
        let mut names = lists.flat_map(|list| &list.found);
        let is_due = |name: &&String| {
            let due = |entry: &Entry| entry.read == Read::Not || entry.stale;
            let is_out =
                |line: &Line| matches!(&line.out, Some(Errand::Sheet(out)) if out == *name);
            self.known.get(*name).is_some_and(due)
                && !self.hidden.contains(name)
                && !self.lines.iter().any(is_out)
        };
        names.find(is_due).cloned()
    }

    /// The next thing to read: the projects on screen, then the pictures in
    /// sight, then the rest.
    fn errand(&mut self) -> Option<Errand> {
        let first = self.first;
        if let Some(name) = self.to_read(|whose| first.is_none_or(|first| first == whose)) {
            return Some(Errand::Sheet(name));
        }
        if !self.wanted_thumbs.is_empty() {
            return Some(Errand::Picture(self.wanted_thumbs.remove(0)));
        }
        self.to_read(|_| true).map(Errand::Sheet)
    }

    /// Takes what the lines brought, and sends them for more.
    pub(crate) fn gather(&mut self) {
        for n in 0..self.lines.len() {
            if let Some(answer) = self.lines[n].net.take()
                && let Some(errand) = self.lines[n].out.take()
            {
                self.brought(errand, answer);
            }
        }
        while let Some(free) = self.lines.iter().position(|line| line.out.is_none()) {
            let Some(errand) = self.errand() else {
                break;
            };
            let (Errand::Sheet(name) | Errand::Picture(name)) = &errand;
            // As its owner writes it, when that is known.
            let known = self.known.get(name);
            let known = known.map(|entry| entry.found.repository.clone());
            let Some(at) = known.or_else(|| Repository::parse(name).ok()) else {
                continue;
            };
            let request = match errand {
                Errand::Sheet(_) => sheet(&at),
                Errand::Picture(_) => preview(&at),
            };
            self.lines[free].net.send(request);
            self.lines[free].out = Some(errand);
        }
    }

    fn brought(&mut self, errand: Errand, answer: Result<Response, String>) {
        match errand {
            Errand::Picture(name) => {
                // One that cannot be read is the same as none.
                let picture = answer.ok().and_then(|answer| read_preview(&answer).ok());
                self.thumbs.push((name, picture.flatten()));
                if self.thumbs.len() > THUMBS {
                    self.thumbs.remove(0);
                }
            }
            Errand::Sheet(name) => {
                let Some(entry) = self.known.get_mut(&name) else {
                    return;
                };
                let sheet = answer.map_err(Problem::Offline);
                let read = match sheet.and_then(|answer| read_sheet(&answer)) {
                    Ok(Some(sheet)) => Read::Project(sheet),
                    Ok(None) => Read::Nothing,
                    // What is known of it from before still stands.
                    Err(_) if entry.stale && entry.read != Read::Not => entry.read.clone(),
                    Err(_) => Read::Failed,
                };
                entry.read = read;
                entry.stale = false;
            }
        }
    }

    /// Whether there is something to ask GitHub for.
    pub(crate) fn has_wanted(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// Whether a line is out, or has something to go for.
    pub(crate) fn is_reading(&self) -> bool {
        let is_due = !self.wanted_thumbs.is_empty() || self.to_read(|_| true).is_some();
        self.lines.iter().any(|line| line.out.is_some()) || !self.lines.is_empty() && is_due
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use protobench_publish::{explore, fake::GitHub, read_found};

    use super::*;
    use crate::net::pretend::Pretend;

    const BLINK: &str = include_str!("../../../examples/blink/blink.json");

    /// A shelf, and the GitHub it is filled from.
    struct Room {
        shelf: Shelf,
        github: Rc<RefCell<GitHub>>,
        offline: Rc<RefCell<bool>>,
    }

    impl Room {
        fn new() -> Self {
            let mut room = Self {
                shelf: Shelf::default(),
                github: Rc::default(),
                offline: Rc::default(),
            };
            for _ in 0..3 {
                let line = Pretend::on(&room.github, &room.offline);
                room.shelf.add_line(Box::new(line));
            }
            room
        }

        /// Someone has a project there, last changed at that moment.
        fn holds(&self, owner: &str, name: &str, changed: u64) {
            let slug = protobench_publish::slug(name);
            let project = BLINK.replace("Blink with a button", name);
            assert!(project.contains(name));
            let mut github = self.github.borrow_mut();
            github.hold_up(owner, &slug, Some(&project));
            github.date(&format!("{owner}/{slug}"), changed);
        }

        /// Everything that is wanted is asked for, and comes.
        fn settle(&mut self) {
            while self.shelf.has_wanted() || self.shelf.is_reading() {
                if let Some(search) = self.shelf.next("ada") {
                    let answer = if *self.offline.borrow() {
                        Err(Problem::Offline("no network".to_owned()))
                    } else {
                        read_found(&self.github.borrow_mut().answer(&explore(None, &search)))
                    };
                    self.shelf.answered(answer);
                }
                self.shelf.gather();
            }
        }

        fn names(&self, whose: Whose, query: &str, sort: Sort) -> Vec<String> {
            let view = self.shelf.view(whose, query, sort);
            let name = |card: Card| card.sheet.unwrap().name;
            view.cards.into_iter().map(name).collect()
        }

        /// How many times the search was asked.
        fn searches(&self) -> usize {
            let github = self.github.borrow();
            let asked = github.asked.iter();
            asked.filter(|asked| asked.contains("/search/")).count()
        }
    }

    #[test]
    fn what_is_typed_is_looked_for_in_names_owners_and_descriptions() {
        let mut room = Room::new();
        room.holds("ada", "Semáforo com pedestre", 100);
        room.holds("grace", "Night light", 200);
        room.holds("linus", "Buzzer", 300);
        room.github
            .borrow_mut()
            .describe("linus/buzzer", "A door bell for the kitchen");
        room.shelf.show(Whose::Everyone);
        room.settle();
        let names = |query: &str| room.names(Whose::Everyone, query, Sort::Recent);
        // The last changed first.
        assert_eq!(
            names(""),
            ["Buzzer", "Night light", "Semáforo com pedestre"]
        );
        assert_eq!(names("SEMAFORO"), ["Semáforo com pedestre"]);
        assert_eq!(names("grace"), ["Night light"]);
        assert_eq!(names("kitchen bell"), ["Buzzer"]);
        assert_eq!(names("light buzzer"), [""; 0]);
        // One's own are the ones of the account.
        assert_eq!(
            room.names(Whose::Mine, "", Sort::Recent),
            ["Semáforo com pedestre"]
        );
        // All there is came already: nothing more is asked for as one types.
        let before = room.searches();
        let key = room.shelf.key(Whose::Everyone, "night", Sort::Stars);
        room.shelf.want(key);
        assert!(!room.shelf.has_wanted());
        assert_eq!(room.searches(), before);
    }

    #[test]
    fn they_are_sorted_as_asked() {
        let mut room = Room::new();
        room.holds("grace", "beta", 300);
        room.holds("grace", "Álamo", 100);
        room.holds("grace", "Cedar", 200);
        room.github.borrow_mut().star("grace/cedar", 7);
        room.shelf.show(Whose::Everyone);
        room.settle();
        let names = |sort| room.names(Whose::Everyone, "", sort);
        assert_eq!(names(Sort::Recent), ["beta", "Cedar", "Álamo"]);
        assert_eq!(names(Sort::Name), ["Álamo", "beta", "Cedar"]);
        assert_eq!(names(Sort::Stars), ["Cedar", "beta", "Álamo"]);
    }

    #[test]
    fn what_holds_no_project_is_not_shown() {
        let mut room = Room::new();
        room.holds("grace", "Night light", 200);
        // Another tool of the same name, and a file that is no project.
        room.github.borrow_mut().hold_up("lcy", "protobench", None);
        room.github
            .borrow_mut()
            .hold_up("lcy", "other", Some("{\"name\": \"x\"}"));
        room.shelf.show(Whose::Everyone);
        room.settle();
        assert_eq!(
            room.names(Whose::Everyone, "", Sort::Recent),
            ["Night light"]
        );
        assert_eq!(room.shelf.count(Whose::Everyone), Some((1, false)));
        assert_eq!(room.shelf.view(Whose::Everyone, "", Sort::Recent).unread, 0);
        assert_eq!(room.shelf.count(Whose::Mine), Some((0, false)));
    }

    #[test]
    fn a_long_list_comes_a_page_at_a_time_and_is_asked_for_once() {
        let mut room = Room::new();
        for n in 0..70 {
            room.holds("grace", &format!("Lamp {n:02}"), 1_000 - n);
        }
        room.shelf.show(Whose::Everyone);
        room.settle();
        let view = room.shelf.view(Whose::Everyone, "", Sort::Recent);
        assert_eq!((view.cards.len(), view.goes_on), (30, true));
        assert_eq!(room.shelf.count(Whose::Everyone), Some((30, true)));

        // What is not here yet is looked for there.
        assert_eq!(
            room.names(Whose::Everyone, "lamp 65", Sort::Recent),
            [""; 0]
        );
        let key = room.shelf.key(Whose::Everyone, "Lamp  65", Sort::Recent);
        room.shelf.want(key);
        room.settle();
        assert_eq!(
            room.names(Whose::Everyone, "lamp 65", Sort::Recent),
            ["Lamp 65"]
        );

        let all = room.shelf.key(Whose::Everyone, "", Sort::Recent);
        for _ in 0..4 {
            room.shelf.more(&all);
            room.settle();
        }
        let view = room.shelf.view(Whose::Everyone, "", Sort::Recent);
        assert_eq!((view.cards.len(), view.goes_on), (70, false));

        // Opened again, it is all there, and nothing is asked.
        let asked = room.github.borrow().asked.len();
        room.shelf.show(Whose::Everyone);
        room.settle();
        assert_eq!(room.github.borrow().asked.len(), asked);
        // Asked again, only the lists are: nothing in them changed.
        let searches = room.searches();
        room.shelf.refresh(&all);
        room.settle();
        assert!(room.searches() > searches);
        let github = room.github.borrow();
        let read = |asked: &&String| asked.starts_with("GET file");
        assert_eq!(github.asked[asked..].iter().filter(read).count(), 0);
    }

    #[test]
    fn with_no_network_what_came_before_stays() {
        let mut room = Room::new();
        *room.offline.borrow_mut() = true;
        room.shelf.show(Whose::Mine);
        room.settle();
        let view = room.shelf.view(Whose::Mine, "", Sort::Recent);
        assert!(matches!(view.problem, Some(Problem::Offline(_))));
        assert_eq!(room.shelf.count(Whose::Mine), None);
        // It is not asked again by itself.
        room.shelf.show(Whose::Mine);
        assert!(!room.shelf.has_wanted());

        *room.offline.borrow_mut() = false;
        room.holds("ada", "Night light", 200);
        let key = room.shelf.key(Whose::Mine, "", Sort::Recent);
        room.shelf.refresh(&key);
        room.settle();
        assert_eq!(room.names(Whose::Mine, "", Sort::Recent), ["Night light"]);

        *room.offline.borrow_mut() = true;
        let key = room.shelf.key(Whose::Mine, "", Sort::Recent);
        room.shelf.refresh(&key);
        room.settle();
        assert_eq!(room.names(Whose::Mine, "", Sort::Recent), ["Night light"]);
        let view = room.shelf.view(Whose::Mine, "", Sort::Recent);
        assert!(matches!(view.problem, Some(Problem::Offline(_))));
    }

    #[test]
    fn the_limit_of_github_is_told_with_its_end_and_what_was_not_read_is_counted() {
        let mut room = Room::new();
        room.holds("ada", "Night light", 200);
        room.github.borrow_mut().limited = true;
        room.github.borrow_mut().again = Some(5_000);
        room.shelf.show(Whose::Mine);
        room.settle();
        let view = room.shelf.view(Whose::Mine, "", Sort::Recent);
        assert_eq!(view.problem, Some(Problem::Busy(Some(5_000))));

        // The list answers, and what serves files does not.
        room.github.borrow_mut().limited = false;
        room.github.borrow_mut().fileless = true;
        let key = room.shelf.key(Whose::Mine, "", Sort::Recent);
        room.shelf.refresh(&key);
        room.settle();
        let view = room.shelf.view(Whose::Mine, "", Sort::Recent);
        assert_eq!((view.cards.len(), view.unread), (0, 1));
        room.github.borrow_mut().fileless = false;
        room.shelf.read_again();
        room.settle();
        assert_eq!(room.names(Whose::Mine, "", Sort::Recent), ["Night light"]);
    }

    #[test]
    fn what_goes_from_here_is_listed_before_the_search_learns_of_it() {
        let mut room = Room::new();
        room.shelf.show(Whose::Mine);
        room.settle();
        let mut project = Project::read(BLINK).unwrap();
        "Lamp".clone_into(&mut project.name);
        let at = |text: &str| Repository::parse(text).unwrap();
        room.shelf.put(&at("ada/lamp"), &project, None, 900);
        assert_eq!(room.names(Whose::Mine, "", Sort::Recent), ["Lamp"]);
        // The search does not have it, and it stays.
        let key = room.shelf.key(Whose::Mine, "", Sort::Recent);
        room.shelf.refresh(&key);
        room.settle();
        assert_eq!(room.names(Whose::Mine, "", Sort::Recent), ["Lamp"]);

        // Renamed, it is there once, though the search goes on giving the
        // address it had.
        "Lantern".clone_into(&mut project.name);
        room.holds("ada", "Lamp", 950);
        room.shelf
            .put(&at("ada/lantern"), &project, Some("ada/lamp"), 1_000);
        room.shelf.refresh(&key);
        room.settle();
        assert_eq!(room.names(Whose::Mine, "", Sort::Recent), ["Lantern"]);
        assert_eq!(room.names(Whose::Everyone, "", Sort::Recent), ["Lantern"]);

        // A copy of someone else's does not take theirs away.
        room.holds("grace", "Night light", 100);
        room.shelf.refresh(&key);
        room.settle();
        "Night light".clone_into(&mut project.name);
        let from = Some("grace/night-light");
        room.shelf
            .put(&at("ada/night-light"), &project, from, 1_100);
        assert_eq!(room.names(Whose::Everyone, "night", Sort::Recent).len(), 2);
        room.shelf.hide("ada/night-light");
        assert_eq!(room.names(Whose::Everyone, "night", Sort::Recent).len(), 1);
    }
}
