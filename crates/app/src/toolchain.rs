//! A compiler of Protobench's own, for a computer that has none: the avr-gcc
//! Arduino builds, fetched once into a folder of the person's, with no
//! password asked for. Or the container that has one, made from the
//! Dockerfile that comes with Protobench.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::firmware::Kit;

/// Where Arduino keeps the tools it builds.
pub(crate) const FROM: &str = "https://downloads.arduino.cc/tools";

/// The avr-gcc that is fetched, by what it calls itself.
pub(crate) const VERSION: &str = "7.3.0";

/// A compiler as Arduino packs it for one kind of computer. It comes with
/// avr-libc and with the tools named after it, such as avr-objcopy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Package {
    /// The name of its file.
    pub(crate) file: &'static str,
    /// How much there is to fetch.
    pub(crate) bytes: u64,
    /// The SHA-256 Arduino's index of packages gives for it, which the file
    /// that arrives has to have.
    pub(crate) sha256: &'static str,
}

impl Package {
    /// Its size as a person says it.
    pub(crate) fn megabytes(&self) -> u64 {
        self.bytes.div_ceil(1_000_000)
    }
}

/// The one for this computer, if Arduino builds one for it: avr-gcc
/// 7.3.0-atmel3.6.1-arduino7, the one its own boards are built with.
pub(crate) fn package() -> Option<Package> {
    let (file, bytes, sha256) = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        (
            "avr-gcc-7.3.0-atmel3.6.1-arduino7-x86_64-pc-linux-gnu.tar.bz2",
            37_630_618,
            "bd8c37f6952a2130ac9ee32c53f6a660feb79bee8353c8e289eb60fdcefed91e",
        )
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        (
            "avr-gcc-7.3.0-atmel3.6.1-arduino7-aarch64-pc-linux-gnu.tar.bz2",
            38_045_723,
            "03d322b9df6da17289e9e7c6233c34a8535d9c645c19efc772ba19e56914f339",
        )
    } else if cfg!(target_os = "macos") {
        // Built for Intel alone: Apple silicon runs it with Rosetta.
        (
            "avr-gcc-7.3.0-atmel3.6.1-arduino7-x86_64-apple-darwin14.tar.bz2",
            36_684_546,
            "f6ed2346953fcf88df223469088633eb86de997fa27ece117fd1ef170d69c1f8",
        )
    } else if cfg!(all(
        windows,
        any(target_arch = "x86_64", target_arch = "aarch64")
    )) {
        // Built for 32 bits, which every Windows runs.
        (
            "avr-gcc-7.3.0-atmel3.6.1-arduino7-i686-w64-mingw32.zip",
            52_519_412,
            "a54f64755fff4cb792a1495e5defdd789902a2a3503982e81b898299cf39800e",
        )
    } else {
        return None;
    };
    Some(Package {
        file,
        bytes,
        sha256,
    })
}

