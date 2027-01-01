//! `protobench library`: a library of parts while it is being written. It
//! starts one with a part that works, builds and packs it, tries it on a bench
//! in the window, and says whether it is fit to be given a version.
//!
//! A library that is not published yet has no name and no commit. The projects
//! in its `bench/` call it `this/library`, and are of the file that its
//! folders pack to now.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use protobench_library::{FILE, Library, hash, pack_folder, shelve};
use serde_json::Value;

use crate::{Opened, run, trial, trials::is_newer};

/// What the code of a part is built for.
const TARGET: &str = "wasm32-unknown-unknown";
/// What its own projects call it.
const THIS: &str = "this/library";

/// What a new one starts with: where each file goes, and what is in it. A
/// program goes after what it is made from, for it is not to be made again.
const STARTER: &[(&str, &[u8])] = &[
    ("library.json", include_bytes!("../starter/library.json")),
    ("README.md", include_bytes!("../starter/README.md")),
    (
        "README.pt-BR.md",
        include_bytes!("../starter/README.pt-BR.md"),
    ),
    (".gitignore", b"target/\nparts/*/code.wasm\n"),
    ("Cargo.toml", include_bytes!("../starter/Cargo.toml.txt")),
    (
        ".cargo/config.toml",
        include_bytes!("../starter/.cargo/config.toml"),
    ),
    (
        "rust-toolchain.toml",
        include_bytes!("../starter/rust-toolchain.toml.txt"),
    ),
    (
        "parts/touch_sensor/part.json",
        include_bytes!("../starter/parts/touch_sensor/part.json"),
    ),
    (
        "parts/touch_sensor/drawing.json",
        include_bytes!("../starter/parts/touch_sensor/drawing.json"),
    ),
    (
        "parts/touch_sensor/symbol.json",
        include_bytes!("../starter/parts/touch_sensor/symbol.json"),
    ),
    (
        "parts/touch_sensor/guide.json",
        include_bytes!("../starter/parts/touch_sensor/guide.json"),
    ),
    (
        "parts/touch_sensor/practice.ino",
        include_bytes!("../starter/parts/touch_sensor/practice.ino"),
    ),
    (
        "parts/touch_sensor/code/Cargo.toml",
        include_bytes!("../starter/parts/touch_sensor/code/Cargo.toml.txt"),
    ),
    (
        "parts/touch_sensor/code/src/lib.rs",
        include_bytes!("../starter/parts/touch_sensor/code/src/lib.rs"),
    ),
    (
        "parts/touch_sensor/code.wasm",
        include_bytes!("../starter/parts/touch_sensor/code.wasm"),
    ),
    (
        "bench/touch.json",
        include_bytes!("../starter/bench/touch.json"),
    ),
    ("bench/touch.c", include_bytes!("../starter/bench/touch.c")),
    (
        "bench/touch.hex",
        include_bytes!("../starter/bench/touch.hex"),
    ),
    (
        "bench/tests/touch.yaml",
        include_bytes!("../starter/bench/tests/touch.yaml"),
    ),
];

/// `protobench library new | pack | try | check`. Whether all is well.
///
/// # Errors
///
/// Returns what could not be done, and why.
pub fn library(args: impl Iterator<Item = String>) -> Result<bool, String> {
    let args: Vec<String> = args.collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let here = |folder: Option<&&str>| PathBuf::from(folder.copied().unwrap_or("."));
    if let Some(option) = args.iter().find(|arg| arg.starts_with('-')) {
        return Err(format!("no option called {option}: see protobench --help"));
    }
    match args.as_slice() {
        ["new", folder] => {
            start(Path::new(folder))?;
            println!("{folder}: a library with one part, a touch sensor.");
            println!("See it at work with: protobench library try {folder}");
            Ok(true)
        }
        ["new", ..] => Err("library new takes the folder to make".to_owned()),
        ["pack", rest @ ..] if rest.len() < 2 => {
            let folder = here(rest.first());
            let packed = packed(&folder)?;
            let file = folder.join(FILE);
            fs::write(&file, &packed.file).map_err(|e| said(&file, &e))?;
            pin_benches(&folder, &packed)?;
            println!("{}: {}", file.display(), packed.told());
            Ok(true)
        }
        ["try", rest @ ..] if rest.len() < 3 => {
            let folder = here(rest.first());
            let bench = match rest.get(1) {
                Some(bench) => PathBuf::from(bench),
                None => benches(&folder)?.into_iter().next().ok_or_else(|| {
                    format!("{}: there is no project in bench/", folder.display())
                })?,
            };
            pin_benches(&folder, &packed(&folder)?)?;
            let bench = std::path::absolute(&bench).map_err(|e| said(&bench, &e))?;
            let opened = Opened::from_file(&bench)?;
            run(opened, Some(bench)).map_err(|e| e.to_string())?;
            Ok(true)
        }
        ["check", rest @ ..] if rest.len() < 2 => check(&here(rest.first())),
        _ => Err("library takes new, pack, try or check: see protobench --help".to_owned()),
    }
}

