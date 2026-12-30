//! Who else is at work on this computer: each `protobench mcp` tells here
//! what assistant it serves, on what project and what was just done, and the
//! window reads it.
//!
//! It is a folder of the person's with two small files for each server: what
//! it tells, and one it holds locked for as long as it runs. The system lets
//! go of the lock however a server ends, so one that was killed is known to
//! be gone, and what it left is swept.

use std::{
    fs::{File, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use protobench_project::Changes;
use serde::{Deserialize, Serialize};

/// How many of the last things it did a server tells.
const ACTS: usize = 12;
/// How long a name of an assistant is shown, in letters.
const NAME: usize = 32;
/// How much is told of why something was refused, in letters.
const WHY: usize = 240;

/// What an assistant did.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Act {
    /// Which one it is, of those its server told: they go up.
    pub(crate) n: u64,
    /// When it was done, in milliseconds since 1970.
    pub(crate) at: u64,
    /// The project it was done to, by its file.
    pub(crate) project: String,
    /// The tool it was done with.
    pub(crate) tool: String,
    /// What a `build` changed of the circuit.
    pub(crate) changes: Changes,
    /// How many bytes the program takes that a `build` compiled.
    pub(crate) program: Option<usize>,
    /// How long a `run` ran, in milliseconds of the bench.
    pub(crate) ran: Option<u64>,
    /// Whether that run told of something that would burn.
    pub(crate) danger: bool,
    /// Why it was refused, when it was.
    pub(crate) refused: Option<String>,
}

/// What a server tells of itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    /// What the assistant calls itself.
    pub(crate) client: String,
    /// The project it was last on, by its file.
    pub(crate) project: Option<String>,
    /// The tool it is at right now.
    pub(crate) doing: Option<String>,
    /// When it last asked for something, in milliseconds since 1970.
    pub(crate) seen: u64,
    /// For how long after that it counts as there, in milliseconds: for a
    /// server that goes on when the assistant leaves. `None` is until the
    /// server ends.
    pub(crate) lasts: Option<u64>,
    pub(crate) acts: Vec<Act>,
}

impl State {
    /// Whether the assistant is still there.
    fn is_there(&self, now: u64) -> bool {
        let is_over = |lasts| now.saturating_sub(self.seen) > lasts;
        self.doing.is_some() || !self.lasts.is_some_and(is_over)
    }
}

/// The time, in milliseconds since 1970.
pub(crate) fn now() -> u64 {
    milliseconds(SystemTime::now())
}