/// The folder the system gives a person's programs and data, and
/// Protobench's in it.
pub(crate) fn folder() -> Option<PathBuf> {
    let named = |name: &str| {
        let value = std::env::var_os(name).filter(|value| !value.is_empty());
        value.map(PathBuf::from)
    };
    let data = if cfg!(windows) {
        named("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        named("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        named("XDG_DATA_HOME").or_else(|| named("HOME").map(|home| home.join(".local/share")))
    };
    data.map(|data| data.join("protobench"))
}

/// The programs of the compiler that was fetched to this computer, if one
/// was: the folder they are in.
pub(crate) fn kept() -> Option<PathBuf> {
    kept_in(&folder()?)
}

fn kept_in(folder: &Path) -> Option<PathBuf> {
    let programs = folder.join("avr-gcc").join("bin");
    let gcc = programs.join(format!("avr-gcc{}", std::env::consts::EXE_SUFFIX));
    gcc.is_file().then_some(programs)
}

/// Fetches a compiler from where they are kept into a folder, and answers
/// where its programs are. A file that is not the one expected is thrown
/// away, and what was in the folder before stays as it was.
pub(crate) fn fetch(from: &str, package: &Package, folder: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let archive = folder.join(package.file);
    let unpacked = folder.join("avr-gcc.part");
    let done = install(from, package, folder, &archive, &unpacked);
    // Neither is kept: only what was unpacked whole, in its place.
    let _ = std::fs::remove_file(&archive);
    let _ = std::fs::remove_dir_all(&unpacked);
    done
}

/// Does it, by way of an archive and a folder that are both removed after.
fn install(
    from: &str,
    package: &Package,
    folder: &Path,
    archive: &Path,
    unpacked: &Path,
) -> Result<PathBuf, String> {
    let told = |error: std::io::Error| format!("{}: {error}", folder.display());
    let url = format!("{}/{}", from.trim_end_matches('/'), package.file);
    let sum = protobench_publish::native::download(&url, archive)?;
    if sum != package.sha256 {
        return Err(format!(
            "{url} is not the file that was expected: its SHA-256 is {sum}, and not {}. \
             Nothing was installed.",
            package.sha256
        ));
    }
    let _ = std::fs::remove_dir_all(unpacked);
    std::fs::create_dir_all(unpacked).map_err(told)?;
    unpack(archive, unpacked)?;
    // Everything in it is in one folder, `avr`.
    let home = folder.join("avr-gcc");
    if home.exists() {
        std::fs::remove_dir_all(&home).map_err(told)?;
    }
    std::fs::rename(unpacked.join("avr"), &home).map_err(told)?;
    kept_in(folder).ok_or_else(|| format!("{url} has no avr-gcc in it"))
}

/// Unpacks an archive into a folder with the `tar` of the system, which
/// every one of them has: it reads `.tar.bz2`, and on Windows `.zip` too.
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    // On Windows the one of the system, and not one that came with another
    // program and reads no `.zip`.
    let system = std::env::var_os("SystemRoot")
        .filter(|_| cfg!(windows))
        .map(|root| PathBuf::from(root).join("System32").join("tar.exe"));
    let tar = system.unwrap_or_else(|| PathBuf::from("tar"));
    let output = Command::new(&tar)
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{} is needed to unpack the compiler: {e}", tar.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let hint = if said.contains("bzip2") {
        " (`tar` needs `bzip2` for this: install it and try again)"
    } else {
        ""
    };
    Err(format!(
        "the compiler could not be unpacked{hint}: {}",
        said.trim()
    ))
}

