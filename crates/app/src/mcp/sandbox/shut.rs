//! Compiling the code of a stranger where there is no Docker to ask: in a
//! process of this server, shut in by the kernel.
//!
//! The compiler runs as whoever runs the server, so what keeps it from the
//! files of the server is not who it is, but what the kernel lets it open:
//! with Landlock, only the compilers to read, and one folder to write in, made
//! for that compile and removed after it. It is given no socket, a limit on
//! its memory, its processor, its files and its time, and it is the first to
//! go when the memory of the server runs out.
//!
//! Three tools of util-linux do it, with nothing asked of the system that a
//! plain user may not ask: `setpriv` (Landlock), `enosys` (no socket) and
//! `prlimit` (the limits). Before a server takes its first caller it is seen
//! that they do it here, and where they do not it does not start.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use super::{Ended, NO_CONTAINER, PATIENCE, Rest, SECONDS, Told, next, script, within};
use protobench_project::Board;

use crate::firmware::{
    Written,
    files::{self, File},
};

/// Bytes of memory each process of a compile may write to: the 384 MB a
/// container has for all of them.
const MEMORY: &str = "402653184";
/// Seconds of a processor each may take: more than the clock gives them all.
const PROCESSOR: &str = "30";
/// Bytes of the longest file one may write.
const FILE: &str = "8388608";
/// Files one may have open.
const OPEN: &str = "256";
/// Compilers a sketch is compiled by at once, and processors arduino-cli
/// itself works on, however many there are: what a compile takes, in memory
/// and in processes, is then the same on every computer.
const AT_ONCE: &str = "2";

/// Folders left by a server that is gone that one compile goes past.
const LEFT: usize = 1024;

/// Where the tools are looked for: only where they may be read.
const PATHS: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
/// What a compile may read and run, where it is there: the system's programs
/// and libraries, and the folder arduino-cli is kept in by `tools/avr-tools`.
const READS: [&str; 7] = [
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib32",
    "/lib64",
    "/opt/arduino",
];
/// What arduino-cli is told by the server's own surroundings, and nothing
/// else of them is told to a compile.
const TOLD: [&str; 3] = [
    "ARDUINO_DIRECTORIES_DATA",
    "ARDUINO_DIRECTORIES_USER",
    "ARDUINO_UPDATER_ENABLE_NOTIFICATION",
];

/// What the first shell does before anything is shut: it says it is the first
/// to be stopped when memory runs out, which nobody is kept from saying of
/// itself, and goes to the folder of the compile.
const FIRST: &str = "{ echo 1000 > /proc/self/oom_score_adj; } 2>/dev/null; \
                     cd \"$1\" && shift && exec \"$@\"";

/// What is run to see that a compile is shut in: it may not read a file
/// beside its folder, and the compiler is there.
const PROBE: &str = "if cat \"$1\" 2>/dev/null; then exit 3; fi; \
                     avr-gcc --version > /dev/null 2>&1 || exit 4; echo shut";

const NOT_SHUT: &str = "--compiler here shuts the compiler in with `setpriv`, `prlimit` and \
    `enosys` of util-linux 2.39 or newer and with `timeout`, on Linux 5.13 or newer with Landlock \
    on, and that did not work on this computer";
const READS_OUTSIDE: &str = "--compiler here did not shut the compiler in on this computer: it \
    read a file outside its folder. Nothing is compiled this way here.";
const NO_AVR_GCC: &str = "--compiler here takes the avr-gcc of this computer, in /usr, and there \
    is none. The image of tools/mcp-host has it, with arduino-cli for sketches.";

/// What a compile may read, and what it is told.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tools {
    /// The folders it reads and runs programs from.
    reads: Vec<String>,
    /// What arduino-cli is told, each by its name.
    told: Vec<(String, String)>,
}

impl Tools {
    /// The ones of this computer.
    fn here() -> Self {
        let told: Vec<(String, String)> = TOLD
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?)))
            .collect();
        // Where arduino-cli keeps its cores and its libraries, when that is
        // somewhere else.
        let kept = told.iter().filter(|(name, _)| name.contains("DIRECTORIES"));
        let reads = READS.iter().map(|folder| (*folder).to_owned());
        let reads = reads.chain(kept.map(|(_, folder)| folder.clone()));
        Self {
            reads: reads.filter(|folder| Path::new(folder).exists()).collect(),
            told,
        }
    }
}