/// A time, in milliseconds since 1970.
pub(crate) fn milliseconds(at: SystemTime) -> u64 {
    let since = at.duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

/// The one name of a project file, whichever way it was reached.
pub(crate) fn key(project: &Path) -> String {
    let whole = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
    whole.to_string_lossy().into_owned()
}

/// Where servers tell. A test has a folder of its own, so that it neither
/// shows in the window of whoever runs it nor sees who is there.
pub(crate) fn folder() -> Option<PathBuf> {
    if cfg!(test) {
        let name = format!("protobench-live-{}", std::process::id());
        return Some(std::env::temp_dir().join(name));
    }
    Some(crate::toolchain::folder()?.join("live"))
}

/// Text from someone else, on one line and no longer than there is room for.
fn plain(text: &str, most: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut short: String = text.trim().chars().take(most).collect();
    if short.len() < text.trim().len() {
        short.push('…');
    }
    short
}

/// What an assistant is called, by what it says of itself: `claude-code` is
/// Claude Code.
pub(crate) fn called(client: &str) -> String {
    let words = client
        .split(['-', '_', ' '])
        .filter(|word| !word.is_empty());
    let words = words.map(|word| {
        let mut letters = word.chars();
        let first = letters.next().map(char::to_uppercase);
        first
            .into_iter()
            .flatten()
            .chain(letters)
            .collect::<String>()
    });
    match words.collect::<Vec<_>>().join(" ").as_str() {
        "" => "MCP".to_owned(),
        "Claude Ai" => "Claude".to_owned(),
        name => plain(name, NAME),
    }
}

/// A server, telling.
#[derive(Debug)]
pub(crate) struct Live {
    told: PathBuf,
    lock: PathBuf,
    /// Held for as long as this is.
    held: Option<File>,
    pub(crate) state: State,
    count: u64,
}

impl Live {
    /// Begins to tell in a folder.
    pub(crate) fn new(folder: &Path, client: &str, lasts: Option<u64>) -> std::io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let name = format!(
            "{}-{}",
            std::process::id(),
            since.unwrap_or_default().as_nanos()
        );
        let lock = folder.join(format!("{name}.lock"));
        let held = File::create(&lock)?;
        held.lock()?;
        let live = Self {
            told: folder.join(format!("{name}.json")),
            lock,
            held: Some(held),
            state: State {
                client: client.to_owned(),
                seen: now(),
                lasts,
                ..State::default()
            },
            count: 0,
        };
        // Only now that the lock is held is there something to read.
        live.tell()?;
        Ok(live)
    }

    /// Writes what there is to tell, whole or not at all.
    fn tell(&self) -> std::io::Result<()> {
        let text = serde_json::to_string(&self.state)?;
        let beside = self.told.with_extension("writing");
        std::fs::write(&beside, text)?;
        std::fs::rename(&beside, &self.told)
    }

    /// The assistant asked for something of a project, and it is being done.
    pub(crate) fn begin(&mut self, tool: &str, project: Option<String>) {
        self.state.seen = now();
        self.state.doing = Some(tool.to_owned());
        if project.is_some() {
            self.state.project = project;
        }
        let _ = self.tell();
    }

    /// It is done. What is of no project is not told as something done.
    pub(crate) fn end(&mut self, act: Option<Act>) {
        self.state.seen = now();
        self.state.doing = None;
        if let Some(mut act) = act {
            self.count += 1;
            (act.n, act.at) = (self.count, self.state.seen);
            act.refused = act.refused.map(|why| plain(&why, WHY));
            // Looking twice is one thing.
            let again = |last: &Act| {
                act.tool == "read" && last.tool == "read" && last.project == act.project
            };
            if self.state.acts.last().is_some_and(again) {
                self.state.acts.pop();
            }
            self.state.acts.push(act);
            if self.state.acts.len() > ACTS {
                self.state.acts.remove(0);
            }
        }
        let _ = self.tell();
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.told);
        drop(self.held.take());
        let _ = std::fs::remove_file(&self.lock);
    }
}

/// An assistant that is there: its server, by a name of its own, and what it
/// tells.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Present {
    pub(crate) id: String,
    pub(crate) state: State,
}

/// Who is there, the last to have asked for something first. What was left
/// by a server that is gone is swept.
pub(crate) fn present(folder: &Path) -> Vec<Present> {
    let Ok(files) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for file in files.flatten() {
        let path = file.path();
        if path.extension().is_none_or(|kind| kind != "json") {
            continue;
        }
        let lock = path.with_extension("lock");
        let is_held = File::open(&lock)
            .is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)));
        if !is_held {
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(&lock);
            continue;
        }
        let text = std::fs::read_to_string(&path).ok();
        let state = text.and_then(|text| serde_json::from_str::<State>(&text).ok());
        let id = path.file_stem().unwrap_or_default().to_string_lossy();
        if let Some(state) = state.filter(|state| state.is_there(now())) {
            all.push(Present {
                id: id.into_owned(),
                state,
            });
        }
    }
    all.sort_by(|a, b| (b.state.seen, &b.id).cmp(&(a.state.seen, &a.id)));
    all
}

/// The files of a project, held while they are written: the window and a
/// server never both read, decide and write at once. Where it cannot be held
/// they are written all the same.
#[derive(Debug)]
pub(crate) struct Held {
    _file: Option<File>,
}

/// Holds the files of a project, once whoever has them lets go: that takes
/// as long as writing a few small files.
pub(crate) fn hold(project: &Path) -> Held {
    let mut hash = DefaultHasher::new();
    key(project).hash(&mut hash);
    let file = folder().and_then(|folder| {
        std::fs::create_dir_all(&folder).ok()?;
        let path = folder.join(format!("{:016x}.hold", hash.finish()));
        let options = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path);
        let file = options.ok()?;
        file.lock().ok()?;
        Some(file)
    });
    Held { _file: file }
}

/// The server this process is, once an assistant spoke to it.
static HERE: Mutex<Option<Live>> = Mutex::new(None);

fn here() -> MutexGuard<'static, Option<Live>> {
    HERE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long a server over HTTP, which is not told when an assistant leaves,
