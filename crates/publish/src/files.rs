//! What a published project is made of: the files of its repository.

use std::fmt::Write as _;

use protobench_project::{Good, Project, WIRE_NAMES, wire_color};
use protobench_schematic::Schematic;

use crate::{
    PAGE, Problem, Repository,
    address::{PAGES_BEFORE, is_plain},
    hex::write_hex,
    shop,
};

/// The file every published project has, by which it is found and opened.
pub const PROJECT: &str = "project.json";
/// The topic every published project carries, by which GitHub lists them.
pub const TOPIC: &str = "protobench";
/// The picture of the bench a published project carries, small, for a list
/// of projects to show.
pub const PREVIEW: &str = "preview.png";
/// The circuit of a published project as an electrical diagram.
pub const SCHEMATIC: &str = "schematic.svg";
/// The most bytes a picture is read with. The ones written here have a tenth
/// of it, and what is under that name in a repository may not be one of them.
pub const LARGEST_PICTURE: u64 = 512 * 1024;
/// Where Protobench itself lives.
const HOME: &str = "https://github.com/3dneweraai/protobench";

/// A file of a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Its name, at the top of the repository.
    pub path: String,
    /// What is in it.
    pub text: String,
}

/// A project with all that makes it run, ready to be published.
#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    /// The parts and the wires.
    pub project: Project,
    /// Its firmware, in 16-bit words.
    pub program: Vec<u16>,
    /// What the firmware was made from, when it is known. It goes in the file
    /// the project names as its source.
    pub source: Option<String>,
    /// A picture of its bench, as a PNG, when one was drawn for this time: it
    /// goes in [`PREVIEW`]. With none, the one that is there stays.
    pub picture: Option<Vec<u8>>,
}

