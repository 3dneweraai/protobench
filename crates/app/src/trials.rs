//! A project tried from a terminal, with no window and nothing to draw one
//! with: its scenarios, a run of it, and what is wrong with its circuit.

use std::{
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

use protobench_contracts::Span;
use protobench_instruments::vcd;
use protobench_project::{Finding, Pick, Project, Severity};
use protobench_publish::{PROJECT, Repository, Scenarios, native};
use protobench_scenario::{Act, Outcome, Report, Scenario, Table, Tried, read, run, waves};
use serde_json::{Value, json};

pub(crate) use crate::scenarios::stem;
use crate::{IDLE, Opened, firmware, follow, picture, sim::Sim};

/// Something was not as it should be.
const FAILED: u8 = 1;
/// It could not be told whether it is.
const UNTRIED: u8 = 2;

/// What a terminal is told, as the rest of the command does.
pub(crate) const ENGLISH: Pick = |english, _| english;

/// The folder of a project its scenarios are in.
const FOLDER: &str = "tests";
/// How much later than its program a source has to be written to be newer: a
/// checkout writes both at once, in whatever order.
const APART: Duration = Duration::from_secs(2);
/// How often what is wrong is looked at, in simulated milliseconds.
const LOOK: u64 = 20;
/// The longest a run may be asked for, in milliseconds: a day.
const LONGEST: f64 = 86_400_000.0;
/// How large the picture of a failure is.
const SIZE: (u32, u32) = (1280, 800);
/// How long before a picture its lights are looked at, in milliseconds: what
/// an eye sees at once.
const EYE: u64 = 20;

/// `protobench test`, `run`, `check` or `build`, by its name. It answers 0 when
/// all is as it should be, 1 when something is not, and 2 when that could not
/// be told.
pub fn trial(command: &str, args: impl Iterator<Item = String>) -> ExitCode {
    let ended = match command {
        "test" => test(args),
        "run" => go(args),
        "build" => compile(args),
        _ => check(args),
    };
    match ended {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(FAILED),
        Err(why) => {
            eprintln!("protobench {command}: {why}");
            ExitCode::from(UNTRIED)
        }
    }
}

/// When the program is compiled from its source before anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Build {
    /// When the source was written after it, or it is not there.
    #[default]
    Newer,
    Always,
    Never,
}

/// What was asked for.
#[derive(Debug, Default)]
struct Asked {
    /// The project: a folder, a file, a repository or an example.
    of: Option<String>,
    build: Build,
    /// The scenarios to try, by their names or their files. All, when empty.
    scenarios: Vec<String>,
    junit: Option<PathBuf>,
    json: Option<PathBuf>,
    pictures: Option<PathBuf>,
    waves: Option<PathBuf>,
    /// Whether the scenarios are only told, and not tried.
    list: bool,
    /// How long to run for, in simulated milliseconds.
    ms: Option<u64>,
    serial: bool,
}

/// Reads what was asked for. `takes` are the options this command has, past
/// those about compiling, which all of them have.
fn asked(mut args: impl Iterator<Item = String>, takes: &[&str]) -> Result<Asked, String> {
    let mut asked = Asked::default();
    while let Some(arg) = args.next() {
        let is_ours = takes.contains(&arg.as_str());
        let mut value = |what: &str| {
            let next = args.next().filter(|next| !next.starts_with("--"));
            next.ok_or_else(|| format!("{arg} takes {what}"))
        };
        match arg.as_str() {
            "--build" => asked.build = Build::Always,
            "--no-build" => asked.build = Build::Never,
            "--scenario" if is_ours => asked.scenarios.push(value("the name of one, or its file")?),
            "--junit" if is_ours => asked.junit = Some(value("a file to write")?.into()),
            "--json" if is_ours => asked.json = Some(value("a file to write")?.into()),
            "--pictures" if is_ours => asked.pictures = Some(value("a folder")?.into()),
            "--vcd" if is_ours => asked.waves = Some(value("a folder")?.into()),
            "--for" if is_ours => {
                let text = value("how long, such as 5s")?;
                asked.ms = Some(lasting(&text).ok_or_else(|| {
                    format!("--for takes how long, such as 5s, 500ms or 2min, and not {text}")
                })?);
            }
            "--list" if is_ours => asked.list = true,
            "--serial" if is_ours => asked.serial = true,
            _ if arg.starts_with('-') => {
                return Err(format!("no option called {arg}: see protobench --help"));
            }
            _ if asked.of.is_some() => {
                return Err(format!("one project at a time, and {arg} is another"));
            }
            _ => asked.of = Some(arg),
        }
    }
    Ok(asked)
}

