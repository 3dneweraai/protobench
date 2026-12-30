//! What a published project is made of: the files of its repository.

use std::fmt::Write as _;

use protobench_project::Project;
use protobench_schematic::Schematic;

use crate::{Problem, Repository, address::is_plain, hex::write_hex};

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
    /// whoever owns it.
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
                text: readme(&project, repository, shows),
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

/// The pictures a README has in it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shows {
    /// Of the bench.
    pub(crate) bench: bool,
    /// Of the circuit, as an electrical diagram.
    pub(crate) schematic: bool,
}

/// The README of a project, as it is written when its repository is made.
/// The picture of the bench is at the top of it when there is one, and the
/// schematic under what it says.
fn readme(project: &Project, repository: &Repository, shows: Shows) -> String {
    let name = line(&project.name);
    let license = project.license.spdx();
    let link = repository.link();
    let picture = if shows.bench {
        format!("![The bench of {name}]({PREVIEW})\n\n")
    } else {
        String::new()
    };
    let mut text = format!(
        "# {name}\n\n{picture}\
         A circuit made with [Protobench]({HOME}), which runs it with its firmware on an \
         emulated Arduino Uno.\n\n\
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
    text
}

/// The README a project has after it was given another name, when the one
/// that is there is still the one written here: `there` is the project as it
/// was kept, at `was`, and `text` the README beside it. One that somebody
/// wrote in is theirs, and is left as it is: then this answers nothing.
pub(crate) fn readme_renamed(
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
        .find(|(project, had)| readme(project, was, *had) == text)?;
    let had = written.1;
    let mut project = now.0.clone();
    if written.0.source.is_none() {
        project.source = None;
    }
    let shows = Shows {
        bench: had.bench || shows.bench,
        schematic: had.schematic || shows.schematic,
    };
    Some(readme(&project, now.1, shows))
}

#[cfg(test)]
mod tests {
    use protobench_engine_avr::parse_hex;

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
        // And the link that opens it in a browser, at the page of Protobench.
        let link = format!("[Open in Protobench]({}?open=ada/blink)", crate::PAGE);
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
            let first = readme(&there, &at(), Shows { bench, schematic });
            assert!(!first.contains(SCHEMATIC), "{first}");
            let schematic = true;
            let shows = Shows { bench, schematic };
            let after = readme_renamed(&first, &there, &at(), (&there, &at()), shows);
            assert_eq!(after, Some(readme(&there, &at(), shows)));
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
            let after = readme_renamed(&written, &there, &old, (&renamed, &new), NONE).unwrap();
            assert!(after.starts_with("# Lamp\n"), "{after}");
            assert!(after.contains("open `ada/lamp`") && after.contains("?open=ada/lamp)"));
            assert!(!after.contains("blink-with") && !after.contains("Blink with"));
            assert_eq!(after.contains("(preview.png)"), pictured);
            assert!(after.contains("`blink.c`"));
            // And it is the README of the new name, so the next one follows too.
            let again = readme_renamed(&after, &renamed, &new, (&there, &old), NONE);
            assert_eq!(again, Some(written.clone()));
            // A picture that goes now shows in it from now on.
            let shown = readme_renamed(&written, &there, &old, (&renamed, &new), BENCH).unwrap();
            assert!(
                shown.contains("![The bench of Lamp](preview.png)"),
                "{shown}"
            );

            // One line written by hand, and it is its owner's.
            let theirs = format!("{written}\nMine now.\n");
            let kept = readme_renamed(&theirs, &there, &old, (&renamed, &new), NONE);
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
        let after = readme_renamed(&files[0].text, &there, &old, (&renamed, &new), NONE).unwrap();
        assert!(!after.contains("blink.c"), "{after}");
    }
}
