//! Firmware from its source: with the avr-gcc of this computer, or with the one
//! in a container.

use std::{
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

/// A program that does nothing, for a circuit that needs none: it jumps to
/// itself.
pub(crate) const IDLE: &str = ":02000000FFCF30\n:00000001FF\n";

/// For an Uno: its chip and its crystal.
const COMPILE: &str = "avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -std=gnu11 -Wall \
                       -o main.elf main.c";
const COPY: &str = "avr-objcopy -O ihex -R .eeprom main.elf main.hex";
/// The image `tools/avr-tools/Dockerfile` makes.
const IMAGE: &str = "protobench-avr-tools";

const NO_COMPILER: &str = "there is no avr-gcc on this computer to compile the firmware. Install \
    it (Debian and Ubuntu: `sudo apt install gcc-avr avr-libc`; macOS: `brew install avr-gcc`), \
    or make the container that has it: `docker build -t protobench-avr-tools tools/avr-tools`. \
    PROTOBENCH_AVR_GCC names another compiler.";

/// What only a sketch for the Arduino IDE has.
const SKETCH: [&str; 9] = [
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

const NO_SKETCH: &str = "This looks like an Arduino sketch, and the firmware here is plain C: \
    int main(void) with its own loop, and the registers of the chip (DDRB, PORTB, PINB, \
    _delay_ms from <util/delay.h>) where a sketch has setup(), loop(), pinMode(), \
    digitalWrite() and Serial. `read` an example to see one.\n";

/// What to say before the errors of code that was written as a sketch.
pub(crate) fn sketch(code: &str) -> &'static str {
    if SKETCH.iter().any(|word| code.contains(word)) {
        NO_SKETCH
    } else {
        ""
    }
}

/// Compiles a program in C and answers its Intel HEX, and what the compiler
/// had to say that was not an error.
pub(crate) fn compile(code: &str) -> Result<(String, String), String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "protobench-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    );
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let done = within(&folder, code);
    // Nothing of it is kept.
    let _ = std::fs::remove_dir_all(&folder);
    done
}

fn within(folder: &Path, code: &str) -> Result<(String, String), String> {
    std::fs::write(folder.join("main.c"), code).map_err(|e| e.to_string())?;
    let mut said = String::new();
    for step in [COMPILE, COPY] {
        let mut words = step.split_whitespace().map(str::to_owned);
        let tool = words.next().unwrap_or_default();
        let output = command(&tool, folder)?
            .args(words)
            .current_dir(folder)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{tool}: {e}"))?;
        said += String::from_utf8_lossy(&output.stderr).trim();
        if !output.status.success() {
            return Err(format!(
                "{}the firmware does not compile:\n{}",
                sketch(code),
                brief(&said)
            ));
        }
    }
    let hex = std::fs::read_to_string(folder.join("main.hex")).map_err(|e| e.to_string())?;
    Ok((hex, brief(&said)))
}

/// How a tool of the compiler is run here, in a folder.
fn command(tool: &str, folder: &Path) -> Result<Command, String> {
    let works = |program: &str, args: &[&str]| {
        let mut asked = Command::new(program);
        let quiet = asked.args(args).stdin(Stdio::null()).stdout(Stdio::null());
        quiet
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let named = std::env::var("PROTOBENCH_AVR_GCC")
        .ok()
        .filter(|gcc| !gcc.is_empty());
    if let Some(gcc) = named {
        // Its other tools are beside it, named alike.
        return Ok(Command::new(
            gcc.replace("gcc", tool.trim_start_matches("avr-")),
        ));
    }
    if works(tool, &["--version"]) {
        return Ok(Command::new(tool));
    }
    let image = std::env::var("PROTOBENCH_AVR_IMAGE").unwrap_or_else(|_| IMAGE.to_owned());
    if !works("docker", &["image", "inspect", &image]) {
        return Err(NO_COMPILER.to_owned());
    }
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
    docker.args([&image, tool]);
    Ok(docker)
}

/// The start of what a compiler said: the first errors are the ones to fix.
fn brief(said: &str) -> String {
    const MOST: usize = 3_000;
    match said.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}\n…", &said[..end]),
        None => said.to_owned(),
    }
}
