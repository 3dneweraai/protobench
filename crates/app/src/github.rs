//! The GitHub account the window is connected to, and what it does with it
//! by itself: a project that is the person's own goes to a public repository
//! of theirs a little after it stops changing, and one is opened from there
//! by its address.
//!
//! Nothing here draws or sends: it is told the time and what is on the bench
//! on every frame, and answers what happened.

use std::sync::OnceLock;

use protobench_project::{Kind, Project};
use protobench_publish::{
    Account, Fetch, Fetched, Found, Problem, Publish, Published, Repository, Request, Response,
    Step, Work,
    device::{self, Code, Grant, Poll},
    explore, read_found, read_who, who,
};

use crate::{EXAMPLES, IDLE, Opened, net::Net};

/// How long the bench has to be still before it is sent, in seconds.
const QUIET: f64 = 20.0;
/// And how long a bench that never stops is left unsent.
const LONGEST: f64 = 120.0;
/// How long after something went wrong it is tried again.
const AGAIN: f64 = 60.0;
/// The same, after GitHub said there were too many requests.
const CALM: f64 = 300.0;
/// Of how many programs it is remembered what each was made from.
const MEMORY: usize = 32;

/// What happened, for the window to act on.
#[derive(Debug)]
pub(crate) enum Event {
    /// An account was connected.
    Connected(String),
    /// The project went to GitHub. `from` is the repository it named before.
    Published {
        published: Published,
        from: Option<String>,
    },
    /// A project came from GitHub, to be put on the bench.
    Opened(Fetched),
    /// Something went wrong that the person should hear about.
    Trouble(Problem),
}

enum Job {
    /// Asking whose a token is.
    Who(Grant),
    Code,
    Poll,
    Refresh,
    Publish(Box<Publish>, Sent),
    Fetch(Box<Fetch>),
    Explore,
}

/// What of a project was sent, to be remembered once it is there.
struct Sent {
    /// The repository it named before.
    from: Option<String>,
    program: Vec<u16>,
    source: Option<(String, String)>,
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

/// Whose published projects are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    /// Those of the account that is connected.
    Mine,
    /// Those of anyone.
    Everyone,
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
    /// An address being typed.
    pub(crate) address: String,
    /// A name being typed for the project.
    pub(crate) name: Option<String>,
    /// Whose projects are listed.
    pub(crate) whose: Whose,
    looking: bool,
    pub(crate) found: Option<Result<Vec<Found>, Problem>>,
    programs: Vec<Known>,
    /// Programs that came from a file on this computer or were made in the
    /// window, and what each was made from: the name of the file and its
    /// text. The newest is the last.
    beside: Vec<(Vec<u16>, (String, String))>,
}

impl std::fmt::Debug for Github {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Github")
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

/// A part as it is when nobody touches it: how a switch was left or what a
/// sensor feels is not part of the design.
fn still(kind: Kind) -> Kind {
    match kind {
        Kind::Switch { .. } => Kind::Switch { closed: false },
        Kind::LightSensor { .. } => Kind::LightSensor { light: 0.0 },
        Kind::Potentiometer { ohms, .. } => Kind::Potentiometer { ohms, turn: 0.0 },
        Kind::TemperatureSensor { .. } => Kind::TemperatureSensor { celsius: 0.0 },
        Kind::DistanceSensor { .. } => Kind::DistanceSensor { cm: 0.0 },
        Kind::MotionSensor { .. } => Kind::MotionSensor { moving: false },
        Kind::Encoder { .. } => Kind::Encoder { position: 0 },
        Kind::Dht11 { .. } => Kind::Dht11 {
            celsius: 0.0,
            humidity: 0.0,
        },
        Kind::Dht22 { .. } => Kind::Dht22 {
            celsius: 0.0,
            humidity: 0.0,
        },
        other => other,
    }
}

/// What of a project is its design: all but where it is kept and how its
/// knobs were left.
pub(crate) fn design(project: &Project) -> Project {
    let mut project = project.clone();
    project.repository = None;
    project.source = None;
    for part in &mut project.parts {
        part.kind = still(part.kind);
    }
    project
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
fn is_own(project: &Project, program: &[u16]) -> bool {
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
            address: String::new(),
            name: None,
            whose: Whose::Mine,
            looking: false,
            found: None,
            programs: Vec::new(),
            beside: Vec::new(),
        }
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
        self.found = None;
        self.token.clear();
    }