impl Work {
    /// The project as it is written in that repository, and its files. The
    /// README is only for a repository that is new: after that it belongs to
    /// whoever owns it, and only what is still as it was written here follows
    /// the project.
    pub fn files(
        &self,
        repository: &Repository,
        is_new: bool,
    ) -> Result<(Project, Vec<File>), Problem> {
        let mut project = self.project.clone();
        project.repository = Some(repository.to_string());
        // What is published is kept, whatever it was before.
        project.apart = false;
        let own = ["README.md", "LICENSE", PROJECT, PREVIEW, SCHEMATIC];
        let taken = |name: &str| own.contains(&name);
        let firmware = project.firmware.clone();
        if !is_plain(&firmware) || taken(&firmware) {
            return Err(Problem::NotAProject(format!(
                "its program cannot be called {firmware}"
            )));
        }
        let fits = |name: &String| is_plain(name) && !taken(name) && *name != firmware;
        let source = project.source.take().filter(fits).zip(self.source.clone());
        let mut files = Vec::new();
        if let Some((name, text)) = source {
            files.push(File {
                path: name.clone(),
                text,
            });
            project.source = Some(name);
        }
        let text = project
            .write()
            .map_err(|e| Problem::NotAProject(e.to_string()))?;
        files.push(File {
            path: PROJECT.to_owned(),
            text: text + "\n",
        });
        files.push(File {
            path: firmware,
            text: write_hex(&self.program),
        });
        let drawing = Schematic::of(&project);
        if is_new {
            let shows = Shows {
                bench: self.picture.is_some(),
                schematic: drawing.is_some(),
            };
            files.push(File {
                path: "README.md".to_owned(),
                text: readme(&project, repository, shows, Age::Now),
            });
        }
        if let Some(drawing) = drawing {
            files.push(File {
                path: SCHEMATIC.to_owned(),
                text: drawing.svg(),
            });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok((project, files))
    }
}

/// One line of text, with nothing that would break a line or a table.
fn line(text: &str) -> String {
    let kept = text.chars().filter(|c| !c.is_control() && *c != '|');
    kept.collect::<String>().trim().to_owned()
}

/// How what a repository says it is ends, when Protobench wrote it.
pub(crate) const MADE_WITH: &str = ": a circuit made with Protobench";

/// What a repository says it is, under its name.
pub(crate) fn description(project: &Project) -> String {
    let text = format!("{}{MADE_WITH}", line(&project.name));
    text.chars().take(200).collect()
}

/// Text for a cell of a table, which shows as it is: what means something to
/// Markdown does not in there, nor does an address become a link by itself.
fn cell(text: &str) -> String {
    let mut out = String::new();
    for letter in line(text).chars() {
        let site = letter == '.' && out.to_ascii_lowercase().ends_with("www");
        if site || "\\`*_[]<>&~:".contains(letter) {
            out.push('\\');
        }
        out.push(letter);
    }
    out
}

/// What a person wrote on the bench and on its parts, in a list.
fn notes(project: &Project) -> String {
    let mut text = String::new();
    for (part, note) in project.all_notes() {
        if text.is_empty() {
            text.push_str("\n## Notes\n\n");
        }
        let said = cell(&note.text.replace('\n', " "));
        let of = match (part, note.to) {
            (Some(part), _) => format!("**{}:** ", cell(&part.titled())),
            (None, Some(to)) => {
                let [at, _] = project.place_words(to);
                format!("**{}:** ", cell(&at))
            }
            (None, None) => String::new(),
        };
        let _ = writeln!(text, "- {of}{said}");
    }
    text
}

/// The notes of a project, what to buy to make it, with the page where it is
/// bought, and how to wire it by hand: the end of its README.
pub(crate) fn lists(project: &Project) -> String {
    let list = project.shopping();
    let mut text = notes(project);
    text += "\n## What to buy\n\n\
                    | How many | What | For |\n| ---: | --- | --- |\n";
    for buy in &list {
        let ([what, _], [of, _]) = (buy.good.name(), project.purpose_words(buy));
        let _ = writeln!(text, "| {} | {} | {} |", buy.count, cell(&what), cell(&of));
    }
    let _ = writeln!(
        text,
        "\n[Where to buy]({}): a page with this list, and the stores that have each thing.",
        shop(&list)
    );
    let legs = project.wiring();
    if !legs.is_empty() {
        text.push_str(
            "\n## How to wire it\n\n\
             | Part | Leg | Goes in | Joined to |\n| --- | --- | --- | --- |\n",
        );
    }
    for row in &legs {
        let Some(part) = project.parts.get(row.part) else {
            continue;
        };
        // What it is, once for each part.
        let title = if row.leg == 0 {
            let [name, _] = Good::Part(part.kind).name();
            format!("**{}** {}", cell(&part.titled()), cell(&name))
        } else {
            String::new()
        };
        let ([leg, _], [at, _]) = (part.kind.leg_words(row.leg), project.plugged_words(row.at));
        let [joined, _] = project.joined_words(row);
        let [leg, at, joined] = [leg, at, joined].map(|text| cell(&text));
        let _ = writeln!(text, "| {title} | {leg} | {at} | {joined} |");
    }
    if !project.wires.is_empty() {
        text.push_str("\n| Wire from | To | Color |\n| --- | --- | --- |\n");
    }
    for wire in &project.wires {
        let ([from, _], [to, _]) = (project.place_words(wire.from), project.place_words(wire.to));
        let color = wire_color(&wire.color).and_then(|n| WIRE_NAMES.get(n));
        let color = color.map_or("", |(_, [name, _])| *name);
        let _ = writeln!(text, "| {} | {} | {color} |", cell(&from), cell(&to));
    }
    text
}

/// How the line that tells about what a project costs begins and goes on. The
/// prices change by themselves, so it is no part of what a README is known by.
const COST: &str = "\n**What it costs:** ";
const LOOKED: &str = ", without delivery. Prices looked at ";
/// What comes after it.
const AFTER_COST: &str = "\n[Where to buy](";

/// A README without that line, and what the line says, when it has one that
/// was written here.
fn without_cost(text: &str) -> (String, Option<&str>) {
    let found = text.match_indices(COST).find_map(|(at, _)| {
        let (cost, rest) = text[at + COST.len()..].split_once('\n')?;
        let is_ours = cost.contains(LOOKED) && rest.starts_with(AFTER_COST);
        is_ours.then(|| (format!("{}{rest}", &text[..at]), Some(cost)))
    });
    found.unwrap_or_else(|| (text.to_owned(), None))
}

/// A README with that line under what there is to buy.
pub(crate) fn with_cost(text: &str, cost: Option<&str>) -> String {
    match (cost, text.split_once(AFTER_COST)) {
        (Some(cost), Some((list, rest))) => format!("{list}{COST}{cost}\n{AFTER_COST}{rest}"),
        _ => text.to_owned(),
    }
}

/// The pictures a README has in it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shows {
    /// Of the bench.
    pub(crate) bench: bool,
    /// Of the circuit, as an electrical diagram.
    pub(crate) schematic: bool,
}

