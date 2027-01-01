//! Bringing a library of parts from its repository: which commit its version
//! is, and the one file it is in.

use protobench_library::{
    FILE, LARGEST, NotThis, Pin, check_pinned, hash, is_repository, is_version,
};

use crate::{
    Problem, base64,
    github::{JSON, RAW, get, read, text, unexpected},
    http::{FILES, Method, Request, Response, Step},
};

/// A library as it came, with what a project says to have it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brought {
    /// Whose it is, which commit, and the hash of its file.
    pub pin: Pin,
    /// Its file.
    pub file: Vec<u8>,
}

#[derive(Debug)]
enum Asking {
    /// What its last version is called.
    Last,
    /// The commit of a version, or the last one of all.
    Commit,
    File,
}

/// Brings a library.
///
/// One that anybody can see takes no key. A private one takes one that can read
/// its repository, and the key is sent to GitHub's API and nowhere else.
pub struct Bring {
    from: String,
    key: Option<String>,
    version: Option<String>,
    commit: String,
    /// What the project says its file is, when a project asks for it.
    wanted: Option<Pin>,
    asking: Asking,
}

impl Bring {
    /// The library of that repository, at one version or at the last.
    ///
    /// # Errors
    ///
    /// When it is not the name of a repository or of a version.
    pub fn new(from: &str, version: Option<&str>, key: Option<&str>) -> Result<Self, Problem> {
        if !is_repository(from) {
            return Err(Problem::NotAnAddress(from.chars().take(80).collect()));
        }
        if let Some(wrong) = version.filter(|version| !is_version(version)) {
            let wrong: String = wrong.chars().take(80).collect();
            return Err(Problem::NoLibrary(format!("{from} {wrong}")));
        }
        Ok(Self {
            from: from.to_owned(),
            key: key.map(str::to_owned),
            version: version.map(str::to_owned),
            commit: String::new(),
            wanted: None,
            asking: if version.is_some() {
                Asking::Commit
            } else {
                Asking::Last
            },
        })
    }

    /// The one a project names: that commit, and that file or none.
    ///
    /// # Errors
    ///
    /// When what the project says cannot be a library.
    pub fn pinned(pin: &Pin, key: Option<&str>) -> Result<Self, Problem> {
        pin.check().map_err(Problem::NotALibrary)?;
        Ok(Self {
            from: pin.from.clone(),
            key: key.map(str::to_owned),
            version: pin.version.clone(),
            commit: pin.commit.clone(),
            wanted: Some(pin.clone()),
            asking: Asking::File,
        })
    }

    /// The first request.
    pub fn start(&self) -> Request {
        self.request()
    }

    fn request(&self) -> Request {
        let (from, key) = (&self.from, self.key.as_deref());
        match self.asking {
            Asking::Last => get(&format!("/repos/{from}/releases/latest"), key, JSON),
            Asking::Commit => {
                let version = self.version.as_deref().unwrap_or("HEAD");
                get(&format!("/repos/{from}/commits/{version}"), key, JSON)
            }
            // A commit never changes, so where the files are served as they are
            // is never behind, and counts nothing.
            Asking::File if key.is_none() => Request {
                method: Method::Get,
                url: format!("{FILES}/{from}/{}/{FILE}", self.commit),
                token: None,
                accept: "*/*",
                body: None,
            },
            Asking::File => {
                let path = format!("/repos/{from}/contents/{FILE}?ref={}", self.commit);
                get(&path, key, RAW)
            }
        }
    }