/// takes one for there.
const QUIET: u64 = 10 * 60 * 1_000;
/// Whether this server goes on when an assistant leaves.
static STAYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// This server is one that goes on when an assistant leaves.
pub(crate) fn stays() {
    STAYS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// An assistant arrived, with the name it gave itself.
pub(crate) fn arrive(client: &str) {
    let mut here = here();
    if let Some(live) = &mut *here {
        client.clone_into(&mut live.state.client);
        live.end(None);
        return;
    }
    let lasts = STAYS
        .load(std::sync::atomic::Ordering::Relaxed)
        .then_some(QUIET);
    // With nowhere to tell it, the bench works as well.
    *here = folder().and_then(|folder| Live::new(&folder, client, lasts).ok());
}

/// The assistant is gone.
pub(crate) fn leave() {
    drop(here().take());
}

/// It asked for something, which is begun.
pub(crate) fn begin(tool: &str, project: Option<&Path>) {
    if here().is_none() {
        arrive("");
    }
    if let Some(live) = &mut *here() {
        live.begin(tool, project.map(key));
    }
}

/// And done.
pub(crate) fn end(act: Option<Act>) {
    if let Some(live) = &mut *here() {
        live.end(act);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let name = format!("protobench-live-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn an_assistant_is_there_from_when_it_speaks_until_it_leaves() {
        let folder = scratch("there");
        assert_eq!(present(&folder), []);
        let mut live = Live::new(&folder, "claude-code", None).unwrap();
        let [there] = &present(&folder)[..] else {
            panic!("one is there");
        };
        assert_eq!(there.state.client, "claude-code");
        assert_eq!(there.state.project, None);

        live.begin("build", Some("/bench/lamp.json".to_owned()));
        assert_eq!(present(&folder)[0].state.doing.as_deref(), Some("build"));
        let act = Act {
            project: "/bench/lamp.json".to_owned(),
            tool: "build".to_owned(),
            program: Some(924),
            ..Act::default()
        };
        live.end(Some(act.clone()));
        let there = &present(&folder)[0].state;
        assert_eq!(there.doing, None);
        assert_eq!((there.acts.len(), there.acts[0].n), (1, 1));
        assert_eq!(there.acts[0].program, Some(924));
        // It tells the last things it did, and not all it ever did.
        for _ in 0..30 {
            live.end(Some(act.clone()));
        }
        let acts = &present(&folder)[0].state.acts;
        assert_eq!((acts.len(), acts.last().unwrap().n), (ACTS, 31));

        // Two at once are two, and each leaves by itself.
        let other = Live::new(&folder, "cursor", None).unwrap();
        assert_eq!(present(&folder).len(), 2);
        drop(live);
        assert_eq!(present(&folder)[0].state.client, "cursor");
        drop(other);
        assert_eq!(present(&folder), []);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn one_that_was_killed_is_gone_and_what_it_left_is_swept() {
        let folder = scratch("killed");
        let live = Live::new(&folder, "claude-code", None).unwrap();
        // Its files as they stay behind, with nobody holding the lock.
        let text = std::fs::read_to_string(&live.told).unwrap();
        std::fs::write(folder.join("1-1.json"), text).unwrap();
        std::fs::write(folder.join("1-1.lock"), "").unwrap();
        assert_eq!(present(&folder).len(), 1);
        assert!(!folder.join("1-1.json").exists());
        assert!(!folder.join("1-1.lock").exists());
        drop(live);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn over_http_one_that_is_quiet_for_long_is_taken_for_gone() {
        let mut state = State {
            seen: 1_000,
            lasts: Some(500),
            ..State::default()
        };
        assert!(state.is_there(1_400));
        assert!(!state.is_there(1_600));
        // Not in the middle of something, however long it takes.
        state.doing = Some("run".to_owned());
        assert!(state.is_there(9_000));
    }

    #[test]
    fn an_assistant_is_called_by_a_name_a_person_knows() {
        assert_eq!(called("claude-code"), "Claude Code");
        assert_eq!(called("claude-ai"), "Claude");
        assert_eq!(called(""), "MCP");
        assert_eq!(called("Zed"), "Zed");
        let long = called(&format!("a\n{}", "b".repeat(90)));
        assert_eq!(long.chars().count(), NAME + 1);
        assert!(!long.contains('\n'));
    }
}
