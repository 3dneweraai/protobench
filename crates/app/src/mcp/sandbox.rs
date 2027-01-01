//! Compiling the code of a stranger, plain C or a sketch: in a container made for that one compile and
//! thrown away after it, that sees no network and no file of this computer.
//!
//! The source goes in by standard input and the program comes out by standard
//! output, so no folder is shared with it. It runs as nobody, on a root that
//! is only read, with nothing it may ask the kernel for, and with a limit on
//! its memory, its processor, its processes, its files, its time and on how
//! much it says.
//!
//! A server that may not ask Docker for anything compiles in a process of its
//! own instead, shut in by the kernel: see `shut`.

mod shut;

use std::{
    fmt::Write as _,
    io::{Read, Write as _},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use protobench_project::Board;

use crate::{
    firmware::{
        self, Written,
        files::{self, File},
    },
    libraries,
    text::Language,
};

/// The most a compile takes on the clock, with the start of its container.
const PATIENCE: Duration = Duration::from_secs(25);
/// The seconds the compiler itself has, inside.
const SECONDS: &str = "20";
/// Bytes of source a compile takes.
pub(super) const SOURCE: usize = 64 * 1024;
/// The files a program may be of.
const FILES: usize = 64;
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

/// Where the code of a stranger is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Shut {
    /// In a container made for one compile, which this server asks Docker
    /// for.
    #[default]
    Container,
    /// In a process of this server, shut in by the kernel: for where there
    /// is no Docker to ask.
    Here,
}

impl Shut {
    /// The one `--compiler` names.
    pub(super) fn named(name: &str) -> Result<Self, String> {
        match name {
            "container" => Ok(Self::Container),
            "here" => Ok(Self::Here),
            _ => Err(format!(
                "--compiler takes `container`, a container of Docker for each compile, or \
                 `here`, a process of this server shut in by the kernel, not {name:?}"
            )),
        }
    }

    /// Sees that a compile is shut in this way on this computer, before
    /// anybody asks for one. A container is only known when it is asked for.
    pub(super) fn ready(self) -> Result<(), String> {
        match self {
            Self::Container => Ok(()),
            Self::Here => shut::ready(),
        }
    }
}

/// What a shell runs for one compile, in a folder of its own. The source
/// comes by standard input, and only the hex and what is known of its lines go
/// to standard output, one after the other: what the tools say goes with their
/// errors.
///
/// A program of more than one file comes as one after the other, each of the
/// length that is told here, and by a name that a shell takes for a name.
fn script(board: Board, written: Written, all: &[File]) -> String {
    let source = written.file();
    let folder = source.rsplit_once('/').map_or(".", |(folder, _)| folder);
    let (last, before) = all.split_last().expect("a program has a file");
    let mut takes = String::new();
    for file in before {
        let _ = write!(
            takes,
            "head -c {} > {folder}/{} && ",
            file.text.len(),
            file.name
        );
    }
    let last = if before.is_empty() {
        source.to_owned()
    } else {
        format!("{folder}/{}", last.name)
    };
    format!(
        "mkdir -p {folder} && {takes}cat > {last} && {{ {}; }} 1>&2 && cat {} {}",
        written.steps(board, all).join(" && "),
        written.hex(),
        written.elf()
    )
}

