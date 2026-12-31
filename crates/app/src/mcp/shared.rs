//! A person at the window while an assistant builds: what the person did to a
//! project since the assistant last read it is in the file, and the assistant
//! does not know. A `build` tells the whole circuit, so it would throw that
//! away; here it is put in what was told, and the circuit is laid around it.
//!
//! What only the person touched stays. Of what both did, the assistant's is
//! the last one, and stays. What was kept is said in the answer, for the
//! assistant to know, and is the person's until the assistant reads it.

use std::fmt::Write as _;
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use protobench_project::{Changes, Part, Project, Wire};
use serde_json::{Map, Value, json};

use super::circuit;

/// How many projects it is remembered of what was told of them.
const MOST: usize = 32;

/// What an assistant knows of a project: as it read it, or told it.
#[derive(Debug, Clone, Default)]
struct Known {
    project: Option<Project>,
    /// The source of its program.
    code: Option<String>,
}

static KNOWN: Mutex<Vec<(PathBuf, Known)>> = Mutex::new(Vec::new());

fn known() -> MutexGuard<'static, Vec<(PathBuf, Known)>> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn of(path: &Path) -> Known {
    let all = known();
    let found = all.iter().find(|(known, _)| known == path);
    found.map(|(_, known)| known.clone()).unwrap_or_default()
}

fn learn(path: &Path, change: impl FnOnce(&mut Known)) {
    let mut all = known();
    let at = all.iter().position(|(known, _)| known == path);
    let (path, mut what) =
        at.map_or_else(|| (path.to_owned(), Known::default()), |at| all.remove(at));
    change(&mut what);
    all.push((path, what));
    if all.len() > MOST {
        all.remove(0);
    }
}

/// The project as the assistant knows it, if it does.
pub(super) fn project(path: &Path) -> Option<Project> {
    of(path).project
}

/// The assistant read a project, and its source when that is there.
pub(super) fn read(path: &Path, project: &Project, code: Option<&str>) {
    learn(path, |known| {
        known.project = Some(project.clone());
        known.code = code.map(str::to_owned);
    });
}

/// The assistant built: what it knows is what it told, without what was kept
/// of the person. `None` leaves what it knows as it was.
pub(super) fn built(path: &Path, base: Option<Project>, code: Option<&str>) {
    learn(path, |known| {
        if base.is_some() {
            known.project = base;
        }
        if let Some(code) = code {
            known.code = Some(code.to_owned());
        }
    });
}

/// The assistant had these put in the project: it knows them too, when it
/// knows the rest.
pub(super) fn added(path: &Path, parts: Vec<Part>, wires: Vec<Wire>) {
    learn(path, |known| {
        if let Some(project) = &mut known.project {
            // One of that name that the person took away is not that one.
            let is_new = |id: &str| parts.iter().any(|part| part.id == id);
            project.parts.retain(|part| !is_new(&part.id));
            project.parts.extend(parts);
            project.wires.extend(wires);
        }
    });
}

/// Whether that code is only what the assistant knew, told again, while the
/// person wrote another: `there` is the source beside the project now.
pub(super) fn is_stale(path: &Path, code: &str, there: Option<&str>) -> bool {
    let known = of(path).code;
    known.as_deref() == Some(code) && there.is_some_and(|there| there != code)
}

/// What the person did since the assistant read or built the project, in
/// words. Nothing, when it knows it all.
pub(super) fn news(path: &Path, now: &Project) -> Option<String> {
    let changes = of(path).project?.changes(now);
    (!changes.is_empty()).then(|| {
        format!(
            "Since you last read it, the person changed the project at the window: {}. `read` \
             tells how it is.",
            told(&changes)
        )
    })
}

/// Changes in words, for an assistant.
fn told(changes: &Changes) -> String {
    let mut all = Vec::new();
    for (names, what) in [
        (&changes.added, "added"),
        (&changes.removed, "took away"),
        (&changes.changed, "changed"),
    ] {
        if !names.is_empty() {
            all.push(format!("{what} {}", names.join(", ")));
        }
    }
    for (wires, what) in [
        (&changes.wired, "wired"),
        (&changes.unwired, "took the wire"),
    ] {
        let wires: Vec<String> = wires.iter().map(|[a, b]| format!("{a} to {b}")).collect();
        if !wires.is_empty() {
            all.push(format!("{what} {}", wires.join(", ")));
        }
    }
    if changes.noted {
        all.push("wrote on the bench".to_owned());
    }
    all.join("; ")
}

