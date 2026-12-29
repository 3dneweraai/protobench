//! The `protobench` command, run as a person runs it.

use std::process::{Command, Output};

/// The command on a computer with nothing of the person's: no compiler on the
/// path, none fetched, no Docker and no account.
fn protobench(args: &[&str]) -> Output {
    let name = format!("protobench-command-{}", std::process::id());
    let empty = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&empty).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_protobench"));
    command.args(args).env("PATH", &empty);
    command.env_remove("PROTOBENCH_AVR_GCC");
    let folders = ["HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME"];
    for folder in folders.into_iter().chain(["LOCALAPPDATA", "APPDATA"]) {
        command.env(folder, &empty);
    }
    command.output().unwrap()
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
}

#[test]
fn it_tells_its_version() {
    let expected = concat!("protobench ", env!("CARGO_PKG_VERSION"), "\n");
    for flag in ["--version", "-V"] {
        let output = protobench(&[flag]);
        assert!(output.status.success());
        assert_eq!(said(&output), expected);
    }
    // The first one that was given out.
    assert!(!expected.starts_with("protobench 0.0."), "{expected}");
}

#[test]
fn the_doctor_fails_where_firmware_cannot_be_compiled_and_says_what_to_run() {
    let output = protobench(&["doctor"]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("Firmware: NOT READY."), "{text}");
    assert!(text.contains("protobench doctor --fix\n"), "{text}");
    assert!(text.contains("Window: "), "{text}");
    assert!(text.contains("GitHub: no account connected."), "{text}");
}

#[test]
fn the_doctor_takes_only_what_it_knows() {
    let output = protobench(&["doctor", "--mend"]);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("doctor has no option called --mend"),
        "{error}"
    );
    assert_eq!(said(&output), "");
}
