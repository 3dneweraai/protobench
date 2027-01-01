//! The `protobench` command.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    match native::run(std::env::args().skip(1).collect()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("protobench: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::{
        path::{Path, PathBuf},
        process::ExitCode,
    };

    use protobench::Opened;

    const HELP: &str = "\
Protobench: build a circuit, run its firmware and see it work, in 3D.

    protobench [project.json | owner/name | example:NAME]
        Opens a project: one in a file, one kept on GitHub, by the address
        of its repository, or an example, such as example:crossing. That one
        when none is named.
        A file is followed: written again, the window shows it as it is now,
        and what is changed in the window is written to it.
        A run that was saved in a file is done again, to go back in it.

    protobench shot <out.png> [project.json | owner/name | example:NAME]
                    [--at MS] [--size WxH] [--day]
        Runs a project for MS milliseconds (100) with no window and draws it.

    protobench test [folder | project.json | owner/name] [--scenario NAME]
                    [--junit FILE] [--json FILE] [--pictures FOLDER]
                    [--vcd FOLDER] [--list] [--build | --no-build]
        Tries the scenarios of a project, the files tests/*.yaml beside it,
        with no window: the project of this folder, when none is named.
        --scenario tries one of them, by its name or its file, and may be
        given again, and --list only tells which there are. --pictures draws
        the bench as it was when one failed, and --vcd writes what every
        pin did until then.
        docs/scenarios.md tells how one is written.

    protobench run [project] [--for 5s] [--serial] [--build | --no-build]
        Runs a project with no window, and tells how fast it went. With
        --serial, what the board says is written as it says it.

    protobench check [project] [--for 3s] [--json FILE] [--build | --no-build]
        Runs a project and tells what is wrong with its circuit, as the
        window does.

        These three compile the program first, when its source was written
        after it, and `protobench build [project]` does only that. They end
        with 0 when all is well, with 1 when something is not, and with 2
        when that could not be told.

    protobench library new <folder>
    protobench library try [folder] [project.json]
    protobench library pack [folder]
    protobench library check [folder]
        For whoever writes parts. new starts a library with a part that
        works, try builds it and opens the window on a project of its
        bench/, pack writes the one file it is published as, and check says
        whether it is fit for a version. docs/your-own-parts.md is the guide.

    protobench mcp
        Serves the bench to an assistant, by the Model Context Protocol on
        standard input and output: it builds circuits, writes their firmware
        and runs them. To give it to Claude Code:
            claude mcp add protobench -- protobench mcp

    protobench mcp --http ADDRESS [--hosted --root FOLDER --page URL] [...]
        The same over HTTP, at an address such as 127.0.0.1:8787. With
        --hosted it gives nobody the files of this computer: each session
        keeps its projects by name in a folder of its own under FOLDER, and
        `show` answers a link that opens the project in the page at URL.
        docs/mcp-hosting.md tells the rest, and what it defends against.

    protobench doctor [--fix] [--docker]
        Tells whether what an assistant needs is on this computer: a compiler
        for firmware, something to draw the window with, and the GitHub
        account that is connected. With --fix it gets a compiler when there
        is none, into a folder of yours and with no password; with --docker
        too, it makes the container that has one instead.

    protobench --version
        Tells which Protobench this is.
";

    /// What `--version` answers.
    const VERSION: &str = concat!("protobench ", env!("CARGO_PKG_VERSION"));

    pub(crate) fn run(args: Vec<String>) -> Result<ExitCode, String> {
        let mut args = args.into_iter();
        match args.next().as_deref() {
            Some("--help" | "-h") => print!("{HELP}"),
            Some("--version" | "-V") => println!("{VERSION}"),
            Some("shot") => shot(args)?,
            Some(command @ ("test" | "run" | "check" | "build")) => {
                return Ok(protobench::trial(command, args));
            }
            Some("library") => {
                if !protobench::library(args)? {
                    return Ok(ExitCode::FAILURE);
                }
            }
            Some("mcp") => protobench::serve(&args.collect::<Vec<_>>())?,
            // It ends in failure where an assistant could not compile.
            Some("doctor") => {
                if !protobench::doctor(args)? {
                    return Ok(ExitCode::FAILURE);
                }
            }
            path => {
                for arg in path
                    .into_iter()
                    .chain(args.as_slice().iter().map(String::as_str))
                {
                    no_option(arg)?;
                }
                if let Some(bundle) = path.and_then(saved) {
                    protobench::run_saved(bundle).map_err(|e| e.to_string())?;
                } else {
                    let (opened, file) = open(path)?;
                    protobench::run(opened, file).map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(ExitCode::SUCCESS)
    }

    /// Refuses what is written as an option where none of that name is: it is
    /// no file.
    fn no_option(arg: &str) -> Result<(), String> {
        if arg.starts_with('-') {
            return Err(format!("no option called {arg}: see protobench --help"));
        }
        Ok(())
    }

    /// A run that was saved, or a project with its program in one file.
    fn saved(path: &str) -> Option<protobench::Bundle> {
        let text = std::fs::read_to_string(path).ok()?;
        protobench::Bundle::read(&text).ok()
    }

    /// A project by what was asked for, and the file it is in when it came
    /// from one.
    fn open(path: Option<&str>) -> Result<(Opened, Option<PathBuf>), String> {
        let Some(path) = path else {
            return Ok((Opened::example()?, None));
        };
        if let Some(name) = path.strip_prefix("example:") {
            return Ok((Opened::from_example(name)?, None));
        }
        if is_on_github(path) {
            return Ok((Opened::from_github(path)?, None));
        }
        let path = std::path::absolute(path).map_err(|e| format!("{path}: {e}"))?;
        Ok((Opened::from_file(&path)?, Some(path)))
    }

    /// Whether that names a repository, and not a file: a file that is there
    /// is a file, and so is anything called `.json`.
    fn is_on_github(text: &str) -> bool {
        let is_file = Path::new(text).exists()
            || Path::new(text)
                .extension()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("json"));
        !is_file && protobench_publish::Repository::parse(text).is_ok()
    }

    fn shot(mut args: impl Iterator<Item = String>) -> Result<(), String> {
        let out = args.next().ok_or("shot needs a file to write")?;
        let (mut project, mut ms, mut size, mut day) = (None, 100, (1600, 1000), false);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--day" => day = true,
                "--at" => {
                    let value = args.next().and_then(|v| v.parse().ok());
                    ms = value.ok_or("--at takes milliseconds")?;
                }
                "--size" => {
                    let value = args.next().unwrap_or_default();
                    let sides = value.split_once('x');
                    let side = |text: &str| {
                        let side = text.parse().ok();
                        side.filter(|n| (16..=8192).contains(n))
                    };
                    size = sides
                        .and_then(|(w, h)| Some((side(w)?, side(h)?)))
                        .ok_or("--size takes a size such as 1600x1000")?;
                }
                _ => {
                    no_option(&arg)?;
                    project = Some(arg);
                }
            }
        }
        let (opened, _) = open(project.as_deref())?;
        let pixels = protobench::shot(opened, ms, size, day)?;
        image::save_buffer(&out, &pixels, size.0, size.1, image::ColorType::Rgba8)
            .map_err(|e| format!("{out}: {e}"))
    }

    #[cfg(test)]
    mod tests {
        use super::{is_on_github, open, run};

        #[test]
        fn an_example_is_opened_by_its_name_and_followed_in_no_file() {
            let (opened, file) = open(Some("example:crossing")).unwrap();
            assert_eq!(opened.project.name, "Crossing");
            assert_eq!(file, None);
            let refused = open(Some("example:toaster")).unwrap_err();
            assert!(refused.contains("no example called toaster"), "{refused}");
            assert!(refused.contains("crossing"), "{refused}");
        }

        #[test]
        fn an_option_there_is_not_is_no_file() {
            let missing = "protobench-no-such-project.json";
            for args in [
                &["--bogus"][..],
                &[missing, "--bogus"],
                &["shot", "out.png", "--bogus"],
                &["shot", "out.png", missing, "--bogus"],
            ] {
                let args = args.iter().map(|arg| (*arg).to_owned()).collect();
                let refused = run(args).unwrap_err();
                assert!(refused.contains("no option called --bogus"), "{refused}");
            }
        }

        #[test]
        fn a_file_is_a_file_and_an_address_is_on_github() {
            assert!(is_on_github("ada/blink-with-a-button"));
            assert!(is_on_github("https://github.com/ada/blink-with-a-button"));
            // One that is not there yet is still a file, by its name.
            assert!(!is_on_github("examples/missing.json"));
            assert!(!is_on_github("project.json"));
            // A folder that is there is not a repository.
            assert!(!is_on_github(env!("CARGO_MANIFEST_DIR")));
            // A file that is there is a file, whatever it is called: tests
            // run in the folder of the crate.
            assert!(!is_on_github("src/main.rs"));
            assert!(!is_on_github("blink"));
        }
    }
}
