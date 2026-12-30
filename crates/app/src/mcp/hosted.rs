//! The bench for strangers: a server that gives nobody the files of the
//! computer it runs on.
//!
//! Each session has a folder of its own under one root, and a `path` is the
//! name of a project in it, never a way to anywhere. A session holds only so
//! many projects of so many bytes, runs and compiles only so often, and is
//! forgotten with its folder when nobody called it for a while. `show` opens
//! no window: it answers a link, at which the page finds the project.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use protobench_project::Project;
use serde_json::{Value, json};

use super::{Files, firmware, kept::Runs, sandbox};
use crate::bundle::Bundle;

/// Where a call is answered.
#[derive(Debug, Clone, Copy)]
pub(super) enum Place<'a> {
    /// On this computer, for who sits at it: with its files and its window.
    Local,
    /// On a server, for a session of somebody it does not know.
    Hosted(&'a Hosted, &'a Session),
}

const HOW: &str = "Protobench simulates an Arduino Uno with the circuit around it, exactly, and \
    shows it in 3D. To make something for a person: call `parts` once to see what there is; \
    `build` the circuit by naming its parts and what is joined to what (holes and wires are \
    found for you), with its firmware as an Arduino sketch, with setup() and loop(), or in \
    plain C; `check` it after each `build` that changes the circuit, which tells what is wrong \
    with it, and cure what is, with `fix` where it names one; `run` it with steps that wait, press, set and type, and read what happened; fix and `build` again (with no `parts`, only the firmware changes) \
    until a `run` shows it doing what was asked; then `show` it, which answers a link: give the \
    link to the person, it opens the project in the Protobench page, in their browser, in 3D \
    and running. This server keeps a project by its name, for this session only, and forgets it \
    after a while with no call: what the person wants to keep, they keep from the page. Say \
    that it works only after a `run` showed it. When they want to make it for real, `shopping` \
    tells what to buy and how to wire it by hand.";

const NAME: &str = "The name of the project, such as night-light: letters, digits, - and _. It \
    is kept on this server by that name, for this session.";

const SHOW: &str = "Answers a link that opens the project in the Protobench page, in a browser, \
    in 3D and running, for the person to look at and touch: give them the link. It shows the \
    project as the last `build` left it, and works for as long as this session does.";

/// How the last run on this computer ended.
static HERE: Runs = Runs::new(1);
/// How many runs a server keeps, of all its sessions, to go on from.
const RUNS: usize = 8;

/// Parts, nets, wires and steps a call may name: a breadboard holds far less.
const PARTS: usize = 80;
const NETS: usize = 200;
const WIRES: usize = 400;
const STEPS: usize = 64;
/// Points and buses to watch in a call.
const WATCHED: usize = 16;

/// What a server gives each session, and all of them together.
#[derive(Debug, Clone)]
pub(super) struct Limits {
    /// Sessions at once.
    pub(super) sessions: usize,
    /// Sessions at once of one address.
    pub(super) per_address: usize,
    /// How long one lasts with no call.
    pub(super) idle: Duration,
    /// And how long one that built nothing does, when that is less.
    pub(super) unbuilt: Duration,
    /// Projects a session keeps.
    pub(super) projects: usize,
    /// Bytes of all the files of a session.
    pub(super) bytes: u64,
    /// Runs and compiles at once, of every session.
    pub(super) at_once: usize,
    /// Runs and compiles a session may ask for in a minute.
    pub(super) per_minute: u32,
    /// How long a run or a compile waits for its turn.
    pub(super) wait: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            sessions: 64,
            per_address: 8,
            idle: Duration::from_secs(3600),
            unbuilt: Duration::from_secs(300),
            projects: 16,
            bytes: 2 * 1024 * 1024,
            at_once: 2,
            per_minute: 12,
            wait: Duration::from_secs(15),
        }
    }
}

/// A server for strangers: its sessions, and what they share.
#[derive(Debug)]
pub(super) struct Hosted {
    /// The folder the folders of the sessions are in, as the system names it.
    root: PathBuf,
    /// The address of the page that shows a project.
    page: String,
    /// The address this server is reached at, by the page.
    public: String,
    limits: Limits,
    sessions: Mutex<Sessions>,
    /// How the last runs ended, each by the id of its session.
    runs: Runs,
    /// Runs and compiles going on.
    working: Mutex<usize>,
    freed: Condvar,
}

