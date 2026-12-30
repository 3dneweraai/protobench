use std::path::{Path, PathBuf};

use protobench_project::{Kind, LedColor, Project, Terminal};
use serde_json::{Value, json};

use super::{ask, bench, call};
use crate::live;

/// A folder of its own for a test, empty, and a project file to be in it.
fn file(name: &str) -> PathBuf {
    let path = PathBuf::from(bench(name));
    let folder = path.with_file_name("");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    path
}

fn lamp(path: &Path) -> Value {
    json!({
        "path": path,
        "parts": [
            {"id": "R1", "kind": "resistor", "ohms": 220},
            {"id": "D1", "kind": "led", "color": "red"},
        ],
        "nets": [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    })
}

fn built(args: &Value) -> String {
    let (told, wrong) = call("build", args);
    assert!(!wrong, "{told}");
    told
}

fn on_file(path: &Path) -> Project {
    Project::read(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The person changes the project at the window, which writes the file.
fn by_hand(path: &Path, change: impl FnOnce(&mut Project)) -> Project {
    let mut project = on_file(path);
    change(&mut project);
    project.check().unwrap();
    std::fs::write(path, project.write().unwrap()).unwrap();
    project
}

fn legs(names: [&str; 2]) -> Vec<Terminal> {
    names.map(|name| Terminal::parse(name).unwrap()).to_vec()
}

/// What each part and pin is joined to, whatever holes that takes.
fn is_joined(project: &Project, one: &str, other: &str) -> bool {
    let points = super::circuit::points(project);
    let has = |names: &Vec<String>, name: &str| names.iter().any(|n| n == name);
    points
        .iter()
        .any(|names| has(names, one) && has(names, other))
}

const GREEN: Kind = Kind::Led {
    color: LedColor::Green,
};

#[test]
fn what_the_person_added_and_set_stays_when_the_assistant_builds_what_it_knew() {
    let path = file("together-added");
    built(&lamp(&path));
    let theirs = by_hand(&path, |project| {
        project.parts[0].kind = Kind::Resistor { ohms: 470.0 };
        project.add_part(GREEN, legs(["c25", "c26"]));
        project.add_wire(
            Terminal::parse("D3").unwrap(),
            Terminal::parse("a25").unwrap(),
        );
    });
    // The assistant adds a button, and tells the rest as it knew it.
    let mut more = lamp(&path);
    let parts = more["parts"].as_array_mut().unwrap();
    parts.push(json!({"id": "S1", "kind": "button"}));
    let nets = more["nets"].as_array_mut().unwrap();
    nets.extend([json!(["D2", "S1.1"]), json!(["GND", "S1.2"])]);
    let told = built(&more);
    assert!(told.contains("The person changed this project"), "{told}");
    assert!(told.contains("D2 added, a led") && told.contains("R1 set to ohms 470"));

    let whole = on_file(&path);
    assert_eq!(whole.part("D2"), theirs.part("D2"));
    assert_eq!(
        whole.part("R1").unwrap().kind,
        Kind::Resistor { ohms: 470.0 }
    );
    assert!(is_joined(&whole, "D3", "D2.+"), "{whole:?}");
    for (one, other) in [("D8", "R1.1"), ("R1.2", "D1.+"), ("D2", "S1.1")] {
        assert!(is_joined(&whole, one, other), "{one} {other}: {told}");
    }
    // What was there did not move under the person's hand.
    assert_eq!(whole.part("D1"), theirs.part("D1"));

    // Told again with nobody touching it, it is still the person's.
    built(&more);
    assert!(on_file(&path).part("D2").is_some());
    // Once the assistant read it, it knows, and may take it away.
    let (read, _) = call("read", &json!({"path": path}));
    assert!(read.contains("\"D2\""), "{read}");
    let told = built(&more);
    assert!(!told.contains("The person"), "{told}");
    assert!(on_file(&path).part("D2").is_none());
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn what_the_person_took_away_or_moved_stays_so() {
    let path = file("together-moved");
    let mut more = lamp(&path);
    let parts = more["parts"].as_array_mut().unwrap();
    parts.push(json!({"id": "S1", "kind": "button"}));
    let nets = more["nets"].as_array_mut().unwrap();
    nets.extend([json!(["D2", "S1.1"]), json!(["GND", "S1.2"])]);
    built(&more);
    by_hand(&path, |project| {
        let button = project.parts.iter().position(|part| part.id == "S1");
        project.remove_part(button.unwrap());
        project.parts[1].legs = legs(["c27", "c28"]);
    });
    let told = built(&more);
    let whole = on_file(&path);
    assert!(whole.part("S1").is_none(), "{told}");
    assert_eq!(whole.part("D1").unwrap().legs, legs(["c27", "c28"]));
    // It is wired where it is now.
    assert!(is_joined(&whole, "R1.2", "D1.+"), "{told}");
    assert!(is_joined(&whole, "GND", "D1.-"), "{told}");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn of_what_both_changed_the_one_who_builds_is_the_last() {
    let path = file("together-both");
    built(&lamp(&path));
    by_hand(&path, |project| {
        project.name = "Mine".to_owned();
        project.parts[0].kind = Kind::Resistor { ohms: 470.0 };
        // Called as the assistant will call a part of its own.
        project.add_part(GREEN, legs(["c25", "c26"]));
    });
    let mut more = lamp(&path);
    more["parts"][0]["ohms"] = json!(330);
    let parts = more["parts"].as_array_mut().unwrap();
    parts.push(json!({"id": "D2", "kind": "diode"}));
    let told = built(&more);
    let whole = on_file(&path);
    assert_eq!(
        whole.part("R1").unwrap().kind,
        Kind::Resistor { ohms: 330.0 }
    );
    assert_eq!(whole.part("D2").unwrap().kind, Kind::Diode);
    // The person's is there still, under a name of its own.
    assert_eq!(whole.part("D3").unwrap().kind, GREEN);
    assert!(told.contains("now called D3"), "{told}");
    assert_eq!(whole.name, "Mine");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_hole_both_want_is_of_the_one_who_builds_and_that_is_said() {
    let path = file("together-hole");
    built(&lamp(&path));
    by_hand(&path, |project| {
        project.add_part(GREEN, legs(["c25", "c26"]));
        project.add_part(Kind::Button, legs(["c20", "c22"]));
    });
    let mut more = lamp(&path);
    let parts = more["parts"].as_array_mut().unwrap();
    parts.push(json!({"id": "R2", "kind": "resistor", "legs": ["c25", "c29"]}));
    let told = built(&more);
    let whole = on_file(&path);
    assert!(whole.part("R2").is_some() && whole.part("D2").is_none());
    assert!(told.contains("D2 added, a led, is not kept"), "{told}");
    // And the rest of what the person did is.
    assert!(whole.part("S1").is_some(), "{told}");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_run_tells_that_the_person_changed_the_circuit() {
    let path = file("together-run");
    built(&lamp(&path));
    let args = json!({"path": path, "steps": [{"ms": 5}]});
    let news = |args: &Value| {
        let reply = ask("tools/call", &json!({"name": "run", "arguments": args}));
        reply["result"]["content"][1]["text"].clone()
    };
    assert_eq!(news(&args), Value::Null);
    by_hand(&path, |project| {
        project.add_part(GREEN, legs(["c25", "c26"]));
    });
    let told = news(&args);
    assert!(told.as_str().unwrap().contains("added D2"), "{told}");
    call("read", &json!({"path": path}));
    assert_eq!(news(&args), Value::Null);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn what_an_assistant_does_is_told_to_the_window() {
    let path = file("together-told");
    built(&lamp(&path));
    call(
        "build",
        &json!({"path": path, "parts": [{"id": "R1", "kind": "toaster"}]}),
    );
    call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
    let key = live::key(&path);
    // Other tests speak for the same server: only so many acts are told.
    let there = live::present(&live::folder().unwrap());
    let [there] = &there[..] else {
        panic!("one server: {there:?}");
    };
    let acts: Vec<_> = there
        .state
        .acts
        .iter()
        .filter(|act| act.project == key)
        .collect();
    for act in acts {
        match (act.tool.as_str(), &act.refused) {
            ("build", None) => assert_eq!(act.changes.added, ["R1", "D1"]),
            ("build", Some(why)) => assert!(why.contains("toaster"), "{why}"),
            ("run", None) => assert_eq!(act.ran, Some(20)),
            other => panic!("{other:?}"),
        }
    }
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
