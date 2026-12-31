use std::path::{Path, PathBuf};

use protobench_project::{Kind, Project, Terminal};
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

static GREEN: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "green"));

#[test]
fn what_the_person_added_and_set_stays_when_the_assistant_builds_what_it_knew() {
    let path = file("together-added");
    built(&lamp(&path));
    let theirs = by_hand(&path, |project| {
        project.parts[0].kind = Kind::ours("resistor").with("ohms", 470.0);
        project.add_part(*GREEN, legs(["c25", "c26"]));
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
        Kind::ours("resistor").with("ohms", 470.0)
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
        project.parts[0].kind = Kind::ours("resistor").with("ohms", 470.0);
        // Called as the assistant will call a part of its own.
        project.add_part(*GREEN, legs(["c25", "c26"]));
    });
    let mut more = lamp(&path);
    more["parts"][0]["ohms"] = json!(330);
    let parts = more["parts"].as_array_mut().unwrap();
    parts.push(json!({"id": "D2", "kind": "diode"}));
    let told = built(&more);
    let whole = on_file(&path);
    assert_eq!(
        whole.part("R1").unwrap().kind,
        Kind::ours("resistor").with("ohms", 330.0)
    );
    assert_eq!(whole.part("D2").unwrap().kind, Kind::ours("diode"));
    // The person's is there still, under a name of its own.
    assert_eq!(whole.part("D3").unwrap().kind, *GREEN);
    assert!(told.contains("now called D3"), "{told}");
    assert_eq!(whole.name, "Mine");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_hole_both_want_is_of_the_one_who_builds_and_that_is_said() {
    let path = file("together-hole");
    built(&lamp(&path));
    by_hand(&path, |project| {
        project.add_part(*GREEN, legs(["c25", "c26"]));
        project.add_part(Kind::ours("button"), legs(["c20", "c22"]));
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
        project.add_part(*GREEN, legs(["c25", "c26"]));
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

#[test]
fn a_name_and_a_lock_are_told_read_and_kept_when_they_are_not_told() {
    let path = file("together-named");
    let mut named = lamp(&path);
    named["parts"][0]["locked"] = json!(true);
    named["parts"][1]["name"] = json!("  Red light ");
    let told = built(&named);
    assert!(told.contains("\"Red light\""), "{told}");
    assert!(told.contains(", locked"), "{told}");
    let was = on_file(&path);
    assert_eq!(was.part("D1").unwrap().called(), "Red light");
    assert!(was.part("R1").unwrap().locked);
    let (read, _) = call("read", &json!({"path": path}));
    let read: Value = serde_json::from_str(read.split_once("\n\n").unwrap().0).unwrap();
    assert_eq!(read["parts"][0]["locked"], true);
    assert_eq!(read["parts"][1]["name"], "Red light");
    assert!(read["parts"][1]["locked"].is_null());

    // Told again with neither, and with only the color of one changed.
    let mut again = lamp(&path);
    again["parts"][1]["color"] = json!("green");
    built(&again);
    let now = on_file(&path);
    assert_eq!(now.part("R1"), was.part("R1"));
    assert_eq!(now.part("D1").unwrap().called(), "Red light");
    assert_eq!(now.part("D1").unwrap().kind, *GREEN);
    // A name of nothing is none.
    again["parts"][1]["name"] = json!("");
    built(&again);
    assert_eq!(on_file(&path).part("D1").unwrap().name, None);

    for (key, value, why) in [
        ("name", json!(5), "`name` is a text"),
        (
            "name",
            json!("a".repeat(41)),
            "`name` is 40 letters at most",
        ),
        ("locked", json!("yes"), "`locked` is true or false"),
    ] {
        let mut wrong = lamp(&path);
        wrong["parts"][1][key] = value;
        let (told, is_wrong) = call("build", &wrong);
        assert!(is_wrong && told.contains(why), "{told}");
    }
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_part_the_person_locked_is_not_moved_or_taken_away_until_it_is_unlocked() {
    let path = file("together-locked");
    built(&lamp(&path));
    let theirs = by_hand(&path, |project| {
        project.parts[0].locked = true;
        project.parts[1].name = Some("Porch".to_owned());
    });
    // Moved, and then left out: neither is done, and how to do it is said.
    let mut moved = lamp(&path);
    moved["parts"][0]["legs"] = json!(["c20", "c24"]);
    let mut gone = lamp(&path);
    gone["parts"].as_array_mut().unwrap().remove(0);
    gone["nets"] = json!([["D8", "D1.+"], ["D1.-", "GND"]]);
    for (args, why) in [
        (&moved, "R1 is locked where it is"),
        (&gone, "R1 is locked, and what was told takes it away"),
    ] {
        let (told, is_wrong) = call("build", args);
        assert!(is_wrong && told.contains(why), "{told}");
        assert!(told.contains("\"locked\": false"), "{told}");
        assert_eq!(on_file(&path), theirs);
    }
    // Set to something else, it stays where it is, and so does the name the
    // person gave the other one.
    let mut set = lamp(&path);
    set["parts"][0]["ohms"] = json!(330);
    let told = built(&set);
    assert!(told.contains("R1 locked"), "{told}");
    assert!(told.contains("D1 named \"Porch\""), "{told}");
    let whole = on_file(&path);
    let resistor = whole.part("R1").unwrap();
    assert!(resistor.locked && resistor.is_placed_as(&theirs.parts[0]));
    assert_eq!(resistor.kind, Kind::ours("resistor").with("ohms", 330.0));
    assert_eq!(whole.part("D1").unwrap().called(), "Porch");

    // Unlocked, it goes where it is told, and can be taken away after.
    moved["parts"][0]["locked"] = json!(false);
    built(&moved);
    let whole = on_file(&path);
    assert!(!whole.part("R1").unwrap().locked);
    assert_eq!(whole.part("R1").unwrap().legs, legs(["c20", "c24"]));
    built(&gone);
    assert!(on_file(&path).part("R1").is_none());
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn what_the_person_unlocked_or_renamed_is_not_undone_by_what_was_known() {
    let path = file("together-unlocked");
    let mut named = lamp(&path);
    named["parts"][0]["locked"] = json!(true);
    named["parts"][1]["name"] = json!("Lamp");
    built(&named);
    by_hand(&path, |project| {
        project.parts[0].locked = false;
        project.parts[1].name = Some("Porch".to_owned());
    });
    // Twice: the first answer said it, and nothing was read since.
    for _ in 0..2 {
        let told = built(&named);
        assert!(told.contains("R1 unlocked"), "{told}");
        let whole = on_file(&path);
        assert!(!whole.part("R1").unwrap().locked);
        assert_eq!(whole.part("D1").unwrap().called(), "Porch");
    }
    // Another name is a change of the assistant's, and the last one.
    named["parts"][1]["name"] = json!("Garden");
    built(&named);
    assert_eq!(on_file(&path).part("D1").unwrap().called(), "Garden");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn notes_are_read_and_written_and_those_of_the_person_stay() {
    let path = file("together-notes");
    let note = |text: &str| json!({"text": text});
    let mut noted = lamp(&path);
    noted["parts"][0]["notes"] = json!([note("Keeps the light from burning")]);
    noted["notes"] = json!([{"text": "PWM", "color": "blue", "to": "D8"}]);
    built(&noted);
    let whole = on_file(&path);
    assert_eq!(whole.parts[0].notes[0].text, "Keeps the light from burning");
    assert_eq!(whole.notes[0].to.unwrap().to_string(), "D8");
    let (told, is_wrong) = call("read", &json!({"path": &path}));
    assert!(
        !is_wrong && told.contains("Keeps the light") && told.contains("PWM"),
        "{told}"
    );

    // What the person writes meanwhile is there after the same is told again,
    // with the notes and without them.
    let theirs = by_hand(&path, |project| {
        project.parts[0].notes[0].text = "Bought on Monday".to_owned();
        project.notes[0].text = "PWM, not here".to_owned();
    });
    for args in [&noted, &lamp(&path)] {
        built(args);
        let whole = on_file(&path);
        assert_eq!(whole.notes, theirs.notes);
        assert_eq!(whole.parts[0].notes, theirs.parts[0].notes);
    }
    // Told otherwise, they are the assistant's, and with none they are gone.
    noted["notes"] = json!([note("Sunday")]);
    built(&noted);
    assert_eq!(on_file(&path).notes[0].text, "Sunday");
    noted["notes"] = json!([]);
    noted["parts"][0]["notes"] = json!([]);
    built(&noted);
    assert_eq!(on_file(&path).all_notes().count(), 0);

    // What is no note is refused, with why, and nothing is written.
    let before = on_file(&path);
    for (notes, why) in [
        (json!("PWM"), "`notes` is a list"),
        (json!([{"text": "PWM", "to": 9}]), "`notes` is a list of"),
        (json!([note("")]), "a note of the bench is a text"),
        (json!([note(&"a".repeat(281))]), "280 letters at most"),
    ] {
        noted["notes"] = notes;
        let (told, is_wrong) = call("build", &noted);
        assert!(is_wrong && told.contains(why), "{told}");
        assert_eq!(on_file(&path), before);
    }
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn copies_of_parts_are_put_beside_them_and_nothing_else_changes() {
    let path = file("duplicate");
    built(&lamp(&path));
    let before = on_file(&path);
    let program = std::fs::read(path.with_extension("hex")).unwrap();
    let copy = |parts: Value| call("duplicate", &json!({"path": &path, "parts": parts}));
    let (told, wrong) = copy(json!(["D1", "R1", "D1"]));
    assert!(!wrong, "{told}");
    for line in ["R2 is a copy of R1.", "D2 is a copy of D1."] {
        assert!(told.contains(line), "{told}");
    }
    let now = on_file(&path);
    assert_eq!(now.parts.len(), 4);
    assert_eq!(now.parts[..2], before.parts[..]);
    assert_eq!(now.wires[..before.wires.len()], before.wires[..]);
    assert_eq!(now.parts[2].kind, before.parts[0].kind);
    // Joined to each other as those are, and to none of them.
    assert!(is_joined(&now, "R2.2", "D2.+"));
    assert!(!is_joined(&now, "R2.1", "R1.1") && !is_joined(&now, "R2.1", "D8"));
    assert!(!is_joined(&now, "D2.+", "D1.+"));
    assert_eq!(std::fs::read(path.with_extension("hex")).unwrap(), program);

    // What cannot be copied is said, and nothing is written.
    for (parts, why) in [
        (json!(["R1", "R9"]), "no part called R9"),
        (json!([]), "`parts` is a list"),
        (json!("R1"), "`parts` is a list"),
        (json!([1]), "no part called"),
    ] {
        let (told, wrong) = copy(parts);
        assert!(wrong && told.contains(why), "{told}");
    }
    assert_eq!(on_file(&path), now);
    let nowhere = json!({"path": path.with_file_name("none.json"), "parts": ["R1"]});
    let (told, wrong) = call("duplicate", &nowhere);
    assert!(wrong && told.contains("`build` it first"), "{told}");

    // The assistant knows of them: a circuit with none takes them away.
    built(&lamp(&path));
    assert_eq!(on_file(&path).parts.len(), 2);
}