#[derive(Debug, Default)]
struct Sessions {
    by_id: HashMap<String, Arc<Session>>,
    /// The id of the session a link is of.
    by_share: HashMap<String, String>,
}

/// One client, from its `initialize` until it ends or is forgotten.
#[derive(Debug)]
pub(super) struct Session {
    /// What the client proves itself with: `Mcp-Session-Id`.
    pub(super) id: String,
    /// What is in its links: it reads the projects, and proves nothing.
    share: String,
    folder: PathBuf,
    /// The address it was started from.
    from: IpAddr,
    /// Whether it keeps a project.
    has_built: AtomicBool,
    seen: Mutex<Instant>,
    spent: Mutex<Rate>,
    /// Held while its files are read or written, so a link never answers
    /// half of a `build`.
    files: Mutex<()>,
}

/// Why a session does not start.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refused {
    /// The address has as many as it may.
    Address(usize),
    /// The server has.
    Full(usize),
    /// Something of this computer is wrong.
    Failed(String),
}

/// An address as sessions are counted by it: whoever has one of IPv6 has a
/// whole network of them, of 64 bits, and is counted by that.
fn counted(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(six) => {
            let [a, b, c, d, ..] = six.segments();
            IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
        }
        four @ IpAddr::V4(_) => four,
    }
}

/// How much a session may still ask for: it fills back in a minute.
#[derive(Debug)]
struct Rate {
    left: f64,
    at: Instant,
}

/// A turn to run or compile, given back when it is dropped.
#[derive(Debug)]
pub(super) struct Turn<'a>(&'a Hosted);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *lock(&self.0.working) -= 1;
        self.0.freed.notify_one();
    }
}

/// A lock, also after something panicked while holding it: what it guards
/// here is never left half done.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Random bytes from the system, as text: nobody guesses them.
fn secret(bytes: usize) -> Result<String, String> {
    use std::fmt::Write as _;
    let mut random = vec![0_u8; bytes];
    getrandom::fill(&mut random).map_err(|e| format!("no randomness from the system: {e}"))?;
    Ok(random.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    }))
}

