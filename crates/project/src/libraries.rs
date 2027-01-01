//! The libraries a project takes parts from, besides ours.
//!
//! `servo` is a part of ours, wherever it is read. `ada/lamps:lamp` is a part of
//! the library that the project it is in pins by that name, at the version
//! pinned there, so whoever reads one on its own says of which project: see
//! [`Project::within`].

use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

use protobench_library::{MOST_LIBRARIES, Package, Pin, Placed, find, shelved};
use serde_json::{Map, Value};

use crate::{Project, Terminal, kind::Kind};

thread_local! {
    /// What parts of other libraries are, while a project is read.
    static WITHIN: RefCell<Vec<Scope>> = const { RefCell::new(Vec::new()) };
}

/// Where the names of parts are looked for.
#[derive(Default)]
struct Scope {
    pins: Vec<Pin>,
    /// How each part that is on the way in is placed, in order, for those that
    /// are of a library that is not here.
    placed: Option<Placed>,
}

/// Does something with parts of these libraries known by their names.
fn within<T>(scope: Scope, does: impl FnOnce() -> T) -> T {
    /// Takes it away however the doing ends.
    struct Leaves;
    impl Drop for Leaves {
        fn drop(&mut self) {
            WITHIN.with_borrow_mut(Vec::pop);
        }
    }
    WITHIN.with_borrow_mut(|all| all.push(scope));
    let _leaves = Leaves;
    does()
}

/// What stood for a part that is missing, by all it is made of: the same part,
/// read again, is the same block.
type Blanks = Mutex<BTreeMap<String, &'static Package>>;
static BLANKS: Blanks = Mutex::new(BTreeMap::new());

/// The part of another library with this name, in the project being read, or
/// what stands for it: with what the project says of it, for it to be written
/// as it came.
pub(crate) fn of_another(id: &str, said: &Map<String, Value>) -> Result<&'static Package, String> {
    let (from, _) = id.split_once(':').ok_or("it is of no library")?;
    WITHIN.with_borrow(|all| {
        let scope = all.last().ok_or_else(|| {
            format!("`{id}` is of a library, and is known only inside a project that names it")
        })?;
        let Some(pin) = scope.pins.iter().find(|pin| pin.from == from) else {
            return Err(format!(
                "`{id}` is of the library {from}, which `libraries` does not name"
            ));
        };
        if shelved(pin).is_some() {
            return find(id, &scope.pins)
                .ok_or_else(|| format!("the library {from} has no part `{id}`"));
        }
        let placed = scope.placed.as_ref().ok_or_else(|| {
            format!("the library {from} is not here, so there is nothing to make `{id}` of")
        })?;
        let said = Value::Object(said.clone());
        let key = format!("{id} {placed:?} {said}");
        let mut blanks = BLANKS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(blank) = blanks.get(&key) {
            return Ok(*blank);
        }
        let mut blank = Package::blank(id, placed)?;
        let Value::Object(said) = said else {
            return Err("it says nothing".into());
        };
        blank.unread = said;
        let blank: &'static Package = Box::leak(Box::new(blank));
        blanks.insert(key, blank);
        Ok(blank)
    })
}

/// How a part is placed, by where its legs go.
fn placed(legs: &[Terminal]) -> Placed {
    let holes: Option<Vec<(u8, u8)>> = legs
        .iter()
        .map(|leg| match leg {
            Terminal::Hole { row, column } => Some((*row, *column)),
            _ => None,
        })
        .collect();
    let apart = Placed::Apart(legs.len());
    let Some(first) = holes
        .as_ref()
        .and_then(|holes| holes.iter().map(|(_, column)| *column).min())
    else {
        return apart;
    };
    let holes = holes.unwrap_or_default();
    // Rows a to e are in front of the gap.
    let is_front = |(row, _): &&(u8, u8)| *row < 5;
    let fronts = holes.iter().take_while(is_front).count();
    if holes.iter().skip(fronts).any(|hole| is_front(&hole)) {
        return apart;
    }
    let columns = |some: &[(u8, u8)]| some.iter().map(|(_, column)| column - first).collect();
    Placed::Across(columns(&holes[..fronts]), columns(&holes[fronts..]))
}

/// The libraries a project file names, before the rest of it is read.
fn pins(file: &Value) -> Result<Vec<Pin>, String> {
    let Some(told) = file.get("libraries") else {
        return Ok(Vec::new());
    };
    let pins: Vec<Pin> =
        serde_json::from_value(told.clone()).map_err(|wrong| format!("`libraries`: {wrong}"))?;
    if pins.len() > MOST_LIBRARIES {
        return Err(format!(
            "`libraries` names {}, and a project uses up to {MOST_LIBRARIES}",
            pins.len()
        ));
    }
    for (n, pin) in pins.iter().enumerate() {
        pin.check()?;
        if pins[..n].iter().any(|other| other.from == pin.from) {
            return Err(format!("`libraries` names {} twice", pin.from));
        }
    }
    Ok(pins)
}