/// When a README was written, by what Protobench put in one then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Age {
    /// Before there was a shopping list: it has none of [`lists`].
    NoLists,
    /// Before a project had a public page: its link opens the window.
    NoPage,
    Now,
}

impl Age {
    const ALL: [Self; 3] = [Self::Now, Self::NoPage, Self::NoLists];
}

/// The README of a project, as it is written when its repository is made.
/// The picture of the bench is at the top of it when there is one, and the
/// schematic under what it says.
fn readme(project: &Project, repository: &Repository, shows: Shows, age: Age) -> String {
    let name = line(&project.name);
    let [board, _] = project.board.called();
    let license = project.license.spdx();
    let link = if age == Age::Now {
        repository.shared()
    } else {
        repository.link()
    };
    let picture = if shows.bench {
        format!("![The bench of {name}]({PREVIEW})\n\n")
    } else {
        String::new()
    };
    let mut text = format!(
        "# {name}\n\n{picture}\
         A circuit made with [Protobench]({HOME}), which runs it with its firmware on an \
         emulated {board}.\n\n\
         - **To see it run:** [Open in Protobench]({link}), in a browser, with nothing to \
         install.\n\
         - **To open it:** in Protobench, open `{repository}`.\n\
         - **License:** [{license}](https://spdx.org/licenses/{license}.html). Anyone may use, \
         study, change and share it.\n"
    );
    if let Some(author) = &project.author {
        let _ = writeln!(text, "- **Made by:** {}", line(author));
    }
    if shows.schematic {
        let _ = write!(text, "\n![The schematic of {name}]({SCHEMATIC})\n");
    }
    text.push_str("\n| File | What it is |\n| --- | --- |\n");
    let _ = writeln!(text, "| `{PROJECT}` | The parts and the wires |");
    let firmware = &project.firmware;
    let _ = writeln!(text, "| `{firmware}` | The program, compiled |");
    if shows.schematic {
        let _ = writeln!(text, "| `{SCHEMATIC}` | The circuit, as a schematic |");
    }
    if let Some(source) = &project.source {
        let _ = writeln!(text, "| `{source}` | What the program was made from |");
    }
    if age != Age::NoLists {
        text.push_str(&lists(project));
    }
    text
}

/// The README a project has after it was changed or given another name, when
/// the one that is there is still the one written here: `there` is the project
/// as it was kept, at `was`, and `text` the README beside it. One that
/// somebody wrote in is theirs: only its lists follow the project, while they
/// are still the ones written here, for they would send people to buy what it
/// no longer takes. With nothing to follow, this answers nothing.
///
/// What it costs is told again only when something else changes, for a project
/// that did not change is not written again. With no price known now, what was
/// told stays while there is the same to buy: it says from when it is.
pub(crate) fn readme_after(
    text: &str,
    there: &Project,
    was: &Repository,
    now: (&Project, &Repository),
    shows: Shows,
    cost: Option<&str>,
) -> Option<String> {
    let mended = |text: String, before: &&str| text.replace(before, PAGE);
    let text = &PAGES_BEFORE.iter().fold(text.to_owned(), mended);
    let (bare, told) = without_cost(text);
    let after = bare_after(&bare, there, was, now, shows)?;
    if after == bare {
        return Some(text.to_owned());
    }
    let told = told.filter(|_| there.shopping() == now.0.shopping());
    Some(with_cost(&after, cost.or(told)))
}

/// The same, of one that does not tell what the project costs.
fn bare_after(
    text: &str,
    there: &Project,
    was: &Repository,
    now: (&Project, &Repository),
    shows: Shows,
) -> Option<String> {
    // The project is kept under the name of its file of source, when it has
    // one, and the README was written with whatever it had on the first day:
    // the first ones had no schematic.
    let mut bare = there.clone();
    bare.source = None;
    let written = [there, &bare]
        .into_iter()
        .flat_map(|project| {
            let with = |bench, schematic| (project, Shows { bench, schematic });
            [
                with(false, false),
                with(true, false),
                with(false, true),
                with(true, true),
            ]
        })
        .find(|(project, had)| {
            let mut ever = Age::ALL.into_iter();
            ever.any(|age| readme(project, was, *had, age) == text)
        });
    let Some((of, had)) = written else {
        let (old, new) = (lists(there), lists(now.0));
        let follows = old != new && text.contains(&old);
        return follows.then(|| text.replacen(&old, &new, 1));
    };
    let mut project = now.0.clone();
    if of.source.is_none() {
        project.source = None;
    }
    let shows = Shows {
        bench: had.bench || shows.bench,
        schematic: had.schematic || shows.schematic,
    };
    Some(readme(&project, now.1, shows, Age::Now))
}