/// What is run for one compile in the folder `scratch`: each program does its
/// part and becomes the next, down to the shell that runs `script` with
/// `args`.
fn asked(scratch: &str, tools: &Tools, script: &str, args: &[&str]) -> Vec<String> {
    let mut asked: Vec<String> = Vec::new();
    let mut add = |words: &[&str]| asked.extend(words.iter().map(|word| (*word).to_owned()));
    add(&["sh", "-c", FIRST, "sh", scratch]);
    // Nothing of what the server was started with: not its token, not where
    // its sessions are.
    add(&["env", "-i", &format!("PATH={PATHS}")]);
    add(&[&format!("HOME={scratch}"), &format!("TMPDIR={scratch}")]);
    // arduino-cli makes this folder when it starts.
    add(&[&format!(
        "ARDUINO_DIRECTORIES_DOWNLOADS={scratch}/downloads"
    )]);
    // arduino-cli is written in Go, which starts a thread for each processor
    // of the computer unless it is told how many to use.
    add(&[&format!("GOMAXPROCS={AT_ONCE}")]);
    for (name, value) in &tools.told {
        add(&[&format!("{name}={value}")]);
    }
    add(&["prlimit", &format!("--data={MEMORY}")]);
    add(&[&format!("--cpu={PROCESSOR}"), &format!("--fsize={FILE}")]);
    add(&[&format!("--nofile={OPEN}"), "--core=0"]);
    // It dies with the server, and gains nothing by what it runs. Of the
    // files of this computer it is let open none but the ones named after.
    add(&["setpriv", "--no-new-privs", "--pdeathsig", "KILL"]);
    add(&["--landlock-access", "fs"]);
    let mut rule = |one: String| add(&["--landlock-rule", &one]);
    for folder in &tools.reads {
        rule(format!("path-beneath:execute,read-file,read-dir:{folder}"));
    }
    // Where the system keeps the list of its libraries, and what a program
    // writes to when it has nothing to say.
    if Path::new("/etc/ld.so.cache").exists() {
        rule("path-beneath:read-file:/etc/ld.so.cache".to_owned());
    }
    rule("path-beneath:read-file,write-file:/dev/null".to_owned());
    // With no access named, all of them: its own folder.
    rule(format!("path-beneath::{scratch}"));
    // No socket, of any kind, by any way of asking for one.
    add(&["enosys", "-s", "socket", "-s", "socketpair"]);
    add(&["-s", "io_uring_setup", "--"]);
    add(&["timeout", "-s", "KILL", SECONDS, "sh", "-c", script, "sh"]);
    add(args);
    asked
}

/// The folder of one compile: made for it, and removed with what is in it
/// when the compile is over, however it ended.
#[derive(Debug)]
struct Scratch(PathBuf);

impl Scratch {
    /// A new one under `root`, that only who runs the server goes into.
    fn new(root: &Path) -> Result<Self, String> {
        let mut maker = std::fs::DirBuilder::new();
        maker.recursive(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            maker.mode(0o700);
        }
        // One that is already there is not this compile's, and is not used:
        // a server that was stopped in the middle of a compile left it, and
        // the one started after it, with the same number, takes the next.
        for _ in 0..LEFT {
            let folder = root.join(next());
            match maker.create(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => {
                    eprintln!("protobench: {}: {error}", folder.display());
                    return Err(NO_CONTAINER.to_owned());
                }
            }
        }
        eprintln!("protobench: {}: too many folders left", root.display());
        Err(NO_CONTAINER.to_owned())
    }

    /// Its name, which is written in what is run.
    fn name(&self) -> Result<&str, String> {
        self.0.to_str().ok_or_else(|| NO_CONTAINER.to_owned())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("protobench: {}: {error}", self.0.display());
        }
    }
}

/// The command that runs `asked`, after `before`: the first of a group of
/// its own, so all it starts can be stopped with it.
fn command(before: &[String], asked: Vec<String>) -> Command {
    let mut words = before.iter().cloned().chain(asked);
    let mut command = Command::new(words.next().unwrap_or_default());
    command.args(words);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
}

