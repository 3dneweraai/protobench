//! The versions of a project for an assistant: how it was after each `build`
//! and after what the person did, what changed from one to another, and the
//! way back to one.
//!
//! They are the ones the window keeps of a file on this computer, in the same
//! place, so either side sees and undoes what the other did.

use std::fmt::Write as _;

use protobench_project::{Edit, FORMAT, Project, Side, Story, diff};
use protobench_publish::{Fetched, Problem, Saves, Version, write_hex};
use serde_json::{Value, json};

use super::{Files, Place, Written, aside, circuit, file_name, files, open, shared, there};
use crate::{
    follow,
    live::{self, Act},
    saves::Whose,
    store, when,
};

/// How many versions are told at most, the newest ones.
const TOLD: usize = 40;
/// How many lines of what changed in a program are told at most.
const LINES: usize = 160;

/// Does something with the versions that are kept on this computer.
#[cfg(not(test))]
fn with<T>(act: impl FnOnce(&mut Saves) -> T) -> T {
    let (drawer, limits) = store::drawer();
    act(&mut Saves::new(drawer, limits))
}

/// In a test they are in memory, and stay there from call to call.
#[cfg(test)]
pub(super) fn with<T>(act: impl FnOnce(&mut Saves) -> T) -> T {
    use std::cell::RefCell;
    thread_local! {
        static SAVES: RefCell<Option<Saves>> = const { RefCell::new(None) };
    }
    SAVES.with(|saves| {
        let mut saves = saves.borrow_mut();
        let new = || {
            let (drawer, limits) = store::drawer();
            Saves::new(drawer, limits)
        };
        act(saves.get_or_insert_with(new))
    })
}

/// What the versions of a file go by, for the window too.
fn key(files: &Files) -> String {
    Whose::File(live::key(&files.project)).key()
}

/// What is told to an assistant is in English.
fn english(en: &'static str, _: &'static str) -> &'static str {
    en
}

fn side(work: &Fetched) -> Side<'_> {
    Side {
        project: &work.project,
        program: &work.program,
        source: work.source.as_deref(),
    }
}

fn now(place: Place, args: &Value) -> Result<Fetched, String> {
    let (opened, source) = open(place, args)?;
    Ok(Fetched {
        project: opened.project,
        program: opened.program,
        source,
    })
}

/// Keeps the project as its file has it, as a version, when it is not the
/// last one already. A file that does not open is kept by whoever wrote it.
pub(super) fn keep(place: Place, args: &Value) {
    if !place.is_here() {
        return;
    }
    if let (Ok(files), Ok(work)) = (files(place, args), now(place, args)) {
        with(|saves| saves.save(&key(&files), &work, when::clock()));
    }
}

fn wrong(problem: &Problem, version: &str) -> String {
    match problem {
        Problem::NotFound(_) => {
            format!("there is no version {version}: `history` lists the ones there are")
        }
        other => format!("version {version} cannot be opened: {other}"),
    }
}

fn told(changes: &Story) -> String {
    let told = changes.told(english);
    if told.is_empty() {
        "nothing changed".to_owned()
    } else {
        told.join(", ")
    }
}

/// The version, by its number, and when it was.
fn called(version: &Version) -> String {
    let now = when::here(when::clock());
    let at = version.when.map(|at| {
        let at = when::here(at);
        format!("{} {}", at.day_in_figures(), at.time())
    });
    let is_today = version
        .when
        .is_some_and(|at| when::here(at).is_same_day(now));
    let mut called = format!("version {}", version.id);
    if let Some(at) = at {
        let _ = write!(called, ", {at}{}", if is_today { ", today" } else { "" });
    }
    if let Some(name) = &version.name {
        let _ = write!(called, ", called \"{name}\"");
    }
    called
}

/// A version by its number, which may come as one or as a text.
fn numbered(args: &Value, key: &str) -> Option<String> {
    match &args[key] {
        Value::String(version) => Some(version.trim().to_owned()),
        Value::Number(version) => Some(version.to_string()),
        _ => None,
    }
    .filter(|version| !version.is_empty())
}

