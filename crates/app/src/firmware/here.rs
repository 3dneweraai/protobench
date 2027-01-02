//! The compilers of this computer, and where each is.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

use protobench_project::{Board, program_of_image};
use protobench_publish::write_hex;

use super::{Kit, Written, brief, files, plain, refused, remember};
use crate::{
    libraries::{There, listed},
    text::{self, Language},
};

const COPY: &str = "avr-objcopy -O ihex -R .eeprom main.elf main.hex";
/// The image `tools/avr-tools/Dockerfile` makes.
pub(crate) const IMAGE: &str = "protobench-avr-tools";

const NO_COMPILER: &str = "there is no avr-gcc on this computer to compile the firmware. \
    `protobench doctor --fix` gets one, with nothing else to install. Or install it (Debian and \
    Ubuntu: `sudo apt install gcc-avr avr-libc`; macOS: `brew install osx-cross/avr/avr-gcc`), \
    or make the container that has it: `protobench doctor --fix --docker`. PROTOBENCH_AVR_GCC \
    names another compiler.";

const NO_ARDUINO: &str = "there is no arduino-cli on this computer to compile a sketch. Make the \
    container that has it, with the libraries most sketches use: `protobench doctor --fix \
    --docker`, or from a checkout `docker build -t protobench-avr-tools tools/avr-tools`. Or \
    install arduino-cli with what a sketch needs: `arduino-cli core install \
    arduino:avr`, and the libraries it includes. PROTOBENCH_ARDUINO_CLI names another one. \
    Firmware in plain C, with main(), needs none of it.";

const ONLY_SKETCHES: [&str; 2] = [
    "For an {chip} only a sketch is compiled, and this was taken for plain C. A sketch has \
    setup() and loop() and no main(), or includes <Arduino.h>.",
    "Para um {chip} só se compila um sketch, e isto pareceu C puro. Um sketch tem setup() e \
    loop() e não tem main(), ou inclui <Arduino.h>.",
];

const NO_ESPRESSIF: &str = "there is nothing on this computer to compile a sketch for an ESP32. \
    Make the container that does it, which fetches about 1 GB: `protobench doctor --fix --esp32`, \
    or from a checkout `docker build -t protobench-esp-tools tools/esp-tools`. Or give an \
    arduino-cli the core of Espressif: `arduino-cli core install esp32:esp32 --additional-urls \
    https://espressif.github.io/arduino-esp32/package_esp32_index.json`. PROTOBENCH_ARDUINO_CLI \
    names another arduino-cli.";

/// What a container made before sketches were accepted says of arduino-cli.
const NOT_IN_IMAGE: &str = "executable file not found";

const OLD_IMAGE: &str = "the container protobench-avr-tools was made before sketches were \
    accepted, and has no arduino-cli. Make it again: `docker build -t protobench-avr-tools \
    tools/avr-tools`. Firmware in plain C, with main(), compiles in it as it is.";

impl Written {
    /// What is run in that folder, in order, for this board: its chip and its
    /// crystal. `-g` tells which line each instruction came from, beside the
    /// program, and changes none of it. A sketch is compiled as the Arduino IDE
    /// does: the Arduino core and the libraries it includes come with
    /// arduino-cli, and it compiles all there is in the folder of the sketch.
    pub(crate) fn steps(self, board: Board, all: &[files::File]) -> Vec<String> {
        let board = board.package();
        match self {
            Self::C => vec![
                files::sources(all).fold(
                    format!(
                        "avr-gcc -mmcu={} -DF_CPU={}UL -Os -g -std=gnu11 -Wall \
                         -Wl,--print-memory-usage -o main.elf main.c",
                        board.chip, board.clock
                    ),
                    |asked, name| asked + " " + name,
                ),
                COPY.to_owned(),
            ],
            Self::Sketch => vec![format!(
                "arduino-cli compile --fqbn {} --warnings more --no-color --build-path build \
                 --output-dir out sketch",
                board.program.fqbn
            )],
        }
    }

    /// What the steps leave with the program and all that is known of it. The
    /// Arduino core asks for that by itself.
    pub(crate) fn elf(self) -> &'static str {
        match self {
            Self::C => "main.elf",
            Self::Sketch => "out/sketch.ino.elf",
        }
    }

    /// The Intel HEX the steps leave.
    pub(crate) fn hex(self) -> &'static str {
        match self {
            Self::C => "main.hex",
            Self::Sketch => "out/sketch.ino.hex",
        }
    }
}