/// How long that is, in milliseconds: `5s`, `500ms`, `2min`.
fn lasting(text: &str) -> Option<u64> {
    let unit = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(unit);
    let each = match unit {
        "ms" => 1.0,
        "s" => 1e3,
        "min" => 6e4,
        _ => return None,
    };
    let ms = number.trim().parse::<f64>().ok()? * each;
    if !(1.0..=LONGEST).contains(&ms) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ms = ms.round() as u64;
    Some(ms)
}

/// A project that was found, with the scenarios beside it.
struct Target {
    opened: Opened,
    /// The folder it is in, when it is on this computer.
    folder: Option<PathBuf>,
    /// The files of its scenarios, by their paths from the project, and what
    /// is in each.
    scenarios: Vec<(String, String)>,
}

/// Finds a project: the one of this folder, when none is named.
fn target(asked: &Asked) -> Result<Target, String> {
    let of = asked.of.as_deref().unwrap_or(".");
    if let Some(name) = of.strip_prefix("example:") {
        return Ok(Target {
            opened: Opened::from_example(name)?,
            folder: None,
            scenarios: Vec::new(),
        });
    }
    let path = Path::new(of);
    let is_named = path.extension().is_some_and(|kind| kind == "json");
    if !path.exists() && !is_named {
        let at = Repository::parse(of)
            .map_err(|_| format!("{of}: there is no such folder, file or repository"))?;
        if asked.build == Build::Always {
            return Err(format!(
                "{at} is on GitHub, and is tried as it is there: --build takes one of this computer"
            ));
        }
        let mut scenarios = Scenarios::new(at, None);
        let opened = Opened::from_github(of)?;
        let first = scenarios.start();
        let read = native::run(first, |answer| scenarios.answer(answer));
        return Ok(Target {
            opened: opened.whole()?,
            folder: None,
            scenarios: read.map_err(|problem| problem.to_string())?,
        });
    }
    let path = std::path::absolute(path).map_err(|e| format!("{of}: {e}"))?;
    let file = if path.is_dir() { inside(&path)? } else { path };
    build(&file, asked.build)?;
    let opened = if asked.list {
        // It may be one that was never compiled.
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Opened::read(&text, |_| Ok(IDLE.to_owned()))?
    } else {
        Opened::from_file(&file)?
    };
    // To tell its scenarios takes none of its parts.
    let opened = if asked.list { opened } else { opened.whole()? };
    Ok(Target {
        opened,
        scenarios: beside(&file)?,
        folder: file.parent().map(Path::to_owned),
    })
}

/// The project of a folder: `project.json`, as one that was published, or the
/// only one there is.
fn inside(folder: &Path) -> Result<PathBuf, String> {
    let named = folder.join(PROJECT);
    if named.is_file() {
        return Ok(named);
    }
    let said = |e: std::io::Error| format!("{}: {e}", folder.display());
    let mut all = Vec::new();
    for entry in fs::read_dir(folder).map_err(said)? {
        let path = entry.map_err(said)?.path();
        let is_json = path.extension().is_some_and(|kind| kind == "json");
        let text = || fs::read_to_string(&path).ok();
        if is_json && text().is_some_and(|text| Project::read(&text).is_ok()) {
            all.push(path);
        }
    }
    all.sort_unstable();
    match all.as_slice() {
        [] => Err(format!(
            "{}: there is no project in this folder",
            folder.display()
        )),
        [one] => Ok(one.clone()),
        all => {
            let names = all.iter().filter_map(|path| path.file_name());
            let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
            Err(format!(
                "{}: there is more than one project in this folder, so name one: {}",
                folder.display(),
                names.join(", ")
            ))
        }
    }
}