/// One compile here: the folder it was in, which is gone, and how it ended.
pub(super) fn compile(
    board: Board,
    all: &[File],
    written: Written,
) -> Result<(PathBuf, Told), String> {
    let script = script(board, written, all);
    let code = files::whole(all);
    compile_in(&[], &std::env::temp_dir(), &Tools::here(), &code, &script)
}

/// A compile in a folder of its own under `root`. `before` is what the whole
/// is run by, which is nothing but in a test.
fn compile_in(
    before: &[String],
    root: &Path,
    tools: &Tools,
    code: &str,
    script: &str,
) -> Result<(PathBuf, Told), String> {
    let scratch = Scratch::new(root)?;
    let jobs = format!("arduino-cli compile --jobs {AT_ONCE} ");
    let script = script.replace("arduino-cli compile ", &jobs);
    let asked = asked(scratch.name()?, tools, &script, &[]);
    let ended = within(command(before, asked), code, Rest::Group, PATIENCE)?;
    Ok((scratch.0.clone(), ended))
}

/// Sees that a compile is shut in on this computer: with the same tools, a
/// process is kept from a file beside its folder, and finds the compiler.
pub(super) fn ready() -> Result<(), String> {
    ready_in(&[], &std::env::temp_dir(), &Tools::here())
}