#[cfg(test)]
mod tests {
    use protobench_engine_avr::parse_hex;
    use protobench_project::Board;

    use super::*;

    fn blink() -> Work {
        let project = include_str!("../../../examples/blink/blink.json");
        let hex = include_str!("../../../examples/blink/blink.hex");
        Work {
            project: Project::read(project).unwrap(),
            program: parse_hex(hex).unwrap(),
            source: Some(include_str!("../../../examples/blink/blink.c").to_owned()),
            picture: None,
        }
    }

    fn at() -> Repository {
        Repository::parse("ada/blink").unwrap()
    }

    #[test]
    fn a_published_project_carries_all_that_makes_it_run() {
        let mut work = blink();
        work.project.source = Some("blink.c".to_owned());
        let (project, files) = work.files(&at(), true).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        let all = [
            "README.md",
            "blink.c",
            "blink.hex",
            "project.json",
            "schematic.svg",
        ];
        assert_eq!(names, all);
        let text = |name: &str| &files.iter().find(|f| f.path == name).unwrap().text;
        // The project says where it is kept, and reads back as it was written.
        assert_eq!(project.repository.as_deref(), Some("ada/blink"));
        assert_eq!(Project::read(text(PROJECT)).unwrap(), project);
        assert_eq!(parse_hex(text("blink.hex")).unwrap(), work.program);
        assert_eq!(text("blink.c"), work.source.as_ref().unwrap());
        let readme = text("README.md");
        assert!(readme.contains("open `ada/blink`"), "{readme}");
        // And the link to its public page, which runs it in a browser.
        let link = format!("[Open in Protobench]({}p/?ada/blink)", crate::PAGE);
        assert!(readme.contains(&link), "{readme}");
        assert!(readme.contains("CERN-OHL-P-2.0"), "{readme}");
        // The circuit shows in it, with every part by its name.
        let shown = "\n![The schematic of Blink with a button](schematic.svg)\n";
        assert!(readme.contains(shown), "{readme}");
        let drawing = text(SCHEMATIC);
        assert!(drawing.starts_with("<svg "), "{drawing}");
        for part in ["R1", "D1", "S1"] {
            assert!(drawing.contains(&format!(">{part}</text>")), "{part}");
        }
    }

    #[test]
    fn an_empty_bench_has_no_schematic() {
        let mut work = blink();
        work.project.parts.clear();
        let (_, files) = work.files(&at(), true).unwrap();
        assert!(files.iter().all(|file| file.path != SCHEMATIC));
        assert!(!files[0].text.contains(SCHEMATIC), "{}", files[0].text);
    }

    #[test]
    fn the_readme_is_only_written_once() {
        let (_, files) = blink().files(&at(), false).unwrap();
        assert!(files.iter().all(|f| f.path != "README.md"));
    }

    #[test]
    fn a_source_goes_only_when_it_is_named_and_known() {
        // Known, but the project does not name it.
        let (project, files) = blink().files(&at(), false).unwrap();
        assert_eq!((project.source, files.len()), (None, 3));
        // Named, but not known: the project does not point at nothing.
        let mut work = blink();
        work.project.source = Some("blink.c".to_owned());
        work.source = None;
        let (project, files) = work.files(&at(), false).unwrap();
        assert_eq!((project.source, files.len()), (None, 3));
        // And a name that would write over another file is left out.
        for name in [
            "project.json",
            "blink.hex",
            "../x.c",
            "README.md",
            "preview.png",
            "schematic.svg",
        ] {
            let mut work = blink();
            work.project.source = Some(name.to_owned());
            let (project, files) = work.files(&at(), false).unwrap();
            assert_eq!((project.source, files.len()), (None, 3), "{name}");
        }
    }

    #[test]
    fn a_program_cannot_take_the_name_of_another_file() {
        for name in [
            "project.json",
            "README.md",
            "preview.png",
            "schematic.svg",
            "../blink.hex",
            "a/b.hex",
            "",
        ] {
            let mut work = blink();
            work.project.firmware = name.to_owned();
            let refused = work.files(&at(), true);
            assert!(matches!(refused, Err(Problem::NotAProject(_))), "{name}");
        }
    }