/// One thing the person did.
#[derive(Debug, Clone)]
enum Deed {
    /// Each part told with no `legs` stays where it is now, so that what the
    /// person joined to its column still is.
    Settled,
    Placed(Part),
    Set(Part),
    /// Under this name: the assistant may have told another part called the
    /// same.
    Added(Part, String),
    Removed(Part),
    Wired(Wire),
    Unwired(Wire),
}

impl Deed {
    fn told(&self) -> Option<String> {
        let ends = |wire: &Wire| format!("{} to {}", wire.from, wire.to);
        Some(match self {
            Self::Settled => return None,
            Self::Placed(part) => format!("{} moved", part.id),
            Self::Set(part) => format!("{} set to {}", part.id, set(part)),
            Self::Added(part, id) if part.id == *id => {
                format!("{id} added, a {}", circuit::tag(part.kind))
            }
            Self::Added(part, id) => format!(
                "a {} added, now called {id}, for you told another {}",
                circuit::tag(part.kind),
                part.id
            ),
            Self::Removed(part) => format!("{} taken away", part.id),
            Self::Wired(wire) => format!("a wire from {} added", ends(wire)),
            Self::Unwired(wire) => format!("the wire from {} taken away", ends(wire)),
        })
    }
}

/// The settings of a part in words.
fn set(part: &Part) -> String {
    let settings = circuit::settings(part.kind);
    let settings = settings.iter().map(|(key, value)| format!("{key} {value}"));
    settings.collect::<Vec<_>>().join(", ")
}

/// A circuit that was laid with what the person did in it.
#[derive(Debug)]
pub(super) struct Shared {
    pub(super) project: Project,
    /// What the assistant knows of it: all but what is the person's.
    pub(super) base: Project,
    /// What to say of it.
    pub(super) said: String,
}

/// Lays what was told, around what the person did since the assistant last
/// knew the project. `now` is the project as it is in the file, whose names
/// and locks are in what was told already.
pub(super) fn lay(
    path: &Path,
    told: &Value,
    stem: &str,
    firmware: &str,
    now: Option<&Project>,
) -> Result<Shared, String> {
    let mut shared = around(path, told, stem, firmware, now)?;
    if let (Some(base), Some(now)) = (project(path), now) {
        let marks = marked(&mut shared.base, &base, now);
        if !marks.is_empty() {
            let _ = writeln!(
                shared.said,
                "At the window, since you read it, the person did this too, and it is kept: {}.",
                marks.join("; ")
            );
        }
    }
    Ok(shared)
}

/// The names and the locks that the person changed from `base` to `now`, in
/// words. `laid`, what the assistant is taken to know from here on, gets them
/// as they were.
fn marked(laid: &mut Project, base: &Project, now: &Project) -> Vec<String> {
    let mut marks = Vec::new();
    for part in &mut laid.parts {
        let (Some(was), Some(there)) = (base.part(&part.id), now.part(&part.id)) else {
            continue;
        };
        let id = &there.id;
        if there.name != was.name && part.name == there.name {
            marks.push(match &there.name {
                Some(name) => format!("{id} named {name:?}"),
                None => format!("the name of {id} taken away"),
            });
            part.name.clone_from(&was.name);
        }
        if there.locked != was.locked && part.locked == there.locked {
            let done = if there.locked { "locked" } else { "unlocked" };
            marks.push(format!("{id} {done}"));
            part.locked = was.locked;
        }
    }
    marks
}