/// The whole flash of an ESP32, which the steps leave of a sketch for one.
const WHOLE_FLASH: &str = "out/sketch.ino.merged.bin";

/// The program the steps left in a folder, as Intel HEX.
fn left(folder: &Path, kit: Kit, written: Written) -> Result<String, String> {
    let read = match kit {
        Kit::Avr => std::fs::read_to_string(folder.join(written.hex())),
        Kit::Espressif => std::fs::read(folder.join(WHOLE_FLASH))
            .map(|image| write_hex(&program_of_image(&image))),
    };
    read.map_err(|e| e.to_string())
}

/// The libraries the arduino-cli that compiles sketches here has.
pub(crate) fn libraries(kit: Kit) -> Result<Vec<There>, String> {
    const LIST: [&str; 4] = ["lib", "list", "--all", "--json"];
    let tool = "arduino-cli";
    let output = with_folder(|folder| {
        let mut asked = command(&compiler(tool, kit)?, tool, folder)?;
        let output = asked.args(LIST).stdin(Stdio::null()).output();
        output.map_err(|e| format!("{tool}: {e}"))
    })?;
    let said = String::from_utf8_lossy(&output.stdout);
    listed(&said, kit).ok_or_else(|| {
        let error = String::from_utf8_lossy(&output.stderr);
        brief(error.trim())
    })
}

/// Compiles a program for a board, in C or as a sketch, and answers its Intel
/// HEX, and what the compiler had to say that was not an error.
pub(crate) fn compile(board: Board, code: &str) -> Result<(String, String), String> {
    with_folder(|folder| within(folder, board, code, Language::English))
}

/// The same for who reads it in the window: what is told of an error is in the
/// language the window speaks.
pub(crate) fn compile_for_the_window(board: Board, code: &str) -> Result<(String, String), String> {
    with_folder(|folder| within(folder, board, code, text::language()))
}

/// Does something with a folder of its own, of which nothing is kept.
fn with_folder<T>(does: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "protobench-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    );
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let done = does(&folder);
    let _ = std::fs::remove_dir_all(&folder);
    done
}

fn within(
    folder: &Path,
    board: Board,
    code: &str,
    language: Language,
) -> Result<(String, String), String> {
    let written = Written::of(code);
    let kit = Kit::of(board);
    if kit == Kit::Espressif && written == Written::C {
        let only = language.pick(ONLY_SKETCHES[0], ONLY_SKETCHES[1]);
        return Err(only.replace("{chip}", board.chip().called()));
    }
    let source = folder.join(written.file());
    if let Some(inside) = source.parent() {
        std::fs::create_dir_all(inside).map_err(|e| e.to_string())?;
    }
    let all = files::all(code);
    for file in &all {
        let file_there = source.with_file_name(&file.name);
        std::fs::write(file_there, &file.text).map_err(|e| e.to_string())?;
    }
    let mut said = String::new();
    for step in written.steps(board, &all) {
        let mut words = step.split_whitespace().map(str::to_owned);
        let tool = words.next().unwrap_or_default();
        let output = command(&compiler(&tool, kit)?, &tool, folder)?
            .args(words)
            .current_dir(folder)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{tool}: {e}"))?;
        said += String::from_utf8_lossy(&output.stderr).trim();
        if !output.status.success() {
            if written == Written::Sketch && kit == Kit::Avr && said.contains(NOT_IN_IMAGE) {
                return Err(OLD_IMAGE.to_owned());
            }
            // How much a program takes is no error, and is told apart.
            said = said + "\n" + &String::from_utf8_lossy(&output.stdout);
            return Err(refused(
                board,
                written,
                code,
                &said,
                folder,
                language,
                || libraries(kit).unwrap_or_default(),
            ));
        }
    }
    let hex = left(folder, kit, written)?;
    if let Ok(elf) = std::fs::read(folder.join(written.elf())) {
        remember(board, code, &hex, &elf);
    }
    Ok((hex, brief(&plain(&said, folder))))
}

/// Where a compiler is on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Compiler {
    /// The program `PROTOBENCH_AVR_GCC` names, or `PROTOBENCH_ARDUINO_CLI`
    /// for a sketch.
    Named(String),
    /// `avr-gcc` or `arduino-cli`, on the path.
    OnPath,
    /// The avr-gcc `protobench doctor --fix` got, by the folder of its
    /// programs.
    Own(PathBuf),
    /// A container of this image.
    Docker(String),
}