/// What is asked of Docker for one compile, of plain C or of a sketch.
fn asked(name: &str, image: &str, board: Board, written: Written, all: &[File]) -> Vec<String> {
    let script = script(board, written, all);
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

/// What a compiler says when it was refused the memory it asked for, or a
/// file as long as it would write, or when a part of it was stopped.
fn is_too_much(said: &str) -> bool {
    const TOLD: [&str; 4] = [
        "Killed signal terminated",
        "out of memory allocating",
        "virtual memory exhausted",
        "File size limit exceeded",
    ];
    TOLD.iter().any(|told| said.contains(told))
}

/// The name of one more compile, on this computer.
fn next() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    format!(
        "protobench-compile-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    )
}

/// How a compile ended, what it wrote and what it said.
type Told = (Ended, Vec<u8>, Vec<u8>);

/// One compile in a container of its own.
fn container(board: Board, all: &[File], written: Written) -> Result<Told, String> {
    let name = next();
    let image =
        std::env::var("PROTOBENCH_AVR_IMAGE").unwrap_or_else(|_| firmware::IMAGE.to_owned());
    let mut docker = Command::new("docker");
    docker.args(asked(&name, &image, board, written, all));
    within(docker, &files::whole(all), Rest::Container(&name), PATIENCE)
}

/// Compiles a program, in C or as a sketch, and answers its Intel HEX, and
/// what the compiler had to say that was not an error.
pub(super) fn compile(how: Shut, board: Board, code: &str) -> Result<(String, String), String> {
    if code.len() > SOURCE {
        return Err(format!(
            "the firmware is {} bytes of source, and {SOURCE} is the most that is compiled here",
            code.len()
        ));
    }
    let written = Written::of(code);
    let all = files::all(code);
    if all.len() > FILES {
        return Err(format!(
            "the firmware is of {} files, and {FILES} is the most that is compiled here",
            all.len()
        ));
    }
    let (work, (ended, hex, said)) = match how {
        Shut::Container => (PathBuf::from(WORK), container(board, &all, written)?),
        Shut::Here => shut::compile(board, &all, written)?,
    };
    let said = String::from_utf8_lossy(&said);
    let work = work.as_path();
    match ended {
        Ended::Well => {
            let (hex, elf) = parted(&hex);
            let hex = String::from_utf8(hex.to_vec());
            let hex = hex.map_err(|_| "the compiler answered no program")?;
            firmware::remember(board, code, &hex, elf);
            Ok((hex, firmware::brief(&firmware::plain(&said, work))))
        }
        // What `timeout` and the kernel answer for one they stopped, and what
        // the compiler says when it was a part of it that they stopped.
        Ended::Late | Ended::With(137) => Err(TOO_MUCH.to_owned()),
        Ended::With(_) if is_too_much(&said) => Err(TOO_MUCH.to_owned()),
        Ended::Loud => Err("the compiler said more than is listened to here".to_owned()),
        // Docker itself, what shuts a process in, or a tool that is not
        // there: nothing a stranger can mend, and nothing of this computer is
        // told to one.
        Ended::With(code @ 125..=127) => {
            eprintln!("protobench: the compiler did not start ({code}): {said}");
            Err(NO_CONTAINER.to_owned())
        }
        Ended::With(_) => Err(firmware::refused(
            board,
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

/// What a command started that ending the command alone leaves running.
#[derive(Debug, Clone, Copy)]
enum Rest<'a> {
    /// The container of this name.
    Container(&'a str),
    /// The processes of its group, which it is the first of.
    Group,
}

/// Runs a command with `input`, for `patience` at most, and answers how it
/// ended with what it wrote and what it said. One that goes on for too long,
/// or says too much, is stopped, with the `rest` of what it started.
fn within(
    mut command: Command,
    input: &str,
    rest: Rest<'_>,
    patience: Duration,
) -> Result<Told, String> {
    let until = Instant::now() + patience;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            eprintln!("protobench: the compiler did not start: {error}");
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
        // The command is still there, so its number is nobody else's.
        stop(rest, child.id());
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok((ended, hex.unwrap_or_default(), said.unwrap_or_default()))
}

/// Stops what a command started: ending the command alone leaves a container
/// running, and the processes a process started.
fn stop(rest: Rest<'_>, command: u32) {
    let quiet = Stdio::null;
    let mut stops = match rest {
        Rest::Container(name) => {
            let mut docker = Command::new("docker");
            docker.args(["kill", name]);
            docker
        }
        // A group is stopped by its number with a dash before it, and a shell
        // is what has the command for that everywhere.
        Rest::Group => {
            let mut shell = Command::new("sh");
            shell.args(["-c", &format!("kill -KILL -{command}")]);
            shell
        }
    };
    let _ = stops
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
        let asked = asked("one", "image", Board::default(), Written::C, &files::all(C));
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

    /// As a shell takes it: each file has what is its own, to the byte.
    #[cfg(unix)]
    #[test]
    fn a_program_of_some_files_comes_as_one_after_the_other() {
        let code = "#include \"a.h\"\nvoid setup() {}\nvoid loop() { é(); }\n//// file: a.h\n\
                    int a; // ç\n//// file: b.cpp\nint b;";
        let all = files::all(code);
        let script = script(Board::default(), Written::Sketch, &all);
        let (takes, _) = script.split_once(" && { arduino-cli").unwrap();
        let folder = std::env::temp_dir().join(next());
        std::fs::create_dir(&folder).unwrap();
        let mut shell = Command::new("sh");
        shell.args(["-c", takes]).current_dir(&folder);
        let whole = files::whole(&all);
        let (ended, _, said) = within(shell, &whole, Rest::Group, PATIENCE).unwrap();
        assert_eq!(ended, Ended::Well, "{}", String::from_utf8_lossy(&said));
        for file in &all {
            let there = std::fs::read_to_string(folder.join("sketch").join(&file.name)).unwrap();
            assert_eq!(there, file.text, "{}", file.name);
        }
        std::fs::remove_dir_all(&folder).unwrap();
        let many = (0..FILES).map(|n| format!("//// file: f{n}.h\n"));
        let many = compile(Shut::Container, Board::default(), &many.collect::<String>());
        assert!(many.unwrap_err().contains("of 65 files"));
    }

    const C: &str = "int main(void) { for (;;) {} }";
    const SKETCH: &str = "void setup() {}\nvoid loop() {}\n";

    #[test]
    fn a_sketch_is_shut_in_the_same_way() {
        let c = asked("one", "image", Board::default(), Written::C, &files::all(C));
        let sketch = asked(
            "one",
            "image",
            Board::default(),
            Written::Sketch,
            &files::all(SKETCH),
        );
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
        let compile = |code: &str| compile(Shut::Container, Board::default(), code);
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
        // One of more than one file, whose lines are those of the whole.
        let tune = "#include \"pitches.h\"\nvoid setup() { tone(8, NOTE_A4); }\nvoid loop() { \
                    more(); }\n//// file: pitches.h\n#define NOTE_A4 440\nvoid more();\n//// \
                    file: more.cpp\n#include \"pitches.h\"\nvoid more() {}\n";
        compile(tune).unwrap();
        let wrong = compile(&tune.replace("more() {}", "more() { no(); }")).unwrap_err();
        assert!(wrong.contains("sketch.ino:9:15: error: 'no'"), "{wrong}");
        // One that is not there is told with the ones that are.
        let wrong = compile("#include <PubSubClient.h>\nvoid setup() {}\nvoid loop() {}\n");
        let wrong = wrong.unwrap_err();
        assert!(
            wrong.starts_with("There is no library with PubSubClient.h") && wrong.contains("DHT.h"),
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
        for shut in [Shut::Container, Shut::Here] {
            assert!(
                compile(shut, Board::default(), &long)
                    .unwrap_err()
                    .contains("the most")
            );
        }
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
        let rest = Rest::Container(&name);
        let (ended, ..) = within(docker, "", rest, Duration::from_secs(3)).unwrap();
        assert_eq!(ended, Ended::Late);
        assert!(began.elapsed() < Duration::from_secs(20));
        // Not only the command that started it: the container itself is gone,
        // as soon as Docker has cleared what was left of it.
        let left = || {
            let listed = Command::new("docker")
                .args(["ps", "--all", "--quiet", "--filter"])
                .arg(format!("name={name}"))
                .output()
                .unwrap();
            String::from_utf8_lossy(&listed.stdout).trim().to_owned()
        };
        let until = Instant::now() + Duration::from_secs(10);
        while !left().is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(200));
        }
        assert_eq!(left(), "");
    }

    #[test]
    fn what_a_compiler_says_when_it_is_refused_more_is_known() {
        for said in [
            "avr-gcc: fatal error: Killed signal terminated program cc1",
            "cc1: out of memory allocating 346666672 bytes after a total of 9150464 bytes",
            "virtual memory exhausted: Cannot allocate memory",
            "avr-gcc: internal compiler error: File size limit exceeded signal terminated \
             program as",
        ] {
            assert!(is_too_much(said), "{said}");
        }
        assert!(!is_too_much(
            "main.c:1:1: error: unknown type name 'nothing'"
        ));
    }

    #[test]
    fn the_way_to_compile_is_named() {
        assert_eq!(Shut::named("container"), Ok(Shut::Container));
        assert_eq!(Shut::named("here"), Ok(Shut::Here));
        assert!(
            Shut::named("docker")
                .unwrap_err()
                .contains("not \"docker\"")
        );
        // A container is not asked for until there is code to compile.
        assert_eq!(Shut::Container.ready(), Ok(()));
    }

    /// How long a command that is to be late is given, in milliseconds, one
    /// try after the other: short where the computer has time, and longer
    /// where the first was stopped before it did anything.
    #[cfg(target_os = "linux")]
    const LATE: [u64; 4] = [500, 4_000, 16_000, 60_000];

    #[cfg(target_os = "linux")]
    #[test]
    fn all_that_a_late_command_started_is_stopped_with_it() {
        use std::os::unix::process::CommandExt;
        // It starts another, tells its number, and waits for it.
        const SCRIPT: &str = "sleep 600 & echo $! > \"$0\"; wait";
        // On a full computer it is stopped before it started anything: then
        // it has no number to tell, and the next one is given longer.
        let mut started = None;
        for patience in LATE {
            let kept = std::env::temp_dir().join(format!("{}-started", next()));
            let mut shell = Command::new("sh");
            shell.args(["-c", SCRIPT]).arg(&kept).process_group(0);
            let patience = Duration::from_millis(patience);
            let (ended, ..) = within(shell, "", Rest::Group, patience).unwrap();
            assert_eq!(ended, Ended::Late);
            let told = std::fs::read_to_string(&kept).unwrap_or_default();
            let _ = std::fs::remove_file(&kept);
            started = told.trim().parse::<u32>().ok();
            if started.is_some() {
                break;
            }
        }
        let started = started.expect("nothing was started, with a minute to");
        let state = format!("/proc/{started}/stat");
        // Gone, or ended and waiting for whoever takes it away.
        let is_over = || match std::fs::read_to_string(&state) {
            Ok(state) => state
                .rsplit_once(") ")
                .is_some_and(|(_, is)| is.starts_with('Z')),
            Err(_) => true,
        };
        let until = Instant::now() + Duration::from_secs(60);
        while !is_over() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(is_over(), "the process {started} goes on");
    }

    #[cfg(unix)]
    #[test]
    fn what_takes_too_long_or_says_too_much_is_stopped() {
        // No container is called this: there is none to stop.
        const NOBODY: Rest<'static> = Rest::Container("protobench-no-such-container");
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