/// The files of scenarios of a project, in order, and what is in each.
pub(crate) fn beside(project: &Path) -> Result<Vec<(String, String)>, String> {
    let folder = project.with_file_name(FOLDER);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let said = |e: std::io::Error| format!("{}: {e}", folder.display());
    let mut all = Vec::new();
    for entry in fs::read_dir(&folder).map_err(said)? {
        let path = entry.map_err(said)?.path();
        let kind = path.extension().and_then(|kind| kind.to_str());
        if let (Some("yaml" | "yml"), Some(name)) = (kind, path.file_name()) {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            all.push((format!("{FOLDER}/{}", name.to_string_lossy()), text));
        }
    }
    all.sort_unstable();
    Ok(all)
}

/// Keeps a scenario that was recorded beside its project, in a file of its own
/// that was not there. Answers what it is called.
pub(crate) fn keep(project: &Path, text: &str) -> Result<String, String> {
    let folder = project.with_file_name(FOLDER);
    let said = |e: std::io::Error| format!("{}: {e}", folder.display());
    fs::create_dir_all(&folder).map_err(said)?;
    for count in 1.. {
        let name = crate::scenarios::recorded(count);
        let there = project.with_file_name(&name);
        match fs::File::options().write(true).create_new(true).open(there) {
            Ok(mut file) => {
                file.write_all(text.as_bytes()).map_err(said)?;
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(said(e)),
        }
    }
    Err(format!("{}: it is full", folder.display()))
}

/// Whether a source was written after the program made from it.
pub(crate) fn is_newer(source: &Path, program: &Path) -> bool {
    let written = |path: &Path| fs::metadata(path).and_then(|file| file.modified()).ok();
    match (written(source), written(program)) {
        (_, None) => true,
        (Some(source), Some(program)) => source
            .duration_since(program)
            .is_ok_and(|after| after > APART),
        (None, Some(_)) => false,
    }
}

/// Compiles the program of a project from the source beside it, when it is to
/// be.
fn build(file: &Path, how: Build) -> Result<(), String> {
    if how == Build::Never {
        return Ok(());
    }
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let project = Project::read(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let called = &project.firmware;
    let Some((name, code)) = follow::source(file, called) else {
        if how == Build::Always {
            return Err(format!(
                "there is nothing to compile {called} from: a sketch or a program in C goes \
                 beside it, with the same name"
            ));
        }
        return Ok(());
    };
    let program = file.with_file_name(called);
    if how == Build::Newer && !is_newer(&file.with_file_name(&name), &program) {
        return Ok(());
    }
    // A project may come from anyone, and this writes a file.
    let is_plain = Path::new(called)
        .file_name()
        .is_some_and(|name| name == called.as_str())
        && Path::new(called)
            .extension()
            .is_some_and(|kind| kind == "hex");
    if !is_plain {
        return Err(format!(
            "{called} is no name for a program: it ends in .hex"
        ));
    }
    eprintln!("Compiling {name}…");
    let (hex, said) = firmware::compile(project.board, &code).map_err(|why| {
        let after = if how == Build::Always {
            String::new()
        } else {
            format!(
                "{name} is newer than {called}, and was not compiled. With --no-build the \
                 program is tried as it is.\n"
            )
        };
        format!("{after}{why}")
    })?;
    if !said.trim().is_empty() {
        eprintln!("{}", said.trim_end());
    }
    follow::stage(&program, &hex)?.put()
}

/// Writes a file, and the folder it is in.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(folder) = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        fs::create_dir_all(folder).map_err(said)?;
    }
    fs::write(path, bytes).map_err(said)
}

fn written(value: &Value) -> Result<String, String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    Ok(text + "\n")
}

/// Writes to whoever reads this. One that stopped reading, as `head` does, is
/// told nothing more, and answers false.
fn print(text: &[u8]) -> bool {
    let mut out = std::io::stdout().lock();
    out.write_all(text).and_then(|()| out.flush()).is_ok()
}

/// The scenarios of a file, or what is wrong with it.
type Scenes = Result<Vec<Scenario>, Vec<protobench_scenario::Flaw>>;

