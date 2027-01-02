//! The GitHub account the window is connected to, and what it does with it
//! by itself: a project that is the person's own goes to a public repository
//! of theirs a little after it stops changing, and one is opened from there
//! by its address.
//!
//! Nothing here draws or sends: it is told the time and what is on the bench
//! on every frame, and answers what happened.

use std::{rc::Rc, sync::OnceLock};

use protobench_project::{Prices, Project};
use protobench_publish::{
    Account, Fetch, Fetched, Problem, Publish, Published, Release, Rename, Repository, Request,
    Response, Step, Work,
    device::{self, Code, Grant, Poll},
    explore, read_found, read_who, who,
};

use std::task::Poll as Ready;

use crate::{
    EXAMPLES, IDLE, Opened,
    gallery::{Shelf, Thumb},
    net::Net,
    shopping::costs::today,
};

/// How long the bench has to be still before it is sent, in seconds.
pub(crate) const QUIET: f64 = 20.0;
/// And how long a bench that never stops is left unsent.
pub(crate) const LONGEST: f64 = 120.0;
/// How long after something went wrong it is tried again.
const AGAIN: f64 = 60.0;
/// The same, after GitHub said there were too many requests.
const CALM: f64 = 300.0;
/// Of how many programs it is remembered what each was made from.
const MEMORY: usize = 32;
/// How long a picture of the bench is waited for before the project goes
/// without one.
const PATIENCE: f64 = 5.0;

/// What happened, for the window to act on.
#[derive(Debug)]
pub(crate) enum Event {
    /// An account was connected.
    Connected(String),
    /// The project went to GitHub. `from` is the repository it named before,
    /// and `name` what it is called on the bench by now.
    Published {
        published: Published,
        from: Option<String>,
        name: String,
    },
    /// A project came from GitHub, to be put on the bench.
    Opened(Fetched),
    /// A project that is not on the bench was given another name. `from` is
    /// where it was.
    Renamed { published: Published, from: String },
    /// A project was let go: its repository is there as it was, and does
    /// not carry the topic of Protobench any more.
    Released(Repository),
    /// The repository a project was kept in is not the account's any more:
    /// it was deleted there, or given away.
    Gone(String),
    /// Something went wrong that the person should hear about.
    Trouble(Problem),
}

enum Job {
    /// Asking whose a token is.
    Who(Grant),
    Code,
    Poll,
    Refresh,
    Publish(Box<Publish>, Box<Sent>),
    Fetch(Box<Fetch>),
    Explore,
    Release(Box<Release>),
    /// Reading a project that is to have another name, and giving it that.
    Read(Box<Fetch>, String),
    Rename(Box<Publish>, Box<Renaming>),
}

/// A project that is being given another name.
struct Renaming {
    at: Repository,
    program: Vec<u16>,
    source: Option<(String, String)>,
}

/// What is being done to a published project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Doing {
    Opening,
    Renaming,
    Unlinking,
}

/// What of a project was sent, to be remembered once it is there.
struct Sent {
    /// The repository it named before.
    from: Option<String>,
    /// What the project is called on the bench: it may be given another
    /// name while this is on its way.
    name: String,
    program: Vec<u16>,
    source: Option<(String, String)>,
    /// The circuit a picture went with, when one did.
    drawn: Option<Project>,
}

/// The picture of the bench that goes with the project.
enum Shot {
    /// Nothing here draws one.
    Never,
    /// None was asked for.
    No,
    /// One is being drawn, since then.
    Wanted(f64),
    /// It came, or could not be drawn.
    Ready(Option<Vec<u8>>),
}

/// A code that waits to be typed on GitHub.
#[derive(Debug)]
pub(crate) struct Waiting {
    pub(crate) code: Code,
    until: f64,
    next: f64,
    interval: f64,
}

/// A program that came from GitHub, and what it was made from.
struct Known {
    repository: String,
    program: Vec<u16>,
    source: Option<(String, String)>,
}

/// How the project on the bench stands with GitHub.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Standing {
    /// An example nobody changed, or an empty bench: there is nothing to keep.
    Nothing,
    /// It is being sent.
    Sending,
    /// It could not be sent.
    Failed(Problem),
    /// It changed, and goes in a moment.
    Owed,
    /// It is there, as it is here.
    Kept(Repository),
    /// It is someone else's, as they published it.
    Theirs(Repository),
    /// It was let go, and is kept nowhere until the person asks.
    Apart,
    /// It is being let go.
    Leaving,
}

pub(crate) struct Github {
    net: Box<dyn Net>,
    /// Keeps the account for the next time.
    keep: fn(Option<&Account>),
    /// The public name GitHub gave Protobench, when it was registered there.
    pub(crate) client: Option<&'static str>,
    pub(crate) account: Option<Account>,
    job: Option<Job>,
    /// A request that waits for its time.
    later: Option<(f64, Request)>,
    /// A token being typed.
    pub(crate) token: String,
    pub(crate) code: Option<Waiting>,
    /// Why connecting did not work.
    pub(crate) trouble: Option<Problem>,
    /// Whether the token was just exchanged for another.
    renewed: bool,
    /// The bench as it was last frame, and when it last changed.
    seen: Option<Project>,
    /// And the program it ran.
    ran: Vec<u16>,
    changed: f64,
    /// What is known to be on GitHub, and the program that is there with it.
    kept: Option<Project>,
    kept_program: Vec<u16>,
    /// Since when the bench has something GitHub does not, if it has.
    owed: Option<f64>,
    failed: Option<Problem>,
    not_before: f64,
    hurry: bool,
    /// A repository to open.
    wanted: Option<Repository>,
    /// A project to give another name, and the name.
    retitled: Option<(Repository, String)>,
    /// A circuit the person asked to have kept as it is: an example nobody
    /// changed, or a project of someone else.
    chosen: Option<Project>,
    /// A name being typed for the project.
    pub(crate) name: Option<String>,
    /// The published projects, one's own and everyone's.
    pub(crate) shelf: Shelf,
    programs: Vec<Known>,
    /// Programs that came from a file on this computer or were made in the
    /// window, and what each was made from: the name of the file and its
    /// text. The newest is the last.
    beside: Vec<(Vec<u16>, (String, String))>,
    /// How many times something was learned of what a program was made from.
    pub(crate) heard: u64,
    /// A repository to let go of.
    leaving: Option<Repository>,
    /// What became of the repository the last time the project went with a
    /// new name.
    pub(crate) rename: Option<Rename>,
    shot: Shot,
    /// The version of it the project just went back to, with the project as
    /// it was then.
    back: Option<(Project, String)>,
    /// Where the last picture went, and the circuit it shows.
    pictured: Option<(String, Project)>,
    /// What things cost, for the README of what is published, when known.
    pub(crate) prices: Option<Rc<Prices>>,
}

impl std::fmt::Debug for Github {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Github")
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

/// What of a project is its design: all but where it is kept and how its
/// knobs were left.
pub(crate) fn design(project: &Project) -> Project {
    let mut project = project.clone();
    project.repository = None;
    project.apart = false;
    project.source = None;
    for part in &mut project.parts {
        part.kind = part.kind.at_rest();
    }
    project
}

/// What a project that tries a library still being written calls it: the one
/// in the folder that the project is in.
pub(crate) const THIS: &str = "this/library";

/// Whether it has parts of a library that is only on this computer. Nobody
/// else could open it, so it goes nowhere, not even when that is asked for.
pub(crate) fn is_trial(project: &Project) -> bool {
    project.libraries.iter().any(|pin| pin.from == THIS)
}

/// The design with no name on it.
fn bare(project: &Project) -> Project {
    let mut project = design(project);
    project.name.clear();
    project.author = None;
    project
}

/// Whether a project is the person's own: something was built, and it is not
/// an example as it comes, or the program it runs is one they made.
pub(crate) fn is_own(project: &Project, program: &[u16]) -> bool {
    static EXAMPLE: OnceLock<Vec<Project>> = OnceLock::new();
    static NOTHING: OnceLock<Vec<u16>> = OnceLock::new();
    let examples = EXAMPLE.get_or_init(|| {
        let read = |example: &crate::Example| Project::read(example.project).ok();
        EXAMPLES.iter().filter_map(read).map(|p| bare(&p)).collect()
    });
    let bare = bare(project);
    let is_empty = bare.parts.is_empty() && bare.wires.is_empty();
    let is_built = !is_empty && examples.iter().all(|example| *example != bare);
    // A program that does nothing was made by nobody, and neither was the
    // one that comes with Protobench under the name this project gives it.
    let nothing =
        NOTHING.get_or_init(|| protobench_engine_avr::parse_hex(IDLE).unwrap_or_default());
    let comes_with = Opened::program_called(&project.firmware);
    let is_made =
        !program.is_empty() && program != nothing && comes_with.as_deref() != Some(program);
    is_built || is_made
}

impl Github {
    pub(crate) fn new(
        net: Box<dyn Net>,
        account: Option<Account>,
        client: Option<&'static str>,
        keep: fn(Option<&Account>),
    ) -> Self {
        Self {
            net,
            keep,
            client,
            account,
            job: None,
            later: None,
            token: String::new(),
            code: None,
            trouble: None,
            renewed: false,
            seen: None,
            ran: Vec::new(),
            changed: 0.0,
            kept: None,
            kept_program: Vec::new(),
            owed: None,
            failed: None,
            not_before: 0.0,
            hurry: false,
            wanted: None,
            retitled: None,
            chosen: None,
            name: None,
            shelf: Shelf::default(),
            programs: Vec::new(),
            beside: Vec::new(),
            heard: 0,
            leaving: None,
            rename: None,
            shot: Shot::Never,
            back: None,
            pictured: None,
            prices: None,
        }
    }

    /// Whether the project on the bench goes to GitHub in a while.
    pub(crate) fn owes(&self) -> bool {
        self.account.is_some() && self.owed.is_some()
    }

    /// What publishes a project, with about what it costs in its README when
    /// prices are known.
    fn publication(&self, account: &Account, work: Work) -> Publish {
        let flow = Publish::new(account, work);
        match &self.prices {
            Some(prices) => flow.priced(prices, today()),
            None => flow,
        }
    }

    /// Gives it a line to read other projects by, and their pictures. More
    /// than one are used at a time.
    pub(crate) fn show_pictures(&mut self, gallery: Box<dyn Net>) {
        self.shelf.add_line(gallery);
    }

    /// Whether an account can be connected with a code, with no token typed.
    pub(crate) fn has_codes(&self) -> bool {
        self.client.is_some()
    }

    fn start(&mut self, job: Job, request: Request) {
        // One thing is asked of GitHub at a time. A project that was being
        // opened when something else was asked is opened after it.
        if let Some(Job::Fetch(flow)) = self.job.take() {
            self.wanted.get_or_insert_with(|| flow.repository().clone());
        }
        self.later = None;
        self.job = Some(job);
        self.net.send(request);
    }