/// Reads a project file with the libraries it names.
pub(crate) fn read(file: Value) -> Result<Project, serde_json::Error> {
    use serde::de::Error;
    let pins = pins(&file).map_err(serde_json::Error::custom)?;
    if pins.is_empty() {
        return serde_json::from_value(file);
    }
    // The parts are read one by one, each with where it is, for what stands
    // for one that is missing to have the shape it had.
    let mut file = file;
    let parts = file
        .get_mut("parts")
        .map_or_else(|| Value::Array(Vec::new()), Value::take);
    let Value::Array(parts) = parts else {
        return Err(serde_json::Error::custom("`parts` is a list"));
    };
    file["parts"] = Value::Array(Vec::new());
    let mut project: Project = serde_json::from_value(file)?;
    for part in parts {
        let legs = part.get("legs").cloned().unwrap_or_default();
        let legs: Vec<Terminal> = serde_json::from_value(legs)?;
        let scope = Scope {
            pins: pins.clone(),
            placed: Some(placed(&legs)),
        };
        project
            .parts
            .push(within(scope, || serde_json::from_value(part))?);
    }
    Ok(project)
}

impl Project {
    /// Does something with the parts of the libraries of this project known by
    /// their names, such as reading one that was written by itself.
    pub fn within<T>(&self, does: impl FnOnce() -> T) -> T {
        let pins = self.libraries.clone();
        within(Scope { pins, placed: None }, does)
    }

    /// The libraries it names that are not at hand: what the bench waits for.
    pub fn missing(&self) -> Vec<&Pin> {
        let mut all: Vec<&Pin> = self.libraries.iter().collect();
        all.retain(|pin| shelved(pin).is_none());
        all
    }

    /// The names of the parts it has that nothing is known of, each once.
    pub fn unknown(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for package in self.parts.iter().map(|part| part.kind.package()) {
            if package.is_missing && !all.contains(&package.id) {
                all.push(package.id.clone());
            }
        }
        all
    }

    /// Whether every part of it is known, so that it can run.
    pub fn is_whole(&self) -> bool {
        self.unknown().is_empty()
    }

    /// Every part there is to put in it: ours, and then those of each library it
    /// names that is at hand.
    pub fn at_hand(&self) -> Vec<Kind> {
        let others = self.libraries.iter().filter_map(shelved);
        let others = others.flat_map(|library| library.parts.iter().map(Kind::of));
        Kind::all_new().into_iter().chain(others).collect()
    }