fn said(path: &Path, why: &std::io::Error) -> String {
    format!("{}: {why}", path.display())
}

/// Writes a new one in a folder that is not there or has nothing in it.
fn start(folder: &Path) -> Result<(), String> {
    let is_taken = fs::read_dir(folder).is_ok_and(|mut all| all.next().is_some());
    if is_taken || folder.is_file() {
        return Err(format!("{}: there is something there", folder.display()));
    }
    let whole = std::path::absolute(folder).map_err(|e| said(folder, &e))?;
    let name = whole.file_name().unwrap_or_default().to_string_lossy();
    let name: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '\\'))
        .take(40)
        .collect();
    for (path, what) in STARTER {
        let file = folder.join(path);
        if let Some(around) = file.parent() {
            fs::create_dir_all(around).map_err(|e| said(around, &e))?;
        }
        let is_named = matches!(*path, "library.json" | "README.md" | "README.pt-BR.md");
        let written = match std::str::from_utf8(what) {
            Ok(text) if is_named => fs::write(&file, text.replace("NAME", &name)),
            _ => fs::write(&file, what),
        };
        written.map_err(|e| said(&file, &e))?;
    }
    Ok(())
}

/// A library as its folders make it now.
struct Packed {
    file: Vec<u8>,
    sha256: String,
    library: &'static Library,
}

impl Packed {
    fn told(&self) -> String {
        let parts = match self.library.parts.len() {
            1 => "1 part".to_owned(),
            count => format!("{count} parts"),
        };
        format!("{parts}, {} KB", self.file.len().div_ceil(1024))
    }
}

/// Builds what was written since it was built, packs the folders, and tries
/// whether the code of each part starts. Its projects find it from here on.
fn packed(folder: &Path) -> Result<Packed, String> {
    build(folder)?;
    let file = pack_folder(folder)?;
    let (sha256, library) = shelve(THIS, &file).map_err(|wrong| wrong.to_string())?;
    for part in &library.parts {
        if let Some(code) = &part.code {
            protobench_parts::code::check(&part.id, code)
                .map_err(|wrong| format!("the part `{}`: {wrong}", part.id))?;
        }
    }
    Ok(Packed {
        file,
        sha256,
        library,
    })
}

/// The files under a folder.
fn all_in(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            all_in(&path, all);
        } else {
            all.push(path);
        }
    }
}

