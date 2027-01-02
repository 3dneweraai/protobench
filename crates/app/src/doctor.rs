//! `protobench doctor`: whether what an assistant needs is on this computer,
//! told in plain words, with what to do about what is missing.

use std::fmt::Write as _;

use protobench_project::Board;
use protobench_view::Gpu;

use crate::{
    firmware::{self, Compiler, Kit},
    libraries::{self, Library, There},
    toolchain::{self, Package},
};

const HELP: &str = "\
protobench doctor [--fix] [--docker | --esp32]
    Tells whether what an assistant needs is on this computer: a compiler for
    firmware, something to draw the window with, and the GitHub account that
    is connected. It ends in failure when firmware cannot be compiled.

    --fix       With no compiler here, gets one: avr-gcc as Arduino builds it,
                into a folder of yours. It asks for no password.
    --docker    With --fix, makes the container that has a compiler instead.
    --esp32     With --fix, makes the container that compiles for an ESP32. It
                fetches about 1 GB.
";

/// The smallest program that needs all of a compiler: its own headers, and
/// the ones of avr-libc.
const PROGRAM: &str = "#include <avr/io.h>\n\
    int main(void) { DDRB |= 1 << PB5; for (;;) { PORTB ^= 1 << PB5; } }\n";

/// How to hand the bench to an assistant.
const GIVE: &str = "claude mcp add protobench -- protobench mcp";

/// What was found on this computer.
#[derive(Debug, Clone)]
struct Facts {
    /// The compiler that made a program, or why none did.
    firmware: Result<Compiler, Trouble>,
    /// The arduino-cli that compiles sketches and the libraries it has, or
    /// what it said when asked. Nothing when there is none.
    sketches: Option<(Compiler, Result<Vec<There>, String>)>,
    /// What compiles sketches for an ESP32, when something does.
    espressif: Option<Compiler>,
    /// The compiler `--fix` would get for this computer, if there is one.
    package: Option<Package>,
    /// Where it would be kept.
    folder: Option<String>,
    /// Whether Docker runs here.
    docker: bool,
    /// What draws here, or why nothing does.
    gpu: Result<Gpu, String>,
    /// Whose GitHub account is connected.
    account: Option<String>,
}

/// Why firmware cannot be compiled here.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Trouble {
    /// There is no compiler.
    Missing,
    /// There is one, and it made no program: what it said.
    Broken(Compiler, String),
}

/// Runs the command, tells what it found, and answers whether firmware can
/// be compiled here.
pub fn doctor(args: impl Iterator<Item = String>) -> Result<bool, String> {
    let (mut fix, mut container) = (false, None);
    for arg in args {
        match arg.as_str() {
            "--fix" => fix = true,
            "--docker" => container = Some(Kit::Avr),
            "--esp32" => container = Some(Kit::Espressif),
            "--help" | "-h" => {
                print!("{HELP}");
                return Ok(true);
            }
            _ => return Err(format!("doctor has no option called {arg}")),
        }
    }
    if container.is_some() && !fix {
        return Err("--docker and --esp32 go with --fix".to_owned());
    }
    if fix && let Err(error) = mend(container) {
        println!("No compiler was got: {error}\n");
    }
    let facts = look();
    print!("{}", report(&facts));
    Ok(facts.firmware.is_ok())
}

/// Gets a compiler, when there is none that works, and says what it does.
fn mend(container: Option<Kit>) -> Result<(), String> {
    if let Some(kit) = container {
        let image = kit.image();
        println!("Making the image {image} with Docker. This takes minutes.");
        toolchain::build_image(kit, &image)?;
        println!("Made.\n");
        return Ok(());
    }
    if firmware::compile(Board::default(), PROGRAM).is_ok() {
        println!("There is a compiler here already: nothing to get.\n");
        return Ok(());
    }
    let package = toolchain::package().ok_or(
        "Arduino builds no avr-gcc for this kind of computer, so there is none to get. \
         `protobench doctor --fix --docker` makes a container that has one.",
    )?;
    let folder = toolchain::folder().ok_or("this computer names no folder to keep it in")?;
    println!(
        "Getting avr-gcc {} as Arduino builds it: {} MB from {}, into {}.",
        toolchain::VERSION,
        package.megabytes(),
        toolchain::FROM,
        folder.display()
    );
    toolchain::fetch(toolchain::FROM, &package, &folder)?;
    println!("Got it.\n");
    Ok(())
}