    #[test]
    fn a_name_cannot_break_the_readme() {
        let mut work = blink();
        work.project.name = "Blink\n# Another | title\u{7}".to_owned();
        work.project.author = Some("Ada\nLovelace".to_owned());
        let (project, files) = work.files(&at(), true).unwrap();
        let readme = &files[0].text;
        assert!(readme.starts_with("# Blink# Another  title\n"), "{readme}");
        assert!(readme.contains("**Made by:** AdaLovelace\n"), "{readme}");
        assert!(!description(&project).contains('\n'));
    }

    #[test]
    fn the_readme_shows_the_picture_of_the_bench_when_there_is_one() {
        let mut work = blink();
        let (_, files) = work.files(&at(), true).unwrap();
        assert!(!files[0].text.contains("preview.png"), "{}", files[0].text);
        work.picture = Some(vec![0x89, b'P', b'N', b'G']);
        let (_, files) = work.files(&at(), true).unwrap();
        let readme = &files[0].text;
        let top = "# Blink with a button\n\n![The bench of Blink with a button](preview.png)\n\n";
        assert!(readme.starts_with(top), "{readme}");
        // The picture is not text: it is not among the files that are.
        assert!(files.iter().all(|file| file.path != PREVIEW));
    }

    const NONE: Shows = Shows {
        bench: false,
        schematic: false,
    };
    const BENCH: Shows = Shows {
        bench: true,
        schematic: false,
    };

    #[test]
    fn a_readme_written_before_there_was_a_schematic_gains_it() {
        let (there, _) = blink().files(&at(), true).unwrap();
        for bench in [false, true] {
            let schematic = false;
            let first = readme(&there, &at(), Shows { bench, schematic }, Age::Now);
            assert!(!first.contains(SCHEMATIC), "{first}");
            let schematic = true;
            let shows = Shows { bench, schematic };
            let after = readme_after(&first, &there, &at(), (&there, &at()), shows, None);
            assert_eq!(after, Some(readme(&there, &at(), shows, Age::Now)));
            assert!(after.unwrap().contains("(schematic.svg)"));
        }
    }

    #[test]
    fn a_readme_follows_a_new_name_only_while_nobody_wrote_in_it() {
        let mut work = blink();
        work.project.source = Some("blink.c".to_owned());
        let old = at();
        let new = Repository::parse("ada/lamp").unwrap();
        for pictured in [false, true] {
            work.picture = pictured.then(|| vec![1]);
            let (there, files) = work.files(&old, true).unwrap();
            let written = files[0].text.clone();
            let mut renamed = there.clone();
            renamed.name = "Lamp".to_owned();
            let after = readme_after(&written, &there, &old, (&renamed, &new), NONE, None).unwrap();
            assert!(after.starts_with("# Lamp\n"), "{after}");
            assert!(after.contains("open `ada/lamp`") && after.contains("/p/?ada/lamp)"));
            assert!(!after.contains("blink-with") && !after.contains("Blink with"));
            assert_eq!(after.contains("(preview.png)"), pictured);
            assert!(after.contains("`blink.c`"));
            // And it is the README of the new name, so the next one follows too.
            let again = readme_after(&after, &renamed, &new, (&there, &old), NONE, None);
            assert_eq!(again, Some(written.clone()));
            // A picture that goes now shows in it from now on.
            let shown =
                readme_after(&written, &there, &old, (&renamed, &new), BENCH, None).unwrap();
            assert!(
                shown.contains("![The bench of Lamp](preview.png)"),
                "{shown}"
            );

            // One line written by hand, and it is its owner's.
            let theirs = format!("{written}\nMine now.\n");
            let kept = readme_after(&theirs, &there, &old, (&renamed, &new), NONE, None);
            assert_eq!(kept, None);
        }
        // It was written before the source was known: it gains no row for it.
        work.project.source = None;
        work.picture = None;
        let (first, files) = work.files(&old, true).unwrap();
        let mut there = first.clone();
        there.source = Some("blink.c".to_owned());
        let mut renamed = there.clone();
        renamed.name = "Lamp".to_owned();
        let after =
            readme_after(&files[0].text, &there, &old, (&renamed, &new), NONE, None).unwrap();
        assert!(!after.contains("blink.c"), "{after}");
    }