/// Keeps the scenarios that were asked for, by their names, by their files or
/// by the line each begins on, as `tests/button.yaml:12`.
pub(crate) fn chosen(
    all: Vec<(String, Scenes)>,
    asked: &[String],
) -> Result<Vec<(String, Scenes)>, String> {
    if asked.is_empty() {
        return Ok(all);
    }
    let mut names = Vec::new();
    let mut found = vec![false; asked.len()];
    let mut kept = Vec::new();
    for (file, scenes) in all {
        names.push(file.clone());
        let mut is_asked = |names: &[&str]| {
            let mut is_one = false;
            for (n, asked) in asked.iter().enumerate() {
                if names.iter().any(|name| name.eq_ignore_ascii_case(asked)) {
                    found[n] = true;
                    is_one = true;
                }
            }
            is_one
        };
        let name = file.rsplit('/').next().unwrap_or(&file);
        if is_asked(&[file.as_str(), name, stem(&file)]) {
            kept.push((file, scenes));
        } else if let Ok(mut scenes) = scenes {
            names.extend(scenes.iter().map(|scene| scene.name.clone()));
            scenes.retain(|scene| {
                let place = format!("{file}:{}", scene.line);
                is_asked(&[scene.name.as_str(), &place])
            });
            if !scenes.is_empty() {
                kept.push((file, Ok(scenes)));
            }
        }
    }
    match found.iter().position(|found| !found) {
        Some(none) => Err(format!(
            "there is no scenario called {}: there is {}",
            asked[none],
            names.join(", ")
        )),
        None => Ok(kept),
    }
}

fn test(args: impl Iterator<Item = String>) -> Result<bool, String> {
    let takes = [
        "--scenario",
        "--junit",
        "--json",
        "--pictures",
        "--vcd",
        "--list",
    ];
    let mut asked = asked(args, &takes)?;
    if asked.list {
        // What they are called has nothing to do with the program.
        asked.build = Build::Never;
    }
    let target = target(&asked)?;
    if target.scenarios.is_empty() {
        return Err(format!(
            "there is no scenario to try: they go in {FOLDER}/, beside the project, in files \
             that end in .yaml. docs/scenarios.md tells how one is written"
        ));
    }
    let project = &target.opened.project;
    let scenes = target.scenarios.iter().map(|(file, text)| {
        let scenes = read(text, stem(file), project, ENGLISH);
        (file.clone(), scenes)
    });
    let scenes = chosen(scenes.collect(), &asked.scenarios)?;
    if asked.list {
        print(written(&listed(&scenes))?.as_bytes());
        return Ok(true);
    }
    let start = Instant::now();
    let tried = scenes.into_iter().map(|(file, scenes)| {
        let (scenes, flaws) = match scenes {
            Ok(scenes) => (scenes, Vec::new()),
            Err(flaws) => (Vec::new(), flaws),
        };
        let outcomes = scenes.into_iter().map(|scene| {
            let program = &target.opened.program;
            run(project, program, &Arc::new(scene), ENGLISH, None)
        });
        Tried {
            file,
            outcomes: outcomes.collect(),
            flaws,
        }
    });
    let report = Report {
        project: project.name.clone(),
        tried: tried.collect(),
    };
    let seconds = start.elapsed().as_secs_f64();
    print(report.human(seconds, ENGLISH).as_bytes());
    if let Some(folder) = on_github(target.folder.as_deref()) {
        print(report.marks(&folder).as_bytes());
    }
    if let Some(file) = &asked.junit {
        write(file, report.junit().as_bytes())?;
    }
    if let Some(file) = &asked.json {
        write(file, written(&report.json(seconds))?.as_bytes())?;
    }
    if let Some(folder) = &asked.pictures {
        draw(&target.opened, &report, folder)?;
    }
    if let Some(folder) = &asked.waves {
        record(&target.opened, &report, folder)?;
    }
    if report.is_read() || report.outcomes().any(|outcome| !outcome.is_passed()) {
        return Ok(report.is_passed());
    }
    Err("what could not be read was not tried".to_owned())
}

/// The scenarios there are, for a program: what an editor shows before any is
/// tried.
fn listed(all: &[(String, Scenes)]) -> Value {
    let files = all.iter().map(|(file, scenes)| {
        let (scenes, flaws) = match scenes {
            Ok(scenes) => (scenes.as_slice(), Default::default()),
            Err(flaws) => (Default::default(), flaws.as_slice()),
        };
        let scenes = scenes.iter();
        let scenes = scenes.map(|scene| json!({ "name": scene.name, "line": scene.line }));
        let flaws = flaws.iter();
        let flaws = flaws.map(|flaw| json!({ "line": flaw.line, "said": flaw.said }));
        json!({
            "file": file,
            "scenarios": scenes.collect::<Vec<_>>(),
            "flaws": flaws.collect::<Vec<_>>(),
        })
    });
    json!({ "files": files.collect::<Vec<_>>() })
}

