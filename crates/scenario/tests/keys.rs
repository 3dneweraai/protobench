//! The keys of a part whose code hears them, pressed by what is printed on
//! each.

use std::sync::Arc;

use protobench_library::{pack_folder, shelve};
use protobench_project::{Pick, Project};
use protobench_scenario::{read, run};

const ENGLISH: Pick = |english, _| english;

const PROJECT: &str = r##"{
    "format": 2, "name": "Remote", "license": "MIT", "firmware": "a.hex",
    "libraries": [{"from": "eva/remotes", "commit": "COMMIT", "sha256": "HASH"}],
    "parts": [
        {"id": "U1", "kind": "eva/remotes:remote", "legs": ["a10", "a11", "a12"]}
    ],
    "wires": [
        {"from": "5V", "to": "b10", "color": "#ff0000"},
        {"from": "GND", "to": "b12", "color": "#000000"},
        {"from": "A0", "to": "b11", "color": "#00ff00"}
    ]
}"##;

fn project() -> Project {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/remote");
    let file = pack_folder(folder.as_ref()).unwrap();
    let (sha256, _) = shelve("eva/remotes", &file).unwrap();
    let text = PROJECT.replace("COMMIT", &"1".repeat(40));
    Project::read(&text.replace("HASH", &sha256)).unwrap()
}

#[test]
fn a_key_is_pressed_by_its_name() {
    // OUT is half a volt for each place the key has among them.
    let text = "steps:
  - press: U1
    key: VOL+
  - wait: 200 ms
  - expect: { pin A0: { voltage: 2.5 V } }
  - release: U1
    key: VOL+
  - wait: 200 ms
  - expect: { pin A0: { voltage: below 0.1 V } }
  - press: U1
    keys: 2 OK
  - press: U1
    key: ok
  - wait: 200 ms
  - expect: { pin A0: { voltage: 2 V } }
";
    let project = project();
    let all = read(text, "test", &project, ENGLISH).unwrap();
    let scenario = Arc::new(all[0].clone());
    // A program that jumps to itself.
    let outcome = run(&project, &[0xcfff], &scenario, ENGLISH, None);
    assert!(outcome.is_passed(), "{outcome:#?}");
}

#[test]
fn one_it_does_not_have_is_told_with_those_it_has() {
    let project = project();
    let wrong = |more: &str| {
        let text = format!("steps:\n  - press: U1\n{more}");
        let flaws = read(&text, "test", &project, ENGLISH).unwrap_err();
        flaws[0].to_string()
    };
    assert!(wrong("    key: PLAY\n").contains("1 2 3 OK VOL+ CH-"));
    assert!(wrong("").contains("`key: 1`"));
}
