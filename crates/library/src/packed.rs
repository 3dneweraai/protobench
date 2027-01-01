//! A library in one file, `protobench.library`.
//!
//! It is what is loaded, whether it comes with the program or from somebody's
//! repository: one request gets it, one hash names it, and it cannot arrive
//! half done. It begins with [`MARK`], and then come the files, by their
//! paths in order: how long the path is, in two bytes, the path, how long the
//! file is, in four, and the file. Numbers are little endian. Nothing is
//! compressed, so the same folders are always the same bytes, and a small file
//! cannot turn out to be a large one.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{Files, Package};

/// What the file begins with. The number is the version of how it is packed.
const MARK: &[u8; 8] = b"PBLIB\x001\n";
/// The most a library is, as one file, in bytes.
pub const LARGEST: usize = 8 << 20;
/// The most parts in one.
pub const MOST_PARTS: usize = 256;
/// The file of its repository a library is in.
pub const FILE: &str = "protobench.library";

/// The longest a path in it is, in bytes.
const PATH: usize = 200;
/// The longest its name and what it says of itself are, in letters.
const NAME: usize = 60;
const WHAT: usize = 400;
/// The files of a part that are part of a library, and whether each has to
/// be there.
const OF_A_PART: [(&str, bool); 6] = [
    ("part.json", true),
    ("symbol.json", true),
    ("drawing.json", true),
    ("guide.json", true),
    ("practice.ino", true),
    ("code.wasm", false),
];

/// A library: what it says of itself, and its parts.
#[derive(Debug)]
pub struct Library {
    /// What it is called, in English and in Portuguese.
    pub name: [String; 2],
    /// What is in it.
    pub what: [String; 2],
    /// The license of what is in it, as [SPDX](https://spdx.org/licenses/)
    /// writes it.
    pub license: String,
    /// Its parts, in the order they are listed in.
    pub parts: Vec<Package>,
}

/// `library.json`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    format: u32,
    name: [String; 2],
    what: [String; 2],
    license: String,
    parts: Vec<String>,
}

/// Puts files in one, each by its path from the root of the library, such as
/// `parts/servo/part.json`.
///
/// # Errors
///
/// Returns what is too long or too much.
pub fn pack(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut packed = MARK.to_vec();
    for (path, file) in files {
        if path.is_empty() || path.len() > PATH {
            return Err(format!("`{path}`: a path is up to {PATH} bytes"));
        }
        let long = u16::try_from(path.len()).map_err(|_| "a path is too long")?;
        let size = u32::try_from(file.len()).map_err(|_| format!("`{path}` is too large"))?;
        packed.extend(long.to_le_bytes());
        packed.extend(path.as_bytes());
        packed.extend(size.to_le_bytes());
        packed.extend(file);
    }
    if packed.len() > LARGEST {
        return Err(format!(
            "it is {} KB in one file, and at most {} fit",
            packed.len().div_ceil(1024),
            LARGEST >> 10
        ));
    }
    Ok(packed)
}

/// The files that are in one, by their paths.
///
/// # Errors
///
/// Returns why it is not a library.
pub fn unpack(packed: &[u8]) -> Result<BTreeMap<&str, &[u8]>, String> {
    if packed.len() > LARGEST {
        return Err(format!("a library is up to {} KB", LARGEST >> 10));
    }
    let Some(mut rest) = packed.strip_prefix(MARK) else {
        return Err(if packed.starts_with(&MARK[..6]) {
            "it is a library packed for another version of Protobench".into()
        } else {
            "it is not a library of Protobench".into()
        });
    };
    let cut = || "it is a library that ends before its end".to_owned();
    let mut files = BTreeMap::new();
    let mut last = "";
    while !rest.is_empty() {
        let (long, after) = rest.split_first_chunk().ok_or_else(cut)?;
        let long = usize::from(u16::from_le_bytes(*long));
        let (path, after) = after.split_at_checked(long).ok_or_else(cut)?;
        let path = str::from_utf8(path).map_err(|_| "it has a path that is not text")?;
        let (size, after) = after.split_first_chunk().ok_or_else(cut)?;
        let size = usize::try_from(u32::from_le_bytes(*size)).map_err(|_| cut())?;
        let (file, after) = after.split_at_checked(size).ok_or_else(cut)?;
        // In order and once each: one library is one row of bytes.
        if path <= last || path.len() > PATH {
            return Err(format!("`{path}` is out of its place in it"));
        }
        (last, rest) = (path, after);
        files.insert(path, file);
    }
    Ok(files)
}

