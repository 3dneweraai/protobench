//! What a published project is made of: the files of its repository.

use std::fmt::Write as _;

use protobench_project::Project;

use crate::{Problem, Repository, address::is_plain, hex::write_hex};

/// The file every published project has, by which it is found and opened.
pub const PROJECT: &str = "project.json";
/// The topic every published project carries, by which GitHub lists them.
pub const TOPIC: &str = "protobench";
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
}

impl Work {
    /// The project as it is written in that repository, and its files. The
    /// README is only for a repository that is new: after that it belongs to
    /// whoever owns it.
    pub(crate) fn files(
        &self,
        repository: &Repository,
        is_new: bool,
    ) -> Result<(Project, Vec<File>), Problem> {
        let mut project = self.project.clone();
        project.repository = Some(repository.to_string());
        let taken = |name: &str| ["README.md", "LICENSE", PROJECT].contains(&name);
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
        if is_new {
            files.push(File {
                path: "README.md".to_owned(),
                text: readme(&project, repository),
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

/// What a repository says it is, under its name.
pub(crate) fn description(project: &Project) -> String {
    let text = format!("{}: a circuit made with Protobench", line(&project.name));
    text.chars().take(200).collect()
}

fn readme(project: &Project, repository: &Repository) -> String {
    let name = line(&project.name);
    let license = project.license.spdx();
    let link = repository.link();
    let mut text = format!(
        "# {name}\n\n\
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
    text.push_str("\n| File | What it is |\n| --- | --- |\n");
    let _ = writeln!(text, "| `{PROJECT}` | The parts and the wires |");
    let firmware = &project.firmware;
    let _ = writeln!(text, "| `{firmware}` | The program, compiled |");
    if let Some(source) = &project.source {
        let _ = writeln!(text, "| `{source}` | What the program was made from |");
    }
    text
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
        assert_eq!(names, ["README.md", "blink.c", "blink.hex", "project.json"]);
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
        assert_eq!((project.source, files.len()), (None, 2));
        // Named, but not known: the project does not point at nothing.
        let mut work = blink();
        work.project.source = Some("blink.c".to_owned());
        work.source = None;
        let (project, files) = work.files(&at(), false).unwrap();
        assert_eq!((project.source, files.len()), (None, 2));
        // And a name that would write over another file is left out.
        for name in ["project.json", "blink.hex", "../x.c", "README.md"] {
            let mut work = blink();
            work.project.source = Some(name.to_owned());
            let (project, files) = work.files(&at(), false).unwrap();
            assert_eq!((project.source, files.len()), (None, 2), "{name}");
        }
    }

    #[test]
    fn a_program_cannot_take_the_name_of_another_file() {
        for name in ["project.json", "README.md", "../blink.hex", "a/b.hex", ""] {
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
}
