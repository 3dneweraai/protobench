//! The libraries at hand: those a project may take its parts from.
//!
//! A library is known by whose repository it came from and by the hash of its
//! file. Two projects that are open at once may be on two versions of one, so
//! the name of a part, such as `ada/thermocouples:max6675`, says which part it
//! is only together with what the project pins: see [`Pin`].

use std::{
    collections::BTreeMap,
    fmt,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Library, Package};

/// A library that a project uses, as it is in its file.
///
/// The commit and the hash are what count. The version is for people: a tag that
/// was moved changes nothing in a project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// Whose it is, `owner/name` on GitHub.
    pub from: String,
    /// The version it was added at, a tag. None for one with no version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The commit its file was taken from.
    pub commit: String,
    /// The SHA-256 of its file, in hexadecimal.
    pub sha256: String,
}

/// The most libraries a project uses.
pub const MOST_LIBRARIES: usize = 16;

/// Whether this can be the name of a repository on GitHub: `owner/name`, and
/// nothing by which an address could be made to go somewhere else.
pub fn is_repository(from: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let Some((owner, name)) = from.split_once('/') else {
        return false;
    };
    let is_owner = (1..=39).contains(&owner.len())
        && owner.chars().all(is_plain)
        && !owner.starts_with('-')
        && !owner.ends_with('-');
    let is_name = (1..=100).contains(&name.len())
        && name.chars().all(|c| is_plain(c) || c == '_' || c == '.')
        && !name.starts_with('.');
    is_owner && is_name
}

/// A commit, a version or a hash, as it goes into an address.
fn is_hex(text: &str, long: usize) -> bool {
    let is_digit = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    text.len() == long && text.chars().all(is_digit)
}

/// Whether this can be the tag of a version, such as `v1.2.0`.
pub fn is_version(tag: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+');
    (1..=60).contains(&tag.len())
        && tag.starts_with(|c: char| c.is_ascii_alphanumeric())
        && tag.chars().all(is_plain)
        && !tag.contains("..")
}

/// The SHA-256 of a file, in hexadecimal.
pub fn hash(file: &[u8]) -> String {
    use fmt::Write as _;
    let mut told = String::with_capacity(64);
    for byte in Sha256::digest(file) {
        let _ = write!(told, "{byte:02x}");
    }
    told
}

impl Pin {
    /// Whether what it says could be true: a name, a commit and a hash, each
    /// written as they are.
    ///
    /// # Errors
    ///
    /// Returns which of them is not.
    pub fn check(&self) -> Result<(), String> {
        let from = &self.from;
        if !is_repository(from) {
            return Err(format!("`{from}` is not a repository, `owner/name`"));
        }
        if self.version.as_ref().is_some_and(|tag| !is_version(tag)) {
            return Err(format!("the version of `{from}` is not the name of a tag"));
        }
        if !is_hex(&self.commit, 40) {
            return Err(format!("the commit of `{from}` is not one: 40 digits"));
        }
        if !is_hex(&self.sha256, 64) {
            return Err(format!("the sha256 of `{from}` is not one: 64 digits"));
        }
        Ok(())
    }
}

/// Why a library is not at hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotThis {
    /// The file is not the one the project names.
    Another {
        /// The hash the project has.
        wanted: String,
        /// The hash of the file.
        got: String,
    },
    /// It is the one, and it is not sound.
    Wrong(String),
    /// It says something that is not known here: what was added to the format
    /// since this program was made is one such thing.
    Newer(String),
}

impl NotThis {
    /// Why a file that was read is no library.
    fn unsound(why: String) -> Self {
        // What reading JSON calls a name it was not told of.
        let is_unknown = ["unknown field", "unknown variant"];
        if is_unknown.iter().any(|unknown| why.contains(unknown)) {
            Self::Newer(why)
        } else {
            Self::Wrong(why)
        }
    }
}

impl fmt::Display for NotThis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Another { wanted, got } => write!(
                f,
                "the file is not the one the project names: its SHA-256 is {got}, and not {wanted}"
            ),
            Self::Wrong(why) => f.write_str(why),
            Self::Newer(why) => write!(f, "it may be for a newer Protobench than this one: {why}"),
        }
    }
}

impl std::error::Error for NotThis {}

/// Whose a library is and the hash of its file, to the library.
type Shelf = BTreeMap<(String, String), &'static Library>;

// A library is kept for as long as the program runs, once: a part of a project
// is a number of bytes that points at it. Whoever takes projects from strangers
// takes them each in a process that ends.
static SHELF: Mutex<Shelf> = Mutex::new(BTreeMap::new());

