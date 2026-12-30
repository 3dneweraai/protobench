//! The program that publishes the numbers and holds a run to them, as the
//! script of the night runs it.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use protobench_accuracy::{Case, Measure, Reference, Unit};

/// A folder of a test's own, gone when it ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("protobench-gate-{name}-{}", std::process::id());
        let folder = env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn at(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }

    /// Writes a measure made up: 10 compared and so many of them the same.
    fn measure(&self, name: &str, matched: u64) -> String {
        let mut case = Case::new("made up");
        (case.compared, case.matched) = (10, matched);
        let measure = Measure {
            id: "made-up".into(),
            against: Reference::Datasheet,
            unit: Unit::Cycles,
            cases: vec![case],
        };
        let folder = self.at(name);
        measure.write(Path::new(&folder)).unwrap();
        folder
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(arguments: &[&str]) -> (bool, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_protobench-accuracy"))
        .args(arguments)
        .output()
        .unwrap();
    let said = String::from_utf8(stdout).unwrap() + &String::from_utf8(stderr).unwrap();
    (status.success(), said)
}

#[test]
fn a_run_that_got_worse_fails_and_one_that_did_not_passes() {
    let folder = Folder::new("worse");
    let (published, new) = (folder.at("published"), folder.at("new"));
    let publish = |measures: &str, into: &str, commit: &str| {
        let (is_well, said) = run(&["publish", measures, into, commit, "2026-12-30"]);
        assert!(is_well, "{said}");
    };

    // With nothing published there is nothing to be worse than.
    publish(&folder.measure("first", 9), &new, "aaaa");
    let (is_well, said) = run(&["judge", &published, &new]);
    assert!(
        is_well && said.contains("Nothing is published yet"),
        "{said}"
    );

    publish(&folder.measure("first", 9), &published, "aaaa");
    for (matched, is_right, word) in [
        (9, true, "The same"),
        (10, true, "Better"),
        (8, false, "Worse"),
    ] {
        publish(&folder.measure("next", matched), &new, "bbbb");
        let (is_well, said) = run(&["judge", &published, &new]);
        assert_eq!(is_well, is_right, "{matched}: {said}");
        assert!(said.starts_with(word), "{matched}: {said}");
    }
}

#[test]
fn a_run_that_measured_nothing_fails() {
    let folder = Folder::new("nothing");
    let (empty, new) = (folder.at("empty"), folder.at("new"));
    fs::create_dir_all(&empty).unwrap();
    for arguments in [
        &["show", &empty][..],
        &["show", &folder.at("nowhere")],
        &["publish", &empty, &new, "aaaa", "2026-12-30"],
        &["judge", &empty, &new],
        &["guess"],
        &[],
    ] {
        let (is_well, said) = run(arguments);
        assert!(!is_well && !said.is_empty(), "{arguments:?}: {said}");
    }
}
