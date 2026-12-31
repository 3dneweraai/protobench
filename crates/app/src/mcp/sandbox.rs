//! Compiling the code of a stranger, plain C or a sketch: in a container made for that one compile and
//! thrown away after it, that sees no network and no file of this computer.
//!
//! The source goes in by standard input and the program comes out by standard
//! output, so no folder is shared with it. It runs as nobody, on a root that
//! is only read, with nothing it may ask the kernel for, and with a limit on
//! its memory, its processor, its processes, its files, its time and on how
//! much it says.

use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use crate::{
    firmware::{self, Written},
    libraries,
    text::Language,
};

/// The most a compile takes on the clock, with the start of its container.
const PATIENCE: Duration = Duration::from_secs(25);
/// The seconds the compiler itself has, inside.
const SECONDS: &str = "20";
/// Bytes of source a compile takes.
pub(super) const SOURCE: usize = 64 * 1024;
/// Bytes it may answer: a full flash in Intel HEX is under 100 kB, and what
/// tells the lines of a sketch and its libraries is some hundreds.
const PROGRAM: usize = 4 * 1024 * 1024;
/// What an Intel HEX ends with.
const END: &[u8] = b":00000001FF";
/// Bytes of what the compiler says that are listened to.
const SAID: usize = 64 * 1024;

const NO_CONTAINER: &str = "firmware is not compiled here just now: the compiler of this server \
    did not start. A circuit with no `code` still builds.";

const TOO_MUCH: &str = "the firmware took more than 20 s or 384 MB to compile, the most there is \
    here";

/// The folder a compile works in, in the container.
const WORK: &str = "/work";

/// What is asked of Docker for one compile, of plain C or of a sketch.
fn asked(name: &str, image: &str, written: Written) -> Vec<String> {
    // The source comes by standard input, and only the hex and what is known
    // of its lines go to standard output, one after the other: what the tools
    // say goes with their errors.
    let source = written.file();
    let folder = source.rsplit_once('/').map_or(".", |(folder, _)| folder);
    let script = format!(
        "mkdir -p {folder} && cat > {source} && {{ {}; }} 1>&2 && cat {} {}",
        written.steps().join(" && "),
        written.hex(),
        written.elf()
    );
    let asked = [
        "run",
        "--rm",
        "--interactive",
        "--name",
        name,
        // One that is not on this computer is not looked for anywhere else.
        "--pull",
        "never",
        "--network",
        "none",
        "--ipc",
        "none",
        "--read-only",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--user",
        "65534:65534",
        "--pids-limit",
        "64",
        "--memory",
        "384m",
        "--memory-swap",
        "384m",
        "--cpus",
        "1",
        "--ulimit",
        "core=0",
        "--ulimit",
        "nofile=256",
        "--ulimit",
        "fsize=8388608",
        "--log-driver",
        "none",
        // The only place it writes: in memory, small, and nothing runs from it.
        "--tmpfs",
        "/work:rw,noexec,nosuid,nodev,size=16m,mode=1777",
        "--workdir",
        WORK,
        "--env",
        "TMPDIR=/work",
        "--env",
        "HOME=/work",
        // arduino-cli makes this folder when it starts, and the image is
        // only read.
        "--env",
        "ARDUINO_DIRECTORIES_DOWNLOADS=/work/downloads",
        image,
        "timeout",
        "-s",
        "KILL",
        SECONDS,
        "sh",
        "-c",
        &script,
    ];
    asked.into_iter().map(str::to_owned).collect()
}

/// Compiles a program, in C or as a sketch, and answers its Intel HEX, and
/// what the compiler had to say that was not an error.
pub(super) fn compile(code: &str) -> Result<(String, String), String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    if code.len() > SOURCE {
        return Err(format!(
            "the firmware is {} bytes of source, and {SOURCE} is the most that is compiled here",
            code.len()
        ));
    }
    let name = format!(
        "protobench-compile-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    );
    let image =
        std::env::var("PROTOBENCH_AVR_IMAGE").unwrap_or_else(|_| firmware::IMAGE.to_owned());
    let mut docker = Command::new("docker");
    let written = Written::of(code);
    docker.args(asked(&name, &image, written));
    let (ended, hex, said) = within(docker, code, &name, PATIENCE)?;
    let said = String::from_utf8_lossy(&said);
    let work = Path::new(WORK);
    match ended {
        Ended::Well => {
            let (hex, elf) = parted(&hex);
            let hex = String::from_utf8(hex.to_vec());
            let hex = hex.map_err(|_| "the compiler answered no program")?;
            firmware::remember(code, &hex, elf);
            Ok((hex, firmware::brief(&firmware::plain(&said, work))))
        }
        // What `timeout` and the kernel answer for one they stopped, and what
        // the compiler says when it was a part of it that they stopped.
        Ended::Late | Ended::With(137) => Err(TOO_MUCH.to_owned()),
        Ended::With(_) if said.contains("Killed signal terminated") => Err(TOO_MUCH.to_owned()),
        Ended::Loud => Err("the compiler said more than is listened to here".to_owned()),
        // Docker itself, or a tool that is not in the image: nothing a
        // stranger can mend, and nothing of this computer is told to one.
        Ended::With(code @ 125..=127) => {
            eprintln!("protobench: the compiler did not start ({code}): {said}");
            Err(NO_CONTAINER.to_owned())
        }
        Ended::With(_) => Err(firmware::refused(
            written,
            code,
            &said,
            work,
            Language::English,
            libraries::in_the_container,
        )),
    }
}

