//! The `protobench` command, run as a person runs it.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, SystemTime},
};

/// The command on a computer with nothing of the person's: no compiler on the
/// path, none fetched, no Docker, no account and no screen.
fn protobench(args: &[&str]) -> Output {
    let name = format!("protobench-command-{}", std::process::id());
    let empty = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&empty).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_protobench"));
    command.args(args).env("PATH", &empty);
    for name in [
        "PROTOBENCH_AVR_GCC",
        "PROTOBENCH_ARDUINO_CLI",
        "GITHUB_ACTIONS",
    ] {
        command.env_remove(name);
    }
    for screen in ["DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR"] {
        command.env_remove(screen);
    }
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

/// The files of an example in a folder of their own, all written at once.
fn copy(example: &str, called: &str) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(example);
    let name = format!("protobench-{called}-{}", std::process::id());
    let to = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&to);
    fs::create_dir_all(to.join("tests")).unwrap();
    let now = SystemTime::now();
    for folder in ["", "tests"] {
        for entry in fs::read_dir(from.join(folder)).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_file() {
                let file = to.join(folder).join(entry.file_name());
                fs::write(&file, fs::read(entry.path()).unwrap()).unwrap();
                write_time(&file, now);
            }
        }
    }
    to
}

fn write_time(file: &Path, time: SystemTime) {
    let file = File::options().write(true).open(file).unwrap();
    file.set_modified(time).unwrap();
}

fn error(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
}

#[test]
fn the_scenarios_of_a_folder_pass_with_no_screen_and_are_written_for_a_ci() {
    let folder = copy("blink", "passes");
    let (junit, json) = (folder.join("out/junit.xml"), folder.join("out/report.json"));
    let output = protobench(&[
        "test",
        folder.to_str().unwrap(),
        "--junit",
        junit.to_str().unwrap(),
        "--json",
        json.to_str().unwrap(),
    ]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(0), "{text}{}", error(&output));
    assert!(text.contains("tests/blink.yaml\n  ok "), "{text}");
    assert!(text.contains("2 passed, 0 failed."), "{text}");
    assert!(text.contains("simulated seconds each second."), "{text}");
    let junit = fs::read_to_string(junit).unwrap();
    assert!(
        junit.contains("tests=\"2\" failures=\"0\" errors=\"0\""),
        "{junit}"
    );
    let json: serde_json::Value = serde_json::from_slice(&fs::read(json).unwrap()).unwrap();
    assert_eq!(json["passed"], true);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_scenario_that_fails_says_what_was_seen_and_marks_its_line_in_github() {
    let folder = copy("blink", "fails");
    let scene = "name: It is dark while held\nsteps:\n  - press: S1\n  - wait: 30 ms\n  \
                 - expect: { D1: dark }\n";
    fs::write(folder.join("tests/held.yaml"), scene).unwrap();
    let path = folder.to_str().unwrap();
    let waves = folder.join("waves");
    let vcd = waves.to_str().unwrap();
    let output = protobench(&["test", path, "--scenario", "held", "--vcd", vcd]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(1), "{text}{}", error(&output));
    assert!(text.contains("FAIL It is dark while held"), "{text}");
    assert!(text.contains("line 5, at "), "{text}");
    assert!(text.contains("D1 should be dark."), "{text}");
    assert!(text.contains("0 passed, 1 failed"), "{text}");
    assert!(!text.contains("::error"), "{text}");
    let wave = fs::read_to_string(waves.join("held-line-1.vcd")).unwrap();
    assert!(wave.contains("$enddefinitions"), "{wave}");
    assert!(wave.contains(" D13 $end"), "{wave}");

    let marked = Command::new(env!("CARGO_BIN_EXE_protobench"))
        .args(["test", path])
        .env("GITHUB_ACTIONS", "true")
        .env("GITHUB_WORKSPACE", folder.parent().unwrap())
        .output()
        .unwrap();
    let text = said(&marked);
    let name = folder.file_name().unwrap().to_str().unwrap();
    let mark = format!("::error file={name}/tests/held.yaml,line=5,title=It is dark while held::");
    assert!(text.contains(&mark), "{text}");
    assert!(text.contains("2 passed, 1 failed"), "{text}");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn what_could_not_be_tried_is_neither_a_pass_nor_a_failure() {
    let folder = copy("blink", "untried");
    let path = folder.to_str().unwrap();
    fs::write(folder.join("tests/blink.yaml"), "steps:\n  - press: S9\n").unwrap();
    let output = protobench(&["test", path]);
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("  line 2: "), "{}", said(&output));

    fs::remove_dir_all(folder.join("tests")).unwrap();
    let output = protobench(&["test", path]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        error(&output).contains("there is no scenario to try"),
        "{}",
        error(&output)
    );

    fs::remove_file(folder.join("blink.json")).unwrap();
    let output = protobench(&["test", path]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        error(&output).contains("there is no project"),
        "{}",
        error(&output)
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_source_newer_than_its_program_is_compiled_or_says_why_it_was_not() {
    let folder = copy("blink", "newer");
    let path = folder.to_str().unwrap();
    let source = folder.join("blink.c");
    write_time(&source, SystemTime::now() + Duration::from_secs(60));
    let output = protobench(&["test", path]);
    let why = error(&output);
    assert_eq!(output.status.code(), Some(2), "{why}");
    assert!(why.contains("blink.c is newer than blink.hex"), "{why}");
    assert!(why.contains("protobench doctor --fix"), "{why}");
    let output = protobench(&["test", path, "--no-build"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    // Telling which there are takes no program.
    fs::remove_file(folder.join("blink.hex")).unwrap();
    let output = protobench(&["test", path, "--list"]);
    let json: serde_json::Value = serde_json::from_str(&said(&output)).unwrap();
    let names = &json["files"][0]["scenarios"];
    assert_eq!(names[0]["name"], "The light blinks by itself", "{json}");
    assert_eq!(names[1]["name"], "The button holds it on", "{json}");
    let output = protobench(&["build", path]);
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(error(&output).contains("no avr-gcc"), "{}", error(&output));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_run_writes_what_the_board_says_and_nothing_else() {
    let folder = copy("talk", "run");
    let path = folder.to_str().unwrap();
    let output = protobench(&["run", path, "--for", "200ms", "--serial"]);
    assert_eq!(output.status.code(), Some(0), "{}", error(&output));
    assert!(said(&output).starts_with("Hello"), "{}", said(&output));
    assert!(!said(&output).contains("simulated"), "{}", said(&output));
    assert!(
        error(&output).contains("0.2 s of the bench"),
        "{}",
        error(&output)
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_check_tells_what_would_break_and_ends_in_failure() {
    let folder = copy("blink", "check");
    let path = folder.to_str().unwrap();
    let output = protobench(&["check", path]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));

    let file = folder.join("blink.json");
    let project = fs::read_to_string(&file).unwrap();
    let burnt = project.replacen("\"ohms\": 220", "\"ohms\": 1", 1);
    assert_ne!(project, burnt);
    fs::write(&file, burnt).unwrap();
    let json = folder.join("found.json");
    let output = protobench(&["check", path, "--json", json.to_str().unwrap()]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(1), "{text}{}", error(&output));
    assert!(text.contains("Breaks on a real table: "), "{text}");
    let json: serde_json::Value = serde_json::from_slice(&fs::read(json).unwrap()).unwrap();
    assert_eq!(json["problems"][0]["severity"], "breaks");
    fs::remove_dir_all(folder).unwrap();
}