/// Builds the code of the parts that has changed since `code.wasm` was made of
/// it. Code in anything but Rust is built by whoever writes it.
fn build(folder: &Path) -> Result<(), String> {
    let mut stale = Vec::new();
    for entry in fs::read_dir(folder.join("parts"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let part = entry.path();
        if !part.join("code/Cargo.toml").is_file() {
            continue;
        }
        let mut sources = Vec::new();
        all_in(&part.join("code"), &mut sources);
        let module = part.join("code.wasm");
        if sources.iter().any(|source| is_newer(source, &module)) {
            stale.push((entry.file_name().to_string_lossy().into_owned(), module));
        }
    }
    if stale.is_empty() {
        return Ok(());
    }
    stale.sort_unstable();
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(folder)
        // The compiler is the one the library says, whoever started this.
        .env_remove("RUSTUP_TOOLCHAIN")
        .args([
            "build",
            "--release",
            "--target",
            TARGET,
            "--target-dir",
            "target",
        ]);
    for (id, _) in &stale {
        cargo.args(["--package", id]);
    }
    let ended = cargo.status().map_err(|e| {
        format!("the code of the parts is in Rust, and cargo, which builds it, did not start: {e}. https://rustup.rs has it")
    })?;
    if !ended.success() {
        return Err("the code of the parts was not built: what is above says why".to_owned());
    }
    for (id, module) in &stale {
        let made = folder.join(format!("target/{TARGET}/release/{id}.wasm"));
        fs::copy(&made, module).map_err(|e| said(&made, &e))?;
    }
    Ok(())
}

/// The projects it is tried with, in order.
fn benches(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let folder = folder.join("bench");
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let all = fs::read_dir(&folder).map_err(|e| said(&folder, &e))?;
    let mut all: Vec<PathBuf> = all
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
        .collect();
    all.sort_unstable();
    Ok(all)
}

/// Has its projects be of the library as it is now. Nothing else of them is
/// touched.
fn pin_benches(folder: &Path, packed: &Packed) -> Result<(), String> {
    for bench in benches(folder)? {
        let text = fs::read_to_string(&bench).map_err(|e| said(&bench, &e))?;
        let project: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", bench.display()))?;
        let pins = project["libraries"].as_array().into_iter().flatten();
        let mut this = pins.filter(|pin| pin["from"] == THIS);
        let old = this.find_map(|pin| pin["sha256"].as_str());
        if let Some(old) = old.filter(|old| old.len() == 64 && *old != packed.sha256) {
            let now = text.replace(old, &packed.sha256);
            fs::write(&bench, now).map_err(|e| said(&bench, &e))?;
        }
    }
    Ok(())
}

/// Whether it is fit for a version: it packs, its code starts, its file is of
/// what the folders say, every part is on a bench, and every bench does as its
/// scenarios say.
fn check(folder: &Path) -> Result<bool, String> {
    let packed = packed(folder)?;
    pin_benches(folder, &packed)?;
    println!(
        "It packs, and the code of its parts starts: {}.",
        packed.told()
    );
    let mut is_well = true;
    let mut wrong = |why: String| {
        println!("{why}");
        is_well = false;
    };
    let file = folder.join(FILE);
    match fs::read(&file) {
        Ok(there) if hash(&there) == packed.sha256 => {}
        Ok(_) => wrong(format!(
            "{FILE} is not what the folders pack to: run protobench library pack."
        )),
        Err(_) => wrong(format!("There is no {FILE}: run protobench library pack.")),
    }
    let benches = benches(folder)?;
    let mut tried = Vec::new();
    for bench in &benches {
        let opened = Opened::from_file(bench)?;
        let parts = opened.project.parts.iter();
        tried.extend(parts.map(|part| part.kind.package().id.as_str()));
        let has_scenarios = !crate::trials::beside(bench)?.is_empty();
        let does = if has_scenarios { "test" } else { "check" };
        println!("{}:", bench.display());
        let of = bench.to_string_lossy().into_owned();
        if trial(does, [of].into_iter()) != ExitCode::SUCCESS {
            wrong(format!("{} is not as it should be.", bench.display()));
        }
    }
    for part in &packed.library.parts {
        if !tried.contains(&part.id.as_str()) {
            let id = part.id.rsplit(':').next().unwrap_or_default();
            wrong(format!("No project in bench/ has the part {id} in it."));
        }
    }
    if is_well {
        println!("It is fit for a version.");
    }
    Ok(is_well)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("protobench-workshop-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&folder);
            Self(folder)
        }

        fn does(&self, what: &str) -> Result<bool, String> {
            let folder = self.0.to_string_lossy().into_owned();
            library([what.to_owned(), folder].into_iter())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_library_is_fit_as_it_comes() {
        let new = Folder::new("fit");
        assert_eq!(new.does("new"), Ok(true));
        // What is there is nobody's to write over.
        assert!(new.does("new").unwrap_err().contains("something there"));
        // It is packed before it is fit.
        assert_eq!(new.does("check"), Ok(false));
        assert_eq!(new.does("pack"), Ok(true));
        assert_eq!(new.does("check"), Ok(true));
        let name = new.0.file_name().unwrap().to_string_lossy().into_owned();
        let library = Library::read(&fs::read(new.0.join(FILE)).unwrap()).unwrap();
        assert_eq!(library.name, [name.clone(), name]);
    }

    #[test]
    fn what_is_wrong_with_a_library_is_told() {
        let new = Folder::new("wrong");
        new.does("new").unwrap();
        new.does("pack").unwrap();
        // A scenario that asks for what the sensor does not do.
        let scenario = new.0.join("bench/tests/touch.yaml");
        let asks = fs::read_to_string(&scenario).unwrap();
        let other = asks.replace("touched: yes", "touched: no");
        assert_ne!(other, asks);
        fs::write(&scenario, other).unwrap();
        assert_eq!(new.does("check"), Ok(false));
        fs::write(&scenario, asks).unwrap();
        assert_eq!(new.does("check"), Ok(true));
        // A part that no bench has.
        fs::remove_file(new.0.join("bench/touch.json")).unwrap();
        assert_eq!(new.does("check"), Ok(false));
        // And one that is not sound.
        let part = new.0.join("parts/touch_sensor/part.json");
        let text = fs::read_to_string(&part).unwrap();
        fs::write(&part, text.replace("\"IO\"", "\"OI\"")).unwrap();
        assert!(new.does("check").unwrap_err().contains("touch_sensor"));
    }
}