/// Whether that is the name of the folder of a session: `s-` and 32 hex.
fn is_session_folder(name: &str) -> bool {
    name.strip_prefix("s-").is_some_and(|hex| {
        hex.len() == 32
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// An address of the web with nothing in it that would break a link.
pub(super) fn address(text: &str, what: &str) -> Result<String, String> {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    let fine = rest.is_some_and(|rest| {
        !rest.is_empty()
            && !rest.starts_with('/')
            && rest
                .chars()
                .all(|c| c.is_ascii_graphic() && !"#\"'<>\\`{}|^".contains(c))
    });
    if fine {
        Ok(text.to_owned())
    } else {
        Err(format!(
            "{what} takes an address such as https://example.org/, not {text:?}"
        ))
    }
}

/// A text as it goes in the query of an address.
fn in_query(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~:/".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The name of a project, from what was given as its `path`: one word, with
/// nothing that leads out of a folder.
pub(super) fn named(path: &str) -> Result<&str, String> {
    /// Names that are devices on Windows, whatever comes after a dot.
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];
    let stem = path.strip_suffix(".json").unwrap_or(path);
    let is_word = !stem.is_empty()
        && stem.len() <= 64
        && stem.starts_with(|c: char| c.is_ascii_alphanumeric())
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let lower = stem.to_ascii_lowercase();
    let is_device = DEVICES.iter().any(|device| {
        lower
            .strip_prefix(device)
            .is_some_and(|rest| rest.len() <= 1 && rest.bytes().all(|b| b.is_ascii_digit()))
    });
    if is_word && !is_device {
        Ok(stem)
    } else {
        let given: String = path.chars().take(80).collect();
        Err(format!(
            "on this server `path` is the name of a project, such as night-light: up to 64 \
             letters, digits, - and _, starting with a letter or a digit, and no folder. \
             {given:?} is not one"
        ))
    }
}

/// Refuses what is there and is not a plain file: a link to somewhere else
/// is not followed.
fn plain(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_file() => Ok(()),
        Ok(_) => Err(format!(
            "{} is not a plain file, and is left alone",
            path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

impl Rate {
    /// Takes one of what is left of `per_minute`, or answers how many seconds
    /// until there is one.
    fn take(&mut self, per_minute: u32, now: Instant) -> Result<(), u64> {
        let most = f64::from(per_minute);
        let since = now.saturating_duration_since(self.at).as_secs_f64();
        self.left = (self.left + since * most / 60.0).min(most);
        self.at = now;
        if self.left >= 1.0 {
            self.left -= 1.0;
            return Ok(());
        }
        let wait = ((1.0 - self.left) * 60.0 / most.max(1.0)).ceil();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Err((wait as u64).max(1))
    }
}

impl Hosted {
    /// A server that keeps its sessions under `root`, which is made when it
    /// is not there. What an earlier server left in it is removed: only
    /// folders it named itself.
    pub(super) fn new(
        root: &Path,
        page: &str,
        public: &str,
        limits: Limits,
    ) -> Result<Self, String> {
        let told = |error: std::io::Error| format!("{}: {error}", root.display());
        if !root.exists() {
            let mut maker = std::fs::DirBuilder::new();
            maker.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                maker.mode(0o700);
            }
            maker.create(root).map_err(told)?;
        }
        let root = root.canonicalize().map_err(told)?;
        for entry in std::fs::read_dir(&root).map_err(told)?.flatten() {
            let is_ours = is_session_folder(&entry.file_name().to_string_lossy());
            // A link is not a folder: it is not gone into.
            if is_ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        Ok(Self {
            root,
            page: address(page, "--page")?,
            public: address(public, "--public")?
                .trim_end_matches('/')
                .to_owned(),
            limits,
            sessions: Mutex::default(),
            runs: Runs::new(RUNS),
            working: Mutex::new(0),
            freed: Condvar::new(),
        })
    }

    /// Starts a session for somebody at an address, when there is room for one
    /// more.
    pub(super) fn begin(&self, from: IpAddr) -> Result<Arc<Session>, Refused> {
        self.sweep();
        let secret = |bytes| secret(bytes).map_err(Refused::Failed);
        let from = counted(from);
        let session = Arc::new(Session {
            id: secret(32)?,
            share: secret(16)?,
            folder: self.root.join(format!("s-{}", secret(16)?)),
            from,
            has_built: AtomicBool::new(false),
            seen: Mutex::new(Instant::now()),
            spent: Mutex::new(Rate {
                left: f64::from(self.limits.per_minute),
                at: Instant::now(),
            }),
            files: Mutex::new(()),
        });
        let mut sessions = lock(&self.sessions);
        let of_address = sessions.by_id.values().filter(|kept| kept.from == from);
        if of_address.count() >= self.limits.per_address {
            return Err(Refused::Address(self.limits.per_address));
        }
        if sessions.by_id.len() >= self.limits.sessions {
            return Err(Refused::Full(self.limits.sessions));
        }
        let mut maker = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            maker.mode(0o700);
        }
        maker
            .create(&session.folder)
            .map_err(|e| Refused::Failed(format!("no folder for the session: {}", e.kind())))?;
        sessions
            .by_share
            .insert(session.share.clone(), session.id.clone());
        sessions.by_id.insert(session.id.clone(), session.clone());
        Ok(session)
    }

    /// The session of that id, which is seen now.
    pub(super) fn find(&self, id: &str) -> Option<Arc<Session>> {
        self.sweep();
        let session = lock(&self.sessions).by_id.get(id).cloned()?;
        session.touch();
        Some(session)
    }

    /// Ends a session and removes what it kept. Whether there was one.
    pub(super) fn end(&self, id: &str) -> bool {
        let ended = {
            let mut sessions = lock(&self.sessions);
            let ended = sessions.by_id.remove(id);
            if let Some(session) = &ended {
                sessions.by_share.remove(&session.share);
            }
            ended
        };
        ended.is_some_and(|session| {
            self.runs.forget(&session.id);
            session.forget();
            true
        })
    }

    /// Forgets the sessions nobody called for too long, with their folders:
    /// sooner the ones that keep nothing.
    pub(super) fn sweep(&self) {
        let now = Instant::now();
        let gone: Vec<Arc<Session>> = {
            let mut sessions = lock(&self.sessions);
            let is_gone = |session: &Session| {
                let idle = if session.has_built.load(Ordering::Relaxed) {
                    self.limits.idle
                } else {
                    self.limits.idle.min(self.limits.unbuilt)
                };
                now.saturating_duration_since(*lock(&session.seen)) > idle
            };
            let gone: Vec<_> = sessions
                .by_id
                .values()
                .filter(|s| is_gone(s))
                .cloned()
                .collect();
            for session in &gone {
                sessions.by_id.remove(&session.id);
                sessions.by_share.remove(&session.share);
            }
            gone
        };
        for session in gone {
            self.runs.forget(&session.id);
            session.forget();
        }
    }

    /// How often this should look for sessions to forget.
    pub(super) fn sweeps_every(&self) -> Duration {
        (self.limits.idle.min(self.limits.unbuilt) / 4)
            .clamp(Duration::from_millis(50), Duration::from_secs(30))
    }

    /// How many sessions there are.
    #[cfg(test)]
    pub(super) fn count(&self) -> usize {
        lock(&self.sessions).by_id.len()
    }

    /// What a link answers: the project of that name of the session the key
    /// is of, with its program and the source of it, in one text.
    pub(super) fn shared(&self, share: &str, name: &str) -> Option<String> {
        self.sweep();
        let session = {
            let sessions = lock(&self.sessions);
            let id = sessions.by_share.get(share)?;
            sessions.by_id.get(id).cloned()?
        };
        session.touch();
        let place = Place::Hosted(self, &session);
        let files = place.files(name)?.ok()?;
        let _held = lock(&session.files);
        let project = std::fs::read_to_string(&files.project).ok()?;
        let firmware = Project::read(&project).ok()?.firmware;
        let firmware = place.beside(&files.project, &firmware).ok()?;
        let hex = std::fs::read_to_string(firmware).ok()?;
        // What it was made from, a sketch or plain C: `build` keeps one.
        let code = crate::follow::ENDINGS
            .iter()
            .find_map(|ending| std::fs::read_to_string(files.project.with_extension(ending)).ok());
        Bundle::write(&project, &hex, code.as_deref()).ok()
    }

    /// A turn to run or compile for a session: refused when it asked for too
    /// many in a minute, or when the server stays busy for too long.
    fn turn(&self, session: &Session) -> Result<Turn<'_>, String> {
        let per_minute = self.limits.per_minute;
        if let Err(wait) = lock(&session.spent).take(per_minute, Instant::now()) {
            return Err(format!(
                "this session ran and compiled {per_minute} times in a minute, the most it may \
                 here: wait {wait} s, and ask for more in each `run`"
            ));
        }
        let until = Instant::now() + self.limits.wait;
        let mut working = lock(&self.working);
        while *working >= self.limits.at_once {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!(
                    "this server is busy: {} runs and compiles of others are going on. Try \
                     again in a few seconds",
                    *working
                ));
            }
            let waited = self.freed.wait_timeout(working, left);
            working = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        *working += 1;
        Ok(Turn(self))
    }
}

impl Session {
    fn touch(&self) {
        *lock(&self.seen) = Instant::now();
    }

    /// Removes its folder, once nothing is being written in it.
    fn forget(&self) {
        let _held = lock(&self.files);
        let _ = std::fs::remove_dir_all(&self.folder);
    }

    /// The key that is in the links of this session.
    #[cfg(test)]
    pub(super) fn share(&self) -> &str {
        &self.share
    }

    /// The folder its projects are in.
    #[cfg(test)]
    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }
}

/// The tools that reach the ports of the computer.
const USB: [&str; 3] = ["ports", "send", "hear"];

/// Whether a tool is about how a project was, which is kept only on the
/// computer of the person.
fn is_of_history(tool: &str) -> bool {
    matches!(tool, "history" | "restore")
}

impl Place<'_> {
    /// Whether it is this computer, where a person may be at the window on
    /// the same project.
    pub(super) fn is_here(&self) -> bool {
        matches!(self, Self::Local)
    }

    /// What an assistant is told on arriving.
    pub(super) fn how(&self) -> &'static str {
        match self {
            Self::Local => super::HOW,
            Self::Hosted(..) => HOW,
        }
    }

    /// The tools, as they are at this place.
    pub(super) fn tools(&self) -> Value {
        let mut tools = super::tools();
        if matches!(self, Self::Local) {
            return tools;
        }
        if let Some(tools) = tools.as_array_mut() {
            tools.retain(|tool| {
                let name = tool["name"].as_str();
                name.is_some_and(|name| self.has(name) && !is_of_history(name))
            });
        }
        for tool in tools.as_array_mut().into_iter().flatten() {
            let name = tool["name"].as_str().unwrap_or_default().to_owned();
            // Only where there is one: asking for it by its name would make it.
            if let Some(path) = tool.pointer_mut("/inputSchema/properties/path") {
                let example = " Or `example:<name>`, with a name `parts` lists.";
                let also = matches!(
                    name.as_str(),
                    "read" | "check" | "run" | "shopping" | "schematic"
                );
                path["description"] = json!(format!("{NAME}{}", if also { example } else { "" }));
            }
            if name == "show" {
                tool["title"] = json!("Show a project in the page");
                tool["description"] = json!(SHOW);
            }
        }
        tools
    }

    /// Whether there is a tool of this name here. A stranger is given none
    /// that reaches what is plugged into the server, and has nothing to report
    /// of this computer, nor of what others did on it.
    pub(super) fn has(&self, tool: &str) -> bool {
        self.is_here() || !(USB.contains(&tool) || tool == "report")
    }

    /// Refuses a call that asks for more than a stranger is given.
    pub(super) fn allows(&self, tool: &str, args: &Value) -> Result<(), String> {
        if matches!(self, Self::Local) {
            return Ok(());
        }
        if is_of_history(tool) {
            return Err(format!(
                "`{tool}` is not on this server, which keeps no versions: `read` a project before \
                 you change it, and `build` what it answered to go back"
            ));
        }
        let most: &[(&str, usize)] = match tool {
            "build" => &[("parts", PARTS), ("nets", NETS), ("wires", WIRES)],
            "duplicate" => &[("parts", PARTS)],
            "run" => &[("steps", STEPS), ("watch", WATCHED)],
            _ => &[],
        };
        for (key, most) in most {
            let given = args[*key].as_array().map_or(0, Vec::len);
            if given > *most {
                return Err(format!(
                    "`{key}` has {given}, and {most} is the most a call takes on this server"
                ));
            }
        }
        match args["code"].as_str() {
            Some(code) if code.len() > sandbox::SOURCE => Err(format!(
                "`code` is {} bytes, and {} is the most that is compiled on this server",
                code.len(),
                sandbox::SOURCE
            )),
            _ => Ok(()),
        }
    }

    /// Refuses a project with more parts than a stranger may keep, however it
    /// came to have them.
    pub(super) fn takes(&self, parts: usize) -> Result<(), String> {
        if matches!(self, Self::Local) || parts <= PARTS {
            return Ok(());
        }
        Err(format!(
            "with them the project would have {parts} parts, and {PARTS} is the most on this \
             server"
        ))
    }

    /// The files of a project by its name, at a place that keeps them in a
    /// folder of its own. Nowhere else: a name leads to no other folder, and
    /// what is there under it is a plain file or nothing.
    pub(super) fn files(&self, path: &str) -> Option<Result<Files, String>> {
        let Self::Hosted(host, session) = self else {
            return None;
        };
        let files = named(path).and_then(|stem| {
            let project = session.folder.join(format!("{stem}.json"));
            // The folder is still the one that was made, under the root.
            let folder = std::fs::symlink_metadata(&session.folder)
                .ok()
                .filter(std::fs::Metadata::is_dir)
                .and_then(|_| session.folder.canonicalize().ok())
                .filter(|folder| folder.parent() == Some(host.root.as_path()));
            if folder.is_none() {
                return Err("this session has no folder any more: start another".to_owned());
            }
            let files = Files {
                firmware: project.with_extension("hex"),
                project,
            };
            for file in [&files.project, &files.firmware] {
                plain(file)?;
            }
            for ending in crate::follow::ENDINGS {
                plain(&files.project.with_extension(ending))?;
            }
            Ok(files)
        });
        Some(files)
    }

    /// The file beside a project that the project names as its firmware.
    /// Hosted, that is only the one `build` writes for it.
    pub(super) fn beside(&self, project: &Path, name: &str) -> Result<PathBuf, String> {
        let beside = project.with_file_name(name);
        match self {
            Self::Hosted(..) if beside != project.with_extension("hex") => Err(format!(
                "the project names {name:?} as its firmware, which is not its own"
            )),
            _ => Ok(beside),
        }
    }

    /// Where it is kept how the last runs ended.
    pub(super) fn runs(&self) -> &Runs {
        match self {
            Self::Local => &HERE,
            Self::Hosted(host, _) => &host.runs,
        }
    }

    /// Whose runs are kept there: one session does not go on from another's.
    pub(super) fn who(&self) -> &str {
        match self {
            Self::Local => "",
            Self::Hosted(_, session) => &session.id,
        }
    }

    /// Holds the files of the session while they are read.
    pub(super) fn hold(&self) -> Option<MutexGuard<'_, ()>> {
        match self {
            Self::Local => None,
            Self::Hosted(_, session) => Some(lock(&session.files)),
        }
    }

    /// Whether there is room for a project that takes `bytes`, in place of
    /// what its files hold now. The files stay held until what is answered is
    /// dropped, so they are written with nobody reading.
    pub(super) fn room(
        &self,
        files: &Files,
        bytes: u64,
    ) -> Result<Option<MutexGuard<'_, ()>>, String> {
        let Self::Hosted(host, session) = self else {
            return Ok(None);
        };
        let held = lock(&session.files);
        let sources = crate::follow::ENDINGS.map(|ending| files.project.with_extension(ending));
        let own = [&files.project, &files.firmware, &sources[0], &sources[1]];
        let (mut projects, mut others) = (0, 0_u64);
        let entries = std::fs::read_dir(&session.folder)
            .map_err(|_| "this session has no folder any more: start another")?;
        for entry in entries.flatten() {
            let path = entry.path();
            let is_project = path.extension().is_some_and(|kind| kind == "json");
            projects += usize::from(is_project && path != files.project);
            if !own.contains(&&path) {
                others += entry.metadata().map_or(0, |found| found.len());
            }
        }
        if projects >= host.limits.projects {
            return Err(format!(
                "this session keeps {projects} projects, the most it may here: `build` over one \
                 of them"
            ));
        }
        let all = others.saturating_add(bytes);
        if all > host.limits.bytes {
            return Err(format!(
                "with this the session would keep {all} bytes, and {} is the most it may here",
                host.limits.bytes
            ));
        }
        Ok(Some(held))
    }

    /// A project was written: where sessions are counted, this one has
    /// something to lose.
    pub(super) fn built(&self) {
        if let Self::Hosted(_, session) = self {
            session.has_built.store(true, Ordering::Relaxed);
        }
    }

    /// A turn to run, where turns are counted.
    pub(super) fn turn(&self) -> Result<Option<Turn<'_>>, String> {
        match self {
            Self::Local => Ok(None),
            Self::Hosted(host, session) => host.turn(session).map(Some),
        }
    }

    /// Compiles firmware: here with the compiler there is, and for a stranger
    /// shut in a container, when it is its turn.
    pub(super) fn compile(&self, code: &str) -> Result<(String, String), String> {
        match self {
            Self::Local => firmware::compile(code),
            Self::Hosted(host, session) => {
                let _turn = host.turn(session)?;
                sandbox::compile(code)
            }
        }
    }

    /// What `show` answers where there is no window: a link for the page.
    pub(super) fn link(&self, files: &Files) -> Option<String> {
        let Self::Hosted(host, session) = self else {
            return None;
        };
        let name = files.project.file_stem()?.to_string_lossy();
        let from = format!("{}/shared/{}/{name}", host.public, session.share);
        let asks = if host.page.contains('?') { '&' } else { '?' };
        Some(format!(
            "{name} opens in the Protobench page, in 3D and running, at this link. Give it to \
             the person:\n{}{asks}from={}\nIt shows the project as the last `build` left it: \
             after another `build`, they open it again. The link works for as long as this \
             session does.",
            host.page,
            in_query(&from)
        ))
    }

    /// Takes out of an answer where on this computer the session is kept:
    /// a stranger is told names, not folders.
    pub(super) fn tidy(&self, reply: &mut Value) {
        let Self::Hosted(_, session) = self else {
            return;
        };
        let folder = session.folder.display().to_string();
        let inside = format!("{folder}{}", std::path::MAIN_SEPARATOR);
        let content = reply["result"]["content"].as_array_mut();
        for item in content.into_iter().flatten() {
            if let Some(text) = item["text"].as_str() {
                let text = text.replace(&inside, "").replace(&folder, "this session");
                item["text"] = json!(text);
            }
        }
    }
}