/// The paths of what is packed of a folder, of all that there are in it: its
/// `library.json`, and of each part it lists the files that are read. What
/// else is there, such as its tests and how its code was made, stays out.
///
/// # Errors
///
/// Returns what is wrong with its `library.json`.
pub fn paths(library: &str) -> Result<Vec<(String, bool)>, String> {
    let written = Written::read(library)?;
    let mut all = vec![("library.json".to_owned(), true)];
    for id in &written.parts {
        all.extend(OF_A_PART.map(|(file, is_needed)| (format!("parts/{id}/{file}"), is_needed)));
    }
    Ok(all)
}

/// Packs the folder of a library, and reads what came out, as whoever loads it
/// will.
///
/// # Errors
///
/// Returns what is missing in it or wrong.
#[cfg(not(target_arch = "wasm32"))]
pub fn pack_folder(folder: &std::path::Path) -> Result<Vec<u8>, String> {
    let read = |path: &str| {
        let file = std::fs::read(folder.join(path));
        file.map_err(|wrong| format!("{path}: {wrong}"))
    };
    let library = String::from_utf8(read("library.json")?);
    let library = library.map_err(|_| "library.json is not text")?;
    let mut files = BTreeMap::new();
    for (path, is_needed) in paths(&library)? {
        if is_needed || folder.join(&path).exists() {
            files.insert(path.clone(), read(&path)?);
        }
    }
    let packed = pack(&files)?;
    Library::read(&packed)?;
    Ok(packed)
}

/// Whether this is a name for a part: letters from a to z, numbers and `_`, and
/// a letter first.
fn is_name(id: &str) -> bool {
    let is_letter = |c: char| c.is_ascii_lowercase();
    id.len() <= NAME
        && id.starts_with(is_letter)
        && id
            .chars()
            .all(|c| is_letter(c) || c.is_ascii_digit() || c == '_')
}

impl Written {
    fn read(text: &str) -> Result<Self, String> {
        let written: Self =
            serde_json::from_str(text).map_err(|wrong| format!("library.json: {wrong}"))?;
        let wrong = |what: String| Err(format!("library.json: {what}"));
        if written.format != crate::FORMAT {
            return wrong(format!(
                "it is in the format {}, and this reads {}",
                written.format,
                crate::FORMAT
            ));
        }
        let texts = [(&written.name, NAME), (&written.what, WHAT)];
        for (both, most) in texts {
            let is_sound = |text: &String| {
                (1..=most).contains(&text.chars().count()) && !text.contains(char::is_control)
            };
            if !both.iter().all(is_sound) {
                return wrong(format!("a text is from 1 to {most} letters, on one line"));
            }
        }
        if written.parts.is_empty() || written.parts.len() > MOST_PARTS {
            return wrong(format!("a library has from 1 to {MOST_PARTS} parts"));
        }
        for (n, id) in written.parts.iter().enumerate() {
            if !is_name(id) {
                return wrong(format!("`{id}` is no name for a part"));
            }
            if written.parts[..n].contains(id) {
                return wrong(format!("`{id}` is there twice"));
            }
        }
        Ok(written)
    }
}