    /// Opens the project at an address, on a frame soon. It takes no
    /// account: what is public is read by anyone, with nothing signed.
    pub(crate) fn open(&mut self, address: &str) -> Result<(), Problem> {
        self.wanted = Some(Repository::parse(address)?);
        Ok(())
    }

    /// Whether a project is being opened, or is about to be.
    #[cfg(test)]
    pub(crate) fn is_opening(&self) -> bool {
        self.wanted.is_some() || matches!(self.job, Some(Job::Fetch(_)))
    }

    /// Asks for the list of published projects again.
    pub(crate) fn look(&mut self) {
        self.looking = true;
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

    /// Takes note of what a program was made from, when that is known: the
    /// file beside the one it was read from, or what was built in the window.
    /// It goes to GitHub with the program.
    pub(crate) fn came_with(&mut self, program: &[u16], source: Option<(String, String)>) {
        let Some(source) = source else {
            return;
        };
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
        };
        (work, source)
    }

    /// How the project on the bench stands with GitHub.
    pub(crate) fn standing(&self, project: &Project) -> Standing {
        let login = self.account.as_ref().map(|account| account.login.as_str());
        let at = project.repository.as_deref();
        let at = at.and_then(|text| Repository::parse(text).ok());
        let theirs = at.clone().filter(|at| login.is_none_or(|l| !at.is_of(l)));
        match (&self.job, &self.failed, self.owed.is_some(), at) {
            (Some(Job::Publish(..)), ..) => Standing::Sending,
            (_, Some(problem), true, _) => Standing::Failed(problem.clone()),
            (_, _, true, _) => Standing::Owed,
            (_, _, false, Some(at)) if theirs.is_none() => Standing::Kept(at),
            (_, _, false, Some(_)) => theirs.map_or(Standing::Nothing, Standing::Theirs),
            (_, _, false, None) => Standing::Nothing,
        }
    }

    /// Whether the list of projects is being asked for.
    pub(crate) fn is_looking(&self) -> bool {
        self.looking || matches!(self.job, Some(Job::Explore | Job::Fetch(_)))
    }

    /// Whether there is something to do on a later frame, with nobody moving
    /// anything.
    pub(crate) fn wants_frames(&self) -> bool {
        self.job.is_some()
            || self.code.is_some()
            || self.wanted.is_some()
            || self.looking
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
        if self.seen.as_ref() != Some(project) || self.ran != program {
            self.seen = Some(project.clone());
            self.ran = program.to_vec();
            self.changed = now;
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
        if let Some(repository) = self.wanted.take() {
            let mut flow = Fetch::new(repository, Some(&account));
            let first = flow.start();
            self.start(Job::Fetch(Box::new(flow)), first);
            return events;
        }
        if self.looking {
            self.looking = false;
            let of = (self.whose == Whose::Mine).then_some(account.login.as_str());
            let request = explore(Some(&account), of, "");
            self.start(Job::Explore, request);
            return events;
        }
        let Some(since) = self.owed else {
            self.hurry = false;
            return events;
        };
        let is_time = self.hurry || now - self.changed >= QUIET || now - since >= LONGEST;
        if is_time && now >= self.not_before {
            self.hurry = false;
            let (work, source) = self.work(project, program);
            let sent = Sent {
                from: work.project.repository.clone(),
                program: program.to_vec(),
                source,
            };
            let mut flow = Publish::new(&account, work);
            let first = flow.start();
            self.start(Job::Publish(Box::new(flow), sent), first);
        }
        events
    }

    /// Works out again whether the bench has something GitHub does not.
    fn settle(&mut self, project: &Project, now: f64) {
        let there = self.kept.as_ref().map(design);
        // The same circuit with another program is not what is there.
        let rebuilt = self.kept_program != self.ran;
        if is_own(project, &self.ran) && (there != Some(design(project)) || rebuilt) {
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
                    self.kept = Some(published.project.clone());
                    self.kept_program.clone_from(&sent.program);
                    let at = published.repository.to_string();
                    self.remember(&at, &sent.program, sent.source);
                    if let Some(seen) = self.seen.clone() {
                        self.settle(&seen, now);
                    }
                    if published.is_new {
                        // The list was made before this one was there.
                        self.found = None;
                    }
                    let from = sent.from;
                    events.push(Event::Published { published, from });
                }
                Err(problem) => self.fail(problem, now, events),
            },
            Job::Fetch(mut flow) => match answer.and_then(|answer| flow.answer(&answer)) {
                Ok(Step::Send(request) | Step::Wait(_, request)) => {
                    self.start(Job::Fetch(flow), request);
                }
                Ok(Step::Done(fetched)) => {
                    self.renewed = false;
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
                Err(Problem::Refused) => self.refused(),
                found => self.found = Some(found),
            },
        }
    }

