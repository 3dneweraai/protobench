//! The libraries a project takes parts from, on this computer: each is brought
//! once from the repository it is in, and kept by the hash of its file, so the
//! next time takes no network and gives the same parts.
//!
//! What a project says of a library is a commit and a hash. A file that is not
//! that one is never read, wherever it came from.

use std::{
    fs,
    path::{Path, PathBuf},
};

use protobench_library::{Pin, hash, shelve_pinned};
use protobench_project::Project;
use protobench_publish::{Bring, Brought, Problem, native};

/// The key that reads a private library, for a terminal: it is sent to
/// GitHub's API, and kept nowhere.
pub(crate) const KEY: &str = "PROTOBENCH_LIBRARY_TOKEN";

/// Where they are kept.
fn folder() -> Option<PathBuf> {
    // A test keeps nothing among what is the person's.
    #[cfg(not(test))]
    return Some(crate::toolchain::folder()?.join("libraries"));
    #[cfg(test)]
    return None;
}

/// The file of one that is kept here, when it is still the one.
pub(crate) fn kept(pin: &Pin) -> Option<Vec<u8>> {
    let file = fs::read(place(&folder()?, pin)).ok()?;
    (hash(&file) == pin.sha256).then_some(file)
}

/// Keeps one for the next time.
pub(crate) fn remember(pin: &Pin, file: &[u8]) {
    if let Some(folder) = folder() {
        let _ = keep(&place(&folder, pin), file);
    }
}

/// The file it is kept in. Its name is 64 digits, which reading the project
/// made sure of.
fn place(folder: &Path, pin: &Pin) -> PathBuf {
    folder.join(format!("{}.library", pin.sha256))
}

/// The same project with every library it names at hand, brought from where
/// they are kept or from GitHub. One that has them all is given back as it is.
///
/// # Errors
///
/// Returns which cannot be had, and why.
pub(crate) fn whole(project: Project) -> Result<Project, String> {
    whole_by(project, folder().as_deref(), from_github)
}

/// The last version of the library in a repository, at hand from here on.
///
/// # Errors
///
/// Returns why there is none to have.
pub(crate) fn newest(from: &str) -> Result<Pin, String> {
    #[cfg(test)]
    let Brought { pin, file } = tests::published(from)?;
    #[cfg(not(test))]
    let Brought { pin, file } = {
        let key = key_of(from);
        let bring = Bring::new(from, None, key.as_deref().map(str::trim));
        ask(bring, key.is_some())?
    };
    let told = |wrong: String| format!("the library {from}: {wrong}");
    shelve_pinned(&pin, &file).map_err(|wrong| told(wrong.to_string()))?;
    remember(&pin, &file);
    Ok(pin)
}

/// The key that reads a library: that of the terminal, when there is one, or
/// the one that was given in the window, for this library alone.
fn key_of(from: &str) -> Option<String> {
    let given = std::env::var(KEY).ok().filter(|key| !key.trim().is_empty());
    given.or_else(|| crate::store::load_library_keys().remove(from))
}

/// Brings one from GitHub.
fn from_github(pin: &Pin) -> Result<Vec<u8>, String> {
    let key = key_of(&pin.from);
    let bring = Bring::pinned(pin, key.as_deref().map(str::trim));
    ask(bring, key.is_some()).map(|brought| brought.file)
}

fn ask(bring: Result<Bring, Problem>, has_key: bool) -> Result<Brought, String> {
    let mut bring = bring.map_err(|problem| problem.to_string())?;
    let first = bring.start();
    match native::run(first, |answer| bring.answer(answer)) {
        Err(problem @ Problem::NoLibrary(_)) if !has_key => {
            Err(format!("{problem}. {KEY} is where one goes"))
        }
        brought => brought.map_err(|problem| problem.to_string()),
    }
}

fn whole_by(
    project: Project,
    folder: Option<&Path>,
    ask: impl Fn(&Pin) -> Result<Vec<u8>, String>,
) -> Result<Project, String> {
    let missing: Vec<Pin> = project.missing().into_iter().cloned().collect();
    if missing.is_empty() {
        return Ok(project);
    }
    for pin in &missing {
        let kept = folder.map(|folder| place(folder, pin));
        let at_hand = kept.as_ref().and_then(|kept| fs::read(kept).ok());
        // One that was spoiled on the disk is brought again.
        if at_hand.is_some_and(|file| shelve_pinned(pin, &file).is_ok()) {
            continue;
        }
        let told = |why: String| format!("the library {}: {why}", pin.from);
        let file = ask(pin).map_err(told)?;
        shelve_pinned(pin, &file).map_err(|wrong| told(wrong.to_string()))?;
        // Without a place to keep it, it is brought every time.
        if let Some(kept) = kept {
            let _ = keep(&kept, &file);
        }
    }
    // What stood for its parts gives way to them.
    project.read_again().map_err(|e| e.to_string())
}