/// Looks at this computer.
fn look() -> Facts {
    let firmware = match firmware::compiler("avr-gcc", Kit::Avr) {
        Err(_) => Err(Trouble::Missing),
        Ok(compiler) => match firmware::compile(Board::default(), PROGRAM) {
            Ok(_) => Ok(compiler),
            Err(said) => Err(Trouble::Broken(compiler, said)),
        },
    };
    Facts {
        firmware,
        sketches: firmware::compiler("arduino-cli", Kit::Avr)
            .ok()
            .map(|cli| (cli, firmware::libraries(Kit::Avr))),
        espressif: firmware::compiler("arduino-cli", Kit::Espressif)
            .ok()
            .filter(|cli| !matches!(cli, Compiler::Named(_))),
        package: toolchain::package(),
        folder: toolchain::folder().map(|folder| folder.display().to_string()),
        docker: firmware::works("docker", &["version"]),
        gpu: protobench_view::gpu(),
        account: protobench_publish::native::kept_account().map(|account| account.login),
    }
}

/// A compiler by where it is.
fn called(compiler: &Compiler) -> String {
    match compiler {
        Compiler::Named(gcc) => format!("The compiler PROTOBENCH_AVR_GCC names, {gcc},"),
        Compiler::OnPath => "avr-gcc, on the path,".to_owned(),
        Compiler::Own(programs) => {
            format!("Protobench's own avr-gcc, in {},", programs.display())
        }
        Compiler::Docker(image) => format!("avr-gcc in a container of the image {image}"),
    }
}

/// What is said of sketches: what compiles them, and the libraries there are.
fn sketches(facts: &Facts) -> String {
    const MAKE: &str = "protobench doctor --fix --docker";
    let Some((cli, there)) = &facts.sketches else {
        let docker = if facts.docker {
            ""
        } else {
            " Once Docker is here,"
        };
        return format!(
            "Sketches: not here. There is no arduino-cli on this computer, so firmware is in plain \
             C.{docker} `{MAKE}` makes a container that has it, with the libraries most sketches \
             use.\n"
        );
    };
    let called = match cli {
        Compiler::Named(cli) => format!("the arduino-cli PROTOBENCH_ARDUINO_CLI names, {cli}"),
        Compiler::Docker(image) => format!("arduino-cli in a container of the image {image}"),
        Compiler::OnPath | Compiler::Own(_) => "arduino-cli, on the path".to_owned(),
    };
    let is_docker = matches!(cli, Compiler::Docker(_));
    let there = match there {
        Ok(there) => there,
        Err(said) => {
            let mut text = format!("Sketches: NOT READY. This is what {called} says:\n");
            for line in said.lines() {
                let _ = writeln!(text, "    {line}");
            }
            if is_docker {
                let _ = writeln!(
                    text,
                    "  A container made by an older Protobench has none: `{MAKE}` makes it again."
                );
            }
            return text;
        }
    };
    let headers = libraries::headers(there);
    let mut text = if headers.is_empty() {
        format!("Sketches: ready, with no libraries, by {called}.\n")
    } else {
        format!(
            "Sketches: ready, by {called}. Its libraries, by what a sketch includes: {}.\n",
            headers.join(", ")
        )
    };
    let lacking = libraries::lacking(there, Kit::Avr);
    if !lacking.is_empty() {
        let names: Vec<&str> = lacking.iter().map(Library::name).collect();
        let how = if is_docker {
            MAKE.to_owned()
        } else {
            libraries::how_to_get(&lacking)
        };
        let _ = writeln!(
            text,
            "  Not there, of the ones Protobench knows: {}. To have them, run:\n      {how}",
            names.join(", ")
        );
    }
    text
}