    /// Sending did not work: it is tried again later, and said once.
    fn fail(&mut self, problem: Problem, now: f64, events: &mut Vec<Event>) {
        if problem == Problem::Refused {
            self.refused();
            return;
        }
        self.not_before = match problem {
            Problem::Busy => now + CALM,
            // Trying again changes nothing until the person does something.
            Problem::NotAllowed | Problem::NoName(_) | Problem::NotAProject(_) => f64::INFINITY,
            _ => now + AGAIN,
        };
        if self.failed.as_ref() != Some(&problem) {
            events.push(Event::Trouble(problem.clone()));
        }
        self.failed = Some(problem);
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use protobench_project::{Part, Terminal};
    use protobench_publish::{PROJECT, fake::GitHub};

    use super::*;
    use crate::{SOURCES, net::pretend::Pretend};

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

    /// A window that is only its dealings with GitHub, and the world it is in.
    struct World {
        github: Rc<RefCell<GitHub>>,
        offline: Rc<RefCell<bool>>,
        driver: Github,
        now: f64,
        clock: u64,
        bench: Opened,
        events: Vec<Event>,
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
                let (project, program) = (&self.bench.project, &self.bench.program);
                let events = self.driver.frame(self.now, self.clock, project, program);
                for event in &events {
                    // What the window does with it.
                    match event {
                        Event::Published { published, .. } => {
                            let at = published.repository.to_string();
                            self.bench.project.repository = Some(at);
                            self.bench
                                .project
                                .source
                                .clone_from(&published.project.source);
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

        /// The person puts one more resistor on the bench.
        fn build(&mut self) {
            let n = self.bench.project.parts.len();
            // Row after row, two holes each.
            let row = ["j", "i", "h", "g"][n / 10 % 4];
            let hole = |column: usize| Terminal::parse(&format!("{row}{column}")).unwrap();
            self.bench.project.parts.push(Part {
                id: format!("R{}", n + 10),
                kind: Kind::Resistor { ohms: 1e3 },
                legs: vec![hole(2 * (n % 10) + 1), hole(2 * (n % 10) + 2)],
                stand: None,
                turn: 0,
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
            kind: Kind::Switch { closed: false },
            legs: vec![
                Terminal::parse("j1").unwrap(),
                Terminal::parse("j2").unwrap(),
            ],
            stand: None,
            turn: 0,
        });
        world.pass(600.0);
        let n = world.bench.project.parts.len() - 1;
        world.bench.project.parts[n].kind = Kind::Switch { closed: true };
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
        assert_eq!(world.standing(), Standing::Failed(Problem::Busy));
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
        assert!(world.driver.is_opening() && world.driver.wants_frames());
        world.pass(3.0);
        assert_eq!(world.bench.project, published.project);
        assert_eq!(world.bench.program, published.program);
        assert!(!world.driver.is_opening());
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
        world.bench.project.name = "Dimmer".to_owned();
        world.build();
        world.pass(QUIET + 4.0);
        let names = |world: &World| {
            let found = world.driver.found.clone().unwrap().unwrap();
            let names = found.iter().map(|found| found.repository.to_string());
            names.collect::<Vec<_>>()
        };
        world.driver.look();
        assert!(world.driver.is_looking());
        world.pass(1.0);
        assert_eq!(names(&world), ["ada/dimmer"]);
        assert!(!world.driver.is_looking());

        // Someone else sees it among everyone's, not among their own.
        world.driver.disconnect();
        world.connect("bob");
        world.driver.look();
        world.pass(1.0);
        assert_eq!(names(&world), [""; 0]);
        world.driver.whose = Whose::Everyone;
        world.driver.look();
        world.pass(1.0);
        assert_eq!(names(&world), ["ada/dimmer"]);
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
}
