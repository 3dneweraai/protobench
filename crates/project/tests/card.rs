//! The files a project puts on the memory card of a part with a slot.

use protobench_library::{pack_folder, shelve};
use protobench_project::{Project, ReadError, build};

const PROJECT: &str = r##"{
    "format": 2, "name": "Card", "license": "MIT", "firmware": "a.hex",
    "libraries": [{"from": "ana/cards", "commit": "COMMIT", "sha256": "HASH"}],
    "parts": [
        {"id": "SD1", "kind": "ana/cards:reader", "legs": ["a10", "a11", "a12"], "card": FILES},
        {"id": "R1", "kind": "resistor", "ohms": 220, "legs": ["a20", "a25"]}
    ],
    "wires": [
        {"from": "5V", "to": "b10", "color": "#ff0000"},
        {"from": "GND", "to": "b12", "color": "#000000"}
    ]
}"##;

fn project(files: &str) -> Result<Project, ReadError> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/cards");
    let file = pack_folder(folder.as_ref()).unwrap();
    let (sha256, _) = shelve("ana/cards", &file).unwrap();
    let text = PROJECT.replace("COMMIT", &"1".repeat(40));
    let text = text.replace("HASH", &sha256).replace("FILES", files);
    Project::read(&text)
}

#[test]
fn what_the_project_puts_on_the_card_is_there_as_the_board_turns_on() {
    let project = project(r#"{"HELLO.TXT": "Hi!\n", "LOGS/DAY1.TXT": "21.5\n"}"#).unwrap();
    // A program that jumps to itself.
    let built = build(&project, &[0xcfff]).unwrap();
    let disk = built.disk(0).unwrap();
    assert!(disk.is_in());
    assert_eq!(disk.read("HELLO.TXT").unwrap(), b"Hi!\n");
    assert_eq!(disk.read("LOGS/DAY1.TXT").unwrap(), b"21.5\n");
    assert!(built.disk(1).is_none());
    // They are of the project, and go with it.
    let text = serde_json::to_string(&project).unwrap();
    assert_eq!(Project::read(&text).unwrap(), project);
    assert!(text.contains("DAY1"), "{text}");
}

#[test]
fn a_card_with_no_files_is_an_empty_one_and_is_not_written_down() {
    let project = project("{}").unwrap();
    let built = build(&project, &[0xcfff]).unwrap();
    assert_eq!(built.disk(0).unwrap().entries().unwrap(), []);
    let text = serde_json::to_string(&project).unwrap();
    assert!(!text.contains("\"card\""), "{text}");
}

#[test]
fn a_file_no_card_takes_is_refused_and_named() {
    let wrong = project(r#"{"A LONG NAME.TEXT": ""}"#).unwrap_err();
    let wrong = wrong.to_string();
    assert!(
        wrong.contains("SD1") && wrong.contains("A LONG NAME.TEXT"),
        "{wrong}"
    );
    assert!(wrong.contains("eight letters"), "{wrong}");
}

#[test]
fn a_part_with_no_slot_takes_no_card() {
    let mut project = project("{}").unwrap();
    project.parts[1].card.insert("A.TXT".into(), String::new());
    let wrong = project.check().unwrap_err();
    assert!(wrong.contains("R1 has no slot"), "{wrong}");
}
