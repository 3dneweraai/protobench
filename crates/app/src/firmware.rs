//! Firmware from its source: plain C with the avr-gcc of this computer, an
//! Arduino sketch with its arduino-cli, or either with the one in a
//! container.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
};

use protobench_engine_avr::parse_hex;

use crate::{
    debug::Map,
    libraries::{self, There, listed, no_library},
};

/// For an Uno: its chip and its crystal. `-g` tells which line each
/// instruction came from, beside the program, and changes none of it.
const COMPILE: &str = "avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -g -std=gnu11 -Wall \
                       -Wl,--print-memory-usage -o main.elf main.c";
const COPY: &str = "avr-objcopy -O ihex -R .eeprom main.elf main.hex";
/// A sketch, for an Uno, as the Arduino IDE compiles it: the Arduino core and
/// the libraries the sketch includes come with arduino-cli.
const SKETCH: &str = "arduino-cli compile --fqbn arduino:avr:uno --warnings more \
                      --no-color --build-path build --output-dir out sketch";
/// Bytes of RAM of an Uno.
const RAM: usize = 2_048;
/// The image `tools/avr-tools/Dockerfile` makes.
pub(super) const IMAGE: &str = "protobench-avr-tools";

const NO_COMPILER: &str = "there is no avr-gcc on this computer to compile the firmware. \
    `protobench doctor --fix` gets one, with nothing else to install. Or install it (Debian and \
    Ubuntu: `sudo apt install gcc-avr avr-libc`; macOS: `brew install osx-cross/avr/avr-gcc`), \
    or make the container that has it: `protobench doctor --fix --docker`. PROTOBENCH_AVR_GCC \
    names another compiler.";

const NO_ARDUINO: &str = "there is no arduino-cli on this computer to compile a sketch. Make the \
    container that has it, with the libraries most sketches use: `protobench doctor --fix \
    --docker`, or from a checkout `docker build -t protobench-avr-tools tools/avr-tools`. Or \
    install arduino-cli with what a sketch for the Uno needs: `arduino-cli core install \
    arduino:avr`, and the libraries it includes. PROTOBENCH_ARDUINO_CLI names another one. \
    Firmware in plain C, with main(), needs none of it.";

/// What a container made before sketches were accepted says of arduino-cli.
const NOT_IN_IMAGE: &str = "executable file not found";

const OLD_IMAGE: &str = "the container protobench-avr-tools was made before sketches were \
    accepted, and has no arduino-cli. Make it again: `docker build -t protobench-avr-tools \
    tools/avr-tools`. Firmware in plain C, with main(), compiles in it as it is.";

/// What only a sketch for the Arduino IDE has.
const ARDUINO: [&str; 9] = [
    "Arduino.h",
    "void setup",
    "void loop",
    "pinMode",
    "digitalWrite",
    "digitalRead",
    "analogWrite",
    "analogRead",
    "Serial.",
];

const NOT_A_SKETCH: &str = "This was compiled as plain C, and it looks like an Arduino sketch. A \
    sketch has setup() and loop() and no main(), or includes <Arduino.h>: then it is compiled \
    as one, with pinMode(), digitalWrite(), Serial and the rest. Plain C has int main(void) \
    with its own loop, and the registers of the chip.\n";

const NO_MAIN: &str = "In plain C there is no main(): the program starts at int main(void), and has \
    its own loop in it. A sketch has setup() and loop(), and no main().\n";
const NO_SETUP: &str = "In the sketch there is no setup(): it runs once, at the start, and may be \
    empty, void setup() {}.\n";
const NO_LOOP: &str = "In the sketch there is no loop(): it runs over and over after setup(), and \
    may be empty, void loop() {}.\n";

const NO_CORE: &str = "The arduino-cli of this computer has no core for the Uno: `arduino-cli \
    core install arduino:avr`.\n";

/// How firmware is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Written {
    /// Plain C, with its own `main`.
    C,
    /// A sketch for the Arduino IDE, in C++: `setup` and `loop`.
    Sketch,
}