pub(super) fn history(place: Place, args: &Value) -> Result<String, String> {
    let files = files(place, args)?;
    let now = now(place, args)?;
    let key = key(&files);
    let open = |version: &str| {
        let work = with(|saves| saves.open(&key, version));
        work.map_err(|problem| wrong(&problem, version))
    };
    let one = numbered(args, "version");
    let other = numbered(args, "to");
    let Some(one) = one else {
        if other.is_some() {
            return Err("`to` goes with `version`: what changed from that one to this".to_owned());
        }
        return Ok(list(&files, &now, &key));
    };
    let was = open(&one)?;
    let (to, is) = match other {
        Some(other) => (format!("version {other}"), open(&other)?),
        None => ("now".to_owned(), now),
    };
    let story = Story::between(side(&was), side(&is));
    let mut said = format!("From version {one} to {to}: {}.\n", told(&story));
    if let (Some(was), Some(is)) = (&was.source, &is.source)
        && was != is
    {
        said += "The program, + for a line that came and - for one that went:\n";
        said += &changed(was, is);
    }
    Ok(said)
}

/// The lines of a program that changed, with their numbers in the new one,
/// or in the old one for those that are gone.
fn changed(was: &str, now: &str) -> String {
    let (mut then, mut today, mut told) = (0, 0, 0);
    let mut said = String::new();
    let mut left = 0;
    for line in diff(was, now) {
        let (sign, number, text) = match line {
            Edit::Same(_) => {
                (then, today) = (then + 1, today + 1);
                continue;
            }
            Edit::Added(text) => {
                today += 1;
                ('+', today, text)
            }
            Edit::Removed(text) => {
                then += 1;
                ('-', then, text)
            }
        };
        if told == LINES {
            left += 1;
            continue;
        }
        told += 1;
        let _ = writeln!(said, "{sign} {number}: {text}");
    }
    if left > 0 {
        let _ = writeln!(said, "and {left} more lines");
    }
    said
}

fn list(files: &Files, now: &Fetched, key: &str) -> String {
    let versions = with(|saves| saves.versions(key).versions);
    let open = |version: &Version| with(|saves| saves.open(key, &version.id)).ok();
    let mut said = String::new();
    if versions.is_empty() {
        let _ = writeln!(
            said,
            "No version of {} is kept yet: one is before and after each `build`, and as the \
             person works on it in the window.",
            file_name(&files.project)
        );
    }
    let count = versions.len();
    // Each is told by what it changed in the one before it.
    let mut newer = versions.first().and_then(open);
    if let Some(newest) = &newer {
        let story = Story::between(side(newest), side(now));
        let _ = writeln!(
            said,
            "{count} {}, the newest first. Now, since the newest: {}.",
            if count == 1 { "version" } else { "versions" },
            told(&story)
        );
    }
    for (n, version) in versions.iter().take(TOLD).enumerate() {
        let before = versions.get(n + 1).and_then(open);
        let what = match (&newer, &before) {
            (Some(is), Some(was)) => told(&Story::between(side(was), side(is))),
            (Some(_), None) if n + 1 == count => "the first one".to_owned(),
            _ => "it cannot be told what changed".to_owned(),
        };
        let _ = writeln!(said, "- {}: {what}", called(version));
        newer = before;
    }
    if count > TOLD {
        let _ = writeln!(said, "and {} older ones", count - TOLD);
    }
    if let Some(at) = &now.project.repository {
        let _ = writeln!(
            said,
            "The project is on GitHub too, at {at}: the versions there show in the window, under \
             History, and not here."
        );
    }
    said
}