/// Whether a program runs here and ends well.
pub(crate) fn works(program: &str, args: &[&str]) -> bool {
    let mut asked = Command::new(program);
    let quiet = asked.args(args).stdin(Stdio::null()).stdout(Stdio::null());
    quiet
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether a tool is the one that compiles sketches, and not one of avr-gcc.
fn is_arduino(tool: &str) -> bool {
    tool == "arduino-cli"
}

/// Finds the compiler a tool is of: the one that was named, the one on the
/// path, the avr-gcc of Protobench's own, and then a container.
pub(crate) fn compiler(tool: &str, kit: Kit) -> Result<Compiler, String> {
    let (variable, own) = if is_arduino(tool) {
        ("PROTOBENCH_ARDUINO_CLI", None)
    } else {
        ("PROTOBENCH_AVR_GCC", crate::toolchain::kept())
    };
    let named = std::env::var(variable).ok();
    find(tool, kit, named, own, kit.image(), works)
}

fn find(
    tool: &str,
    kit: Kit,
    named: Option<String>,
    own: Option<PathBuf>,
    image: String,
    works: impl Fn(&str, &[&str]) -> bool,
) -> Result<Compiler, String> {
    if let Some(named) = named.filter(|named| !named.is_empty()) {
        return Ok(Compiler::Named(named));
    }
    // Each says which it is in its own way.
    let (program, asks, none) = match kit {
        Kit::Espressif => ("arduino-cli", kit.asks(), NO_ESPRESSIF),
        Kit::Avr if is_arduino(tool) => ("arduino-cli", kit.asks(), NO_ARDUINO),
        Kit::Avr => ("avr-gcc", &["--version"][..], NO_COMPILER),
    };
    if works(program, asks) {
        return Ok(Compiler::OnPath);
    }
    if let Some(own) = own {
        return Ok(Compiler::Own(own));
    }
    if works("docker", &["image", "inspect", &image]) {
        return Ok(Compiler::Docker(image));
    }
    Err(none.to_owned())
}

/// How a tool of a compiler is run from where the compiler is, on a folder.
fn command(compiler: &Compiler, tool: &str, folder: &Path) -> Result<Command, String> {
    let image = match compiler {
        Compiler::Named(cli) if is_arduino(tool) => return Ok(Command::new(cli)),
        // Its other tools are beside it, named alike.
        Compiler::Named(gcc) => {
            return Ok(Command::new(
                gcc.replace("gcc", tool.trim_start_matches("avr-")),
            ));
        }
        Compiler::OnPath => return Ok(Command::new(tool)),
        Compiler::Own(programs) => {
            let program = format!("{tool}{}", std::env::consts::EXE_SUFFIX);
            return Ok(Command::new(programs.join(program)));
        }
        Compiler::Docker(image) => image,
    };
    let mut docker = Command::new("docker");
    docker.args(["run", "--rm", "--network", "none", "-w", "/work", "-v"]);
    docker.arg(format!("{}:/work", folder.display()));
    #[cfg(unix)]
    {
        // As whoever owns the folder, so what it writes can be read and removed.
        use std::os::unix::fs::MetadataExt;
        let owner = std::fs::metadata(folder).map_err(|e| e.to_string())?;
        docker.args(["-u", &format!("{}:{}", owner.uid(), owner.gid())]);
    }
    docker.args([image, tool]);
    Ok(docker)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer where only these programs run.
    fn with(there: &'static [&'static str]) -> impl Fn(&str, &[&str]) -> bool {
        move |program, _| there.contains(&program)
    }

    fn found(
        named: Option<&str>,
        own: Option<&str>,
        there: &'static [&'static str],
    ) -> Result<Compiler, String> {
        let image = "protobench-avr-tools".to_owned();
        let (named, own) = (named.map(str::to_owned), own.map(PathBuf::from));
        find("avr-gcc", Kit::Avr, named, own, image, with(there))
    }

    #[test]
    fn the_compiler_is_looked_for_in_order() {
        let all = &["avr-gcc", "docker"];
        assert_eq!(
            found(Some("/opt/avr/bin/avr-gcc"), Some("/own/bin"), all),
            Ok(Compiler::Named("/opt/avr/bin/avr-gcc".to_owned()))
        );
        // A name with nothing in it names nothing.
        assert_eq!(found(Some(""), Some("/own/bin"), all), Ok(Compiler::OnPath));
        assert_eq!(
            found(None, Some("/own/bin"), &["docker"]),
            Ok(Compiler::Own(PathBuf::from("/own/bin")))
        );
        assert_eq!(
            found(None, None, &["docker"]),
            Ok(Compiler::Docker("protobench-avr-tools".to_owned()))
        );
    }

    #[test]
    fn with_no_compiler_it_says_how_to_get_one() {
        let error = found(None, None, &[]).unwrap_err();
        assert!(error.contains("protobench doctor --fix"), "{error}");
    }

    #[test]
    #[ignore = "needs avr-gcc and arduino-cli, or the container of tools/avr-tools"]
    fn a_program_of_more_than_one_file_compiles() {
        let sketch = "#include \"pitches.h\"\nvoid loop() { more(); }\n//// \
                      file: pitches.h\n#define NOTE_A4 440\nvoid more();\n//// \
                      file: more.cpp\n#include <Arduino.h>\n#include \"pitches.h\"\n\
                      void more() { tone(8, NOTE_A4); }\n//// \
                      file: start.ino\nvoid setup() { more(); }\n";
        let c = "#include \"lamp.h\"\nint main(void) { lamp(); for (;;) {} }\n//// \
                 file: lamp.h\nvoid lamp(void);\n//// \
                 file: lamp.c\n#include <avr/io.h>\n#include \"lamp.h\"\n\
                 void lamp(void) { DDRB = 32; }\n";
        for (code, was, wrong, line) in [
            (
                sketch,
                "NOTE_A4); }",
                "NOTE_B4); }",
                "sketch.ino:9:23: error",
            ),
            (
                sketch,
                "{ more(); }\n",
                "{ less(); }\n",
                "sketch.ino:2:15: error",
            ),
            (c, "DDRB = 32", "DDRX = 32", "main.c:8:19: error"),
        ] {
            let (_, said) = compile(Board::default(), code).unwrap();
            assert_eq!(said, "");
            let said = compile(Board::default(), &code.replacen(was, wrong, 1)).unwrap_err();
            assert!(said.contains(line), "{said}");
            // And back from the program to each line of it.
            let (_, map) = crate::firmware::way_back(Board::default(), code).unwrap();
            let deep = if code == c { 8 } else { 9 };
            assert!(map.stops_of(deep).is_some(), "{code}");
        }
    }

    /// What is run, as its words.
    fn words(command: &Command) -> Vec<String> {
        let all = std::iter::once(command.get_program()).chain(command.get_args());
        all.map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn each_is_compiled_by_its_own_compiler() {
        let folder = std::env::temp_dir();
        // Plain C, as ever: avr-gcc for the chip of the Uno, then its HEX.
        let uno = Board::default();
        let steps = Written::C.steps(uno, &[]);
        assert_eq!(steps.len(), 2);
        assert!(steps[0].starts_with("avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL "));
        assert!(steps[0].ends_with(Written::C.file()));
        assert!(steps[1].starts_with("avr-objcopy -O ihex ") && steps[1].ends_with("main.hex"));
        assert_eq!(Written::C.hex(), "main.hex");
        // A sketch: arduino-cli, for the Uno, on a folder with the name of its file.
        let steps = Written::Sketch.steps(uno, &[]);
        assert_eq!(steps.len(), 1);
        assert!(steps[0].starts_with("arduino-cli compile --fqbn arduino:avr:uno "));
        let sketch = steps[0].split_whitespace().next_back().unwrap();
        assert_eq!(Written::Sketch.file(), format!("{sketch}/{sketch}.ino"));
        let mut after = steps[0]
            .split_whitespace()
            .skip_while(|w| *w != "--output-dir");
        let out = after.nth(1).unwrap();
        assert_eq!(Written::Sketch.hex(), format!("{out}/{sketch}.ino.hex"));

        // For another board, that one: the chip of a Nano is the same.
        let nano = Board::named("nano").unwrap();
        assert_eq!(Written::C.steps(nano, &[]), Written::C.steps(uno, &[]));
        let step = Written::Sketch.steps(nano, &[]).concat();
        assert!(step.starts_with("arduino-cli compile --fqbn arduino:avr:nano "));

        // The one of this computer is run by its name.
        let here = command(&Compiler::OnPath, "arduino-cli", &folder).unwrap();
        assert_eq!(words(&here), ["arduino-cli"]);
        // One that was named is run as named, and the tools of a compiler are beside it.
        let named = Compiler::Named("/opt/avr/bin/avr-gcc-14".to_owned());
        let copy = command(&named, "avr-objcopy", &folder).unwrap();
        assert_eq!(words(&copy), ["/opt/avr/bin/avr-objcopy-14"]);
        let named = Compiler::Named("/opt/arduino-cli".to_owned());
        let cli = command(&named, "arduino-cli", &folder).unwrap();
        assert_eq!(words(&cli), ["/opt/arduino-cli"]);
        // In the container: with no network, on the folder, the tool last.
        let image = Compiler::Docker("some-image".to_owned());
        let inside = words(&command(&image, "arduino-cli", &folder).unwrap());
        assert_eq!(
            inside[..7],
            ["docker", "run", "--rm", "--network", "none", "-w", "/work"]
        );
        assert!(inside.contains(&format!("{}:/work", folder.display())));
        assert_eq!(inside[inside.len() - 2..], ["some-image", "arduino-cli"]);
    }

    #[test]
    fn the_compiler_of_a_sketch_is_looked_for_in_order() {
        let image = || "protobench-avr-tools".to_owned();
        let found = |named: Option<&str>, there| {
            find(
                "arduino-cli",
                Kit::Avr,
                named.map(str::to_owned),
                None,
                image(),
                with(there),
            )
        };
        let all = &["arduino-cli", "avr-gcc", "docker"];
        assert_eq!(
            found(Some("/opt/arduino-cli"), all),
            Ok(Compiler::Named("/opt/arduino-cli".to_owned()))
        );
        // A name with nothing in it names nothing.
        assert_eq!(found(Some(""), all), Ok(Compiler::OnPath));
        // An avr-gcc on the path compiles no sketch: the container does.
        assert_eq!(
            found(None, &["avr-gcc", "docker"]),
            Ok(Compiler::Docker(image()))
        );
        let none = found(None, &["avr-gcc"]).unwrap_err();
        assert!(
            none.contains("no arduino-cli") && none.contains("docker build"),
            "{none}"
        );
        // And plain C is not held up by an arduino-cli.
        let gcc = |there| find("avr-objcopy", Kit::Avr, None, None, image(), with(there));
        assert_eq!(gcc(&["avr-gcc"]), Ok(Compiler::OnPath));
        assert_eq!(
            gcc(&["arduino-cli", "docker"]),
            Ok(Compiler::Docker(image()))
        );
        let none = gcc(&["arduino-cli"]).unwrap_err();
        assert!(none.contains("no avr-gcc"), "{none}");
    }

    /// An arduino-cli with no core of Espressif compiles nothing for an ESP32.
    #[test]
    fn what_compiles_for_an_esp32_is_looked_for_apart() {
        let board = Board::named("esp32c3_supermini").unwrap();
        let kit = Kit::of(board);
        assert_eq!(kit, Kit::Espressif);
        let found = |has_core: bool, has_image: bool| {
            let works = move |program: &str, args: &[&str]| match program {
                "arduino-cli" => args == ["version"] || has_core,
                "docker" => has_image && args.last() == Some(&"protobench-esp-tools"),
                _ => false,
            };
            let image = "protobench-esp-tools".to_owned();
            find("arduino-cli", kit, None, None, image, works)
        };
        assert_eq!(found(true, true), Ok(Compiler::OnPath));
        let image = Compiler::Docker("protobench-esp-tools".to_owned());
        assert_eq!(found(false, true), Ok(image));
        let none = found(false, false).unwrap_err();
        assert!(none.contains(kit.remake()) && none.contains(kit.get_core()));

        let steps = Written::Sketch.steps(board, &[]);
        assert_eq!(steps.len(), 1);
        let begins = "arduino-cli compile --fqbn esp32:esp32:nologo_esp32c3_super_mini ";
        assert!(steps[0].starts_with(begins), "{}", steps[0]);
        let plain = compile(board, "int main(void) { return 0; }").unwrap_err();
        assert!(plain.contains("only a sketch is compiled"), "{plain}");
    }
}