/// The hex, and after its last line what is known of its lines.
fn parted(all: &[u8]) -> (&[u8], &[u8]) {
    let end = all.windows(END.len()).position(|bytes| bytes == END);
    let end = end.map_or(all.len(), |at| at + END.len());
    let (hex, rest) = all.split_at(end);
    let ends = rest.iter().take_while(|b| b"\r\n".contains(b)).count();
    (hex, &rest[ends..])
}

/// How a compile ended.
#[derive(Debug, PartialEq, Eq)]
enum Ended {
    Well,
    /// With what it answered the system.
    With(i32),
    /// It was stopped: it took too long.
    Late,
    /// It was stopped: it said too much.
    Loud,
}

/// Runs a command with `input`, for `patience` at most, and answers how it
/// ended with what it wrote and what it said. One that goes on for too long,
/// or says too much, is stopped, and so is the container called `name`.
fn within(
    mut command: Command,
    input: &str,
    name: &str,
    patience: Duration,
) -> Result<(Ended, Vec<u8>, Vec<u8>), String> {
    let until = Instant::now() + patience;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            eprintln!("protobench: docker did not start: {error}");
            NO_CONTAINER.to_owned()
        })?;
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(mut to), Some(out), Some(err)) = pipes else {
        let _ = child.kill();
        return Err(NO_CONTAINER.to_owned());
    };
    let input = input.to_owned();
    std::thread::spawn(move || {
        // One that does not listen has its own error to tell.
        let _ = to.write_all(input.as_bytes());
    });
    let (tell, told) = mpsc::channel();
    let listen = |from: Box<dyn Read + Send>, most: usize, which: bool| {
        let tell = tell.clone();
        std::thread::spawn(move || {
            let mut heard = Vec::new();
            let _ = from.take(most as u64 + 1).read_to_end(&mut heard);
            let _ = tell.send((which, heard));
        });
    };
    listen(Box::new(out), PROGRAM, true);
    listen(Box::new(err), SAID, false);
    let (mut hex, mut said) = (None, None);
    let mut ended = None;
    while hex.is_none() || said.is_none() {
        let left = until.saturating_duration_since(Instant::now());
        match told.recv_timeout(left) {
            Ok((true, heard)) if heard.len() > PROGRAM => ended = Some(Ended::Loud),
            Ok((false, heard)) if heard.len() > SAID => ended = Some(Ended::Loud),
            Ok((true, heard)) => hex = Some(heard),
            Ok((false, heard)) => said = Some(heard),
            Err(_) => ended = Some(Ended::Late),
        }
        if ended.is_some() {
            break;
        }
    }
    // Both ends were closed: it is over, or about to be.
    while ended.is_none() {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => ended = Some(Ended::Well),
            Ok(Some(status)) => ended = Some(Ended::With(status.code().unwrap_or(137))),
            Ok(None) if Instant::now() >= until => ended = Some(Ended::Late),
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => return Err(error.to_string()),
        }
    }
    let ended = ended.unwrap_or(Ended::Late);
    if matches!(ended, Ended::Late | Ended::Loud) {
        stop(name);
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok((ended, hex.unwrap_or_default(), said.unwrap_or_default()))
}

