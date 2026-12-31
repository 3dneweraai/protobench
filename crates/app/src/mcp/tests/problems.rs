//! What is wrong with a circuit is told as data, and cured by its name.

use protobench_project::{Kind, Project, Terminal};
use serde_json::{Value, json};

use super::{bench, call};
use crate::{
    live::Act,
    mcp::{check, hosted::Place},
};

fn built(args: &Value) {
    let (told, wrong) = call("build", args);
    assert!(!wrong, "{told}");
}

/// The problems of a project, as `check` answers them.
fn problems(path: &str) -> Vec<Value> {
    let (told, wrong) = call("check", &json!({"path": path}));
    assert!(!wrong, "{told}");
    let told: Value = serde_json::from_str(&told).unwrap();
    assert_eq!(told["stopped"], Value::Null, "{told}");
    assert!(told["ran_ms"].as_u64().unwrap() > 3_000, "{told}");
    told["problems"].as_array().unwrap().clone()
}

fn on_file(path: &str) -> Project {
    Project::read(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// An LED straight on 5 V, with nothing to hold its current back.
fn bare(path: &str) -> Value {
    json!({
        "path": path,
        "parts": [{"id": "D1", "kind": "led", "color": "red"}],
        "nets": [["5V", "D1.+"], ["D1.-", "GND"]],
    })
}

#[test]
fn what_is_wrong_is_told_as_data_and_cured_by_its_name() {
    let path = bench("check-cure");
    built(&bare(&path));
    let found = problems(&path);
    let first = &found[0];
    assert_eq!(first["id"], "no-resistor:D1", "{found:?}");
    assert_eq!(first["severity"], "breaks");
    assert_eq!(first["parts"], json!(["D1"]));
    assert_eq!(first["fix"], "Add a 220 Ω resistor");
    for key in ["what", "why", "cure"] {
        assert!(first[key].as_str().unwrap().len() > 10, "{first}");
    }

    let args = json!({"path": path, "id": "no-resistor:D1"});
    let (told, wrong) = call("fix", &args);
    assert!(!wrong && told.contains("220 Ω"), "{told}");
    assert!(told.contains("Nothing else looks wrong"), "{told}");
    assert!(told.contains("not measured again"), "{told}");
    let project = on_file(&path);
    assert_eq!(project.parts.len(), 2);
    assert_eq!(
        project.parts[1].kind,
        Kind::ours("resistor").with("ohms", 220.0)
    );
    assert_eq!(problems(&path), Vec::<Value>::new());
    let (told, _) = call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
    assert!(!told.contains("DANGER"), "{told}");

    // It is not there to be cured twice, and nothing is written.
    let (told, wrong) = call("fix", &args);
    assert!(wrong && told.contains("nothing looks wrong"), "{told}");
    assert_eq!(on_file(&path), project);
}

#[test]
fn a_fix_is_a_version_to_go_back_from() {
    let path = bench("check-version");
    built(&bare(&path));
    let before = on_file(&path);
    let (told, wrong) = call("fix", &json!({"path": path, "id": "no-resistor:D1"}));
    assert!(!wrong, "{told}");
    let (told, wrong) = call("history", &json!({"path": path}));
    assert!(!wrong && told.starts_with("2 versions"), "{told}");
    assert!(told.contains("since the newest: nothing changed"), "{told}");
    let (told, wrong) = call("restore", &json!({"path": path, "version": "0"}));
    assert!(!wrong, "{told}");
    assert_eq!(on_file(&path).parts, before.parts);
}

#[test]
fn what_no_change_surely_cures_is_only_told() {
    let path = bench("check-advice");
    built(&json!({
        "path": path,
        "parts": [{"id": "D1", "kind": "led"}],
        "nets": [["5V", "D1.+"]],
    }));
    let before = on_file(&path);
    let found = problems(&path);
    let loose = found.iter().find(|one| one["id"] == "loose-legs:D1");
    let loose = loose.unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(
        (&loose["severity"], &loose["fix"]),
        (&json!("fails"), &Value::Null)
    );

    let (told, wrong) = call("fix", &json!({"path": path, "id": "loose-legs:D1"}));
    assert!(wrong && told.contains("nothing was changed"), "{told}");
    // One that is not there is told with those that are.
    let (told, wrong) = call("fix", &json!({"path": path, "id": "backwards:D9"}));
    assert!(wrong && told.contains("loose-legs:D1"), "{told}");
    let (told, wrong) = call("fix", &json!({"path": path}));
    assert!(wrong && told.contains("`id`"), "{told}");
    assert_eq!(on_file(&path), before);
}

#[test]
fn a_fix_keeps_what_the_person_did_meanwhile_and_says_it() {
    let path = bench("check-together");
    built(&bare(&path));
    let mut theirs = on_file(&path);
    let legs = ["h20", "h24"].map(|hole| Terminal::parse(hole).unwrap());
    let kind = Kind::ours("resistor").with("ohms", 470.0);
    let added = theirs.add_part(kind, legs.to_vec());
    let added = theirs.parts[added].clone();
    std::fs::write(&path, theirs.write().unwrap()).unwrap();

    let (told, wrong) = call("fix", &json!({"path": path, "id": "no-resistor:D1"}));
    assert!(!wrong && told.contains("the person changed"), "{told}");
    let project = on_file(&path);
    assert!(project.parts.contains(&added), "{project:?}");
    assert_eq!(project.parts.len(), 3);
}

#[test]
fn nothing_is_written_over_what_changed_while_it_was_looked_at() {
    let path = bench("check-race");
    built(&bare(&path));
    let mut theirs = on_file(&path);
    theirs.name = "Of the person".to_owned();
    let theirs = theirs.write().unwrap();
    let args = json!({"path": path, "id": "no-resistor:D1"});
    let told = check::fix_while(Place::Local, &args, &mut Act::default(), || {
        std::fs::write(&path, &theirs).unwrap();
    });
    let why = told.unwrap_err();
    assert!(why.contains("`check` it again"), "{why}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
}

#[test]
fn an_example_is_checked_and_is_not_written_over() {
    let path = "example:crossing";
    let found = problems(path);
    assert!(
        found.iter().all(|one| one["severity"] == "note"),
        "{found:?}"
    );
    let (told, wrong) = call("fix", &json!({"path": path, "id": "no-resistor:D1"}));
    assert!(wrong && told.contains("only read and run"), "{told}");
}