    /// Takes the libraries it names and has no part of out of it.
    pub fn drop_unused(&mut self) {
        let parts = &self.parts;
        self.libraries.retain(|pin| {
            let mut ids = parts.iter().map(|part| &part.kind.package().id);
            ids.any(|id| id.split_once(':').is_some_and(|(from, _)| from == pin.from))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAMPS: &str = r##"{
        "format": 2, "name": "Lamps", "license": "MIT", "firmware": "a.hex",
        "libraries": [{"from": "ada/lamps", "version": "v1.0.0", "commit": "COMMIT", "sha256": "HASH"}],
        "parts": [
            {"id": "R1", "kind": "resistor", "ohms": 220.0, "legs": ["a1", "a5"]},
            {"id": "U1", "kind": "ada/lamps:lamp", "glow": 0.5, "shade": "blue", "legs": ["e8", "e9", "e10", "f10", "f9", "f8"]},
            {"id": "U2", "kind": "ada/lamps:lantern", "legs": ["~1", "~2"]}
        ],
        "wires": [{"from": "D2", "to": "~1", "color": "#ff0000"}]
    }"##;

    fn lamps() -> String {
        LAMPS
            .replace("COMMIT", &"0".repeat(40))
            .replace("HASH", &"0".repeat(64))
    }

    #[test]
    fn with_its_library_missing_a_project_opens_and_loses_nothing() {
        let project = Project::read(&lamps()).unwrap();
        assert_eq!(project.parts.len(), 3);
        assert!(!project.is_whole());
        assert_eq!(project.missing().len(), 1);
        let [_, lamp, lantern] = &project.parts[..] else {
            panic!("three parts");
        };
        assert_eq!(lamp.kind.package().legs.len(), 6);
        assert!(!lamp.kind.package().stands.apart && lantern.kind.package().stands.apart);
        // And does not run: without them it is another circuit.
        let wrong = crate::build(&project, &[])
            .err()
            .map(|wrong| wrong.to_string());
        let wrong = wrong.unwrap();
        assert!(
            wrong.contains("not here: ada/lamps:lamp, ada/lamps:"),
            "{wrong}"
        );
        // It is written as it came, with what nobody here understands.
        let written: Value = serde_json::to_value(&project).unwrap();
        let came: Value = serde_json::from_str(&lamps()).unwrap();
        assert_eq!(written["parts"], came["parts"]);
        assert_eq!(written["libraries"], came["libraries"]);
        // Read again, it is the same project: nothing to undo or to publish.
        assert_eq!(Project::read(&written.to_string()).unwrap(), project);
    }

    #[test]
    fn a_part_of_a_library_the_project_does_not_name_is_told() {
        let wrong = |was: &str, is: &str| {
            let text = lamps();
            assert!(text.contains(was), "{was}");
            Project::read(&text.replace(was, is))
                .unwrap_err()
                .to_string()
        };
        assert!(wrong("ada/lamps:lamp\"", "bob/lamps:lamp\"").contains("does not name"));
        assert!(
            wrong("\"from\": \"ada/lamps\"", "\"from\": \"ada/..\"").contains("not a repository")
        );
        assert!(wrong(&"0".repeat(40), "main").contains("40 digits"));
        // On its own, nobody can tell which version it is of.
        let part = r#"{"kind": "ada/lamps:lamp"}"#;
        let alone = serde_json::from_str::<Kind>(part).unwrap_err().to_string();
        assert!(alone.contains("inside a project"), "{alone}");
    }

    #[test]
    fn a_library_with_no_part_in_the_project_is_let_go() {
        let mut project = Project::read(&lamps()).unwrap();
        project.drop_unused();
        assert_eq!(project.libraries.len(), 1);
        project.parts.truncate(1);
        project.drop_unused();
        assert_eq!(project.libraries, []);
        assert!(project.is_whole());
    }

    /// A flasher of the library of the tests, seen by the board on D2.
    fn flashing() -> (Project, Pin) {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/lamps");
        let file = protobench_library::pack_folder(folder.as_ref()).unwrap();
        let (sha256, _) = protobench_library::shelve("bea/lamps", &file).unwrap();
        let text = r##"{
            "format": 2, "name": "Flash", "license": "MIT", "firmware": "a.hex",
            "libraries": [{"from": "bea/lamps", "commit": "COMMIT", "sha256": "HASH"}],
            "parts": [
                {"id": "U1", "kind": "bea/lamps:flasher", "ms": 20.0, "legs": ["a10", "a11", "a12"]},
                {"id": "E1", "kind": "bea/lamps:lamp", "ohms": 470.0, "legs": ["c11", "c16"]}
            ],
            "wires": [
                {"from": "5V", "to": "b10", "color": "#ff0000"},
                {"from": "GND", "to": "b12", "color": "#000000"},
                {"from": "GND2", "to": "d16", "color": "#000000"}
            ]
        }"##;
        let text = text
            .replace("COMMIT", &"1".repeat(40))
            .replace("HASH", &sha256);
        let project = Project::read(&text).unwrap();
        let pin = project.libraries[0].clone();
        (project, pin)
    }

    #[test]
    fn a_part_of_a_library_that_is_here_runs_as_ours_do() {
        let (project, _) = flashing();
        assert!(project.is_whole() && project.missing().is_empty());
        // A program that jumps to itself.
        let mut built = crate::build(&project, &[0xcfff]).unwrap();
        // Through the lamp, 470 ohms: nothing for 20 ms, and then what 5 V push
        // through it and the 100 of the leg.
        let through = |built: &crate::Built| built.currents(1)[0].abs();
        for (ms, amperes) in [(15, 0.0), (35, 5.0 / 570.0), (55, 0.0), (75, 5.0 / 570.0)] {
            let at = protobench_contracts::Time::ZERO + protobench_contracts::Span::from_ms(ms);
            built.run_until(at).unwrap();
            let got = through(&built);
            assert!((got - amperes).abs() < 1e-4, "at {ms} ms: {got}");
        }
    }

    #[test]
    fn it_is_written_as_it_came_and_offered_beside_ours() {
        let (project, pin) = flashing();
        let again = Project::read(&serde_json::to_string(&project).unwrap()).unwrap();
        assert_eq!(again, project);
        let kinds = project.at_hand();
        let ours = Kind::all_new().len();
        let ids: Vec<_> = kinds[ours..]
            .iter()
            .map(|kind| &kind.package().id[..])
            .collect();
        assert_eq!(ids, ["bea/lamps:lamp", "bea/lamps:flasher"]);
        // It is the library that was fixed, and not another under its name.
        let other = Pin {
            sha256: "0".repeat(64),
            ..pin
        };
        assert!(shelved(&other).is_none());
    }
}