/// Makes the image that has these tools, with Docker, from the Dockerfile
/// that comes with Protobench. What Docker says goes to the person, as it
/// says it: this takes minutes.
pub(crate) fn build_image(kit: Kit, image: &str) -> Result<(), String> {
    let mut docker = Command::new("docker")
        .args(["build", "-t", image, "-"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Docker is not on this computer, or does not run: {e}"))?;
    let wrote = match docker.stdin.take() {
        // Dropped at the end of this, which is how Docker knows it is whole.
        Some(mut to) => to.write_all(kit.dockerfile().as_bytes()),
        None => Ok(()),
    };
    let status = docker.wait().map_err(|e| format!("docker: {e}"))?;
    if status.success() && wrote.is_ok() {
        Ok(())
    } else {
        Err(format!("Docker did not make the image {image}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(
        all(target_os = "linux", target_arch = "x86_64"),
        target_os = "macos",
        all(windows, target_arch = "x86_64")
    ))]
    #[test]
    fn there_is_a_compiler_to_fetch_for_every_computer_with_a_release() {
        let package = package().expect("Arduino builds avr-gcc for this computer");
        assert!(package.file.starts_with("avr-gcc-7.3.0-"));
        assert_eq!(package.sha256.len(), 64);
        assert!((30..60).contains(&package.megabytes()));
    }

    #[test]
    fn the_container_is_made_from_the_dockerfile_alone() {
        // It is given to Docker with no folder beside it, so it may copy
        // nothing from one.
        let copies = |line: &str| line.starts_with("COPY") || line.starts_with("ADD");
        for (kit, with) in [(Kit::Avr, "gcc-avr"), (Kit::Espressif, "esp32:esp32@")] {
            let made = kit.dockerfile();
            assert!(made.contains(with), "{kit:?}");
            assert!(!made.lines().any(|line| copies(line.trim_start())));
        }
    }

    #[cfg(unix)]
    mod fetched {
        use std::{
            io::{BufRead as _, BufReader, Write as _},
            os::unix::fs::PermissionsExt as _,
            path::{Path, PathBuf},
            process::Command,
        };

        use super::super::{Package, fetch, kept_in};

        /// A folder of this test's own, empty.
        fn scratch(name: &str) -> PathBuf {
            let name = format!("protobench-toolchain-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            folder
        }

        /// A compiler packed as Arduino packs it, that only says its name.
        fn archive(folder: &Path, says: &str) -> Vec<u8> {
            let programs = folder.join("avr/bin");
            std::fs::create_dir_all(&programs).unwrap();
            let gcc = programs.join("avr-gcc");
            std::fs::write(&gcc, format!("#!/bin/sh\necho {says}\n")).unwrap();
            std::fs::set_permissions(&gcc, std::fs::Permissions::from_mode(0o755)).unwrap();
            let packed = folder.join("packed.tar.bz2");
            let tar = Command::new("tar")
                .arg("-cjf")
                .arg(&packed)
                .arg("-C")
                .arg(folder)
                .arg("avr")
                .status()
                .unwrap();
            assert!(tar.success());
            std::fs::read(packed).unwrap()
        }

        /// A server on this machine that answers every request with these
        /// bytes.
        fn server(body: Vec<u8>) -> String {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/tools/", listener.local_addr().unwrap());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap() > 2 {
                        line.clear();
                    }
                    let head = "HTTP/1.1 200 OK\r\nConnection: close\r\n";
                    write!(stream, "{head}Content-Length: {}\r\n\r\n", body.len()).unwrap();
                    stream.write_all(&body).unwrap();
                }
            });
            url
        }

        fn says(programs: &Path) -> String {
            let output = Command::new(programs.join("avr-gcc")).output().unwrap();
            String::from_utf8(output.stdout).unwrap()
        }

        #[test]
        fn a_compiler_is_fetched_checked_and_unpacked_in_its_place() {
            let folder = scratch("fetched");
            let body = archive(&scratch("packed"), "first");
            let sha256 = protobench_publish::native::sha256(&body).leak();
            let package = Package {
                file: "avr-gcc.tar.bz2",
                bytes: body.len() as u64,
                sha256,
            };
            assert_eq!(kept_in(&folder), None);
            let programs = fetch(&server(body), &package, &folder).unwrap();
            assert_eq!(programs, folder.join("avr-gcc/bin"));
            assert_eq!(kept_in(&folder), Some(programs.clone()));
            assert_eq!(says(&programs), "first\n");
            // Nothing else is left there.
            let left = std::fs::read_dir(&folder).unwrap().count();
            assert_eq!(left, 1);

            // Fetched again, the new one takes its place.
            let body = archive(&scratch("packed-again"), "second");
            let sha256 = protobench_publish::native::sha256(&body).leak();
            let package = Package { sha256, ..package };
            let programs = fetch(&server(body), &package, &folder).unwrap();
            assert_eq!(says(&programs), "second\n");
        }

        #[test]
        fn a_file_that_is_not_the_one_expected_is_not_installed() {
            let folder = scratch("tampered");
            let body = archive(&scratch("packed-tampered"), "other");
            let package = Package {
                file: "avr-gcc.tar.bz2",
                bytes: body.len() as u64,
                sha256: "bd8c37f6952a2130ac9ee32c53f6a660feb79bee8353c8e289eb60fdcefed91e",
            };
            let error = fetch(&server(body), &package, &folder).unwrap_err();
            assert!(error.contains("not the file that was expected"), "{error}");
            assert_eq!(kept_in(&folder), None);
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        }
    }
}