    #[test]
    fn the_readme_tells_the_board_of_the_project() {
        let mut work = blink();
        for (board, told) in [("uno", "Arduino Uno"), ("nano", "Arduino Nano")] {
            work.project.board = Board::named(board).unwrap();
            let text = readme(&work.project, &at(), NONE, Age::Now);
            let line = format!("firmware on an emulated {told}.\n");
            assert!(text.contains(&line), "{text}");
        }
    }

    #[test]
    fn the_readme_tells_what_to_buy_and_how_to_wire_it() {
        let mut work = blink();
        // A name that would be a link and a new column, if it were let.
        work.project.parts[0].name = Some("[a](b) | *c*".to_owned());
        let (project, files) = work.files(&at(), true).unwrap();
        let readme = &files[0].text;
        for line in [
            "## What to buy",
            "| 1 | Arduino Uno R3, with its USB cable |  |",
            "| 1 | Breadboard, 400 points |  |",
            "## How to wire it",
            "| Wire from | To | Color |",
        ] {
            assert!(readme.lines().any(|l| l == line), "{line:?}: {readme}");
        }
        assert!(readme.contains(r"**\[a\](b)  \*c\* ("), "{readme}");
        let link = format!("[Where to buy]({})", shop(&project.shopping()));
        assert!(readme.contains(&link), "{readme}");
        // Every row of a table has as many cells as the one over it.
        let mut cells = None;
        for line in readme.lines() {
            let of = line.starts_with('|').then(|| line.matches('|').count());
            assert!(cells.is_none() || of.is_none() || cells == of, "{line}");
            cells = of;
        }
        // One leg of one part in each row, and every wire.
        let legs: usize = project.parts.iter().map(|part| part.legs.len()).sum();
        let rows = readme.lines().filter(|l| l.starts_with('|')).count();
        let heads = 4 * 2;
        let files = 3;
        let list = project.shopping().len();
        assert_eq!(rows, heads + files + list + legs + project.wires.len());
    }

    #[test]
    fn a_name_in_a_table_is_only_a_name() {
        assert_eq!(cell("https://a.example"), r"https\://a.example");
        assert_eq!(cell("see WWW.a.example"), r"see WWW\.a.example");
        assert_eq!(cell("<b> `x` \\ a_b"), r"\<b\> \`x\` \\ a\_b");
        assert_eq!(cell("4.7 kΩ"), "4.7 kΩ");
    }

    #[test]
    fn the_readme_has_the_notes_of_the_bench_and_of_the_parts() {
        let (mut project, _) = blink().files(&at(), true).unwrap();
        assert!(!lists(&project).contains("## Notes"));
        let note = |text: &str| protobench_project::Note {
            text: text.to_owned(),
            ..Default::default()
        };
        project.notes = vec![note("Built on\na Sunday"), note("PWM")];
        project.notes[1].to = protobench_project::Terminal::parse("D9");
        project.parts[1].notes = vec![note("<b> [no](https://a.example) |")];
        let lists = lists(&project);
        let end = lists.find("\n## What to buy").unwrap();
        let [pin, _] = project.place_words(project.notes[1].to.unwrap());
        let part = cell(&project.parts[1].titled());
        assert_eq!(
            lists[..end],
            format!(
                "\n## Notes\n\n- Built on a Sunday\n- **{}:** PWM\n\
                 - **{part}:** \\<b\\> \\[no\\](https\\://a.example)\n",
                cell(&pin)
            )
        );
        // Written on after it was published, they are in it with the rest.
        let (there, _) = blink().files(&at(), true).unwrap();
        let old = readme(&there, &at(), NONE, Age::Now);
        let after = readme_after(&old, &there, &at(), (&project, &at()), NONE, None);
        assert!(after.unwrap().contains("- Built on a Sunday\n"));
    }

    #[test]
    fn a_readme_from_before_the_lists_gains_them() {
        let (there, _) = blink().files(&at(), true).unwrap();
        let old = readme(&there, &at(), NONE, Age::NoLists);
        assert!(!old.contains("What to buy"), "{old}");
        // Word by word what was published before there were lists.
        let end = "| `project.json` | The parts and the wires |\n\
                   | `blink.hex` | The program, compiled |\n";
        assert!(old.ends_with(end), "{old}");
        let after = readme_after(&old, &there, &at(), (&there, &at()), NONE, None).unwrap();
        let new = old.replace(&at().link(), &at().shared());
        assert_eq!(after, format!("{new}{}", lists(&there)));
        // One that somebody wrote in, before there were lists, gets none.
        let theirs = format!("{old}\nMine now.\n");
        assert_eq!(
            readme_after(&theirs, &there, &at(), (&there, &at()), NONE, None),
            None
        );
    }