/// Stops a container: ending the command that started it leaves it running.
fn stop(name: &str) {
    let quiet = Stdio::null;
    let _ = Command::new("docker")
        .args(["kill", name])
        .stdin(quiet())
        .stdout(quiet())
        .stderr(quiet())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketches::SKETCHES;

    #[test]
    fn a_compile_is_shut_in() {
        let asked = asked("one", "image", Written::C);
        let has = |flag: &str, value: &str| {
            asked
                .windows(2)
                .any(|pair| pair[0] == flag && pair[1] == value)
        };
        assert!(has("--network", "none"));
        assert!(has("--pull", "never"));
        assert!(has("--cap-drop", "ALL"));
        assert!(has("--security-opt", "no-new-privileges"));
        assert!(has("--user", "65534:65534"));
        assert!(has("--pids-limit", "64"));
        assert!(has("--memory", "384m"));
        assert!(has("--cpus", "1"));
        assert!(asked.iter().any(|flag| flag == "--read-only"));
        // No folder of this computer goes in.
        assert!(
            !asked
                .iter()
                .any(|flag| flag == "-v" || flag == "--volume" || flag == "--mount")
        );
        // And the image comes after every option, before what runs in it.
        let image = asked.iter().position(|word| word == "image").unwrap();
        assert_eq!(asked[image + 1], "timeout");
        assert!(asked[..image].iter().any(|flag| flag == "--tmpfs"));
    }

    #[test]
    fn a_sketch_is_shut_in_the_same_way() {
        let c = asked("one", "image", Written::C);
        let sketch = asked("one", "image", Written::Sketch);
        // Only what runs inside is another thing: every limit is the same.
        assert_eq!(c[..c.len() - 1], sketch[..sketch.len() - 1]);
        let script = sketch.last().unwrap();
        assert!(script.starts_with("mkdir -p sketch && cat > sketch/sketch.ino && { arduino-cli "));
        assert!(script.ends_with("; } 1>&2 && cat out/sketch.ino.hex out/sketch.ino.elf"));
        let script = c.last().unwrap();
        assert!(script.starts_with("mkdir -p . && cat > main.c && { avr-gcc "));
        assert!(script.ends_with("; } 1>&2 && cat main.hex main.elf"));
    }

    #[test]
    #[ignore = "needs Docker, and the container of tools/avr-tools"]
    fn a_stranger_has_plain_c_and_a_sketch_compiled() {
        let c = "#include <avr/io.h>\nint main(void) { DDRB = 1 << PB5; for (;;) {} }\n";
        let (hex, _) = compile(c).unwrap();
        assert!(hex.trim_end().ends_with(":00000001FF"), "{hex}");
        let sketch = "#include <Servo.h>\nServo arm;\nvoid setup() { arm.attach(9); \
                      Serial.begin(9600); }\nvoid loop() { Serial.println(millis()); }\n";
        let (hex, _) = compile(sketch).unwrap();
        assert!(hex.trim_end().ends_with(":00000001FF"), "{hex}");
        // The libraries that take the most to compile, inside the same limits.
        for with in ["U8g2", "FastLED", "Adafruit SSD1306 and GFX"] {
            let heavy = SKETCHES.iter().find(|sketch| sketch.with == with).unwrap();
            let (hex, _) = compile(heavy.code).unwrap_or_else(|error| panic!("{with}: {error}"));
            assert!(hex.trim_end().ends_with(":00000001FF"), "{with}: {hex}");
        }
        // One that is not there is told with the ones that are.
        let wrong = compile("#include <IRremote.h>\nvoid setup() {}\nvoid loop() {}\n");
        let wrong = wrong.unwrap_err();
        assert!(
            wrong.starts_with("There is no library with IRremote.h") && wrong.contains("DHT.h"),
            "{wrong}"
        );
        // What does not compile is told by the name of its file, not by a folder.
        let wrong = compile("void setup() { nothing(); }\nvoid loop() {}\n").unwrap_err();
        assert!(
            wrong.contains("sketch.ino:1:") && !wrong.contains("/work"),
            "{wrong}"
        );
    }

    #[test]
    fn the_program_is_parted_from_what_is_known_of_it() {
        let all = b":020000000C94\r\n:00000001FF\r\n\x7fELF:00000001FF";
        let (hex, elf) = parted(all);
        assert!(hex.ends_with(b":00000001FF"));
        assert_eq!(elf, b"\x7fELF:00000001FF");
        assert_eq!(parted(b"nothing"), (&b"nothing"[..], &b""[..]));
    }

    #[test]
    fn source_that_is_too_long_is_not_sent_to_the_compiler() {
        let long = "/".repeat(SOURCE + 1);
        assert!(compile(&long).unwrap_err().contains("the most"));
    }

    #[test]
    #[ignore = "needs Docker, and the container of tools/avr-tools"]
    fn a_container_that_is_late_is_stopped() {
        let name = format!("protobench-late-{}", std::process::id());
        let mut docker = Command::new("docker");
        docker.args(["run", "--rm", "--interactive", "--name", &name]);
        docker.args(["--pull", "never", "--network", "none"]);
        docker.args([firmware::IMAGE, "sleep", "60"]);
        let began = Instant::now();
        let (ended, ..) = within(docker, "", &name, Duration::from_secs(3)).unwrap();
        assert_eq!(ended, Ended::Late);
        assert!(began.elapsed() < Duration::from_secs(20));
        // Not only the command that started it: the container itself is gone.
        let left = Command::new("docker")
            .args([
                "ps",
                "--all",
                "--quiet",
                "--filter",
                &format!("name={name}"),
            ])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&left.stdout).trim(), "");
    }

    #[cfg(unix)]
    #[test]
    fn what_takes_too_long_or_says_too_much_is_stopped() {
        // No container is called this: there is none to stop.
        const NOBODY: &str = "protobench-no-such-container";
        let shell = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            command
        };
        let short = Duration::from_millis(300);
        let began = Instant::now();
        let (ended, ..) = within(shell("sleep 30"), "", NOBODY, short).unwrap();
        assert_eq!(ended, Ended::Late);
        assert!(began.elapsed() < Duration::from_secs(10));
        let long = Duration::from_secs(20);
        let (ended, ..) = within(shell("yes"), "", NOBODY, long).unwrap();
        assert_eq!(ended, Ended::Loud);
        // What it is given comes in, and what it answers comes out.
        let (ended, out, said) =
            within(shell("cat; echo no >&2; exit 3"), "in", NOBODY, long).unwrap();
        assert_eq!(ended, Ended::With(3));
        assert_eq!(
            (out.as_slice(), said.as_slice()),
            (&b"in"[..], &b"no\n"[..])
        );
    }
}