/// Puts a library where its parts are found, and gives it back. What is
/// already there is not read again.
///
/// # Errors
///
/// Returns why it cannot be used.
pub fn shelve(from: &str, file: &[u8]) -> Result<(String, &'static Library), NotThis> {
    let sha256 = hash(file);
    let mut shelf = SHELF.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (from.to_owned(), sha256.clone());
    if let Some(library) = shelf.get(&key) {
        return Ok((sha256, library));
    }
    let mut library = Library::read(file).map_err(NotThis::unsound)?;
    for part in &mut library.parts {
        part.id = format!("{from}:{}", part.id);
    }
    let library: &'static Library = Box::leak(Box::new(library));
    shelf.insert(key, library);
    Ok((sha256, library))
}

/// The same, for the library that a project names.
///
/// # Errors
///
/// Returns why it cannot be used: before anything of a file that is not the
/// one that was asked for is read, too.
pub fn shelve_pinned(pin: &Pin, file: &[u8]) -> Result<&'static Library, NotThis> {
    is_that(pin, file)?;
    shelve(&pin.from, file).map(|(_, library)| library)
}

/// Whether a file is the library that is named, and one that can be used. It
/// is not at hand for that: a project has none that nobody let in.
///
/// # Errors
///
/// As [`shelve_pinned`].
pub fn check_pinned(pin: &Pin, file: &[u8]) -> Result<(), NotThis> {
    is_that(pin, file)?;
    Library::read(file).map_err(NotThis::unsound)?;
    Ok(())
}

fn is_that(pin: &Pin, file: &[u8]) -> Result<(), NotThis> {
    let got = hash(file);
    if got == pin.sha256 {
        return Ok(());
    }
    let wanted = pin.sha256.clone();
    Err(NotThis::Another { wanted, got })
}

/// The library that a project names, if it is at hand.
pub fn shelved(pin: &Pin) -> Option<&'static Library> {
    let shelf = SHELF.lock().unwrap_or_else(PoisonError::into_inner);
    shelf.get(&(pin.from.clone(), pin.sha256.clone())).copied()
}

/// A part by its name in a project that uses these libraries, such as
/// `ada/thermocouples:max6675`.
pub fn find(id: &str, pins: &[Pin]) -> Option<&'static Package> {
    let (from, _) = id.split_once(':')?;
    let pin = pins.iter().find(|pin| pin.from == from)?;
    let library = shelved(pin)?;
    library.parts.iter().find(|part| part.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_could_lead_somewhere_else_is_no_repository() {
        for good in [
            "ada/thermocouples",
            "a/b",
            "3dneweraai/protobench-parts",
            "a-b/c_d.e",
        ] {
            assert!(is_repository(good), "{good}");
        }
        for bad in [
            "",
            "ada",
            "ada/",
            "/parts",
            "ada/a/b",
            "ada/..",
            "ada/.git",
            "ada/a b",
            "ada/a?b",
            "ada/a#b",
            "ada/a%2fb",
            "-ada/a",
            "ada-/a",
            "a_b/c",
            "ada/a@b",
            "ada:x/y",
            "ada/á",
        ] {
            assert!(!is_repository(bad), "{bad}");
        }
        assert!(is_version("v1.2.0") && is_version("2024-05"));
        for bad in ["", "../v1", "v1/..", "v1..2", "-v1", "v 1", "v1?x"] {
            assert!(!is_version(bad), "{bad}");
        }
    }

    #[test]
    fn a_file_that_is_not_the_one_that_was_named_is_not_read() {
        let pin = Pin {
            from: "ada/lamps".into(),
            version: Some("v1".into()),
            commit: "0".repeat(40),
            sha256: "0".repeat(64),
        };
        assert_eq!(pin.check(), Ok(()));
        let told = shelve_pinned(&pin, b"anything").unwrap_err();
        assert!(matches!(told, NotThis::Another { .. }), "{told}");
        // The right file, and it is no library.
        let sha256 = hash(b"anything");
        assert_eq!(sha256.len(), 64);
        let told = shelve_pinned(
            &Pin {
                sha256,
                ..pin.clone()
            },
            b"anything",
        )
        .unwrap_err();
        assert!(matches!(told, NotThis::Wrong(_)), "{told}");
        assert!(shelved(&pin).is_none());
        assert!(find("ada/lamps:lamp", &[pin]).is_none());
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