    #[test]
    fn what_a_project_costs_is_told_and_followed_in_its_readme() {
        const THEN: &str = "about USD 9, without delivery. Prices looked at in May 2026.";
        const NOW: &str = "about USD 8, without delivery. Prices looked at in June 2026.";
        let (there, files) = blink().files(&at(), true).unwrap();
        let bare = &files[0].text;
        assert_eq!(with_cost(bare, None), *bare);
        let text = with_cost(bare, Some(THEN));
        let line = format!("|\n\n**What it costs:** {THEN}\n\n[Where to buy](");
        assert!(text.contains(&line), "{text}");
        assert_eq!(without_cost(&text), (bare.clone(), Some(THEN)));
        let after = |text: &str, now: &Project, cost| {
            readme_after(text, &there, &at(), (now, &at()), NONE, cost)
        };
        // With the same to buy, it is not written again for the price alone.
        let same = readme_after(
            &with_cost(&readme(&there, &at(), NONE, Age::Now), Some(THEN)),
            &there,
            &at(),
            (&there, &at()),
            NONE,
            Some(NOW),
        );
        let same = same.unwrap();
        assert!(same.contains(THEN) && !same.contains(NOW), "{same}");
        // With another list, it is the price of that one or none.
        let mut now = there.clone();
        now.parts.pop();
        let new = after(&text, &now, Some(NOW)).unwrap();
        assert!(new.contains(NOW) && !new.contains(THEN), "{new}");
        let new = after(&text, &now, None).unwrap();
        assert!(!new.contains("What it costs"), "{new}");
        // Under another name there is the same to buy: what was told stays.
        let mut now = there.clone();
        now.name = "Lamp".to_owned();
        let new = after(&text, &now, None).unwrap();
        assert!(new.starts_with("# Lamp\n") && new.contains(THEN), "{new}");
        // It is followed where somebody wrote around it, and not where they
        // wrote it themselves.
        now.parts.pop();
        let theirs = format!("{text}\nMine.\n");
        let new = after(&theirs, &now, Some(NOW)).unwrap();
        assert!(new.contains(NOW) && new.ends_with("\nMine.\n"), "{new}");
        let theirs = text.replace(THEN, "nothing, I had it all");
        assert_eq!(after(&theirs, &now, Some(NOW)), None);
    }

    #[test]
    fn a_readme_from_before_the_public_page_goes_there_from_now_on() {
        let (there, _) = blink().files(&at(), true).unwrap();
        let old = readme(&there, &at(), NONE, Age::NoPage);
        assert!(old.contains("/?open=ada/blink)"), "{old}");
        let after = readme_after(&old, &there, &at(), (&there, &at()), NONE, None).unwrap();
        assert_eq!(after, old.replace("?open=ada/blink", "p/?ada/blink"));
        assert_ne!(after, old);
        // Nor does it lead any more to where Protobench ran before.
        for before in PAGES_BEFORE {
            let older = old.replace(PAGE, before);
            assert!(older.contains(before), "{older}");
            let mended = readme_after(&older, &there, &at(), (&there, &at()), NONE, None);
            assert_eq!(mended, Some(after.clone()));
        }
    }

    #[test]
    fn the_lists_follow_the_project_in_a_readme_somebody_wrote_in() {
        let (there, files) = blink().files(&at(), true).unwrap();
        let theirs = files[0].text.replace("# Blink with a button", "# My lamp") + "\nMine.\n";
        let mut now = there.clone();
        now.parts.pop();
        let after = readme_after(&theirs, &there, &at(), (&now, &at()), NONE, None).unwrap();
        assert_eq!(after, theirs.replace(&lists(&there), &lists(&now)));
        assert!(after.starts_with("# My lamp\n") && after.ends_with("\nMine.\n"));
        assert_ne!(after, theirs);
        // Lists somebody wrote in are theirs too.
        let theirs = theirs.replace("| 1 | Breadboard", "| 2 | Breadboard");
        assert_eq!(
            readme_after(&theirs, &there, &at(), (&now, &at()), NONE, None),
            None
        );
    }
}