pub(super) fn restore(place: Place, args: &Value, act: &mut Act) -> Result<String, String> {
    let files = files(place, args)?;
    let version = numbered(args, "version")
        .ok_or("`version` is the one to go back to, by the number `history` tells")?;
    let version = &*version;
    // From here to the last file written, nobody else writes them.
    let _alone = live::hold(&files.project);
    let was = there(&files.project)?.ok_or_else(|| {
        format!(
            "there is no project at {} to go back in",
            files.project.display()
        )
    })?;
    // How it is now is a version first, or nothing is done.
    let now = now(place, args)?;
    let key = key(&files);
    let work = with(|saves| {
        let work = saves.open(&key, version)?;
        if saves.save(&key, &now, when::clock()) == protobench_publish::Saved::NotKept {
            return Err(Problem::NoRoom);
        }
        Ok(work)
    });
    let work = work.map_err(|problem| match problem {
        Problem::NoRoom => "how the project is now could not be kept, and nothing was changed: \
                            there is no room left on this computer"
            .to_owned(),
        other => wrong(&other, version),
    })?;
    let is_same_program = work.program == now.program && work.source == now.source;
    let own = file_name(&files.firmware);
    let mut project = Project {
        name: was.name.clone(),
        license: was.license,
        author: was.author.clone(),
        repository: was.repository.clone(),
        apart: was.apart,
        format: FORMAT,
        firmware: if is_same_program {
            was.firmware.clone()
        } else {
            own
        },
        source: None,
        ..work.project
    };
    let code = work.source.as_deref().filter(|_| !is_same_program);
    if is_same_program {
        project.source.clone_from(&was.source);
    } else if let Some(code) = code {
        let ending = crate::firmware::Written::of(code).ending();
        project.source = Some(file_name(&files.project.with_extension(ending)));
    }
    protobench_project::build(&project, &work.program).map_err(|e| e.to_string())?;
    let text = project.write().map_err(|e| e.to_string())?;
    let hex = write_hex(&work.program);
    let writes = Written {
        project: &text,
        firmware: (!is_same_program).then_some((&*files.firmware, &*hex)),
        code,
    };
    let in_the_way = writes.in_the_way(&files, Some(&was));
    let mut said = String::new();
    if !is_same_program && code.is_none() {
        // What the program of then was made from is not known, and what is
        // there would pass for it.
        for ending in follow::ENDINGS {
            let source = files.project.with_extension(ending);
            if std::fs::symlink_metadata(&source).is_ok() {
                let kept = aside(&source);
                std::fs::rename(&source, &kept)
                    .map_err(|e| format!("{}: {e}", source.display()))?;
                let _ = writeln!(
                    said,
                    "What the program of version {version} was made from is not known. {} is kept \
                     as {}.",
                    file_name(&source),
                    file_name(&kept)
                );
            }
        }
    }
    said += &writes.put(&files, &in_the_way)?;
    let back = Fetched {
        project: project.clone(),
        program: work.program,
        source: work.source,
    };
    let told = told(&Story::between(side(&now), side(&back)));
    with(|saves| saves.save_back(&key, &back, when::clock(), version));
    let code = back.source.as_deref().filter(|_| !is_same_program);
    shared::built(&files.project, Some(project.clone()), code);
    act.changes = was.changes(&project);
    act.program = (!is_same_program).then_some(back.program.len() * 2);
    Ok(format!(
        "{} is as it was in version {version}: {told}. How it was until now is a version too, the \
         one before the newest of `history`.\n{said}{}",
        files.project.display(),
        circuit::joined(&project)
    ))
}