    /// Connects the account of the token that was typed.
    pub(crate) fn connect(&mut self) {
        let token = self.token.trim().to_owned();
        if token.is_empty() {
            return;
        }
        self.trouble = None;
        // What is not a token would not even go in a request.
        if !token.chars().all(|c| c.is_ascii_graphic()) {
            self.trouble = Some(Problem::Refused);
            return;
        }
        let request = who(&token);
        let grant = Grant {
            token,
            refresh: None,
            lasts: None,
        };
        self.start(Job::Who(grant), request);
    }

    /// Asks GitHub for a code to type there.
    pub(crate) fn ask_for_code(&mut self) {
        if let Some(client) = self.client {
            self.trouble = None;
            self.code = None;
            self.start(Job::Code, device::ask(client));
        }
    }

    /// Gives up on connecting.
    pub(crate) fn cancel(&mut self) {
        self.code = None;
        self.trouble = None;
        // A project being opened has nothing to do with connecting.
        if self.account.is_none() && !matches!(self.job, Some(Job::Fetch(_))) {
            self.job = None;
            self.later = None;
        }
    }

    /// Whether GitHub is being asked whose a token is, or for a code.
    pub(crate) fn is_connecting(&self) -> bool {
        matches!(self.job, Some(Job::Who(_) | Job::Code))
    }

    /// Forgets the account, on this computer. Nothing changes on GitHub.
    pub(crate) fn disconnect(&mut self) {
        self.forget(None);
    }

    fn forget(&mut self, why: Option<Problem>) {
        self.account = None;
        (self.keep)(None);
        self.job = None;
        self.later = None;
        self.code = None;
        self.trouble = why;
        self.failed = None;
        self.shelf.forget();
        self.leaving = None;
        self.retitled = None;
        self.chosen = None;
        self.drop_shot();
        self.token.clear();
    }

    /// Opens the project at an address, on a frame soon. It takes no
    /// account: what is public is read by anyone, with nothing signed.
    pub(crate) fn open(&mut self, address: &str) -> Result<(), Problem> {
        self.wanted = Some(Repository::parse(address)?);
        Ok(())
    }

    /// Saves at once a project that went back to one of its versions, by its
    /// name there when it is one of those.
    pub(crate) fn go_back(&mut self, project: &Project, version: Option<&str>, now: f64) {
        let of = |version: &str| (bare(project), version.to_owned());
        self.back = version.map(of);
        self.keep_it(project, now);
    }

    /// The project that is being opened, or is about to be.
    pub(crate) fn opening(&self) -> Option<&Repository> {
        match &self.job {
            Some(Job::Fetch(flow)) if self.wanted.is_none() => Some(flow.repository()),
            _ => self.wanted.as_ref(),
        }
    }

    /// What is being done to a published project, if anything is.
    pub(crate) fn doing(&self, at: &Repository) -> Option<Doing> {
        let is_it = |other: &Repository| {
            other.is_of(&at.owner) && other.name.eq_ignore_ascii_case(&at.name)
        };
        let renaming = match (&self.job, &self.retitled) {
            (Some(Job::Read(flow, _)), _) => Some(flow.repository()),
            (Some(Job::Rename(_, renaming)), _) => Some(&renaming.at),
            (_, Some((at, _))) => Some(at),
            _ => None,
        };
        if self.opening().is_some_and(is_it) {
            Some(Doing::Opening)
        } else if renaming.is_some_and(is_it) {
            Some(Doing::Renaming)
        } else if self.letting_go().is_some_and(is_it) {
            Some(Doing::Unlinking)
        } else {
            None
        }
    }

    /// The repository that is being let go of, or is about to be.
    fn letting_go(&self) -> Option<&Repository> {
        match &self.job {
            Some(Job::Release(flow)) => Some(flow.repository()),
            _ => self.leaving.as_ref(),
        }
    }

    /// Gives a project of the person's that is not on the bench another
    /// name: there, and to its repository.
    pub(crate) fn retitle(&mut self, at: Repository, name: &str) {
        self.retitled = Some((at, name.to_owned()));
    }

    /// Keeps what is on the bench on the person's GitHub though they did not
    /// build it: they asked.
    pub(crate) fn keep_it(&mut self, project: &Project, now: f64) {
        self.chosen = Some(bare(project));
        self.settle(project, now);
        self.send_now();
    }

    /// Lets a project go: its repository stays as it is, and stops being
    /// listed among the projects of Protobench. It is done on a frame soon,
    /// after whatever is being sent.
    pub(crate) fn release(&mut self, repository: Repository) {
        self.leaving = Some(repository);
    }

    /// The project was given another name on the bench. One that is on its
    /// way to GitHub is still the same project when it gets there.
    pub(crate) fn renamed(&mut self, old: &str, new: &str) {
        if let Some(Job::Publish(_, sent)) = &mut self.job
            && sent.name == old
        {
            new.clone_into(&mut sent.name);
        }
    }

    /// Whoever holds this can draw a picture of the bench, and gives one
    /// when it is waited for.
    pub(crate) fn draws(&mut self) {
        if matches!(self.shot, Shot::Never) {
            self.shot = Shot::No;
        }
    }

    /// A picture that was waited for, or came, is not wanted any more.
    fn drop_shot(&mut self) {
        if !matches!(self.shot, Shot::Never) {
            self.shot = Shot::No;
        }
    }

    /// Whether a picture of the bench is waited for, to go with the project.
    pub(crate) fn wants_picture(&self) -> bool {
        matches!(self.shot, Shot::Wanted(_))
    }

    /// The picture that was waited for: a PNG, or nothing when it could not
    /// be drawn.
    pub(crate) fn picture(&mut self, picture: Option<Vec<u8>>) {
        if self.wants_picture() {
            self.shot = Shot::Ready(picture);
        }
    }

    /// The picture that goes with the project this time, once that is
    /// known: none when the one that is there shows the same circuit.
    /// Pending while one is being drawn.
    fn shoot(&mut self, project: &Project, now: f64) -> Ready<Option<Vec<u8>>> {
        let at = project.repository.as_deref().unwrap_or_default();
        let is_there = self.pictured.as_ref().is_some_and(|(there, drawn)| {
            there.eq_ignore_ascii_case(at) && *drawn == bare(project)
        });
        match std::mem::replace(&mut self.shot, Shot::No) {
            Shot::Never => {
                self.shot = Shot::Never;
                Ready::Ready(None)
            }
            _ if is_there => Ready::Ready(None),
            Shot::No => {
                self.shot = Shot::Wanted(now);
                Ready::Pending
            }
            Shot::Wanted(since) if now - since < PATIENCE => {
                self.shot = Shot::Wanted(since);
                Ready::Pending
            }
            // It did not come: the project goes all the same.
            Shot::Wanted(_) => Ready::Ready(None),
            Shot::Ready(picture) => Ready::Ready(picture),
        }
    }

    /// The picture of a published project, asked for the first time it is
    /// wanted and kept after that.
    pub(crate) fn thumb(&mut self, at: &Repository) -> Thumb<'_> {
        self.shelf.thumb(at)
    }

    /// Whether the project on the bench is on its way, or goes at once.
    pub(crate) fn is_sending(&self) -> bool {
        matches!(self.job, Some(Job::Publish(..))) || self.owed.is_some() && self.hurry
    }

    /// Sends the project now, without waiting for the bench to be still.
    pub(crate) fn send_now(&mut self) {
        self.hurry = true;
        self.not_before = 0.0;
    }

    /// Takes note of a program that is in a repository, and of what it was
    /// made from.
    pub(crate) fn remember(
        &mut self,
        repository: &str,
        program: &[u16],
        source: Option<(String, String)>,
    ) {
        self.heard += 1;
        let repository = repository.to_lowercase();
        let before = self
            .programs
            .iter()
            .position(|k| k.repository == repository);
        if let Some(before) = before.map(|n| self.programs.remove(n)) {
            // What was there can come back to the bench with undo, and is
            // still made from what it was made from.
            self.came_with(&before.program, before.source);
        }
        self.programs.push(Known {
            repository,
            program: program.to_vec(),
            source,
        });
    }