fn around(
    path: &Path,
    told: &Value,
    stem: &str,
    firmware: &str,
    now: Option<&Project>,
) -> Result<Shared, String> {
    // What is wrong with what was told is said first, whatever the person did.
    let alone = circuit::lay(told, stem, firmware)?;
    let base = of(path).project;
    let deeds = match (&base, now) {
        (Some(base), Some(now)) => deeds(base, now, &alone, told),
        _ => Vec::new(),
    };
    let (base, now) = match (base, now) {
        (Some(base), Some(now)) if !deeds.is_empty() => (base, now),
        _ => {
            return Ok(Shared {
                base: alone.clone(),
                project: alone,
                said: String::new(),
            });
        }
    };
    let lay = |deeds: &[Deed]| {
        let mut laid = circuit::lay(&with(told, deeds, now), stem, firmware)?;
        for deed in deeds {
            if let Deed::Unwired(wire) = deed {
                laid.wires
                    .retain(|laid| !laid.is_along([wire.from, wire.to]));
            }
        }
        laid.breadboard = laid.uses_breadboard();
        laid.check()?;
        Ok::<_, String>(laid)
    };
    let mut kept = deeds.clone();
    let mut dropped = Vec::new();
    let project = if let Ok(laid) = lay(&deeds) {
        laid
    } else {
        // Something of it does not go with what was told: the rest does.
        let mut best = alone;
        kept.clear();
        for deed in deeds {
            kept.push(deed);
            match lay(&kept) {
                Ok(laid) => best = laid,
                Err(why) => dropped.extend(kept.pop().map(|deed| (deed, why))),
            }
        }
        best
    };
    let mut said = String::new();
    let all: Vec<String> = kept.iter().filter_map(Deed::told).collect();
    if !all.is_empty() {
        said = format!(
            "The person changed this project at the window since you read it, and that is kept: \
             {}. `read` it before you change any of that.\n",
            all.join("; ")
        );
    }
    for (deed, why) in dropped {
        if let Some(deed) = deed.told() {
            let _ = writeln!(
                said,
                "Of the person, {deed}, is not kept, for yours is the last: {why}."
            );
        }
    }
    Ok(Shared {
        base: without(&project, &kept, &base),
        project,
        said,
    })
}

/// What the person did from `base` to `now` that `alone`, what the assistant
/// told, does not say otherwise.
fn deeds(base: &Project, now: &Project, alone: &Project, told: &Value) -> Vec<Deed> {
    let has_legs = |id: &str| {
        let mut parts = told["parts"].as_array().into_iter().flatten();
        parts.any(|part| part["id"] == id && !part["legs"].is_null())
    };
    let mut deeds = Vec::new();
    for part in &now.parts {
        let (was, own) = (base.part(&part.id), alone.part(&part.id));
        match (was, own) {
            (Some(was), Some(own)) => {
                // Of one that is locked, it is told where it is now.
                let is_told = part.locked && own.is_placed_as(part);
                let is_as_known = is_told || !has_legs(&own.id) || own.is_placed_as(was);
                if !part.is_placed_as(was) && is_as_known {
                    deeds.push(Deed::Placed(part.clone()));
                }
                if part.kind != was.kind && own.kind == was.kind {
                    deeds.push(Deed::Set(part.clone()));
                }
            }
            (None, None) => deeds.push(Deed::Added(part.clone(), part.id.clone())),
            // Another part that happens to be called the same.
            (None, Some(own)) if circuit::tag(own.kind) != circuit::tag(part.kind) => {
                let id = Project::free_id(&part.id, &[now, alone]);
                deeds.push(Deed::Added(part.clone(), id));
            }
            // Told by the assistant after the answer named it: the same one.
            (None, Some(own)) if !has_legs(&own.id) => deeds.push(Deed::Placed(part.clone())),
            // Or taken away by it.
            (None, Some(_)) | (Some(_), None) => {}
        }
    }
    for was in &base.parts {
        let own = alone.part(&was.id).filter(|own| own.kind == was.kind);
        let own = own.filter(|own| !has_legs(&own.id) || own.is_placed_as(was));
        if now.part(&was.id).is_none() && own.is_some() {
            deeds.push(Deed::Removed(was.clone()));
        }
    }
    let ends = |wire: &Wire| [wire.from, wire.to];
    let changes = base.changes(now);
    let gone = changes.unwired.iter().filter_map(|ends| base.wire(*ends));
    deeds.extend(gone.cloned().map(Deed::Unwired));
    let given = told["wires"].as_array().is_some();
    for wire in changes.wired.iter().filter_map(|ends| now.wire(*ends)) {
        if !(given && alone.wire(ends(wire)).is_some()) {
            deeds.push(Deed::Wired(wire.clone()));
        }
    }
    let is_loose = told["layout"] == "loose";
    if !deeds.is_empty() && !is_loose {
        deeds.insert(0, Deed::Settled);
    }
    deeds
}