    /// Takes the answer to the last request, and says what comes next.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be had.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Brought>, Problem> {
        // GitHub says that what is private is not there, and a key that it no
        // longer takes is as good as none.
        // Of a version there is not, it says that it cannot be processed.
        let missing = matches!(response.status, 401 | 404 | 422);
        match self.asking {
            Asking::Last if response.status == 404 => {
                // It has no versions: the last commit is what there is.
                self.asking = Asking::Commit;
            }
            _ if missing => return Err(Problem::NoLibrary(self.asked())),
            Asking::Last => {
                let tag = text(&read(response, 200)?, &["tag_name"], response)?;
                if !is_version(&tag) {
                    let tag: String = tag.chars().take(80).collect();
                    let why = format!("its last version is called {tag}");
                    return Err(Problem::NotALibrary(why));
                }
                self.version = Some(tag);
                self.asking = Asking::Commit;
            }
            Asking::Commit => {
                self.commit = text(&read(response, 200)?, &["sha"], response)?;
                self.asking = Asking::File;
            }
            Asking::File if response.status == 200 => return self.done(response),
            Asking::File => return Err(Problem::of(response)),
        }
        Ok(Step::Send(self.request()))
    }

    /// What it brings, in words.
    fn asked(&self) -> String {
        match &self.version {
            Some(version) => format!("{} {version}", self.from),
            None => self.from.clone(),
        }
    }

    fn done(&self, response: &Response) -> Result<Step<Brought>, Problem> {
        let file = base64::decode(&response.body).ok_or_else(|| unexpected(response))?;
        let pin = self.wanted.clone().unwrap_or_else(|| Pin {
            from: self.from.clone(),
            version: self.version.clone(),
            commit: self.commit.clone(),
            sha256: hash(&file),
        });
        // One that cannot be used is told now, and not when a part of it is
        // put on the bench.
        let read = pin.check().map_err(NotThis::Wrong);
        read.and_then(|()| check_pinned(&pin, &file))
            .map_err(Problem::from)?;
        Ok(Step::Done(Brought { pin, file }))
    }
}

// A key never shows in a log or in what a test prints.
impl std::fmt::Debug for Bring {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let signed = if self.key.is_some() { ", signed" } else { "" };
        write!(f, "Bring({}{signed})", self.asked())
    }
}

