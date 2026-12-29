//! The `protobench` command.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    match native::run(std::env::args().skip(1).collect()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("protobench: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::Path;

    use protobench::Opened;

    const HELP: &str = "\
Protobench: build a circuit, run its firmware and see it work, in 3D.

    protobench [project.json | owner/name]
        Opens a project: one in a file, or one kept on GitHub, by the
        address of its repository. The crossing example when none is named.

    protobench shot <out.png> [project.json | owner/name] [--at MS] [--size WxH] [--day]
        Runs a project for MS milliseconds (100) with no window and draws it.

    protobench mcp
        Serves the bench to an assistant, by the Model Context Protocol on
        standard input and output: it builds circuits, writes their firmware
        and runs them.
";

    pub(crate) fn run(args: Vec<String>) -> Result<(), String> {
        let mut args = args.into_iter();
        match args.next().as_deref() {
            Some("--help" | "-h") => {
                print!("{HELP}");
                Ok(())
            }
            Some("shot") => shot(args),
            Some("mcp") => protobench::serve(),
            path => protobench::run(open(path)?).map_err(|e| e.to_string()),
        }
    }

    fn open(path: Option<&str>) -> Result<Opened, String> {
        let Some(path) = path else {
            return Opened::example();
        };
        let read = |path: &Path| {
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
        };
        if is_on_github(path) {
            return Opened::from_github(path);
        }
        let path = Path::new(path);
        Opened::read(&read(path)?, |firmware| {
            read(&path.with_file_name(firmware))
        })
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
                _ if arg.starts_with('-') => return Err(format!("no option called {arg}")),
                _ => project = Some(arg),
            }
        }
        let pixels = protobench::shot(open(project.as_deref())?, ms, size, day)?;
        image::save_buffer(&out, &pixels, size.0, size.1, image::ColorType::Rgba8)
            .map_err(|e| format!("{out}: {e}"))
    }

    #[cfg(test)]
    mod tests {
        use super::is_on_github;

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