/// The folder of the project from the top of the repository, when this runs
/// in GitHub Actions: its log takes marks on the lines that failed.
fn on_github(folder: Option<&Path>) -> Option<String> {
    if std::env::var_os("GITHUB_ACTIONS")? != "true" {
        return None;
    }
    let top = fs::canonicalize(std::env::var_os("GITHUB_WORKSPACE")?).ok()?;
    let folder = fs::canonicalize(folder?).ok()?;
    let from_top = folder.strip_prefix(top).ok()?;
    let names = from_top.iter().map(|name| name.to_string_lossy());
    Some(names.collect::<Vec<_>>().join("/"))
}

/// Writes what every pin did in each scenario that failed, up to there.
fn record(opened: &Opened, report: &Report, folder: &Path) -> Result<(), String> {
    for tried in &report.tried {
        for outcome in tried.outcomes.iter().filter(|outcome| !outcome.is_passed()) {
            let file = folder.join(format!("{}-line-{}.vcd", stem(&tried.file), outcome.line));
            let capture = waves(&opened.project, &opened.program, outcome)?;
            let (from, to) = capture.range();
            write(&file, vcd(&capture, from, to).as_bytes())?;
            println!("{}", file.display());
        }
    }
    Ok(())
}

/// Draws the bench as it was when each scenario failed.
fn draw(opened: &Opened, report: &Report, folder: &Path) -> Result<(), String> {
    for tried in &report.tried {
        for outcome in tried.outcomes.iter().filter(|outcome| !outcome.is_passed()) {
            let name = format!("{}-line-{}.png", stem(&tried.file), outcome.line);
            let file = folder.join(name);
            // A computer with nothing to draw with still told what failed.
            match as_it_was(opened, outcome).and_then(|sim| picture(&sim, SIZE, false)) {
                Ok(pixels) => {
                    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
                    let kind = image::ColorType::Rgba8;
                    image::save_buffer(&file, &pixels, SIZE.0, SIZE.1, kind)
                        .map_err(|e| format!("{}: {e}", file.display()))?;
                    println!("{}", file.display());
                }
                Err(why) => eprintln!("{} was not drawn: {why}", file.display()),
            }
        }
    }
    Ok(())
}

/// The bench at the end of a scenario: the same is done to it again, at the
/// same instants.
fn as_it_was(opened: &Opened, outcome: &Outcome) -> Result<Sim, String> {
    fn go(sim: &mut Sim, at: &mut u64, until: u64) {
        let left = until.saturating_sub(*at);
        // What an eye would see at the end of it.
        for ms in [left.saturating_sub(EYE), left.min(EYE)] {
            if ms > 0 {
                sim.run_for(Span::from_ms(ms));
            }
        }
        *at = until.max(*at);
    }
    let mut sim = Sim::new(opened.clone())?;
    let mut at = 0;
    for (ms, act) in &outcome.done {
        go(&mut sim, &mut at, *ms);
        match act {
            Act::Hold {
                part,
                key: Some(key),
                down,
            } => sim.press_key(*part, *key, *down),
            Act::Hold { part, down, .. } => sim.press(*part, *down),
            Act::Set { part, kind } => {
                sim.set(*part, *kind);
            }
            Act::Type(line) => sim.type_line(line),
        }
    }
    go(&mut sim, &mut at, outcome.ms);
    Ok(sim)
}

/// Compiles the program of a project from the source beside it, whenever
/// either was written.
fn compile(args: impl Iterator<Item = String>) -> Result<bool, String> {
    let mut asked = asked(args, &[])?;
    asked.build = Build::Always;
    let target = target(&asked)?;
    if target.folder.is_none() {
        return Err("only a project of this computer has a program to compile".to_owned());
    }
    let Opened { project, program } = &target.opened;
    println!(
        "{}: {} bytes of program.",
        project.firmware,
        program.len() * 2
    );
    Ok(true)
}