impl Written {
    /// Tells a sketch from plain C: a sketch includes `Arduino.h`, or has
    /// `setup` and `loop` and no `main`.
    pub(crate) fn of(code: &str) -> Self {
        let includes = bare(code, true).lines().any(|line| {
            let line = line.trim_start().strip_prefix('#');
            let named = line.and_then(|line| line.trim_start().strip_prefix("include"));
            named.is_some_and(|named| {
                let named = named.trim();
                named.starts_with("<Arduino.h>") || named.starts_with("\"Arduino.h\"")
            })
        });
        let code = bare(code, false);
        let is_sketch = has(&code, "setup") && has(&code, "loop") && !has(&code, "main");
        if includes || is_sketch {
            Self::Sketch
        } else {
            Self::C
        }
    }

    /// The ending of the file its source is kept in, beside the project.
    pub(crate) fn ending(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Sketch => "ino",
        }
    }

    /// The file the source is compiled from, in a folder of its own: a sketch
    /// is in a folder of its name.
    pub(super) fn file(self) -> &'static str {
        match self {
            Self::C => "main.c",
            Self::Sketch => "sketch/sketch.ino",
        }
    }

    /// What is run in that folder, in order.
    pub(super) fn steps(self) -> &'static [&'static str] {
        match self {
            Self::C => &[COMPILE, COPY],
            Self::Sketch => &[SKETCH],
        }
    }

    /// What the steps leave with the program and all that is known of it. The
    /// Arduino core asks for that by itself.
    pub(super) fn elf(self) -> &'static str {
        match self {
            Self::C => "main.elf",
            Self::Sketch => "out/sketch.ino.elf",
        }
    }

    /// The Intel HEX the steps leave.
    pub(super) fn hex(self) -> &'static str {
        match self {
            Self::C => "main.hex",
            Self::Sketch => "out/sketch.ino.hex",
        }
    }
}

/// How many programs are remembered with the way back to their source.
const REMEMBERED: usize = 16;

/// A source, the program it made, and the way back from one to the other.
struct Way {
    code: String,
    program: Vec<u16>,
    map: Arc<Map>,
}

/// The ways back of the last programs that were compiled, whoever asked. By
/// the source and not by the program: two sources that differ in the name of
/// a variable make the same program.
static WAYS: Mutex<Vec<Way>> = Mutex::new(Vec::new());

/// Remembers which line each instruction came from, read from what the
/// compiler left beside the program. With nothing there that can be read the
/// program runs all the same, and has no lines.
pub(super) fn remember(code: &str, hex: &str, elf: &[u8]) {
    let mine = Written::of(code).file();
    let mine = mine.rsplit_once('/').map_or(mine, |(_, name)| name);
    let (Some(map), Ok(program)) = (Map::read(elf, mine), parse_hex(hex)) else {
        return;
    };
    let mut ways = WAYS.lock().unwrap_or_else(PoisonError::into_inner);
    ways.retain(|way| way.code != code);
    ways.push(Way {
        code: code.to_owned(),
        program,
        map: Arc::new(map),
    });
    if ways.len() > REMEMBERED {
        ways.remove(0);
    }
}

/// The program a source last made here, and the way back from it, once it
/// was compiled.
pub(crate) fn way_back(code: &str) -> Option<(Vec<u16>, Arc<Map>)> {
    let ways = WAYS.lock().unwrap_or_else(PoisonError::into_inner);
    let way = ways.iter().find(|way| way.code == code);
    way.map(|way| (way.program.clone(), way.map.clone()))
}

/// Code with its comments taken out, and what is between quotes too unless
/// `quoted` keeps it: what is left is what the compiler takes for names.
fn bare(code: &str, quoted: bool) -> String {
    let mut left = String::with_capacity(code.len());
    let mut letters = code.chars().peekable();
    while let Some(letter) = letters.next() {
        match (letter, letters.peek()) {
            ('/', Some('/')) => {
                // To the end of the line, which stays.
                while letters.next_if(|next| *next != '\n').is_some() {}
            }
            ('/', Some('*')) => {
                letters.next();
                let mut last = ' ';
                for next in letters.by_ref() {
                    if (last, next) == ('*', '/') {
                        break;
                    }
                    last = next;
                }
                left.push(' ');
            }
            ('"' | '\'', _) => {
                left.push(letter);
                while let Some(next) = letters.next() {
                    if next == '\\' {
                        // What is escaped ends nothing.
                        let escaped = letters.next();
                        if quoted {
                            left.push(next);
                            left.extend(escaped);
                        }
                        continue;
                    }
                    if next == letter || next == '\n' {
                        left.push(next);
                        break;
                    }
                    if quoted {
                        left.push(next);
                    }
                }
            }
            _ => left.push(letter),
        }
    }
    left
}