impl Library {
    /// Reads one.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it, for whoever wrote it.
    pub fn read(packed: &[u8]) -> Result<Self, String> {
        let files = unpack(packed)?;
        let text = |path: &str| {
            let file = files.get(path).ok_or_else(|| format!("it has no {path}"))?;
            str::from_utf8(file).map_err(|_| format!("{path} is not text"))
        };
        let written = Written::read(text("library.json")?)?;
        let part = |id: &String| {
            let file = |name: &str| text(&format!("parts/{id}/{name}"));
            let code = files.get(format!("parts/{id}/code.wasm").as_str());
            let package = Package::read(&Files {
                part: file("part.json")?,
                symbol: file("symbol.json")?,
                drawing: file("drawing.json")?,
                guide: file("guide.json")?,
                practice: file("practice.ino")?,
                code: code.copied(),
            });
            let package = package.map_err(|wrong| format!("the part `{id}`: {wrong}"))?;
            if package.id != *id {
                return Err(format!(
                    "the part `{id}` calls itself `{}` in its part.json",
                    package.id
                ));
            }
            Ok(package)
        };
        Ok(Self {
            parts: written.parts.iter().map(part).collect::<Result<_, _>>()?,
            name: written.name,
            what: written.what,
            license: written.license,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> BTreeMap<String, Vec<u8>> {
        let one = |(path, file): (&str, &str)| (path.to_owned(), file.as_bytes().to_vec());
        [("b", "two"), ("a/long/path", ""), ("a", "one")]
            .map(one)
            .into()
    }

    #[test]
    fn what_goes_in_comes_out_in_order() {
        let packed = pack(&some()).unwrap();
        let files = unpack(&packed).unwrap();
        let paths: Vec<&str> = files.keys().copied().collect();
        assert_eq!(paths, ["a", "a/long/path", "b"]);
        assert_eq!(files["b"], b"two");
        assert_eq!(packed.len(), 8 + 3 * 6 + 1 + 11 + 1 + 6);
    }

    #[test]
    fn one_that_was_cut_or_changed_is_not_read() {
        let packed = pack(&some()).unwrap();
        // Between two files it is whole, only shorter: what is missing is told
        // when it is looked for.
        let ends = [8, 8 + 6 + 1 + 3, 8 + 2 * 6 + 1 + 3 + 11];
        for end in (0..packed.len()).filter(|end| !ends.contains(end)) {
            assert!(unpack(&packed[..end]).is_err(), "{end}");
        }
        let mut twice = packed.clone();
        twice.extend(&packed[8..]);
        assert!(unpack(&twice).unwrap_err().contains("out of its place"));
        let mut other = packed;
        other[6] = b'2';
        assert!(unpack(&other).unwrap_err().contains("another version"));
        assert!(unpack(b"PK\x03\x04").unwrap_err().contains("not a library"));
        // A size past the end asks for no memory.
        let mut vast = MARK.to_vec();
        vast.extend([1, 0, b'a', 0xff, 0xff, 0xff, 0xff]);
        assert!(unpack(&vast).is_err());
        assert!(unpack(&vec![0; LARGEST + 1]).unwrap_err().contains("8192"));
    }

    #[test]
    fn what_is_wrong_with_a_library_is_told() {
        const GOOD: &str = r#"{"format": 1, "name": ["Lamps", "Lâmpadas"],
            "what": ["Lamps.", "Lâmpadas."], "license": "MIT", "parts": ["lamp", "lamp_2"]}"#;
        assert_eq!(paths(GOOD).unwrap().len(), 13);
        for (was, is, told) in [
            ("\"format\": 1", "\"format\": 9", "format 9"),
            ("Lamps\"", "\"", "from 1 to 60"),
            ("Lamps.", "La\\nmps", "one line"),
            ("lamp_2", "lamp", "twice"),
            ("lamp_2", "../lamp", "no name"),
            ("lamp_2", "Lamp", "no name"),
            ("[\"lamp\", \"lamp_2\"]", "[]", "from 1 to 256"),
        ] {
            assert!(GOOD.contains(was), "{was}");
            let wrong = paths(&GOOD.replacen(was, is, 1)).unwrap_err();
            assert!(wrong.contains(told), "{told}: {wrong}");
        }
        let alone = BTreeMap::from([("library.json".to_owned(), GOOD.into())]);
        let wrong = Library::read(&pack(&alone).unwrap()).unwrap_err();
        assert_eq!(wrong, "it has no parts/lamp/part.json");
    }
}