/// Writes it whole or not at all: two programs may do it at once.
fn keep(kept: &Path, file: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = kept.parent() {
        fs::create_dir_all(folder)?;
    }
    let beside = kept.with_extension(format!("{}.writing", std::process::id()));
    let written = fs::write(&beside, file).and_then(|()| fs::rename(&beside, kept));
    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }
    written
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::{Cell, RefCell};

    use protobench_library::pack_folder;

    use super::*;

    /// A folder that goes away with the test.
    struct Kept(PathBuf);

    impl Kept {
        fn new(name: &str) -> Self {
            let name = format!("protobench-lent-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn files(&self) -> Vec<PathBuf> {
            let all = fs::read_dir(&self.0).into_iter().flatten();
            all.map(|file| file.unwrap().path()).collect()
        }
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    thread_local! {
        /// The repositories a test has a library in.
        static PUBLISHED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Whoever asks on this thread finds the library of the tests in there.
    pub(crate) fn publish(from: &str) {
        PUBLISHED.with_borrow_mut(|all| all.push(from.to_owned()));
    }

    pub(super) fn published(from: &str) -> Result<Brought, String> {
        if !PUBLISHED.with_borrow(|all| all.iter().any(|one| one == from)) {
            return Err(format!("there is no library at {from}"));
        }
        let (file, _) = lamps(from);
        let pin = Pin {
            from: from.to_owned(),
            version: Some("v1.0.0".to_owned()),
            commit: "1".repeat(40),
            sha256: hash(&file),
        };
        Ok(Brought { pin, file })
    }

    /// A library nobody has, and a project with a part of it.
    fn lamps(from: &str) -> (Vec<u8>, String) {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/lamps");
        let file = pack_folder(folder.as_ref()).unwrap();
        let project = serde_json::json!({
            "format": 2, "name": "Lamp", "license": "MIT", "firmware": "a.hex",
            "libraries": [{"from": from, "commit": "1".repeat(40), "sha256": hash(&file)}],
            "parts": [{"id": "E1", "kind": format!("{from}:lamp"), "ohms": 470.0, "legs": ["c11", "c16"]}],
            "wires": [],
        });
        (file, project.to_string())
    }

    #[test]
    fn a_library_is_brought_once_and_then_is_here() {
        let kept = Kept::new("once");
        let asked = Cell::new(0);
        // The shelf of this program has it after the first time, so each time
        // it is of another repository, as in another run.
        let open = |from: &str, folder: &Path, is_there: bool| {
            let (file, text) = lamps(from);
            let project = Project::read(&text).unwrap();
            assert!(!project.is_whole());
            whole_by(project, Some(folder), |_| {
                asked.set(asked.get() + 1);
                is_there
                    .then(|| file.clone())
                    .ok_or_else(|| "no network".to_owned())
            })
        };
        assert!(open("cai/lamps", &kept.0, true).unwrap().is_whole());
        assert_eq!(asked.get(), 1);
        // With no network, from what was kept.
        assert!(open("dea/lamps", &kept.0, false).unwrap().is_whole());
        assert_eq!(asked.get(), 1);
        // One that was spoiled is brought again, and is right after that.
        let [one] = &kept.files()[..] else {
            panic!("one file");
        };
        fs::write(one, "spoiled").unwrap();
        let wrong = open("eva/lamps", &kept.0, false).unwrap_err();
        assert_eq!(wrong, "the library eva/lamps: no network");
        assert!(open("eva/lamps", &kept.0, true).unwrap().is_whole());
        assert_eq!(fs::read(one).unwrap(), lamps("eva/lamps").0);
    }

    #[test]
    fn a_file_that_is_not_the_one_is_not_read_nor_kept() {
        let kept = Kept::new("another");
        let project = Project::read(&lamps("fay/lamps").1).unwrap();
        let wrong = whole_by(project, Some(&kept.0), |_| Ok(b"another".to_vec()));
        let wrong = wrong.unwrap_err();
        assert!(wrong.contains("not the one the project names"), "{wrong}");
        assert_eq!(kept.files(), [] as [PathBuf; 0]);
    }

    /// Every part of ours that has words on it, asked of a library of somebody
    /// else, looks the same.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_printed_on_a_part_is_there_whoever_it_is_of() {
        let file = include_bytes!("../../../library/protobench.library");
        let pin = Pin {
            from: "ivo/copies".to_owned(),
            version: None,
            commit: "1".repeat(40),
            sha256: hash(file),
        };
        shelve_pinned(&pin, file).unwrap();
        let opened = crate::Opened::from_example("plotter").unwrap();
        let mut text = serde_json::to_value(&opened.project).unwrap();
        text["libraries"] = serde_json::json!([pin]);
        for part in text["parts"].as_array_mut().unwrap() {
            let kind = format!("ivo/copies:{}", part["kind"].as_str().unwrap());
            part["kind"] = kind.into();
        }
        let project = Project::read(&text.to_string()).unwrap();
        assert!(project.is_whole());
        let lent = crate::Opened {
            project,
            program: opened.program.clone(),
        };
        let size = (1_600, 1_000);
        let [ours, theirs] = [opened, lent].map(|one| crate::shot(one, 100, size, true).unwrap());
        // The same print is at another place of another picture: the last bits
        // of a color may differ, and no more.
        let far = ours.iter().zip(&theirs).map(|(a, b)| a.abs_diff(*b));
        assert!(far.max().unwrap() < 24);
    }

    #[test]
    fn a_project_with_no_library_asks_for_nothing() {
        let project = crate::Opened::example().unwrap().project;
        let same = whole_by(project.clone(), None, |_| panic!("it asks")).unwrap();
        assert_eq!(same, project);
    }
}