/// The two tools, as they are told to an assistant.
pub(super) fn tools(path: &Value, reads: &Value) -> [Value; 2] {
    let version = |description: &str| json!({"type": "string", "description": description});
    [
        json!({
            "name": "history",
            "title": "How a project was",
            "annotations": reads,
            "description": "The versions of a project on this computer, the newest first, each \
                with its number, when it was, and what changed in it: one is kept before and \
                after each `build`, and as the person works in the window. With `version`, what \
                changed from that one to now, or to another one, with the lines of the program.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "version": version("Tell what changed since this one, by its number."),
                    "to": version("Tell what changed until this one, and not until now."),
                },
                "required": ["path"],
            },
        }),
        json!({
            "name": "restore",
            "title": "Go back to a version",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false,
            },
            "description": "Puts the circuit and the program of a project back as they were in a \
                version, by the number `history` tells: the way out of a change that made it \
                worse. Nothing is lost: how it is now is kept as a version first, and going back \
                is a new one. It takes back what the person did since, too: ask them first when \
                they did something.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "version": version("The version to go back to, by its number."),
                },
                "required": ["path", "version"],
            },
        }),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::tests::{bench, call};

    fn lamp(path: &str, ohms: u32) -> Value {
        json!({
            "path": path,
            "parts": [
                {"id": "R1", "kind": "resistor", "ohms": ohms},
                {"id": "D1", "kind": "led", "color": "red"},
            ],
            "nets": [["D9", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
        })
    }

    fn does(name: &str, args: &Value) -> String {
        let (told, wrong) = call(name, args);
        assert!(!wrong, "{told}");
        told
    }

    #[test]
    fn an_assistant_undoes_a_change_that_made_it_worse() {
        let path = bench("history");
        let mut first = lamp(&path, 220);
        first["code"] = json!("int main(void) { for (;;) {} }\n");
        let has_compiler = !call("build", &first).1;
        if !has_compiler {
            // With nothing to compile it, it does nothing.
            does("build", &lamp(&path, 220));
        }
        does("build", &lamp(&path, 1_000));
        let told = does("history", &json!({"path": path}));
        assert!(told.starts_with("2 versions"), "{told}");
        assert!(told.contains("since the newest: nothing changed"), "{told}");
        assert!(
            told.contains("- version 1, ") && told.contains("- version 0, "),
            "{told}"
        );
        assert!(told.contains("220 Ω to 1 kΩ"), "{told}");

        let told = does("history", &json!({"path": path, "version": "0"}));
        assert!(
            told.starts_with("From version 0 to now: R1 from 220 Ω to 1 kΩ"),
            "{told}"
        );
        let told = does("history", &json!({"path": path, "version": "1", "to": "0"}));
        assert!(told.contains("1 kΩ to 220 Ω"), "{told}");

        // What the person did to the file since is no less a version.
        let file = std::fs::read_to_string(&path).unwrap();
        let mut project = protobench_project::Project::read(&file).unwrap();
        project.name = "Lamp of Ada".to_owned();
        project.parts[0].kind = protobench_project::Kind::Resistor { ohms: 470.0 };
        std::fs::write(&path, project.write().unwrap()).unwrap();
        let told = does("restore", &json!({"path": path, "version": "0"}));
        assert!(told.contains("R1 from 470 Ω to 220 Ω"), "{told}");
        let read = |path: &str| {
            let file = std::fs::read_to_string(path).unwrap();
            protobench_project::Project::read(&file).unwrap()
        };
        let back = read(&path);
        let ohms = |ohms| protobench_project::Kind::Resistor { ohms };
        assert_eq!(back.parts[0].kind, ohms(220.0));
        // It is still the project it was.
        assert_eq!(back.name, "Lamp of Ada");
        let told = does("history", &json!({"path": path}));
        assert!(told.starts_with("4 versions"), "{told}");
        // A number is as good as a text.
        does("restore", &json!({"path": path, "version": 2}));
        assert_eq!(read(&path).parts[0].kind, ohms(470.0));
        // It runs, whatever it went back to.
        does("run", &json!({"path": path}));
    }

    #[test]
    fn a_version_that_is_not_there_is_said_and_nothing_changes() {
        let path = bench("history-wrong");
        let (told, wrong) = call("history", &json!({"path": path}));
        assert!(wrong && told.contains("no project"), "{told}");
        does("build", &lamp(&path, 220));
        let file = std::fs::read_to_string(&path).unwrap();
        for (tool, args, said) in [
            (
                "restore",
                json!({"path": path, "version": "9"}),
                "no version 9",
            ),
            ("restore", json!({"path": path}), "`version` is the one"),
            (
                "history",
                json!({"path": path, "version": "x"}),
                "no version x",
            ),
            (
                "history",
                json!({"path": path, "to": "0"}),
                "`to` goes with",
            ),
        ] {
            let (told, wrong) = call(tool, &args);
            assert!(wrong && told.contains(said), "{told}");
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), file);
    }

    #[test]
    fn a_program_that_changed_is_told_by_its_lines() {
        let told = super::changed("a\nb\nc", "a\nx\nc\nd");
        assert_eq!(told, "- 2: b\n+ 2: x\n+ 4: d\n");
        let many = "x\n".repeat(super::LINES + 5);
        assert!(super::changed("", &many).ends_with("and 5 more lines\n"));
    }
}