/// Whether bare code has a function of this name: the whole name, with its
/// arguments after it, and not as a part of something else.
fn has(code: &str, name: &str) -> bool {
    let is_of_a_name = |letter: char| letter.is_alphanumeric() || letter == '_';
    code.match_indices(name).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + name.len()..].trim_start();
        !before.is_some_and(|letter| is_of_a_name(letter) || letter == '.')
            && after.starts_with('(')
    })
}

/// What to say before the errors of code that did not compile. `there` tells
/// the libraries there are, when one is missing.
pub(super) fn hint(
    written: Written,
    code: &str,
    said: &str,
    there: impl FnOnce() -> Vec<There>,
) -> String {
    let hint = match written {
        Written::C if ARDUINO.iter().any(|word| code.contains(word)) => NOT_A_SKETCH,
        Written::C if said.contains("undefined reference to `main'") => NO_MAIN,
        Written::Sketch if said.contains("undefined reference to `setup'") => NO_SETUP,
        Written::Sketch if said.contains("undefined reference to `loop'") => NO_LOOP,
        Written::Sketch if said.contains("not installed") => NO_CORE,
        Written::Sketch => {
            let missing = libraries::missing(said);
            return missing.map_or_else(String::new, |header| no_library(header, &there()));
        }
        Written::C => "",
    };
    hint.to_owned()
}

/// The libraries the arduino-cli that compiles sketches here has.
pub(crate) fn libraries() -> Result<Vec<There>, String> {
    const LIST: [&str; 4] = ["lib", "list", "--all", "--json"];
    let tool = "arduino-cli";
    let output = with_folder(|folder| {
        let mut asked = command(&compiler(tool)?, tool, folder)?;
        let output = asked.args(LIST).stdin(Stdio::null()).output();
        output.map_err(|e| format!("{tool}: {e}"))
    })?;
    let said = String::from_utf8_lossy(&output.stdout);
    listed(&said).ok_or_else(|| {
        let error = String::from_utf8_lossy(&output.stderr);
        brief(error.trim())
    })
}

/// What to say of code that did not compile, from what the tools said: its
/// cause first, where it is known. `there` tells the libraries there are, when
/// one is missing.
pub(super) fn refused(
    written: Written,
    code: &str,
    said: &str,
    folder: &Path,
    there: impl FnOnce() -> Vec<There>,
) -> String {
    let too_large = too_large(said);
    let plain = plain(said, folder);
    match too_large {
        // There is nothing in the code to point at.
        Some(told) if plain.is_empty() || written == Written::C => told,
        told => format!(
            "{}{}the firmware does not compile:\n{}",
            hint(written, code, &plain, there),
            told.unwrap_or_default(),
            brief(&plain)
        ),
    }
}

/// What a program takes of the chip and what the chip has, when it does not
/// fit: arduino-cli and the linker of avr-gcc each tell it in their own way.
fn too_large(said: &str) -> Option<String> {
    let is_full = [
        "exceeds available space in board",
        "is not within region `data'",
        "will not fit in region `",
    ];
    if !is_full.iter().any(|full| said.contains(full)) {
        return None;
    }
    let taken = |sketch: &str, c: &str| {
        said.lines().find_map(|line| {
            let line = line.trim_start();
            let rest = line.strip_prefix(sketch).or_else(|| line.strip_prefix(c))?;
            let mut words = rest.split_whitespace();
            let number: usize = words.next()?.parse().ok()?;
            let unit = if words.next()? == "KB" { 1024 } else { 1 };
            Some(number * unit)
        })
    };
    let flash = taken("Sketch uses ", "text:").filter(|bytes| *bytes > crate::FLASH);
    let ram = taken("Global variables use ", "data:").filter(|bytes| *bytes > RAM);
    let flash = flash.map(|bytes| {
        format!(
            "The program does not fit: it takes {bytes} bytes of flash, and an Uno has {}. What \
             takes the most is a large library, its fonts and pictures, float in print() and \
             String. A smaller font, or U8g2 in place of Adafruit_SSD1306 with Adafruit_GFX, \
             saves several thousand.\n",
            crate::FLASH
        )
    });
    let ram = ram.map(|bytes| {
        format!(
            "The program does not fit: its variables take {bytes} bytes of RAM, and an Uno has \
             {RAM}, for the stack too. What does not change can stay in flash: texts as \
             F(\"text\"), tables with PROGMEM.\n"
        )
    });
    let told: String = flash.into_iter().chain(ram).collect();
    Some(told).filter(|told| !told.is_empty())
}