/// Runs a project for a while.
fn go(args: impl Iterator<Item = String>) -> Result<bool, String> {
    let asked = asked(args, &["--for", "--serial"])?;
    let target = target(&asked)?;
    let ms = asked.ms.unwrap_or(5_000);
    let start = Instant::now();
    let Opened { project, program } = target.opened;
    let mut table = Table::new(project, &program).map_err(|e| e.to_string())?;
    let mut said = 0;
    for _ in 0..ms {
        let (_, bytes) = table.pass().map_err(|error| error.to_string())?;
        said += bytes.len();
        if asked.serial && !bytes.is_empty() && !print(&bytes) {
            return Ok(true);
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let simulated = ms as f64 / 1e3;
    let seconds = start.elapsed().as_secs_f64().max(1e-6);
    let mut text = format!(
        "{simulated} s of the bench in {seconds:.2} s: {:.1} simulated seconds each second.\n",
        simulated / seconds
    );
    if !asked.serial && said > 0 {
        let _ = writeln!(text, "The board said {said} bytes: --serial shows them.");
    }
    let burns = table.findings().iter();
    let burns = burns.filter(|finding| finding.severity == Severity::Breaks);
    for finding in burns {
        let words = finding.words(table.project(), ENGLISH, |part| &part.id);
        let _ = writeln!(text, "It would break on a real table: {}", words.what);
    }
    if asked.serial {
        // What the board said is alone in what a program reads.
        eprint!("{text}");
    } else {
        print(text.as_bytes());
    }
    Ok(true)
}

fn severity(severity: Severity) -> (&'static str, &'static str) {
    match severity {
        Severity::Breaks => ("breaks", "Breaks on a real table"),
        Severity::Fails => ("fails", "Does not work"),
        Severity::Note => ("note", "Worth knowing"),
    }
}

/// So many of something.
fn many(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// Tells what is wrong with a circuit, the worst first, as the window does.
fn check(args: impl Iterator<Item = String>) -> Result<bool, String> {
    let asked = asked(args, &["--for", "--json"])?;
    let target = target(&asked)?;
    let ms = asked.ms.unwrap_or(3_000);
    let Opened { project, program } = target.opened;
    let mut table = Table::new(project, &program).map_err(|e| e.to_string())?;
    let mut found: Vec<Finding> = Vec::new();
    let mut stopped = None;
    for at in 1..=ms {
        if let Err(error) = table.pass() {
            stopped = Some(error.to_string());
        }
        if !at.is_multiple_of(LOOK) && at != ms && stopped.is_none() {
            continue;
        }
        // What burnt at the start and is quiet by now burnt all the same.
        for finding in table.findings() {
            match found.iter_mut().find(|known| known.is_same(finding)) {
                Some(known) => known.clone_from(finding),
                None => found.push(finding.clone()),
            }
        }
        if stopped.is_some() {
            break;
        }
    }
    found.sort_by_key(|finding| finding.severity);
    let project = table.project();
    let words = |finding: &Finding| finding.words(project, ENGLISH, |part| &part.id);
    let mut text = String::new();
    for finding in &found {
        let (told, name) = (words(finding), severity(finding.severity).1);
        let id = finding.id(project);
        let _ = writeln!(text, "{name}: {}  [{id}]", told.what);
        let _ = writeln!(text, "  {}\n  {}", told.why, told.cure);
    }
    let wrong = found.iter().filter(|f| f.severity != Severity::Note);
    let wrong = wrong.count();
    let _ = match (wrong, found.len()) {
        (0, 0) => writeln!(text, "Looks right."),
        (wrong, all) => writeln!(
            text,
            "{}, {}.",
            many(wrong, "problem"),
            many(all - wrong, "note")
        ),
    };
    if let Some(why) = &stopped {
        let _ = writeln!(text, "It stopped: {why}");
    }
    print(text.as_bytes());
    if let Some(file) = &asked.json {
        let problems = found.iter().map(|finding| {
            let told = words(finding);
            json!({
                "id": finding.id(project),
                "severity": severity(finding.severity).0,
                "what": told.what,
                "why": told.why,
                "cure": told.cure,
            })
        });
        let all = json!({
            "problems": problems.collect::<Vec<_>>(),
            "ran_ms": ms,
            "stopped": stopped,
        });
        write(file, written(&all)?.as_bytes())?;
    }
    Ok(wrong == 0 && stopped.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_with_its_unit() {
        assert_eq!(lasting("5s"), Some(5_000));
        assert_eq!(lasting("0.5s"), Some(500));
        assert_eq!(lasting("250ms"), Some(250));
        assert_eq!(lasting("2min"), Some(120_000));
        for text in ["5", "s", "-1s", "0s", "5h", "NaNs", "infs", "1e99s", ""] {
            assert_eq!(lasting(text), None, "{text}");
        }
    }

    #[test]
    fn one_is_told_as_one() {
        let told = [0, 1, 2].map(|count| many(count, "note"));
        assert_eq!(told, ["0 notes", "1 note", "2 notes"]);
    }

    #[test]
    fn an_option_of_another_command_is_refused() {
        let args = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            args.into_iter()
        };
        let refused = |all: &[&str]| asked(args(all), &["--for"]).unwrap_err();
        assert!(refused(&["--serial"]).contains("no option called --serial"));
        assert!(refused(&["--for"]).contains("--for takes how long"));
        assert!(refused(&["--for", "--build"]).contains("--for takes how long"));
        assert!(refused(&["--for", "soon"]).contains("not soon"));
        assert!(refused(&["a", "b"]).contains("b is another"));
        let asked = asked(args(&["a", "--for", "2s", "--no-build"]), &["--for"]).unwrap();
        assert_eq!(asked.of.as_deref(), Some("a"));
        assert_eq!((asked.ms, asked.build), (Some(2_000), Build::Never));
    }

    #[test]
    fn a_scenario_is_chosen_by_its_name_or_its_file() {
        let project = Opened::example().unwrap().project;
        let scene = |name: &str| {
            let text = format!("name: {name}\nsteps:\n  - wait: 1 ms\n");
            read(&text, "", &project, ENGLISH)
        };
        let all = || {
            let broken = read("steps: 1", "", &project, ENGLISH);
            vec![
                ("tests/one.yaml".to_owned(), scene("First")),
                ("tests/two.yaml".to_owned(), scene("Second")),
                ("tests/broken.yaml".to_owned(), broken),
            ]
        };
        let files = |asked: &[&str]| {
            let asked: Vec<String> = asked.iter().map(|name| (*name).to_owned()).collect();
            let kept = chosen(all(), &asked)?;
            Ok::<_, String>(kept.into_iter().map(|(file, _)| file).collect::<Vec<_>>())
        };
        assert_eq!(files(&[]).unwrap().len(), 3);
        assert_eq!(files(&["first"]).unwrap(), ["tests/one.yaml"]);
        assert_eq!(files(&["two", "First"]).unwrap().len(), 2);
        assert_eq!(files(&["tests/two.yaml"]).unwrap(), ["tests/two.yaml"]);
        assert_eq!(files(&["tests/two.yaml:1"]).unwrap(), ["tests/two.yaml"]);
        assert!(files(&["tests/two.yaml:2"]).is_err());
        assert_eq!(files(&["broken"]).unwrap(), ["tests/broken.yaml"]);
        let none = files(&["First", "third"]).unwrap_err();
        assert!(none.contains("no scenario called third"), "{none}");
        assert!(none.contains("Second"), "{none}");
    }

    #[test]
    fn done_again_it_leads_to_the_same_bench() {
        let opened = Opened::from_example("blink-with-a-button").unwrap();
        let text = "steps:\n  - press: S1\n  - wait: 30 ms\n  - expect: { D1: dark }\n";
        let scenes = read(text, "held", &opened.project, ENGLISH).unwrap();
        let scene = Arc::new(scenes.into_iter().next().unwrap());
        let outcome = run(&opened.project, &opened.program, &scene, ENGLISH, None);
        assert!(!outcome.is_passed());
        let sim = as_it_was(&opened, &outcome).unwrap();
        #[allow(clippy::cast_precision_loss)]
        let at = outcome.ms as f64 / 1e3;
        assert!((sim.seconds() - at).abs() < 1e-9, "{}", sim.seconds());
        assert_eq!(sim.pressed, [true]);
        assert!(sim.lamps.iter().any(|lamp| *lamp > 0.1), "{:?}", sim.lamps);
    }
}