/// What was told, with what the person did in it.
fn with(told: &Value, deeds: &[Deed], now: &Project) -> Value {
    let mut told = told.clone();
    let list = |told: &mut Value, key: &str| match told[key].take() {
        Value::Array(list) => list,
        _ => Vec::new(),
    };
    let mut parts = list(&mut told, "parts");
    let mut nets = list(&mut told, "nets");
    let mut wires = list(&mut told, "wires");
    let place = |part: &mut Value, at: &Part| {
        part["legs"] = json!(at.legs);
        part["stand"] = json!(at.stand);
        part["quarters"] = json!(at.turn);
    };
    for deed in deeds {
        let find = |parts: &mut Vec<Value>, id: &str| parts.iter().position(|p| p["id"] == id);
        match deed {
            Deed::Settled => {
                for part in &mut parts {
                    let kind = part["kind"].as_str().unwrap_or_default().to_owned();
                    let there = part["id"].as_str().and_then(|id| now.part(id));
                    if let Some(there) = there
                        && part["legs"].is_null()
                        && circuit::tag(there.kind) == kind
                    {
                        place(part, there);
                    }
                }
            }
            Deed::Placed(there) => {
                if let Some(n) = find(&mut parts, &there.id) {
                    place(&mut parts[n], there);
                }
            }
            Deed::Set(there) => {
                if let Some(n) = find(&mut parts, &there.id) {
                    let mut set: Map<String, Value> = circuit::settings(there.kind);
                    set.insert("id".to_owned(), json!(there.id));
                    set.insert("kind".to_owned(), json!(circuit::tag(there.kind)));
                    for key in ["legs", "stand", "quarters", "name", "locked"] {
                        set.insert(key.to_owned(), parts[n][key].take());
                    }
                    parts[n] = Value::Object(set);
                }
            }
            Deed::Added(part, id) => {
                let mut part = json!(part);
                part["id"] = json!(id);
                parts.push(part);
            }
            Deed::Removed(part) => {
                parts.retain(|told| told["id"] != part.id.as_str());
                let of = format!("{}.", part.id);
                for net in &mut nets {
                    if let Value::Array(ends) = net {
                        ends.retain(|end| !end.as_str().is_some_and(|end| end.starts_with(&of)));
                    }
                }
                nets.retain(|net| net.as_array().is_none_or(|ends| ends.len() > 1));
            }
            Deed::Wired(wire) => wires.push(json!([wire.from, wire.to, wire.color])),
            Deed::Unwired(wire) => {
                let ends = [wire.from, wire.to].map(|end| json!(end));
                wires.retain(|told| {
                    let (a, b) = (&told[0], &told[1]);
                    !(*a == ends[0] && *b == ends[1] || *a == ends[1] && *b == ends[0])
                });
            }
        }
    }
    told["parts"] = Value::Array(parts);
    told["nets"] = Value::Array(nets);
    told["wires"] = Value::Array(wires);
    told
}

/// A project as the assistant knows it: without what the person did, which
/// `base` had as it was before.
fn without(project: &Project, deeds: &[Deed], base: &Project) -> Project {
    let mut known = project.clone();
    for deed in deeds {
        let find = |known: &Project, id: &str| known.parts.iter().position(|p| p.id == id);
        match deed {
            Deed::Settled => {}
            Deed::Placed(part) => {
                if let (Some(n), Some(was)) = (find(&known, &part.id), base.part(&part.id)) {
                    known.parts[n].place_as(was);
                }
            }
            Deed::Set(part) => {
                if let (Some(n), Some(was)) = (find(&known, &part.id), base.part(&part.id)) {
                    known.parts[n].kind = was.kind;
                }
            }
            Deed::Added(_, id) => known.parts.retain(|part| part.id != *id),
            Deed::Removed(part) => known.parts.push(part.clone()),
            Deed::Wired(wire) => known
                .wires
                .retain(|known| !known.is_along([wire.from, wire.to])),
            Deed::Unwired(wire) => known.wires.push(wire.clone()),
        }
    }
    known
}