/// The most that is read of its file.
pub(crate) const MOST: u64 = LARGEST as u64;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use protobench_library::{pack, pack_folder, shelved, unpack};

    use super::*;
    use crate::fake::GitHub;

    const LAMPS: &str = "ada/lamps";

    /// The library of the tests, under another name.
    fn library(name: &str) -> Vec<u8> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/lamps");
        let packed = pack_folder(folder.as_ref()).unwrap();
        let files = unpack(&packed).unwrap().into_iter();
        let mut files: BTreeMap<String, Vec<u8>> = files
            .map(|(path, bytes)| (path.to_owned(), bytes.to_vec()))
            .collect();
        let said = files.get_mut("library.json").unwrap();
        *said = String::from_utf8(said.clone())
            .unwrap()
            .replace("Lamps", name)
            .into_bytes();
        pack(&files).unwrap()
    }

    fn github() -> GitHub {
        let mut github = GitHub::new();
        github.connect("ada");
        github.hold_up("ada", "lamps", None);
        github.push_bytes(LAMPS, FILE, &library("One"));
        github
    }

    fn bring(github: &mut GitHub, mut bring: Bring) -> Result<Brought, Problem> {
        github.run(bring.start(), |answer| bring.answer(answer)).0
    }

    #[test]
    fn a_library_comes_by_its_last_version_and_then_by_what_a_project_says() {
        let mut github = github();
        github.release(LAMPS, "v1.0.0");
        let new = |version| Bring::new(LAMPS, version, None).unwrap();
        let one = bring(&mut github, new(None)).unwrap();
        assert_eq!(one.pin.version.as_deref(), Some("v1.0.0"));
        assert_eq!(one.file, library("One"));
        // Another version does not change what a project has.
        github.push_bytes(LAMPS, FILE, &library("Two"));
        github.release(LAMPS, "v2.0.0");
        github.asked.clear();
        let again = Bring::pinned(&one.pin, None).unwrap();
        // A browser keeps that file, and nothing that may be another one later.
        assert!(again.start().is_for_ever());
        assert!(!new(None).start().is_for_ever());
        assert!(!new(Some("v1.0.0")).start().is_for_ever());
        assert_eq!(bring(&mut github, again).unwrap(), one);
        // And asks the API for nothing.
        assert_eq!(github.asked.len(), 1);
        assert!(
            github.asked[0].starts_with("GET file"),
            "{:?}",
            github.asked
        );
        assert_eq!(bring(&mut github, new(None)).unwrap().file, library("Two"));
        assert_eq!(bring(&mut github, new(Some("v1.0.0"))).unwrap(), one);
    }

    #[test]
    fn one_with_no_version_comes_by_its_last_commit() {
        let mut github = github();
        let one = bring(&mut github, Bring::new(LAMPS, None, None).unwrap()).unwrap();
        // That it came does not let it in: whoever asked says so.
        assert!(shelved(&one.pin).is_none());
        assert_eq!((one.pin.version, one.pin.commit.len()), (None, 40));
    }

    #[test]
    fn a_private_one_comes_only_with_a_key_that_reads_it() {
        let mut github = github();
        github.hide(LAMPS);
        let (hers, his) = (github.connect_to_read("ada"), github.connect("bob"));
        for key in [None, Some(his.as_str()), Some("none")] {
            let wrong = bring(&mut github, Bring::new(LAMPS, None, key).unwrap());
            assert_eq!(
                wrong.unwrap_err(),
                Problem::NoLibrary(LAMPS.into()),
                "{key:?}"
            );
        }
        github.asked.clear();
        let asks = Bring::new(LAMPS, None, Some(&hers)).unwrap();
        assert!(!format!("{asks:?}").contains(&hers));
        let one = bring(&mut github, asks).unwrap();
        // The key goes to the API and nowhere else.
        assert!(
            !github
                .asked
                .iter()
                .any(|asked| asked.starts_with("GET file"))
        );
        let again = |key| Bring::pinned(&one.pin, key).unwrap();
        assert_eq!(bring(&mut github, again(Some(&hers))).unwrap(), one);
        assert!(bring(&mut github, again(None)).is_err());
    }

    #[test]
    fn what_is_not_the_library_a_project_names_is_not_taken() {
        let mut github = github();
        let one = bring(&mut github, Bring::new(LAMPS, None, None).unwrap()).unwrap();
        let other = Pin {
            sha256: "0".repeat(64),
            ..one.pin.clone()
        };
        let wrong = bring(&mut github, Bring::pinned(&other, None).unwrap()).unwrap_err();
        assert!(
            matches!(&wrong, Problem::NotALibrary(why) if why.contains("SHA-256")),
            "{wrong}"
        );
        github.push_bytes(LAMPS, FILE, b"hello");
        let wrong = bring(&mut github, Bring::new(LAMPS, None, None).unwrap()).unwrap_err();
        assert!(matches!(wrong, Problem::NotALibrary(_)), "{wrong}");
        // One that says something that is not known yet.
        let packed = library("One");
        let files = unpack(&packed).unwrap().into_iter();
        let mut files: BTreeMap<String, Vec<u8>> = files
            .map(|(path, bytes)| (path.to_owned(), bytes.to_vec()))
            .collect();
        let said = files.get_mut("library.json").unwrap();
        said.splice(..1, *b"{\"said_later\": 1,");
        github.push_bytes(LAMPS, FILE, &pack(&files).unwrap());
        let wrong = bring(&mut github, Bring::new(LAMPS, None, None).unwrap()).unwrap_err();
        assert!(
            matches!(&wrong, Problem::ANewerLibrary(why) if why.contains("said_later")),
            "{wrong}"
        );
        assert!(matches!(
            Bring::new("ada/../bob", None, None),
            Err(Problem::NotAnAddress(_))
        ));
        assert!(matches!(
            Bring::new(LAMPS, Some("../../x"), None),
            Err(Problem::NoLibrary(_))
        ));
    }
}