/// What to do on a computer with no compiler.
fn advice(facts: &Facts) -> String {
    if let Some(package) = &facts.package {
        let folder = facts.folder.as_deref().unwrap_or("a folder of yours");
        return format!(
            "  To get one, run:\n      protobench doctor --fix\n  It fetches avr-gcc {} as \
             Arduino builds it, {} MB, into {folder}. Nothing else is installed and no \
             password is asked for.\n",
            toolchain::VERSION,
            package.megabytes()
        );
    }
    if facts.docker {
        return "  Docker is here. To make a container that has one, run:\n      protobench \
                doctor --fix --docker\n"
            .to_owned();
    }
    "  Install avr-gcc and avr-libc (Debian and Ubuntu: `sudo apt install gcc-avr avr-libc`), \
     or Docker and then run `protobench doctor --fix --docker`.\n"
        .to_owned()
}

/// What was found, as it is told to a person.
fn report(facts: &Facts) -> String {
    let mut text = format!("protobench {}\n\n", env!("CARGO_PKG_VERSION"));
    match &facts.firmware {
        Ok(compiler) => {
            let _ = writeln!(
                text,
                "Firmware: ready. {} compiled a test program.",
                called(compiler)
            );
        }
        Err(Trouble::Missing) => {
            text += "Firmware: NOT READY. There is no avr-gcc on this computer, so an \
                     assistant cannot compile what it writes.\n";
            text += &advice(facts);
        }
        Err(Trouble::Broken(compiler, said)) => {
            let _ = writeln!(
                text,
                "Firmware: NOT READY. {} did not compile a test program:",
                called(compiler)
            );
            for line in said.lines() {
                let _ = writeln!(text, "    {line}");
            }
            if matches!(compiler, Compiler::Own(_))
                && cfg!(all(target_os = "macos", target_arch = "aarch64"))
            {
                text += "  It is built for Intel, and runs here with Rosetta: \
                         `softwareupdate --install-rosetta` installs it.\n";
            }
            if matches!(compiler, Compiler::Docker(_)) {
                text += "  Is Docker running?\n";
            }
        }
    }
    text += &sketches(facts);
    if let Some(cli) = &facts.espressif {
        let cli = match cli {
            Compiler::Docker(image) => format!("a container of the image {image}"),
            _ => "arduino-cli, on the path".to_owned(),
        };
        let _ = writeln!(text, "Sketches for an ESP32: ready, by {cli}.");
    }
    match &facts.gpu {
        Ok(gpu) if gpu.software => {
            let _ = writeln!(
                text,
                "Window: ready, and slow. It is drawn by the processor ({}, {}), for want \
                 of a graphics card with a driver.",
                gpu.name, gpu.backend
            );
        }
        Ok(gpu) => {
            let _ = writeln!(
                text,
                "Window: ready. It is drawn by {} ({}).",
                gpu.name, gpu.backend
            );
        }
        Err(why) => {
            // The first of what it says is why; the rest is what it tried.
            let why = why.split(';').next().unwrap_or(why);
            let _ = writeln!(
                text,
                "Window: not here. Nothing on this computer draws in 3D ({why}), so the \
                 window does not open and `run` returns no picture. An assistant can still \
                 build and test."
            );
        }
    }
    match &facts.account {
        Some(login) => {
            let _ = writeln!(text, "GitHub: connected as {login}.");
        }
        None => {
            text += "GitHub: no account connected. The window asks for one when it opens, to \
                     keep your projects; an assistant needs none.\n";
        }
    }
    if facts.firmware.is_ok() {
        let _ = write!(
            text,
            "\nAn assistant can build and test here. To give it the bench:\n    {GIVE}\n"
        );
    } else {
        let _ = write!(
            text,
            "\nOnce firmware compiles, give the bench to an assistant:\n    {GIVE}\n"
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A computer with everything.
    fn whole() -> Facts {
        Facts {
            firmware: Ok(Compiler::OnPath),
            sketches: Some((Compiler::OnPath, Ok(libraries::in_the_container(Kit::Avr)))),
            espressif: None,
            package: toolchain::package(),
            folder: Some("/home/ada/.local/share/protobench".to_owned()),
            docker: true,
            gpu: Ok(Gpu {
                name: "A graphics card".to_owned(),
                backend: "Vulkan".to_owned(),
                software: false,
            }),
            account: Some("ada".to_owned()),
        }
    }

    #[test]
    fn with_everything_there_it_says_so_and_how_to_give_it_to_an_assistant() {
        let text = report(&whole());
        let version = concat!("protobench ", env!("CARGO_PKG_VERSION"), "\n");
        assert!(text.starts_with(version), "{text}");
        for line in [
            "Firmware: ready. avr-gcc, on the path, compiled a test program.\n",
            "Sketches: ready, by arduino-cli, on the path. Its libraries, by what a sketch \
             includes: AccelStepper.h, ",
            "Window: ready. It is drawn by A graphics card (Vulkan).\n",
            "GitHub: connected as ada.\n",
            "    claude mcp add protobench -- protobench mcp\n",
        ] {
            assert!(text.contains(line), "{line:?} is not in:\n{text}");
        }
        assert!(!text.contains("NOT READY"), "{text}");
    }

    #[test]
    fn with_no_compiler_it_says_the_one_thing_to_run() {
        let package = Package {
            file: "avr-gcc.tar.bz2",
            bytes: 37_630_618,
            sha256: "",
        };
        let mut facts = Facts {
            firmware: Err(Trouble::Missing),
            package: Some(package),
            ..whole()
        };
        let text = report(&facts);
        assert!(text.contains("Firmware: NOT READY."), "{text}");
        assert!(text.contains("\n      protobench doctor --fix\n"), "{text}");
        assert!(
            text.contains("38 MB, into /home/ada/.local/share/protobench."),
            "{text}"
        );

        // Where Arduino builds none, the container is the way, if Docker is
        // there to make it.
        facts.package = None;
        let text = report(&facts);
        assert!(text.contains("doctor --fix --docker\n"), "{text}");
        facts.docker = false;
        let text = report(&facts);
        assert!(text.contains("sudo apt install gcc-avr avr-libc"), "{text}");
    }

    #[test]
    fn the_libraries_that_are_not_there_are_told_with_how_to_get_them() {
        let mut there = libraries::in_the_container(Kit::Avr);
        assert!(!sketches(&whole()).contains("Not there"));
        there.retain(|one| !["DHT.h", "Keypad.h"].contains(&one.header.as_str()));
        let image = Compiler::Docker("protobench-avr-tools".to_owned());
        let mut facts = Facts {
            sketches: Some((image, Ok(there.clone()))),
            ..whole()
        };
        let text = sketches(&facts);
        assert!(
            text.contains("knows: DHT sensor library, Keypad. To have them, run:\n")
                && text.ends_with("\n      protobench doctor --fix --docker\n"),
            "{text}"
        );
        facts.sketches = Some((Compiler::OnPath, Ok(there)));
        let text = sketches(&facts);
        assert!(
            text.contains("arduino-cli lib install \"DHT sensor library@1.4.7\" \"Keypad@"),
            "{text}"
        );
        // With none at all, firmware is still written in C.
        facts.sketches = None;
        let text = sketches(&facts);
        assert!(text.starts_with("Sketches: not here."), "{text}");
        assert!(!report(&facts).contains("NOT READY"));
    }

    #[test]
    fn a_compiler_that_makes_nothing_is_told_with_what_it_said() {
        let own = Compiler::Own(PathBuf::from("/own/bin"));
        let said = "main.c:1:10: fatal error: avr/io.h: No such file or directory".to_owned();
        let facts = Facts {
            firmware: Err(Trouble::Broken(own, said)),
            ..whole()
        };
        let text = report(&facts);
        assert!(
            text.contains(
                "NOT READY. Protobench's own avr-gcc, in /own/bin, did not compile a test \
                 program:\n    main.c:1:10: fatal error"
            ),
            "{text}"
        );
        assert!(!text.contains("doctor --fix\n"), "{text}");
    }

    #[test]
    fn a_window_that_cannot_open_and_no_account_stop_no_assistant() {
        let facts = Facts {
            gpu: Err("no adapter; vulkan could not be loaded".to_owned()),
            account: None,
            ..whole()
        };
        let text = report(&facts);
        assert!(
            text.contains("Window: not here.") && text.contains("(no adapter)"),
            "{text}"
        );
        assert!(text.contains("GitHub: no account connected."), "{text}");
        assert!(
            text.contains("An assistant can build and test here."),
            "{text}"
        );

        let mut facts = whole();
        facts.gpu = Ok(Gpu {
            name: "llvmpipe".to_owned(),
            backend: "Vulkan".to_owned(),
            software: true,
        });
        let text = report(&facts);
        assert!(text.contains("Window: ready, and slow."), "{text}");
    }
}