    /// A project came to the bench from somewhere that is not GitHub, to be
    /// looked at: a link sent it, with its program and what that was made
    /// from. As one opened from a repository of someone else, it is nobody's
    /// to send until something is built on it.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn shown(
        &mut self,
        project: &Project,
        program: &[u16],
        source: Option<(String, String)>,
    ) {
        self.kept = Some(project.clone());
        self.kept_program = program.to_vec();
        self.came_with(program, source);
    }

    /// Takes note of what a program was made from, when that is known: the
    /// file beside the one it was read from, or what was built in the window.
    /// It goes to GitHub with the program.
    pub(crate) fn came_with(&mut self, program: &[u16], source: Option<(String, String)>) {
        let Some(source) = source else {
            return;
        };
        self.heard += 1;
        self.beside.retain(|(of, _)| of != program);
        self.beside.push((program.to_vec(), source));
        if self.beside.len() > MEMORY {
            self.beside.remove(0);
        }
    }

    fn known(&self, project: &Project) -> Option<&Known> {
        let repository = project.repository.as_ref()?.to_lowercase();
        self.programs.iter().find(|k| k.repository == repository)
    }

    /// The program of a project that came from GitHub.
    pub(crate) fn program_of(&self, project: &Project) -> Option<Vec<u16>> {
        self.known(project).map(|known| known.program.clone())
    }

    /// What the program of a project was made from, when that is known: the
    /// name of the file and its text. It is what the code panel shows, and
    /// what goes to GitHub.
    pub(crate) fn source_of(&self, project: &Project, program: &[u16]) -> Option<(String, String)> {
        let known = self.known(project).filter(|k| k.program == program);
        let beside = self.beside.iter().find(|(of, _)| of == program);
        let known = known.and_then(|known| known.source.clone());
        known
            .or_else(|| beside.map(|(_, source)| source.clone()))
            .or_else(|| {
                // A program of the same name is not always the same program.
                let name = &project.firmware;
                let comes_with = Opened::program_called(name).as_deref() == Some(program);
                Opened::source_called(name).filter(|_| comes_with)
            })
    }

    /// The project with all that makes it run, as it goes to GitHub, and what
    /// its program was made from: the name of the file and its text.
    pub(crate) fn work(
        &self,
        project: &Project,
        program: &[u16],
    ) -> (Work, Option<(String, String)>) {
        let mut project = project.clone();
        let source = self.source_of(&project, program);
        project.source = source.as_ref().map(|(name, _)| name.clone());
        let work = Work {
            project,
            program: program.to_vec(),
            source: source.as_ref().map(|(_, text)| text.clone()),
            picture: None,
        };
        (work, source)
    }

    /// How the project on the bench stands with GitHub.
    pub(crate) fn standing(&self, project: &Project) -> Standing {
        let login = self.account.as_ref().map(|account| account.login.as_str());
        let at = project.repository.as_deref();
        let at = at.and_then(|text| Repository::parse(text).ok());
        let theirs = at.clone().filter(|at| login.is_none_or(|l| !at.is_of(l)));
        let is_it = |leaving: &Repository| {
            at.as_ref()
                .is_some_and(|at| at.to_string().eq_ignore_ascii_case(&leaving.to_string()))
        };
        if self.letting_go().is_some_and(is_it) {
            return Standing::Leaving;
        }
        match (&self.job, &self.failed, self.owed.is_some(), at) {
            (Some(Job::Publish(..)), ..) => Standing::Sending,
            _ if project.apart || is_trial(project) => Standing::Apart,
            (_, Some(problem), true, _) => Standing::Failed(problem.clone()),
            (_, _, true, _) => Standing::Owed,
            (_, _, false, Some(at)) if theirs.is_none() => Standing::Kept(at),
            (_, _, false, Some(_)) => theirs.map_or(Standing::Nothing, Standing::Theirs),
            (_, _, false, None) => Standing::Nothing,
        }
    }

    /// Whether there is something to do on a later frame, with nobody moving
    /// anything.
    pub(crate) fn wants_frames(&self) -> bool {
        self.job.is_some()
            || self.code.is_some()
            || self.wanted.is_some()
            || self.shelf.is_reading()
            || self.account.is_some()
                && (self.leaving.is_some() || self.retitled.is_some() || self.shelf.has_wanted())
            || self.account.is_some() && self.owed.is_some() && self.not_before.is_finite()
    }

    /// A frame went by: `now` is the time of the window, in seconds, and
    /// `clock` the time of the world, in seconds since 1970.
    pub(crate) fn frame(
        &mut self,
        now: f64,
        clock: u64,
        project: &Project,
        program: &[u16],
    ) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(answer) = self.net.take()
            && let Some(job) = self.job.take()
        {
            self.answered(job, answer, now, clock, &mut events);
        }
        if self.later.as_ref().is_some_and(|(at, _)| now >= *at)
            && let Some((_, request)) = self.later.take()
        {
            self.net.send(request);
        }
        self.shelf.gather();
        if self.seen.as_ref() != Some(project) || self.ran != program {
            self.seen = Some(project.clone());
            self.ran = program.to_vec();
            self.changed = now;
            // A picture that was being drawn was of the bench as it was.
            self.drop_shot();
            self.settle(project, now);
        }
        if self.code.as_ref().is_some_and(|code| now >= code.until) {
            self.code = None;
            self.trouble = Some(Problem::Expired);
            if matches!(self.job, Some(Job::Poll)) {
                self.job = None;
            }
        }
        if self.job.is_some() {
            return events;
        }
        let Some(account) = self.account.clone() else {
            if let Some(repository) = self.wanted.take() {
                // Nobody is connected, and nobody has to be to look.
                let mut flow = Fetch::new(repository, None);
                let first = flow.start();
                self.start(Job::Fetch(Box::new(flow)), first);
            } else if let (Some(client), Some(waiting)) = (self.client, &mut self.code)
                && now >= waiting.next
            {
                waiting.next = now + waiting.interval;
                let request = device::poll(client, &waiting.code);
                self.start(Job::Poll, request);
            }
            return events;
        };
        if account.is_stale(clock) {
            match (self.client, &account.refresh) {
                (Some(client), Some(refresh)) if !self.renewed => {
                    self.start(Job::Refresh, device::refresh(client, refresh));
                }
                _ => self.forget(Some(Problem::Refused)),
            }
            return events;
        }
        if let Some(repository) = self.leaving.take() {
            let mut flow = Release::new(&account, repository);
            let first = flow.start();
            self.start(Job::Release(Box::new(flow)), first);
            return events;
        }
        if let Some(repository) = self.wanted.take() {
            let mut flow = Fetch::new(repository, Some(&account));
            let first = flow.start();
            self.start(Job::Fetch(Box::new(flow)), first);
            return events;
        }
        if let Some((repository, name)) = self.retitled.take() {
            let mut flow = Fetch::new(repository, Some(&account));
            let first = flow.start();
            self.start(Job::Read(Box::new(flow), name), first);
            return events;
        }
        if let Some(search) = self.shelf.next(&account.login) {
            let request = explore(Some(&account), &search);
            self.start(Job::Explore, request);
            return events;
        }
        let Some(since) = self.owed else {
            self.hurry = false;
            return events;
        };
        let is_time = self.hurry || now - self.changed >= QUIET || now - since >= LONGEST;
        if is_time && now >= self.not_before {
            // The picture of the bench goes with it, when the circuit is not
            // the one in the picture that is there.
            let Ready::Ready(picture) = self.shoot(project, now) else {
                return events;
            };
            self.hurry = false;
            let (mut work, source) = self.work(project, program);
            let sent = Sent {
                from: work.project.repository.clone(),
                name: project.name.clone(),
                program: program.to_vec(),
                source,
                drawn: picture.is_some().then(|| bare(project)),
            };
            work.picture = picture;
            let mut flow = self.publication(&account, work);
            if let Some((_, version)) = self.back.take().filter(|(of, _)| *of == bare(project)) {
                flow = flow.told_back_to(&version);
            }
            let first = flow.start();
            self.start(Job::Publish(Box::new(flow), Box::new(sent)), first);
        }
        events
    }

    /// Works out again whether the bench has something GitHub does not.
    fn settle(&mut self, project: &Project, now: f64) {
        let there = self.kept.as_ref().map(design);
        // The same circuit with another program is not what is there.
        let rebuilt = self.kept_program != self.ran;
        // One that was let go is kept nowhere until the person asks.
        // One nobody built is kept when they ask for that, once.
        if self
            .chosen
            .as_ref()
            .is_some_and(|chosen| *chosen != bare(project))
        {
            self.chosen = None;
        }
        let is_chosen = self.chosen.is_some();
        let goes = !project.apart && !is_trial(project);
        let is_kept = goes && (is_chosen || is_own(project, &self.ran));
        if is_kept && (is_chosen || there != Some(design(project)) || rebuilt) {
            self.owed.get_or_insert(now);
        } else {
            self.owed = None;
            self.failed = None;
        }
    }

    /// The account stopped being taken: with something to renew it with, that
    /// is tried once; with nothing, it has to be connected again.
    fn refused(&mut self) {
        let renews = self.client.is_some() && !self.renewed;
        match &mut self.account {
            Some(account) if renews && account.refresh.is_some() => account.expires = Some(0),
            _ => self.forget(Some(Problem::Refused)),
        }
    }

    fn answered(
        &mut self,
        job: Job,
        answer: Result<Response, String>,
        now: f64,
        clock: u64,
        events: &mut Vec<Event>,
    ) {
        let answer = answer.map_err(Problem::Offline);
        match job {
            Job::Who(grant) => match answer.and_then(|answer| read_who(&answer)) {
                Ok(login) => {
                    let account = Account {
                        login: login.clone(),
                        token: grant.token,
                        refresh: grant.refresh,
                        expires: grant.lasts.map(|lasts| clock.saturating_add(lasts)),
                    };
                    (self.keep)(Some(&account));
                    self.account = Some(account);
                    self.token.clear();
                    self.code = None;
                    self.trouble = None;
                    self.renewed = false;
                    events.push(Event::Connected(login));
                }
                Err(problem) => {
                    self.code = None;
                    self.trouble = Some(problem);
                }
            },
            Job::Code => match answer.and_then(|answer| device::read_code(&answer)) {
                Ok(code) => {
                    let interval = f64::from(code.interval);
                    self.code = Some(Waiting {
                        until: now + f64::from(code.lasts),
                        next: now + interval,
                        interval,
                        code,
                    });
                }
                Err(problem) => self.trouble = Some(problem),
            },
            Job::Poll => match answer.and_then(|answer| device::read_poll(&answer)) {
                // Not typed yet. With no network it is asked again, at its pace.
                Ok(Poll::Pending) | Err(Problem::Offline(_)) => {}
                Ok(Poll::SlowDown) => {
                    if let Some(waiting) = &mut self.code {
                        waiting.interval += 5.0;
                        waiting.next = now + waiting.interval;
                    }
                }
                Ok(Poll::Granted(grant)) => {
                    let request = who(&grant.token);
                    self.start(Job::Who(grant), request);
                }
                Err(problem) => {
                    self.code = None;
                    self.trouble = Some(problem);
                }
            },
            Job::Refresh => match answer.and_then(|answer| device::read_poll(&answer)) {
                Ok(Poll::Granted(grant)) => {
                    if let Some(account) = &mut self.account {
                        account.token = grant.token;
                        account.refresh = grant.refresh.or(account.refresh.take());
                        account.expires = grant.lasts.map(|lasts| clock.saturating_add(lasts));
                        (self.keep)(Some(account));
                    }
                    self.renewed = true;
                }
                // No network is no reason to forget who it was.
                Err(Problem::Offline(why)) => self.fail(Problem::Offline(why), now, events),
                _ => self.forget(Some(Problem::Refused)),
            },
            Job::Publish(mut flow, sent) => match answer.and_then(|answer| flow.answer(&answer)) {
                Ok(Step::Send(request)) => self.start(Job::Publish(flow, sent), request),
                Ok(Step::Wait(seconds, request)) => {
                    self.job = Some(Job::Publish(flow, sent));
                    self.later = Some((now + f64::from(seconds), request));
                }
                Ok(Step::Done(published)) => {
                    self.renewed = false;
                    self.failed = None;
                    self.owed = None;
                    self.chosen = None;
                    self.kept = Some(published.project.clone());
                    self.kept_program.clone_from(&sent.program);
                    let at = published.repository.to_string();
                    self.remember(&at, &sent.program, sent.source);
                    if let Some(seen) = self.seen.clone() {
                        self.settle(&seen, now);
                    }
                    let (there, from) = (&published.repository, sent.from.as_deref());
                    self.shelf.put(there, &published.project, from, clock);
                    if let Some(drawn) = sent.drawn.filter(|_| published.pictured) {
                        // The one a list showed is not the one that is there.
                        self.shelf.drop_picture(&at);
                        self.pictured = Some((at.clone(), drawn));
                    } else if let (Some((there, _)), Some(from)) = (&mut self.pictured, &sent.from)
                        && there.eq_ignore_ascii_case(from)
                    {
                        // The picture went along to the new address.
                        there.clone_from(&at);
                    }
                    self.rename.clone_from(&published.rename);
                    let (from, name) = (sent.from, sent.name);
                    events.push(Event::Published {
                        published,
                        from,
                        name,
                    });
                }
                Err(problem) => self.fail(problem, now, events),
            },
            Job::Fetch(mut flow) => match answer.and_then(|answer| flow.answer(&answer)) {
                Ok(Step::Send(request) | Step::Wait(_, request)) => {
                    self.start(Job::Fetch(flow), request);
                }
                Ok(Step::Done(fetched)) => {
                    self.renewed = false;
                    self.rename = None;
                    self.kept = Some(fetched.project.clone());
                    self.kept_program.clone_from(&fetched.program);
                    let source = fetched.project.source.clone().zip(fetched.source.clone());
                    if let Some(at) = &fetched.project.repository {
                        self.remember(&at.clone(), &fetched.program, source);
                    }
                    events.push(Event::Opened(fetched));
                }
                Err(Problem::Refused) => self.refused(),
                Err(problem) => events.push(Event::Trouble(problem)),
            },
            Job::Explore => match answer.and_then(|answer| read_found(&answer)) {
                Err(Problem::Refused) => {
                    // It is asked again once the account is good again.
                    self.shelf.unanswered();
                    self.refused();
                }
                listing => self.shelf.answered(listing),
            },
            Job::Release(mut flow) => match answer.and_then(|answer| flow.answer(&answer)) {
                Ok(Step::Send(request) | Step::Wait(_, request)) => {
                    self.start(Job::Release(flow), request);
                }
                Ok(Step::Done(repository)) => {
                    self.renewed = false;
                    let key = repository.to_string().to_lowercase();
                    self.let_go(&key);
                    events.push(Event::Released(repository));
                }
                Err(Problem::Refused) => self.refused(),
                // Nothing was forgotten: it is said, and can be asked again.
                Err(problem) => events.push(Event::Trouble(problem)),
            },
            Job::Read(mut flow, name) => match answer.and_then(|answer| flow.answer(&answer)) {
                Ok(Step::Send(request) | Step::Wait(_, request)) => {
                    self.start(Job::Read(flow, name), request);
                }
                Ok(Step::Done(fetched)) => {
                    let Some(account) = self.account.clone() else {
                        return;
                    };
                    let mut project = fetched.project;
                    project.name = name;
                    let renaming = Renaming {
                        at: flow.repository().clone(),
                        program: fetched.program.clone(),
                        source: project.source.clone().zip(fetched.source.clone()),
                    };
                    let work = Work {
                        project,
                        program: fetched.program,
                        source: fetched.source,
                        // The bench is the same, and so is its picture.
                        picture: None,
                    };
                    let mut flow = self.publication(&account, work);
                    let first = flow.start();
                    self.start(Job::Rename(Box::new(flow), Box::new(renaming)), first);
                }
                Err(Problem::Refused) => self.refused(),
                Err(problem) => events.push(Event::Trouble(problem)),
            },
            Job::Rename(mut flow, renaming) => {
                match answer.and_then(|answer| flow.answer(&answer)) {
                    Ok(Step::Send(request)) => self.start(Job::Rename(flow, renaming), request),
                    Ok(Step::Wait(seconds, request)) => {
                        self.job = Some(Job::Rename(flow, renaming));
                        self.later = Some((now + f64::from(seconds), request));
                    }
                    Ok(Step::Done(published)) => {
                        self.renewed = false;
                        let from = renaming.at.to_string();
                        let there = &published.repository;
                        self.remember(&there.to_string(), &renaming.program, renaming.source);
                        let project = &published.project;
                        self.shelf.put(there, project, Some(&from), clock);
                        events.push(Event::Renamed { published, from });
                    }
                    Err(Problem::Refused) => self.refused(),
                    Err(problem) => {
                        if let Problem::Gone(at) = &problem {
                            self.shelf.hide(at);
                        }
                        events.push(Event::Trouble(problem));
                    }
                }
            }
        }
    }

    /// Forgets what is known of a repository that is not the project's any
    /// more: what was kept there is not what the bench is compared with.
    fn let_go(&mut self, key: &str) {
        let names = |project: &Project| {
            let at = project.repository.as_deref();
            at.is_some_and(|at| at.eq_ignore_ascii_case(key))
        };
        if self.kept.as_ref().is_some_and(names) {
            self.kept = None;
            self.kept_program.clear();
        }
        self.pictured = self
            .pictured
            .take()
            .filter(|(at, _)| !at.eq_ignore_ascii_case(key));
        self.shelf.hide(key);
        // What the bench owes is its own, when something else is on it.
        if self.seen.as_ref().is_some_and(names) {
            self.owed = None;
            self.failed = None;
            self.rename = None;
        }
    }

    /// Sending did not work: it is tried again later, and said once.
    fn fail(&mut self, problem: Problem, now: f64, events: &mut Vec<Event>) {
        if problem == Problem::Refused {
            self.refused();
            return;
        }
        if let Problem::Gone(at) = problem {
            // Its owner took it away on GitHub. It is said once and not
            // tried again: the window lets the project go.
            self.let_go(&at);
            events.push(Event::Gone(at));
            return;
        }
        self.not_before = match problem {
            Problem::Busy(_) => now + CALM,
            // Trying again changes nothing until the person does something.
            Problem::NotAllowed | Problem::NoName(_) | Problem::NotAProject(_) => f64::INFINITY,
            _ => now + AGAIN,
        };
        // Asked to wait again, until another moment, is the same trouble.
        let is_same = |failed: &Problem| {
            matches!((failed, &problem), (Problem::Busy(_), Problem::Busy(_))) || *failed == problem
        };
        if !self.failed.as_ref().is_some_and(is_same) {
            events.push(Event::Trouble(problem.clone()));
        }
        self.failed = Some(problem);
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use protobench_project::{Kind, Part, Terminal};
    use protobench_publish::{PROJECT, fake::GitHub};

    use super::*;
    use crate::{
        SOURCES,
        gallery::{Card, Sort, Whose},
        net::pretend::Pretend,
    };

    thread_local! {
        /// Every account that was kept for the next time, and every time it
        /// was forgotten.
        static KEPT: RefCell<Vec<Option<Account>>> = const { RefCell::new(Vec::new()) };
    }

    fn keep(account: Option<&Account>) {
        KEPT.with(|kept| kept.borrow_mut().push(account.cloned()));
    }

    fn kept() -> Vec<Option<Account>> {
        KEPT.with(|kept| kept.borrow().clone())
    }

    /// What the window does when a picture of the bench is waited for.
    enum Camera {
        /// It never answers.
        Silent,
        /// It says it could not draw one.
        Blind,
        Takes(Vec<u8>),
    }

    /// A window that is only its dealings with GitHub, and the world it is in.
    struct World {
        github: Rc<RefCell<GitHub>>,
        offline: Rc<RefCell<bool>>,
        driver: Github,
        now: f64,
        clock: u64,
        bench: Opened,
        events: Vec<Event>,
        /// What the window answers when a picture of the bench is waited
        /// for.
        camera: Camera,
        /// How many pictures were taken.
        shots: u32,
    }

    impl World {
        fn new(client: Option<&'static str>) -> Self {
            let github = Rc::new(RefCell::new(GitHub::new()));
            let offline = Rc::new(RefCell::new(false));
            let net = Pretend::on(&github, &offline);
            Self {
                driver: Github::new(Box::new(net), None, client, keep),
                github,
                offline,
                now: 0.0,
                clock: 1_800_000_000,
                bench: Opened::blink().unwrap(),
                events: Vec::new(),
                camera: Camera::Silent,
                shots: 0,
            }
        }

        /// One with `ada` connected.
        fn connected() -> Self {
            let mut world = Self::new(None);
            world.connect("ada");
            world
        }

        fn connect(&mut self, login: &str) {
            self.driver.token = self.github.borrow_mut().connect(login);
            self.driver.connect();
            self.pass(1.0);
        }

        /// Time goes by, a frame every half second.
        // A test passes a few thousand seconds at most.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        fn pass(&mut self, seconds: f64) {
            let frames = (seconds * 2.0).ceil().max(1.0);
            for _ in 0..frames as u32 {
                self.now += 0.5;
                if self.driver.wants_picture() {
                    let picture = match &self.camera {
                        Camera::Silent => None,
                        Camera::Blind => Some(None),
                        Camera::Takes(picture) => Some(Some(picture.clone())),
                    };
                    if let Some(picture) = picture {
                        self.shots += 1;
                        self.driver.picture(picture);
                    }
                }
                let (project, program) = (&self.bench.project, &self.bench.program);
                let events = self.driver.frame(self.now, self.clock, project, program);
                for event in &events {
                    // What the window does with it.
                    let bench = &mut self.bench.project;
                    match event {
                        Event::Published {
                            published,
                            from,
                            name,
                        } if bench.name == *name && bench.repository == *from => {
                            let at = published.repository.to_string();
                            bench.repository = Some(at);
                            bench.source.clone_from(&published.project.source);
                        }
                        Event::Released(at) if bench.repository == Some(at.to_string()) => {
                            (bench.repository, bench.apart) = (None, true);
                        }
                        Event::Gone(at) if bench.repository.as_ref() == Some(at) => {
                            (bench.repository, bench.apart) = (None, true);
                        }
                        Event::Opened(fetched) => {
                            self.bench = Opened {
                                project: fetched.project.clone(),
                                program: fetched.program.clone(),
                            };
                        }
                        _ => {}
                    }
                }
                self.events.extend(events);
            }
            self.clock += seconds as u64;
        }

        /// The person gives the project another name.
        fn rename(&mut self, name: &str) {
            let old = std::mem::replace(&mut self.bench.project.name, name.to_owned());
            self.driver.renamed(&old, name);
        }

        /// The person asks for a project that was apart to be kept again.
        fn keep_again(&mut self) {
            self.bench.project.apart = false;
            self.driver.send_now();
        }

        /// What happened, by name, less what went wrong.
        fn happened(&self) -> Vec<String> {
            let name = |event: &Event| match event {
                Event::Connected(login) => format!("connected {login}"),
                Event::Published { published, .. } => format!("published {}", published.repository),
                Event::Opened(_) => "opened".to_owned(),
                Event::Renamed { published, from } => {
                    format!("renamed {from} to {}", published.repository)
                }
                Event::Released(at) => format!("released {at}"),
                Event::Gone(at) => format!("gone {at}"),
                Event::Trouble(_) => "trouble".to_owned(),
            };
            self.events.iter().map(name).collect()
        }

        /// One line to read other projects by.
        fn add_line(&mut self) {
            let line = Pretend::on(&self.github, &self.offline);
            self.driver.show_pictures(Box::new(line));
        }

        /// The projects of a list, by their addresses, asked for again.
        fn listed(&mut self, whose: Whose) -> Vec<String> {
            let key = self.driver.shelf.key(whose, "", Sort::Recent);
            self.driver.shelf.show(whose);
            self.driver.shelf.refresh(&key);
            self.pass(4.0);
            let view = self.driver.shelf.view(whose, "", Sort::Recent);
            assert_eq!((view.problem, view.unread), (None, 0));
            let cards = view.cards.iter();
            let name = |card: &Card| card.found.repository.to_string();
            cards.map(name).collect()
        }

        fn topics(&self, repository: &str) -> Vec<String> {
            self.github.borrow().topics(repository).to_vec()
        }

        fn kept_name(&self, repository: &str) -> String {
            let github = self.github.borrow();
            let files = github.files(repository).unwrap();
            Project::read(&files[PROJECT]).unwrap().name
        }

        fn picture(&self, repository: &str) -> Option<Vec<u8>> {
            let github = self.github.borrow();
            let picture = github.bytes(repository, protobench_publish::PREVIEW);
            picture.map(<[u8]>::to_vec)
        }

        /// The person puts one more resistor on the bench.
        fn build(&mut self) {
            let n = self.bench.project.parts.len();
            // Row after row, two holes each.
            let row = ["j", "i", "h", "g"][n / 10 % 4];
            let hole = |column: usize| Terminal::parse(&format!("{row}{column}")).unwrap();
            self.bench.project.parts.push(Part {
                id: format!("R{}", n + 10),
                kind: Kind::ours("resistor").with("ohms", 1e3),
                legs: vec![hole(2 * (n % 10) + 1), hole(2 * (n % 10) + 2)],
                stand: None,
                turn: 0,
                name: None,
                locked: false,
                notes: Vec::new(),
                card: std::collections::BTreeMap::new(),
            });
        }

        fn repositories(&self) -> Vec<String> {
            let github = self.github.borrow();
            github
                .repositories()
                .into_iter()
                .map(str::to_owned)
                .collect()
        }

        fn commits(&self, repository: &str) -> usize {
            self.github.borrow().history(repository).len()
        }

        fn standing(&self) -> Standing {
            self.driver.standing(&self.bench.project)
        }

        fn troubles(&self) -> Vec<&Problem> {
            let mut troubles = Vec::new();
            for event in &self.events {
                if let Event::Trouble(problem) = event {
                    troubles.push(problem);
                }
            }
            troubles
        }
    }

    fn at(text: &str) -> Repository {
        Repository::parse(text).unwrap()
    }

    #[test]
    fn an_account_is_connected_with_a_token() {
        let mut world = World::new(None);
        assert!(!world.driver.has_codes());
        // One GitHub does not know, and one that is not even a token.
        for wrong in ["ghp_wrong", "two words", "ação"] {
            world.driver.token = wrong.to_owned();
            world.driver.connect();
            world.pass(1.0);
            assert_eq!(world.driver.account, None, "{wrong}");
            assert_eq!(world.driver.trouble, Some(Problem::Refused), "{wrong}");
        }
        assert_eq!(kept(), []);

        let token = world.github.borrow_mut().connect("ada");
        world.driver.token = format!("  {token}\n");
        world.driver.connect();
        assert!(world.driver.is_connecting());
        world.pass(1.0);
        let account = world.driver.account.clone().unwrap();
        assert_eq!((account.login.as_str(), &account.token), ("ada", &token));
        assert_eq!(account.expires, None);
        assert_eq!(kept(), [Some(account)]);
        // What was typed does not stay around.
        assert_eq!(world.driver.token, "");
        assert_eq!(world.driver.trouble, None);
        assert!(matches!(&world.events[..], [Event::Connected(login)] if login == "ada"));

        world.driver.disconnect();
        assert_eq!(world.driver.account, None);
        assert_eq!(kept().last(), Some(&None));
    }

    #[test]
    fn an_account_is_connected_with_a_code() {
        let mut world = World::new(Some("Iv1.protobench"));
        assert!(world.driver.has_codes());
        world.driver.ask_for_code();
        world.pass(1.0);
        let shown = world.driver.code.as_ref().unwrap().code.clone();
        assert_eq!(shown.user, "WDJB-MJHT");
        assert_eq!(shown.page, "https://github.com/login/device");

        // GitHub is asked every five seconds, as it said, and no more often.
        world.github.borrow_mut().asked.clear();
        world.pass(21.0);
        assert_eq!(world.github.borrow().asked.len(), 4);
        assert_eq!(world.driver.account, None);

        world.github.borrow_mut().approve("ada");
        world.pass(6.0);
        let account = world.driver.account.clone().unwrap();
        assert_eq!(account.login, "ada");
        assert!(world.driver.code.is_none());
        assert_eq!(kept(), [Some(account)]);
    }

    #[test]
    fn a_code_that_is_not_typed_runs_out() {
        let mut world = World::new(Some("Iv1.protobench"));
        world.driver.ask_for_code();
        world.pass(1.0);
        // With no network meanwhile, it keeps asking.
        *world.offline.borrow_mut() = true;
        world.pass(30.0);
        assert!(world.driver.code.is_some());
        *world.offline.borrow_mut() = false;
        world.pass(880.0);
        assert!(world.driver.code.is_none());
        assert_eq!(world.driver.trouble, Some(Problem::Expired));
        assert!(!world.driver.wants_frames());

        // And one the person gives up on is not asked about again.
        world.driver.ask_for_code();
        world.pass(1.0);
        world.driver.cancel();
        world.github.borrow_mut().asked.clear();
        world.pass(30.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
        assert_eq!(world.driver.trouble, None);
    }

    #[test]
    fn an_example_as_it_comes_is_not_published() {
        let mut world = World::connected();
        world.pass(600.0);
        assert_eq!(world.standing(), Standing::Nothing);
        // Playing with it is not building: a switch flipped, a knob turned.
        world.bench.project.name = "Pisca com botão".to_owned();
        world.bench.project.parts.push(Part {
            id: "S1".to_owned(),
            kind: Kind::ours("switch").with("closed", 0.0),
            legs: vec![
                Terminal::parse("j1").unwrap(),
                Terminal::parse("j2").unwrap(),
            ],
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
            card: std::collections::BTreeMap::new(),
        });
        world.pass(600.0);
        let n = world.bench.project.parts.len() - 1;
        world.bench.project.parts[n].kind = Kind::ours("switch").with("closed", 1.0);
        world.pass(600.0);
        // The switch was built, so that went. Flipping it sent nothing more.
        assert_eq!(world.repositories(), ["ada/pisca-com-botao"]);
        assert_eq!(world.commits("ada/pisca-com-botao"), 2);

        // Nor is an empty bench, or any example by another name.
        let mut world = World::connected();
        world.bench.project = Project::empty("Untitled", "blink.hex");
        world.pass(600.0);
        for example in &EXAMPLES {
            world.bench.project = Project::read(example.project).unwrap();
            world.bench.project.name = example.name[1].to_owned();
            world.bench.program = Opened::program_called(example.firmware).unwrap();
            world.pass(200.0);
        }
        // Nor a new project, whose program does nothing yet, or a bench
        // with nothing on it and a program that jumps to itself.
        world.bench.project = Project::empty("Untitled", crate::code::START);
        world.bench.program = Opened::program_called(crate::code::START).unwrap();
        world.pass(600.0);
        world.bench.project.firmware = "bench.hex".to_owned();
        world.bench.program = protobench_engine_avr::parse_hex(IDLE).unwrap();
        world.pass(600.0);
        assert_eq!(world.repositories(), [""; 0]);
        assert!(!world.driver.wants_frames());
    }

    #[test]
    fn a_program_made_here_makes_a_project_ones_own() {
        // An example as it comes, with another program built for it.
        let mut world = World::connected();
        let source = |text: &str| Some(("blink.c".to_owned(), text.to_owned()));
        let before = world.bench.program.clone();
        world.bench.program = vec![0x0000, 0xCFFF];
        let text = "int main(void) { for (;;) {} }";
        world.driver.came_with(&world.bench.program, source(text));
        world.pass(QUIET + 8.0);
        let at = "ada/blink-with-a-button";
        assert_eq!(world.repositories(), [at]);
        assert_eq!(world.github.borrow().files(at).unwrap()["blink.c"], text);

        // Another is built, and that goes too. Undo puts back the first
        // one, then the one it came with: each is still known by what it
        // was made from.
        let built = world.bench.program.clone();
        world.bench.program = vec![0x0001, 0xCFFF];
        let again = "int main(void) { for (;;); }";
        world.driver.came_with(&world.bench.program, source(again));
        world.pass(QUIET + 8.0);
        assert_eq!(world.github.borrow().files(at).unwrap()["blink.c"], again);
        let project = &world.bench.project;
        assert_eq!(world.driver.source_of(project, &built), source(text));
        let comes = world.driver.source_of(project, &before);
        assert_eq!(comes, Opened::source_called("blink.hex"));
        assert!(comes.unwrap().1.contains("PORTB |= 1 << PB0"));
        assert_eq!(world.driver.source_of(project, &[1, 2, 3]), None);

        // A bench with nothing on it but a program someone wrote.
        let mut world = World::connected();
        world.bench.project = Project::empty("Only code", crate::code::START);
        world.bench.program = vec![0x0000, 0xCFFF];
        let program = ("program.c".to_owned(), text.to_owned());
        world.driver.came_with(&world.bench.program, Some(program));
        world.pass(QUIET + 8.0);
        assert_eq!(world.repositories(), ["ada/only-code"]);
        let github = world.github.borrow();
        assert_eq!(github.files("ada/only-code").unwrap()["program.c"], text);
    }

    #[test]
    fn a_project_of_ones_own_goes_to_github_by_itself() {
        let mut world = World::connected();
        world.bench.project.name = "Meu pisca".to_owned();
        world.build();
        world.pass(1.0);
        assert_eq!(world.standing(), Standing::Owed);
        assert!(world.driver.wants_frames());
        // Not while it is still being built.
        world.pass(QUIET - 2.0);
        assert_eq!(world.repositories(), [""; 0]);
        world.pass(3.0);
        assert_eq!(world.standing(), Standing::Sending);
        world.pass(8.0);
        assert_eq!(world.repositories(), ["ada/meu-pisca"]);
        assert_eq!(world.standing(), Standing::Kept(at("ada/meu-pisca")));
        assert_eq!(world.bench.project.source.as_deref(), Some("blink.c"));
        {
            let github = world.github.borrow();
            let files = github.files("ada/meu-pisca").unwrap();
            let there = Project::read(&files[PROJECT]).unwrap();
            assert_eq!(there, world.bench.project);
            assert!(files["blink.c"].contains("int main"));
        }
        assert!(!world.driver.wants_frames());

        // It changes: the same repository, one more commit.
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), ["ada/meu-pisca"]);
        assert_eq!(world.commits("ada/meu-pisca"), 3);
        // And left alone, nothing more is asked of GitHub.
        world.github.borrow_mut().asked.clear();
        world.pass(3_600.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
    }

    /// A sketch goes with the program it made, as a program in C does: by
    /// the name it has beside the project.
    #[test]
    fn a_sketch_goes_with_the_program_it_made() {
        let mut world = World::connected();
        world.bench.project.name = "Lamp".to_owned();
        world.bench.project.firmware = "lamp.hex".to_owned();
        world.build();
        world.bench.program = vec![0xCFFF];
        let sketch = "void setup() {}\nvoid loop() {}\n";
        let source = Some(("lamp.ino".to_owned(), sketch.to_owned()));
        world.driver.came_with(&world.bench.program, source);
        world.pass(QUIET + 8.0);
        assert_eq!(world.standing(), Standing::Kept(at("ada/lamp")));
        assert_eq!(world.bench.project.source.as_deref(), Some("lamp.ino"));
        let github = world.github.borrow();
        let files = github.files("ada/lamp").unwrap();
        assert_eq!(files["lamp.ino"], sketch);
        assert!(!files.contains_key("lamp.c"));
    }

    #[test]
    fn a_program_built_again_goes_with_what_it_was_made_from() {
        let mut world = World::connected();
        world.bench.project.name = "Lamp".to_owned();
        world.bench.project.firmware = "lamp.hex".to_owned();
        world.build();
        // It came from a file, with what the program was made from beside it.
        world.bench.program = vec![0xCFFF];
        let source = |text: &str| Some(("lamp.c".to_owned(), text.to_owned()));
        world
            .driver
            .came_with(&world.bench.program, source("int main(void) { for (;;); }"));
        world.pass(QUIET + 8.0);
        assert_eq!(world.standing(), Standing::Kept(at("ada/lamp")));
        assert_eq!(world.bench.project.source.as_deref(), Some("lamp.c"));
        let commits = world.commits("ada/lamp");
        {
            let github = world.github.borrow();
            let files = github.files("ada/lamp").unwrap();
            assert!(files["lamp.c"].contains("for (;;)"));
        }

        // The file is written again with the same circuit and another
        // program: that goes too, to the same repository.
        world.bench.program = vec![0x0000, 0xCFFF];
        world.driver.remember(
            "ada/lamp",
            &world.bench.program,
            source("int main(void) {}"),
        );
        world.pass(1.0);
        assert_eq!(world.standing(), Standing::Owed);
        world.pass(QUIET + 8.0);
        assert_eq!(world.standing(), Standing::Kept(at("ada/lamp")));
        assert_eq!(world.repositories(), ["ada/lamp"]);
        assert!(world.commits("ada/lamp") > commits);
        let github = world.github.borrow();
        let files = github.files("ada/lamp").unwrap();
        assert_eq!(files["lamp.c"], "int main(void) {}");
        assert_eq!(
            files["lamp.hex"],
            protobench_publish::write_hex(&world.bench.program)
        );
    }

    #[test]
    fn every_program_that_comes_with_it_has_what_it_was_made_from() {
        for example in &EXAMPLES {
            let found = SOURCES.iter().find(|(name, _)| *name == example.firmware);
            assert!(found.is_some(), "{}", example.firmware);
        }
    }

    #[test]
    fn a_bench_that_never_stops_is_sent_anyway() {
        let mut world = World::connected();
        for _ in 0..14 {
            world.build();
            world.pass(QUIET / 2.0);
            assert!(world.repositories().len() <= 1);
        }
        // More than two minutes of building went by.
        assert_eq!(world.repositories(), ["ada/blink-with-a-button"]);
    }

    #[test]
    fn it_can_be_sent_at_once() {
        let mut world = World::connected();
        world.build();
        world.pass(1.0);
        world.driver.send_now();
        world.pass(4.0);
        assert_eq!(world.repositories(), ["ada/blink-with-a-button"]);
    }

    #[test]
    fn with_no_network_it_is_sent_when_there_is_one() {
        let mut world = World::connected();
        *world.offline.borrow_mut() = true;
        world.build();
        world.pass(QUIET + 300.0);
        assert!(matches!(
            world.standing(),
            Standing::Failed(Problem::Offline(_))
        ));
        // It was said once, not every time it was tried.
        assert_eq!(world.troubles().len(), 1);
        assert!(world.driver.account.is_some());

        *world.offline.borrow_mut() = false;
        world.pass(AGAIN + 4.0);
        assert_eq!(world.repositories(), ["ada/blink-with-a-button"]);
        assert!(matches!(world.standing(), Standing::Kept(_)));
    }

    #[test]
    fn when_github_asks_to_wait_it_waits() {
        let mut world = World::connected();
        world.github.borrow_mut().limited = true;
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.standing(), Standing::Failed(Problem::Busy(None)));
        world.github.borrow_mut().asked.clear();
        world.pass(CALM - 30.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
        world.github.borrow_mut().limited = false;
        world.pass(40.0);
        assert!(matches!(world.standing(), Standing::Kept(_)));
    }

    #[test]
    fn a_token_that_may_not_publish_is_not_tried_over_and_over() {
        let mut world = World::new(None);
        world.driver.token = world.github.borrow_mut().connect_to_read("ada");
        world.driver.connect();
        world.pass(1.0);
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.standing(), Standing::Failed(Problem::NotAllowed));
        world.github.borrow_mut().asked.clear();
        world.pass(3_600.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
        assert!(!world.driver.wants_frames());
        // Until the person asks.
        world.driver.send_now();
        world.pass(2.0);
        assert_ne!(world.github.borrow().asked, [] as [String; 0]);
        assert_eq!(world.troubles(), [&Problem::NotAllowed]);
    }

    #[test]
    fn an_account_github_no_longer_takes_has_to_be_connected_again() {
        let mut world = World::connected();
        let token = world.driver.account.clone().unwrap().token;
        world.github.borrow_mut().revoke(&token);
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.driver.account, None);
        assert_eq!(world.driver.trouble, Some(Problem::Refused));
        assert_eq!(kept().last(), Some(&None));
        // The project is still owed, and goes once someone is connected.
        world.connect("ada");
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), ["ada/blink-with-a-button"]);
    }

    #[test]
    fn a_token_that_runs_out_is_renewed_by_itself() {
        let mut world = World::new(Some("Iv1.protobench"));
        world.github.borrow_mut().expiring = true;
        world.driver.ask_for_code();
        world.pass(1.0);
        world.github.borrow_mut().approve("ada");
        world.pass(6.0);
        let first = world.driver.account.clone().unwrap();
        // Eight hours from when it was given.
        let lasts = first.expires.unwrap() - world.clock;
        assert!((28_700..=28_800).contains(&lasts), "{lasts}");
        assert!(first.refresh.is_some());

        // Nine hours later the token is of no use, and nobody is asked.
        world.clock += 9 * 3_600;
        world.build();
        world.pass(QUIET + 4.0);
        let second = world.driver.account.clone().unwrap();
        assert_ne!(second.token, first.token);
        assert_ne!(second.refresh, first.refresh);
        assert_eq!(kept().last(), Some(&Some(second)));
        assert_eq!(world.repositories(), ["ada/blink-with-a-button"]);

        // With nothing left to renew it with, it is connected again.
        world.clock += 9 * 3_600;
        let account = world.driver.account.as_mut().unwrap();
        account.refresh = Some("ghr_lost".to_owned());
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.driver.account, None);
        assert_eq!(world.driver.trouble, Some(Problem::Refused));
    }

    #[test]
    fn a_project_is_opened_from_github_and_changed_into_ones_own() {
        // Ada builds and publishes.
        let mut hers = World::connected();
        hers.bench.project.name = "Dimmer".to_owned();
        hers.build();
        hers.pass(QUIET + 4.0);
        let published = hers.bench.clone();

        // Bob, on the same GitHub, opens it by its address.
        let mut his = World::new(None);
        his.github = hers.github.clone();
        his.driver = Github::new(
            Box::new(Pretend::on(&his.github, &his.offline)),
            None,
            None,
            keep,
        );
        his.connect("bob");
        assert!(his.driver.open("not an address").is_err());
        his.driver.open("https://github.com/ada/dimmer").unwrap();
        his.pass(2.0);
        assert_eq!(his.bench.project, published.project);
        assert_eq!(his.bench.program, published.program);
        assert_eq!(his.standing(), Standing::Theirs(at("ada/dimmer")));
        // Looking at it publishes nothing.
        his.pass(600.0);
        assert_eq!(his.repositories(), ["ada/dimmer"]);

        // Changed, it is his: a repository of his own, with its source.
        his.build();
        his.pass(QUIET + 4.0);
        assert_eq!(his.repositories(), ["ada/dimmer", "bob/dimmer"]);
        assert_eq!(his.standing(), Standing::Kept(at("bob/dimmer")));
        let github = his.github.borrow();
        assert!(github.files("bob/dimmer").unwrap().contains_key("blink.c"));
        assert_eq!(github.history("ada/dimmer").len(), 2);
    }

    /// Ada publishes a dimmer, and someone on the same GitHub has a window
    /// with nobody connected, and a way to connect with a code.
    fn a_visitor_of_ada() -> (World, Opened) {
        let mut hers = World::connected();
        hers.bench.project.name = "Dimmer".to_owned();
        hers.build();
        hers.pass(QUIET + 4.0);
        let mut theirs = World::new(Some("Iv1.protobench"));
        theirs.github = hers.github.clone();
        let net = Pretend::on(&theirs.github, &theirs.offline);
        theirs.driver = Github::new(Box::new(net), None, Some("Iv1.protobench"), keep);
        (theirs, hers.bench)
    }

    #[test]
    fn with_no_account_a_project_still_opens_to_be_looked_at() {
        let (mut world, published) = a_visitor_of_ada();
        // With nobody connected and nothing asked for, GitHub hears nothing.
        world.github.borrow_mut().asked.clear();
        world.pass(2.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
        world.driver.open("ada/dimmer").unwrap();
        assert!(world.driver.opening().is_some() && world.driver.wants_frames());
        world.pass(3.0);
        assert_eq!(world.bench.project, published.project);
        assert_eq!(world.bench.program, published.program);
        assert!(world.driver.opening().is_none());
        // Nothing was signed, nobody was connected by it, and looking at it
        // sends nothing anywhere.
        assert_eq!(world.driver.account, None);
        assert_eq!(world.standing(), Standing::Theirs(at("ada/dimmer")));
        world.pass(600.0);
        assert_eq!(world.repositories(), ["ada/dimmer"]);
        assert!(!world.driver.wants_frames());

        // What is not there is said, with nobody connected too.
        world.driver.open("ada/nothing").unwrap();
        world.pass(2.0);
        assert_eq!(
            world.troubles(),
            [&Problem::NotFound("ada/nothing".to_owned())]
        );
        assert_eq!(world.bench.project, published.project);

        // And when the API has answered this address enough, it still opens.
        world.bench = Opened::blink().unwrap();
        world.github.borrow_mut().limited = true;
        world.driver.open("ada/dimmer").unwrap();
        world.pass(4.0);
        assert_eq!(world.bench.project, published.project);
    }

    #[test]
    fn connecting_does_not_lose_a_project_that_was_being_opened() {
        let (mut world, published) = a_visitor_of_ada();
        world.driver.open("ada/dimmer").unwrap();
        // The first file was asked for, and the person asks for a code, has
        // second thoughts, and asks again.
        world.pass(0.5);
        world.driver.ask_for_code();
        world.pass(0.5);
        world.driver.cancel();
        world.driver.ask_for_code();
        world.pass(4.0);
        assert!(world.driver.code.is_some());
        assert_eq!(world.bench.project, published.project);
        // It goes on waiting for the code to be typed.
        world.github.borrow_mut().approve("bob");
        world.pass(6.0);
        assert_eq!(world.driver.account.clone().unwrap().login, "bob");
        assert_eq!(world.bench.project, published.project);
    }

    #[test]
    fn what_is_not_there_is_said_and_changes_nothing() {
        let mut world = World::connected();
        world.driver.open("ada/nothing").unwrap();
        world.pass(2.0);
        assert_eq!(
            world.troubles(),
            [&Problem::NotFound("ada/nothing".to_owned())]
        );
        assert_eq!(world.bench.project, Opened::blink().unwrap().project);
        assert!(!world.driver.wants_frames());
    }

    #[test]
    fn published_projects_are_listed() {
        let mut world = World::connected();
        world.add_line();
        world.bench.project.name = "Dimmer".to_owned();
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.listed(Whose::Mine), ["ada/dimmer"]);

        // Someone else sees it among everyone's, not among their own.
        world.driver.disconnect();
        world.connect("bob");
        assert_eq!(world.listed(Whose::Mine), [""; 0]);
        assert_eq!(world.listed(Whose::Everyone), ["ada/dimmer"]);
        assert!(!world.driver.wants_frames());
    }

    #[test]
    fn a_project_that_is_not_on_the_bench_is_renamed_where_it_is_kept() {
        let mut world = World::connected();
        world.add_line();
        world.bench.project.name = "Dimmer".to_owned();
        world.build();
        world.pass(QUIET + 4.0);
        let files = world.github.borrow().files("ada/dimmer").unwrap().clone();
        // Something else is on the bench by now, and it is owed.
        world.bench = Opened::blink().unwrap();
        world.build();
        world.pass(1.0);
        let bench = world.bench.project.clone();

        world.driver.retitle(at("ada/dimmer"), "Luz da noite");
        assert_eq!(world.driver.doing(&at("ada/dimmer")), Some(Doing::Renaming));
        assert!(world.driver.wants_frames());
        world.pass(8.0);
        assert_eq!(world.driver.doing(&at("ada/dimmer")), None);
        assert!(
            world
                .happened()
                .contains(&"renamed ada/dimmer to ada/luz-da-noite".to_owned())
        );
        assert_eq!(world.repositories(), ["ada/luz-da-noite"]);
        assert_eq!(world.kept_name("ada/luz-da-noite"), "Luz da noite");
        // The same project, but for its name and where it is.
        let now = world
            .github
            .borrow()
            .files("ada/luz-da-noite")
            .unwrap()
            .clone();
        assert_eq!(now["blink.hex"], files["blink.hex"]);
        assert_eq!(now.len(), files.len());
        // The bench is as it was, and still goes.
        assert_eq!(world.bench.project, bench);
        assert_eq!(world.standing(), Standing::Owed);
        assert_eq!(world.listed(Whose::Mine), ["ada/luz-da-noite"]);

        // A name another one has leaves the address, and the name is given.
        world.pass(QUIET + 6.0);
        world
            .driver
            .retitle(at("ada/luz-da-noite"), "Blink with a button");
        world.pass(8.0);
        assert_eq!(world.kept_name("ada/luz-da-noite"), "Blink with a button");
        let there = ["ada/blink-with-a-button", "ada/luz-da-noite"];
        assert_eq!(world.repositories(), there);
    }

    #[test]
    fn letting_go_of_another_project_leaves_the_bench_as_it_stands() {
        let mut world = World::connected();
        world.add_line();
        world.bench.project.name = "Dimmer".to_owned();
        world.build();
        world.pass(QUIET + 4.0);
        world.bench = Opened::blink().unwrap();
        world.build();
        world.pass(1.0);
        assert_eq!(world.standing(), Standing::Owed);

        world.driver.release(at("ada/dimmer"));
        assert_eq!(
            world.driver.doing(&at("ada/dimmer")),
            Some(Doing::Unlinking)
        );
        // It is not the one on the bench that is going.
        assert_eq!(world.standing(), Standing::Owed);
        world.pass(3.0);
        assert_eq!(world.topics("ada/dimmer"), [""; 0]);
        assert_eq!(world.standing(), Standing::Owed);
        assert_eq!(world.listed(Whose::Mine), [""; 0]);
        world.pass(QUIET + 6.0);
        assert_eq!(world.listed(Whose::Mine), ["ada/blink-with-a-button"]);
    }

    #[test]
    fn an_example_is_kept_as_it_is_when_the_person_asks() {
        let mut world = World::connected();
        world.pass(QUIET + 4.0);
        assert_eq!(world.standing(), Standing::Nothing);
        assert_eq!(world.repositories(), [""; 0]);
        world.driver.keep_it(&world.bench.project, world.now);
        assert!(world.driver.is_sending());
        world.pass(8.0);
        let there = "ada/blink-with-a-button";
        assert_eq!(world.repositories(), [there]);
        assert_eq!(world.standing(), Standing::Kept(at(there)));
        world.pass(600.0);
        assert_eq!(world.commits(there), 2);
        assert!(!world.driver.is_sending());
    }

    #[test]
    fn the_source_goes_only_with_the_program_it_made() {
        let mut world = World::connected();
        // A program of the person's, under the name of one that comes along.
        world.bench.program[0] ^= 1;
        world.build();
        world.pass(QUIET + 4.0);
        let github = world.github.borrow();
        let files = github.files("ada/blink-with-a-button").unwrap();
        assert!(!files.contains_key("blink.c"));
        assert_eq!(Project::read(&files[PROJECT]).unwrap().source, None);
    }

    #[test]
    fn a_new_name_renames_the_repository_the_next_time_it_goes() {
        let mut world = World::connected();
        world.rename("Meu pisca");
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), ["ada/meu-pisca"]);

        world.rename("Luz da noite");
        world.pass(1.0);
        assert_eq!(world.standing(), Standing::Owed);
        world.pass(QUIET + 6.0);
        // The same repository, under the name the project has now.
        assert_eq!(world.repositories(), ["ada/luz-da-noite"]);
        assert_eq!(world.commits("ada/luz-da-noite"), 3);
        assert_eq!(world.kept_name("ada/luz-da-noite"), "Luz da noite");
        assert_eq!(world.standing(), Standing::Kept(at("ada/luz-da-noite")));
        let there = Some("ada/luz-da-noite");
        assert_eq!(world.bench.project.repository.as_deref(), there);
        let was = Rename::Done(at("ada/meu-pisca"));
        assert_eq!(world.driver.rename, Some(was));
        // And the program that is there is still known to be the one here.
        assert!(world.driver.program_of(&world.bench.project).is_some());
        // Left alone, nothing more is asked of GitHub.
        world.github.borrow_mut().asked.clear();
        world.pass(3_600.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
        // What changes next goes to the new address, and renames nothing.
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), ["ada/luz-da-noite"]);
        assert_eq!(world.commits("ada/luz-da-noite"), 4);
        assert_eq!(world.driver.rename, None);
    }

    #[test]
    fn a_name_given_while_it_is_on_its_way_is_not_another_project() {
        let mut world = World::connected();
        world.build();
        world.pass(1.0);
        world.driver.send_now();
        world.pass(1.0);
        assert_eq!(world.standing(), Standing::Sending);
        // It is being sent under one name, and is given another meanwhile.
        world.rename("Outro nome");
        world.pass(8.0);
        assert_eq!(world.repositories(), ["ada/blink-with-a-button"]);
        let there = Some("ada/blink-with-a-button");
        assert_eq!(world.bench.project.repository.as_deref(), there);
        // The new name is owed, and goes to the same repository.
        assert_eq!(world.standing(), Standing::Owed);
        world.pass(QUIET + 6.0);
        assert_eq!(world.repositories(), ["ada/outro-nome"]);
        assert_eq!(world.commits("ada/outro-nome"), 3);
        assert_eq!(world.standing(), Standing::Kept(at("ada/outro-nome")));
    }

    #[test]
    fn a_name_another_repository_has_leaves_both_where_they_were() {
        let mut world = World::connected();
        world.rename("Lamp");
        world.build();
        world.pass(QUIET + 4.0);
        // Another project of the same person.
        world.bench.project.repository = None;
        world.rename("Dimmer");
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), ["ada/dimmer", "ada/lamp"]);
        let lamp = world.github.borrow().files("ada/lamp").unwrap().clone();

        world.rename("Lamp");
        world.pass(QUIET + 6.0);
        // Nothing was written over, and nothing was made.
        assert_eq!(world.repositories(), ["ada/dimmer", "ada/lamp"]);
        assert_eq!(world.github.borrow().files("ada/lamp").unwrap(), &lamp);
        assert_eq!(world.standing(), Standing::Kept(at("ada/dimmer")));
        assert_eq!(world.kept_name("ada/dimmer"), "Lamp");
        let taken = Rename::Taken("lamp".to_owned());
        assert_eq!(world.driver.rename, Some(taken));
        assert_eq!(world.troubles().len(), 0);
        // It is not asked for again and again.
        world.github.borrow_mut().asked.clear();
        world.pass(3_600.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
    }

    #[test]
    fn with_no_network_a_new_name_is_owed_and_given_later() {
        let mut world = World::connected();
        world.build();
        world.pass(QUIET + 4.0);
        *world.offline.borrow_mut() = true;
        world.rename("Dimmer");
        world.pass(QUIET + 100.0);
        assert!(matches!(
            world.standing(),
            Standing::Failed(Problem::Offline(_))
        ));
        assert_eq!(world.repositories(), ["ada/blink-with-a-button"]);
        *world.offline.borrow_mut() = false;
        world.pass(AGAIN + 6.0);
        assert_eq!(world.repositories(), ["ada/dimmer"]);
        assert_eq!(world.standing(), Standing::Kept(at("ada/dimmer")));
    }

    #[test]
    fn a_project_of_someone_else_keeps_its_repository_whatever_it_is_called_here() {
        let mut world = World::connected();
        world.rename("Dimmer");
        world.build();
        world.pass(QUIET + 4.0);
        let theirs = world.github.borrow().files("ada/dimmer").unwrap().clone();
        world.driver.disconnect();
        world.connect("bob");
        world.pass(1.0);
        assert_eq!(world.standing(), Standing::Theirs(at("ada/dimmer")));
        // A name alone makes it a copy, called that.
        world.rename("Dimmer of Bob");
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), ["ada/dimmer", "bob/dimmer-of-bob"]);
        assert_eq!(world.github.borrow().files("ada/dimmer").unwrap(), &theirs);
        assert_eq!(world.driver.rename, None);
        assert_eq!(world.standing(), Standing::Kept(at("bob/dimmer-of-bob")));
    }

    #[test]
    fn a_repository_renamed_on_github_is_followed() {
        let mut world = World::connected();
        world.build();
        world.pass(QUIET + 4.0);
        assert!(
            world
                .github
                .borrow_mut()
                .rename("ada/blink-with-a-button", "lamp")
        );
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), ["ada/lamp"]);
        assert_eq!(world.commits("ada/lamp"), 3);
        assert_eq!(world.standing(), Standing::Kept(at("ada/lamp")));
        assert_eq!(world.bench.project.repository.as_deref(), Some("ada/lamp"));
        // The name it was given there is its owner's: it is not taken back.
        assert_eq!(world.driver.rename, None);
        assert_eq!(world.troubles().len(), 0);
    }

    #[test]
    fn what_tries_a_library_still_being_written_never_leaves_the_computer() {
        let mut world = World::connected();
        world.bench.project.libraries = vec![protobench_project::Pin {
            from: THIS.to_owned(),
            version: None,
            commit: "0".repeat(40),
            sha256: "0".repeat(64),
        }];
        world.build();
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), [""; 0]);
        assert_eq!(world.standing(), Standing::Apart);
        let (project, now) = (world.bench.project.clone(), world.now);
        world.driver.keep_it(&project, now);
        world.pass(QUIET + 4.0);
        assert_eq!(world.repositories(), [""; 0]);
    }

    #[test]
    fn a_repository_deleted_on_github_is_said_once_and_not_made_again() {
        let mut world = World::connected();
        world.build();
        world.pass(QUIET + 4.0);
        let was = "ada/blink-with-a-button";
        world.github.borrow_mut().delete(was);
        world.build();
        world.pass(QUIET + 4.0);
        let gone = world
            .happened()
            .iter()
            .filter(|e| e.starts_with("gone"))
            .count();
        assert_eq!(gone, 1);
        assert_eq!(world.repositories(), [""; 0]);
        // The project is on the bench, kept nowhere, and stays so.
        assert_eq!(world.standing(), Standing::Apart);
        assert!(world.bench.project.apart);
        assert_eq!(world.bench.project.repository, None);
        world.github.borrow_mut().asked.clear();
        world.build();
        world.pass(3_600.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
        assert_eq!(world.repositories(), [""; 0]);
        assert!(!world.driver.wants_frames());
        assert_eq!(world.troubles().len(), 0);

        // Until the person asks: then it has a repository again.
        world.keep_again();
        world.pass(6.0);
        assert_eq!(world.repositories(), [was]);
        assert_eq!(world.standing(), Standing::Kept(at(was)));
        assert!(!world.bench.project.apart);
    }

    #[test]
    fn a_project_let_go_stays_on_the_bench_and_is_not_sent_again() {
        let mut world = World::connected();
        world.build();
        world.pass(QUIET + 4.0);
        let was = "ada/blink-with-a-button";
        let files = world.github.borrow().files(was).unwrap().clone();
        world.github.borrow_mut().tag(was, "arduino");

        world.driver.release(at(was));
        assert_eq!(world.standing(), Standing::Leaving);
        assert!(world.driver.wants_frames());
        world.pass(2.0);
        assert!(world.happened().contains(&format!("released {was}")));
        // The repository is as it was, less the topic that listed it.
        assert_eq!(world.repositories(), [was]);
        assert_eq!(world.github.borrow().files(was).unwrap(), &files);
        assert_eq!(world.commits(was), 2);
        assert_eq!(world.topics(was), ["arduino"]);
        // The circuit is still on the bench, kept nowhere.
        assert_eq!(world.standing(), Standing::Apart);
        assert_eq!(world.bench.project.repository, None);
        assert_eq!(world.bench.project.parts.len(), 4);

        // Twenty seconds later, and an hour later, nothing went anywhere.
        world.github.borrow_mut().asked.clear();
        world.build();
        world.pass(3_600.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
        assert_eq!(world.commits(was), 2);
        assert!(!world.driver.wants_frames());

        // GitHub may go on listing it for a while: the list does not.
        world.github.borrow_mut().tag(was, "protobench");
        world.add_line();
        assert_eq!(world.listed(Whose::Mine), [""; 0]);

        // Asked to keep it again, it goes to a repository that is new, and
        // the one that was let go is not written to.
        world.keep_again();
        world.pass(6.0);
        let again = "ada/blink-with-a-button-2";
        assert_eq!(world.repositories(), [was, again]);
        assert_eq!(world.standing(), Standing::Kept(at(again)));
        assert_eq!(world.commits(was), 2);
        assert_eq!(world.github.borrow().files(was).unwrap(), &files);
        assert_eq!(world.listed(Whose::Mine), [again]);
    }

    #[test]
    fn letting_go_with_no_network_forgets_nothing() {
        let mut world = World::connected();
        world.build();
        world.pass(QUIET + 4.0);
        let was = "ada/blink-with-a-button";
        *world.offline.borrow_mut() = true;
        world.driver.release(at(was));
        world.pass(2.0);
        // It is said, and the project is still kept where it was.
        assert!(matches!(world.troubles()[..], [Problem::Offline(_)]));
        assert_eq!(world.standing(), Standing::Kept(at(was)));
        assert!(!world.bench.project.apart);
        assert_eq!(world.topics(was), ["protobench"]);
        // It is not tried again by itself: the person asks again.
        *world.offline.borrow_mut() = false;
        world.pass(600.0);
        assert_eq!(world.topics(was), ["protobench"]);
        world.driver.release(at(was));
        world.pass(2.0);
        assert_eq!(world.topics(was), [""; 0]);
        assert_eq!(world.standing(), Standing::Apart);
    }

    #[test]
    fn letting_go_waits_for_what_is_being_sent() {
        let mut world = World::connected();
        world.build();
        world.pass(QUIET + 4.0);
        let was = "ada/blink-with-a-button";
        world.build();
        world.driver.send_now();
        world.pass(1.0);
        assert_eq!(world.standing(), Standing::Sending);
        world.driver.release(at(was));
        assert_eq!(world.standing(), Standing::Leaving);
        world.pass(8.0);
        // What was on its way got there, and then it was let go.
        assert_eq!(world.commits(was), 3);
        assert_eq!(world.topics(was), [""; 0]);
        assert_eq!(world.standing(), Standing::Apart);
        world.pass(3_600.0);
        assert_eq!(world.commits(was), 3);
        assert_eq!(world.repositories(), [was]);
    }

    /// What stands for a picture of the bench.
    fn png(seed: u8) -> Vec<u8> {
        vec![
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0xff, seed,
        ]
    }

    #[test]
    fn the_picture_of_the_bench_goes_when_the_circuit_changed_and_only_then() {
        let mut world = World::connected();
        world.driver.draws();
        world.camera = Camera::Takes(png(1));
        world.build();
        world.pass(QUIET + 10.0);
        let there = "ada/blink-with-a-button";
        assert_eq!(world.picture(there), Some(png(1)));
        assert_eq!(world.shots, 1);
        let readme = world.github.borrow().files(there).unwrap()["README.md"].clone();
        assert!(readme.contains("](preview.png)"), "{readme}");

        // A new name is not a new circuit: the picture that is there stays,
        // and goes along to the new address.
        world.camera = Camera::Takes(png(2));
        world.rename("Dimmer");
        world.pass(QUIET + 10.0);
        assert_eq!(world.repositories(), ["ada/dimmer"]);
        assert_eq!(
            (world.shots, world.picture("ada/dimmer")),
            (1, Some(png(1)))
        );
        // Nor is a knob that was turned: that is not even sent.
        let knob = Kind::ours("potentiometer")
            .with("ohms", 10e3)
            .with("turn", 0.2);
        let hole = |text: &str| Terminal::parse(text).unwrap();
        world.bench.project.parts.push(Part {
            id: "RV1".to_owned(),
            kind: knob,
            legs: vec![hole("b28"), hole("b29"), hole("b30")],
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
            card: std::collections::BTreeMap::new(),
        });
        world.pass(QUIET + 10.0);
        assert_eq!(
            (world.shots, world.picture("ada/dimmer")),
            (2, Some(png(2)))
        );
        world.camera = Camera::Takes(png(3));
        let last = world.bench.project.parts.len() - 1;
        world.bench.project.parts[last].kind = Kind::ours("potentiometer")
            .with("ohms", 10e3)
            .with("turn", 0.9);
        world.pass(3_600.0);
        assert_eq!(
            (world.shots, world.picture("ada/dimmer")),
            (2, Some(png(2)))
        );
        // One more part is: there is a new picture.
        world.build();
        world.pass(QUIET + 10.0);
        assert_eq!(
            (world.shots, world.picture("ada/dimmer")),
            (3, Some(png(3)))
        );
    }

    #[test]
    fn a_picture_that_does_not_come_does_not_hold_the_project_back() {
        let mut world = World::connected();
        world.driver.draws();
        // The window never answers.
        world.build();
        world.pass(QUIET + 2.0);
        assert!(world.driver.wants_picture());
        assert_eq!(world.repositories(), [""; 0]);
        world.pass(PATIENCE + 6.0);
        let there = "ada/blink-with-a-button";
        assert_eq!(world.repositories(), [there]);
        assert_eq!(world.picture(there), None);
        let readme = world.github.borrow().files(there).unwrap()["README.md"].clone();
        assert!(!readme.contains("preview.png"), "{readme}");
        // Nor does one that could not be drawn.
        world.camera = Camera::Blind;
        world.build();
        world.pass(QUIET + 10.0);
        assert_eq!(world.commits(there), 3);
        assert_eq!(world.picture(there), None);
        // The next one that can be goes, and the README shows it.
        world.camera = Camera::Takes(png(4));
        world.build();
        world.pass(QUIET + 10.0);
        assert_eq!(world.picture(there), Some(png(4)));
        let readme = world.github.borrow().files(there).unwrap()["README.md"].clone();
        assert!(readme.contains("](preview.png)"), "{readme}");
    }

    #[test]
    fn the_pictures_of_listed_projects_are_asked_for_once_and_kept() {
        let mut world = World::connected();
        let gallery = Pretend::on(&world.github, &world.offline);
        world.driver.show_pictures(Box::new(gallery));
        world.driver.draws();
        world.camera = Camera::Takes(png(1));
        world.build();
        world.pass(QUIET + 10.0);
        let there = at("ada/blink-with-a-button");
        let nowhere = at("ada/nothing-there");

        world.github.borrow_mut().asked.clear();
        assert_eq!(world.driver.thumb(&there), Thumb::Coming);
        assert_eq!(world.driver.thumb(&nowhere), Thumb::Coming);
        assert!(world.driver.wants_frames());
        world.pass(2.0);
        assert_eq!(world.driver.thumb(&there), Thumb::Png(&png(1)));
        assert_eq!(world.driver.thumb(&nowhere), Thumb::No);
        world.pass(60.0);
        assert_eq!(world.driver.thumb(&there), Thumb::Png(&png(1)));
        let asked = [
            "GET file /ada/blink-with-a-button/HEAD/preview.png",
            "GET file /ada/nothing-there/HEAD/preview.png",
        ];
        assert_eq!(world.github.borrow().asked, asked);
        assert!(!world.driver.wants_frames());

        // A new picture of one's own takes the place of the one at hand.
        world.camera = Camera::Takes(png(2));
        world.build();
        world.pass(QUIET + 10.0);
        assert_eq!(world.driver.thumb(&there), Thumb::Coming);
        world.pass(2.0);
        assert_eq!(world.driver.thumb(&there), Thumb::Png(&png(2)));
        // One that did not come is asked for again with the list.
        world.driver.shelf.read_again();
        assert_eq!(world.driver.thumb(&nowhere), Thumb::Coming);
    }

    #[test]
    fn with_nothing_to_carry_them_no_picture_is_asked_for() {
        let mut world = World::connected();
        world.build();
        world.pass(QUIET + 10.0);
        world.github.borrow_mut().asked.clear();
        assert_eq!(
            world.driver.thumb(&at("ada/blink-with-a-button")),
            Thumb::No
        );
        world.pass(10.0);
        assert_eq!(world.github.borrow().asked, [""; 0]);
    }
}