fn ready_in(before: &[String], root: &Path, tools: &Tools) -> Result<(), String> {
    let scratch = Scratch::new(root)?;
    let outside = root.join(format!("{}-outside", next()));
    std::fs::write(&outside, "outside").map_err(|e| format!("{}: {e}", outside.display()))?;
    let named = outside.to_string_lossy().into_owned();
    let asked = asked(scratch.name()?, tools, PROBE, &[&named]);
    let ended = within(command(before, asked), "", Rest::Group, PATIENCE);
    let _ = std::fs::remove_file(&outside);
    match ended {
        Ok((Ended::Well, wrote, _)) if wrote == b"shut\n" => Ok(()),
        Ok((Ended::With(3), ..)) => Err(READS_OUTSIDE.to_owned()),
        Ok((Ended::With(4), ..)) => Err(NO_AVR_GCC.to_owned()),
        Ok((ended, _, said)) => {
            let how = match ended {
                Ended::With(answer) => format!("it answered {answer}"),
                Ended::Late => format!("it did not end in {} s", PATIENCE.as_secs()),
                Ended::Loud | Ended::Well => "it said what was not asked".to_owned(),
            };
            let said = String::from_utf8_lossy(&said);
            Err(format!("{NOT_SHUT}: {how}. {}", said.trim()))
        }
        Err(_) => Err(format!("{NOT_SHUT}: there is no `sh` to start with")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Tools {
        Tools {
            reads: vec!["/usr".to_owned(), "/opt/arduino".to_owned()],
            told: vec![("ARDUINO_DIRECTORIES_DATA".to_owned(), "/data".to_owned())],
        }
    }

    #[test]
    fn a_compile_here_is_shut_in() {
        let asked = asked("/tmp/one", &tools(), "the script", &[]);
        let has = |words: &[&str]| asked.windows(words.len()).any(|at| at == words);
        // Each part becomes the next, in this order.
        let at = |word: &str| asked.iter().position(|one| one == word).unwrap();
        let order = ["env", "prlimit", "setpriv", "enosys", "timeout"].map(at);
        assert!(order.is_sorted(), "{asked:?}");
        assert_eq!(asked[..5], ["sh", "-c", FIRST, "sh", "/tmp/one"]);
        // It is told nothing the server was told but what is named.
        assert!(has(&["env", "-i"]));
        assert!(has(&["TMPDIR=/tmp/one"]) && has(&["ARDUINO_DIRECTORIES_DATA=/data"]));
        assert!(has(&["GOMAXPROCS=2"]));
        // Memory, processor, files.
        assert!(has(&["--data=402653184"]) && has(&["--cpu=30"]));
        assert!(has(&["--fsize=8388608"]) && has(&["--nofile=256"]) && has(&["--core=0"]));
        assert!(has(&["--no-new-privs"]) && has(&["--pdeathsig", "KILL"]));
        // Every file is shut, and then only these are opened.
        assert!(has(&["--landlock-access", "fs"]));
        let rules: Vec<&str> = asked
            .windows(2)
            .filter(|pair| pair[0] == "--landlock-rule")
            .map(|pair| pair[1].as_str())
            .collect();
        let mut expected = vec![
            "path-beneath:execute,read-file,read-dir:/usr",
            "path-beneath:execute,read-file,read-dir:/opt/arduino",
        ];
        if Path::new("/etc/ld.so.cache").exists() {
            expected.push("path-beneath:read-file:/etc/ld.so.cache");
        }
        expected.push("path-beneath:read-file,write-file:/dev/null");
        expected.push("path-beneath::/tmp/one");
        assert_eq!(rules, expected);
        // No socket.
        assert!(has(&["enosys", "-s", "socket"]) && has(&["-s", "io_uring_setup", "--"]));
        // And the clock, around what runs.
        let end = [
            "timeout",
            "-s",
            "KILL",
            "20",
            "sh",
            "-c",
            "the script",
            "sh",
        ];
        assert_eq!(asked[asked.len() - end.len()..], end);
    }

    #[test]
    fn what_a_compile_reads_is_only_what_is_there() {
        let tools = Tools::here();
        assert!(tools.reads.iter().all(|folder| Path::new(folder).exists()));
        // Never the whole of the computer, or where its secrets are.
        for never in ["/", "/etc", "/home", "/tmp", "/proc", "/var", "/root"] {
            assert!(!tools.reads.iter().any(|folder| folder == never));
        }
    }

    #[test]
    fn the_folder_of_a_compile_is_made_once_and_removed() {
        let root = std::env::temp_dir();
        let scratch = Scratch::new(&root).unwrap();
        let folder = scratch.0.clone();
        assert!(folder.is_dir() && folder.starts_with(&root));
        // One of that name is not made again, or taken over.
        let again = std::fs::DirBuilder::new().create(&folder);
        assert!(again.is_err());
        std::fs::write(folder.join("left"), "by a compile").unwrap();
        drop(scratch);
        assert!(!folder.exists());
    }

    #[test]
    fn the_image_of_the_server_has_the_compilers_line_by_line() {
        // One `docker build` makes the image of tools/mcp-host, so it cannot
        // be made from the image of tools/avr-tools: it has its lines.
        const HOST: &str = include_str!("../../../../../tools/mcp-host/Dockerfile");
        let from = "FROM debian:trixie-slim\n";
        let tools = crate::firmware::Kit::Avr.dockerfile().replace("\r\n", "\n");
        let (_, tools) = tools.split_once(from).unwrap();
        let copied = format!("FROM debian:trixie-slim AS tools\n{tools}\n{from}");
        assert!(
            HOST.replace("\r\n", "\n").contains(&copied),
            "tools/mcp-host/Dockerfile is to have, from `AS tools` to the next FROM, every line \
             of tools/avr-tools/Dockerfile after its FROM: copy them again"
        );
    }

    #[test]
    fn a_folder_a_stopped_server_left_is_gone_past() {
        let root = std::env::temp_dir().join(format!("{}-left", next()));
        std::fs::create_dir(&root).unwrap();
        // The names the compiles after this one would be given, already there
        // with what another left in them.
        let name = next();
        let (stem, count) = name.rsplit_once('-').unwrap();
        let count: u32 = count.parse().unwrap();
        let left: Vec<PathBuf> = (1..=40)
            .map(|more| root.join(format!("{stem}-{}", count + more)))
            .collect();
        for folder in &left {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("left"), "by another").unwrap();
        }
        let scratch = Scratch::new(&root).unwrap();
        assert!(!left.contains(&scratch.0), "{}", scratch.0.display());
        assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 0);
        drop(scratch);
        // What was left is not this compile's to remove.
        assert!(left.iter().all(|folder| folder.join("left").exists()));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_sketch_is_compiled_by_two_at_once() {
        let all = files::all("void setup() {}\nvoid loop() {}\n");
        let script = script(Board::default(), Written::Sketch, &all);
        let jobs = format!("arduino-cli compile --jobs {AT_ONCE} ");
        // What the image names its command is what is looked for.
        assert!(script.contains("{ arduino-cli compile --fqbn"), "{script}");
        assert!(
            script
                .replace("arduino-cli compile ", &jobs)
                .contains("--jobs 2 --fqbn")
        );
    }

    /// A folder of a test, and the compiler shut in as on a server, in a
    /// container made as the server's own is: nothing written but that
    /// folder, nothing it may ask the kernel for, and not as root.
    #[cfg(unix)]
    fn image(name: &str) -> (PathBuf, Vec<String>, Tools) {
        use std::os::unix::fs::MetadataExt;
        let root = std::env::temp_dir().join(format!("protobench-shut-{name}-{}", next()));
        std::fs::create_dir_all(&root).unwrap();
        let owner = std::fs::metadata(&root).unwrap();
        let user = format!("{}:{}", owner.uid(), owner.gid());
        let volume = format!("{0}:{0}", root.display());
        let image = crate::firmware::Kit::Avr.image();
        let before = [
            "docker",
            "run",
            "--rm",
            "--interactive",
            "--pull",
            "never",
            "--network",
            "none",
            "--read-only",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--user",
            &user,
            "--volume",
            &volume,
            &image,
        ];
        let tools = Tools {
            reads: vec!["/usr".to_owned(), "/opt/arduino".to_owned()],
            told: vec![
                (TOLD[0].to_owned(), "/opt/arduino/data".to_owned()),
                (TOLD[1].to_owned(), "/opt/arduino/user".to_owned()),
                (TOLD[2].to_owned(), "false".to_owned()),
            ],
        };
        (root, before.map(str::to_owned).to_vec(), tools)
    }

    /// What a compile answered, as text: its program, or what it said.
    #[cfg(unix)]
    fn compiled(before: &[String], root: &Path, tools: &Tools, code: &str) -> (Ended, String) {
        let written = Written::of(code);
        let (folder, (ended, wrote, said)) = compile_in(
            before,
            root,
            tools,
            &files::whole(&files::all(code)),
            &script(Board::default(), written, &files::all(code)),
        )
        .unwrap();
        assert!(!folder.exists(), "{} was left", folder.display());
        let text = if ended == Ended::Well { wrote } else { said };
        (ended, String::from_utf8_lossy(&text).into_owned())
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "needs Docker, and the container of tools/avr-tools"]
    fn a_stranger_has_plain_c_and_a_sketch_compiled_here() {
        let (root, before, tools) = image("compiles");
        ready_in(&before, &root, &tools).unwrap();
        let c = "#include <avr/io.h>\nint main(void) { DDRB = 1 << PB5; for (;;) {} }\n";
        let (ended, hex) = compiled(&before, &root, &tools, c);
        assert!(ended == Ended::Well && hex.contains(":00000001FF"), "{hex}");
        let sketch = "#include <Servo.h>\nServo arm;\nvoid setup() { arm.attach(9); \
                      Serial.begin(9600); }\nvoid loop() { Serial.println(millis()); }\n";
        let (ended, hex) = compiled(&before, &root, &tools, sketch);
        assert!(ended == Ended::Well && hex.contains(":00000001FF"), "{hex}");
        // The libraries that take the most to compile, inside the same limits.
        for with in ["U8g2", "FastLED", "Adafruit SSD1306 and GFX"] {
            let heavy = crate::sketches::SKETCHES
                .iter()
                .find(|sketch| sketch.with == with);
            let (ended, hex) = compiled(&before, &root, &tools, heavy.unwrap().code);
            assert!(
                ended == Ended::Well && hex.contains(":00000001FF"),
                "{with}: {hex}"
            );
        }
        // Nothing is left of any of them.
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "needs Docker, and the container of tools/avr-tools"]
    fn what_a_stranger_writes_reads_nothing_of_this_computer() {
        const SECRET: &str = "what-another-session-keeps";
        let (root, before, tools) = image("reads");
        // What another session keeps, where whoever runs the server reads it.
        let other = root.join("other");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(
            other.join("secret.h"),
            format!("#define KEPT \"{SECRET}\"\n"),
        )
        .unwrap();
        let kept = other.join("secret.h").display().to_string();
        let main = "int main(void) { return 0; }\n";
        let hostile = [
            format!("#include \"{kept}\"\n{main}"),
            // From its own folder, by the folder above.
            format!("#include \"../other/secret.h\"\n{main}"),
            // By the assembler, which reads files of its own accord.
            format!("__asm__(\".incbin \\\"{kept}\\\"\");\n{main}"),
            format!("#include \"{kept}\"\nvoid setup() {{}}\nvoid loop() {{}}\n"),
            format!("#include \"/etc/passwd\"\n{main}"),
            format!("#include \"/etc/hostname\"\n{main}"),
            // The surroundings of the first process, where a token would be.
            format!("#include \"/proc/1/environ\"\n{main}"),
            // No end to it, and nothing to read it into.
            format!("#include \"/dev/zero\"\n{main}"),
            format!("#include \"/dev/urandom\"\n{main}"),
        ];
        for code in &hostile {
            let began = std::time::Instant::now();
            let (ended, said) = compiled(&before, &root, &tools, code);
            assert!(
                matches!(ended, Ended::With(1..=4)),
                "{code}: {ended:?} {said}"
            );
            let refused = said.contains("Permission denied") || said.contains("file not found");
            assert!(refused, "{code}: {said}");
            assert!(
                !said.contains(SECRET) && !said.contains("root:"),
                "{code}: {said}"
            );
            assert!(began.elapsed().as_secs() < 15, "{code}");
        }
        // And nothing was written beside its own folder, which is gone.
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "needs Docker, and the container of tools/avr-tools"]
    fn what_asks_for_too_much_is_stopped_here() {
        let (root, before, tools) = image("bombs");
        // A thousand million numbers from four lines.
        let bomb = "#define A(x) x x x x x x x x x x\n\
                    #define B(x) A(A(A(A(A(A(A(A(A(x)))))))))\nint a = B(1 +) 1;\n";
        let c = format!("{bomb}int main(void) {{ return 0; }}\n");
        let sketch = format!("{bomb}void setup() {{}}\nvoid loop() {{}}\n");
        // A file of two thousand million bytes.
        let long = "__asm__(\".fill 2000000000, 1, 65\");\nint main(void) { return 0; }\n";
        for code in [c.as_str(), sketch.as_str(), long] {
            let began = std::time::Instant::now();
            let (ended, said) = compiled(&before, &root, &tools, code);
            assert!(ended != Ended::Well, "{code}");
            assert!(
                ended == Ended::Late || super::super::is_too_much(&said),
                "{code}: {said}"
            );
            assert!(began.elapsed() < PATIENCE + std::time::Duration::from_secs(10));
        }
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "needs Docker, and the container of tools/avr-tools"]
    fn what_is_shut_in_reaches_no_network_and_no_other_folder() {
        let (root, before, tools) = image("reaches");
        std::fs::write(root.join("beside"), "beside").unwrap();
        let beside = root.join("beside").display().to_string();
        let scratch = Scratch::new(&root).unwrap();
        // Each line says what it could do, and should say none of it.
        let script = "bash -c 'echo > /dev/tcp/127.0.0.1/9' 2>&1 | grep -c 'socket: Function not \
                      implemented'; \
                      cat \"$1\" 2>/dev/null && echo READ; \
                      echo more > \"$1\" 2>/dev/null && echo WROTE; \
                      ls / > /dev/null 2>&1 && echo LISTED; \
                      echo mine > mine && cat mine";
        let asked = asked(scratch.name().unwrap(), &tools, script, &[&beside]);
        let run = within(command(&before, asked), "", Rest::Group, PATIENCE);
        let (ended, wrote, said) = run.unwrap();
        let said = String::from_utf8_lossy(&said);
        assert_eq!(ended, Ended::Well, "{said}");
        // It is given no socket to call with, and does only what is in its
        // own folder.
        assert_eq!(String::from_utf8_lossy(&wrote), "1\nmine\n", "{said}");
        assert_eq!(
            std::fs::read_to_string(root.join("beside")).unwrap(),
            "beside"
        );
        drop(scratch);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