/// Compiles a program, in C or as a sketch, and answers its Intel HEX, and
/// what the compiler had to say that was not an error.
pub(crate) fn compile(code: &str) -> Result<(String, String), String> {
    with_folder(|folder| within(folder, code))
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

fn within(folder: &Path, code: &str) -> Result<(String, String), String> {
    let written = Written::of(code);
    let source = folder.join(written.file());
    if let Some(inside) = source.parent() {
        std::fs::create_dir_all(inside).map_err(|e| e.to_string())?;
    }
    std::fs::write(&source, code).map_err(|e| e.to_string())?;
    let mut said = String::new();
    for step in written.steps() {
        let mut words = step.split_whitespace().map(str::to_owned);
        let tool = words.next().unwrap_or_default();
        let output = command(&compiler(&tool)?, &tool, folder)?
            .args(words)
            .current_dir(folder)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{tool}: {e}"))?;
        said += String::from_utf8_lossy(&output.stderr).trim();
        if !output.status.success() {
            if written == Written::Sketch && said.contains(NOT_IN_IMAGE) {
                return Err(OLD_IMAGE.to_owned());
            }
            // How much a program takes is no error, and is told apart.
            said = said + "\n" + &String::from_utf8_lossy(&output.stdout);
            return Err(refused(written, code, &said, folder, || {
                libraries().unwrap_or_default()
            }));
        }
    }
    let hex = std::fs::read_to_string(folder.join(written.hex())).map_err(|e| e.to_string())?;
    if let Ok(elf) = std::fs::read(folder.join(written.elf())) {
        remember(code, &hex, &elf);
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

/// The image a container of the compilers is made from.
pub(crate) fn image() -> String {
    std::env::var("PROTOBENCH_AVR_IMAGE").unwrap_or_else(|_| IMAGE.to_owned())
}

/// Whether a tool is the one that compiles sketches, and not one of avr-gcc.
fn is_arduino(tool: &str) -> bool {
    tool == "arduino-cli"
}

/// Finds the compiler a tool is of: the one that was named, the one on the
/// path, the avr-gcc of Protobench's own, and then a container.
pub(crate) fn compiler(tool: &str) -> Result<Compiler, String> {
    let (variable, own) = if is_arduino(tool) {
        ("PROTOBENCH_ARDUINO_CLI", None)
    } else {
        ("PROTOBENCH_AVR_GCC", crate::toolchain::kept())
    };
    find(tool, std::env::var(variable).ok(), own, image(), works)
}

fn find(
    tool: &str,
    named: Option<String>,
    own: Option<PathBuf>,
    image: String,
    works: impl Fn(&str, &[&str]) -> bool,
) -> Result<Compiler, String> {
    if let Some(named) = named.filter(|named| !named.is_empty()) {
        return Ok(Compiler::Named(named));
    }
    // Each says which it is in its own way.
    let (program, version, none) = if is_arduino(tool) {
        ("arduino-cli", "version", NO_ARDUINO)
    } else {
        ("avr-gcc", "--version", NO_COMPILER)
    };
    if works(program, &[version]) {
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

/// What a compiler said, with the file as who wrote it knows it: not the
/// folder it was compiled in, not where the compiler is, and not what the
/// tools add of themselves.
pub(super) fn plain(said: &str, folder: &Path) -> String {
    /// What only tells that it failed, or how large it is.
    const NOISE: [&str; 9] = [
        "Error during build: exit status",
        "Error during build: data section exceeds",
        "Error during build: text section exceeds",
        "Sketch uses ",
        "Global variables use ",
        "Not enough memory; see ",
        "Sketch too big; see ",
        "collect2: error: ld returned ",
        // The largest libraries come compiled, which is nothing to warn of.
        "Using precompiled library in ",
    ];
    let sketch = Path::new(Written::Sketch.file()).parent();
    let sketch = sketch.unwrap_or_else(|| Path::new(""));
    let here = folder.join(sketch).display().to_string() + std::path::MAIN_SEPARATOR_STR;
    let there = format!("/work/{}/", sketch.display());
    let said = said.replace(&here, "").replace(&there, "");
    let mut lines: Vec<String> = Vec::new();
    // How much is used, and of what, comes in tables, by how they start.
    let mut table = "";
    for line in said.lines() {
        let starts = |all: &[&'static str]| all.iter().copied().find(|text| line.starts_with(text));
        if let Some(header) = starts(&["Memory region ", "Used platform", "Used library"]) {
            table = header;
            continue;
        }
        table = match table {
            "Memory region " if line.trim_end().ends_with('%') => continue,
            "Used platform" | "Used library"
                if !line.is_empty() && !line.starts_with("Error during build") =>
            {
                continue;
            }
            _ => "",
        };
        if starts(&NOISE).is_some() || line.ends_with(" has been declared precompiled:") {
            continue;
        }
        lines.extend(named(line));
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// A line of a compiler with the files in it by their names alone. None for
/// one that only tells of files the person did not write.
fn named(line: &str) -> Option<String> {
    const FROM: &str = "In file included from ";
    let trimmed = line.trim_start();
    // By which files another was reached: only the ones of the person count.
    let from = line.strip_prefix(FROM).or_else(|| {
        let is_more = trimmed.starts_with("from ") && trimmed.len() < line.len();
        is_more.then(|| &trimmed["from ".len()..])
    });
    if let Some(from) = from {
        return bare_file(from).is_none().then(|| format!("{FROM}{from}"));
    }
    let Some((file, rest)) = bare_file(line) else {
        return Some(line.to_owned());
    };
    match file.strip_suffix(".exe").unwrap_or(file) {
        // The linker names itself first.
        "ld" | "avr-ld" => named(rest.trim_start()),
        _ if file
            .rsplit_once('.')
            .is_some_and(|(_, ending)| ending == "o")
            && rest.to_ascii_lowercase().contains("in function `") =>
        {
            None
        }
        // arduino-cli compiles a sketch from a copy of it.
        "sketch.ino.cpp" => Some(format!("sketch.ino:{rest}")),
        _ => Some(format!("{file}:{rest}")),
    }
}

/// The name of the file a line starts with the whole path of, and what comes
/// after its colon.
fn bare_file(line: &str) -> Option<(&str, &str)> {
    let has_drive =
        matches!(line.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic());
    if !has_drive && !line.starts_with('/') {
        return None;
    }
    let start = if has_drive { 2 } else { 0 };
    let (path, rest) = line[start..].split_once(':')?;
    Some((path.rsplit(['/', '\\']).next()?, rest))
}

/// The start of what a compiler said: the first errors are the ones to fix.
pub(super) fn brief(said: &str) -> String {
    const MOST: usize = 3_000;
    match said.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}\n…", &said[..end]),
        None => said.to_owned(),
    }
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
        find("avr-gcc", named, own, image, with(there))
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
    fn a_sketch_is_told_from_plain_c() {
        let sketch =
            "void setup() { pinMode(13, OUTPUT); }\nvoid loop() { digitalWrite(13, HIGH); }";
        assert_eq!(Written::of(sketch), Written::Sketch);
        let plain = "#include <avr/io.h>\nint main(void) { DDRB = 1 << PB5; for (;;) {} }";
        assert_eq!(Written::of(plain), Written::C);
        // C with functions of those names, and its own main, is C still.
        let both = "void setup(void) {}\nvoid loop(void) {}\nint main(void) { setup(); for (;;) \
                    loop(); }";
        assert_eq!(Written::of(both), Written::C);
        // A main that is only spoken of is none, and nor is one in a name.
        let spoken = "// no main() here\nconst char *said = \"main()\";\nvoid setup () {}\n/* int \
                      main(void) */\nvoid loop\n() { domain(); lcd.main(); }\n";
        assert_eq!(Written::of(spoken), Written::Sketch);
        // A setup that is only spoken of is none either.
        let unset = "// void setup() {} void loop() {}\nint x;\n";
        assert_eq!(Written::of(unset), Written::C);
        let half = "void setup() { pinMode(13, OUTPUT); }\n";
        assert_eq!(Written::of(half), Written::C);
        // Whoever includes Arduino.h writes for the Arduino core.
        for include in [
            "#include <Arduino.h>",
            "  #  include \"Arduino.h\" // the core",
        ] {
            let code = format!("{include}\nint main(void) {{ init(); for (;;) {{}} }}\n");
            assert_eq!(Written::of(&code), Written::Sketch, "{include}");
        }
        let quoted = "// #include <Arduino.h>\nconst char *s = \"\\\"#include <Arduino.h>\";\nint \
                      main(void) {}\n";
        assert_eq!(Written::of(quoted), Written::C);
        assert_eq!(Written::of(""), Written::C);
        assert_eq!(
            (Written::C.ending(), Written::Sketch.ending()),
            ("c", "ino")
        );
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
        let steps = Written::C.steps();
        assert_eq!(steps.len(), 2);
        assert!(steps[0].starts_with("avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL "));
        assert!(steps[0].ends_with(Written::C.file()));
        assert!(steps[1].starts_with("avr-objcopy -O ihex ") && steps[1].ends_with("main.hex"));
        assert_eq!(Written::C.hex(), "main.hex");
        // A sketch: arduino-cli, for the Uno, on a folder with the name of its file.
        let steps = Written::Sketch.steps();
        assert_eq!(steps.len(), 1);
        assert!(steps[0].starts_with("arduino-cli compile --fqbn arduino:avr:uno "));
        let sketch = steps[0].split_whitespace().next_back().unwrap();
        assert_eq!(Written::Sketch.file(), format!("{sketch}/{sketch}.ino"));
        let mut after = steps[0]
            .split_whitespace()
            .skip_while(|w| *w != "--output-dir");
        let out = after.nth(1).unwrap();
        assert_eq!(Written::Sketch.hex(), format!("{out}/{sketch}.ino.hex"));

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
        let gcc = |there| find("avr-objcopy", None, None, image(), with(there));
        assert_eq!(gcc(&["avr-gcc"]), Ok(Compiler::OnPath));
        assert_eq!(
            gcc(&["arduino-cli", "docker"]),
            Ok(Compiler::Docker(image()))
        );
        let none = gcc(&["arduino-cli"]).unwrap_err();
        assert!(none.contains("no avr-gcc"), "{none}");
    }

    #[test]
    fn what_a_compiler_said_names_the_file_and_not_its_folder() {
        let folder = std::env::temp_dir().join("protobench-1-2");
        let here = folder.join("sketch").join("sketch.ino");
        let said = format!(
            "{}:3:3: error: expected ';'\n/work/sketch/sketch.ino: In function 'void \
             setup()':\nError during build: exit status 1",
            here.display()
        );
        assert_eq!(
            plain(&said, &folder),
            "sketch.ino:3:3: error: expected ';'\nsketch.ino: In function 'void setup()':"
        );
        assert_eq!(plain("main.c:1:5: error", &folder), "main.c:1:5: error");
        // Nor where the compiler and its own files are.
        let core = "/opt/arduino/data/packages/arduino/hardware/avr/1.8.8/cores/arduino";
        let said = format!(
            "/work/sketch/sketch.ino:2:31: warning: invalid conversion\n void setup() {{ \
             Serial.begin(\"a\"); }}\nIn file included from {core}/Arduino.h:233:0,\n                 \
             from /work/build/sketch/sketch.ino.cpp:1:\n{core}/HardwareSerial.h:121:10: note:   \
             initializing argument 1\nIn file included from /work/sketch/sketch.ino:1:0:\n\
             /tmp/ccUl.ltrans0.ltrans.o: In function `setup':\n/work/sketch/sketch.ino:2: \
             undefined reference to `helper()'\ncollect2: error: ld returned 1 exit status\nUsed \
             library Version Path\nServo        1.3.0   /opt/arduino/user/libraries/Servo\n\nUsed \
             platform Version Path\narduino:avr   1.8.8   /opt/arduino/hardware/avr/1.8.8\n"
        );
        assert_eq!(
            plain(&said, &folder),
            "sketch.ino:2:31: warning: invalid conversion\n void setup() { Serial.begin(\"a\"); }\n\
             HardwareSerial.h:121:10: note:   initializing argument 1\nIn file included from \
             sketch.ino:1:0:\nsketch.ino:2: undefined reference to `helper()'"
        );
        let ld = "/usr/lib/gcc/avr/14.2.0/../../../avr/bin/ld: ";
        let said = format!(
            "{ld}/tmp/cc9i.o: in function `main':\nmain.c:(.text.startup+0x0): undefined reference \
             to `h'\nC:\\avr\\bin\\ld.exe: C:/avr/lib/crt.o:(.init9+0x0): undefined reference to \
             `main'\nMemory region         Used Size  Region Size  %age Used\n            text:         \
             174 B        32 KB      0.53%\n"
        );
        assert_eq!(
            plain(&said, &folder),
            "main.c:(.text.startup+0x0): undefined reference to `h'\ncrt.o:(.init9+0x0): undefined \
             reference to `main'"
        );
        let said = "Library U8g2 has been declared precompiled:\nUsing precompiled library in \
                    /opt/arduino/user/libraries/U8g2/src/atmega328p";
        assert_eq!(plain(said, &folder), "");
    }

    #[test]
    fn a_program_that_does_not_fit_is_told_in_numbers() {
        let sketch = "Not enough memory; see https://support.arduino.cc/ for tips.\nError during \
                      build: data section exceeds available space in board\nSketch uses 1582 bytes \
                      (4%) of program storage space. Maximum is 32256 bytes.\nGlobal variables use \
                      3188 bytes (155%) of dynamic memory, leaving -1140 bytes.\n";
        let told = refused(Written::Sketch, "", sketch, Path::new("/work"), Vec::new);
        assert!(
            told.contains("take 3188 bytes of RAM, and an Uno has 2048"),
            "{told}"
        );
        assert!(
            !told.contains("flash, and") && !told.contains("http"),
            "{told}"
        );
        let c = "/usr/bin/ld: main.elf section `.text' will not fit in region `text'\nMemory region  \
                 Used Size  Region Size  %age Used\n   text:          40 KB        32 KB    \
                 125.00%\n   data:         0 B         2 KB      0.00%\n";
        let told = refused(Written::C, "", c, Path::new("/work"), Vec::new);
        assert!(
            told.contains("takes 40960 bytes of flash, and an Uno has 32256"),
            "{told}"
        );
        assert!(!told.contains("RAM") && !told.contains('%'), "{told}");
        assert_eq!(too_large("main.c:1:5: error: expected ';'"), None);
    }

    #[test]
    fn code_that_does_not_compile_is_told_what_it_was_taken_for() {
        let sketch = "void setup() { pinMode(13, OUTPUT); }\n";
        let hint = |written, code, said| hint(written, code, said, libraries::in_the_container);
        assert!(hint(Written::C, sketch, "").contains("compiled as plain C"));
        assert_eq!(hint(Written::C, "int main(void) { return x; }", ""), "");
        let missing = "sketch.ino:1:10: fatal error: IRremote.h: No such file or directory";
        let told = hint(Written::Sketch, sketch, missing);
        assert!(
            told.contains("no library with IRremote.h") && told.contains("LiquidCrystal_I2C.h"),
            "{told}"
        );
        let no_core =
            "Error during build: Platform 'arduino:avr' not found: platform not installed";
        assert!(hint(Written::Sketch, sketch, no_core).contains("core install arduino:avr"));
        assert_eq!(hint(Written::Sketch, sketch, "expected ';'"), "");
    }
}
