use std::path::{Path, PathBuf};

use protobench_project::Project;
use serde_json::{Value, json};

use super::{EXAMPLES, bench, call};

/// A folder of its own for a test, empty, and a path in it.
fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(bench(name)).with_file_name("");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Every file of a folder with its text, in the order of their names.
fn all(folder: &Path) -> Vec<(String, String)> {
    let files = std::fs::read_dir(folder).unwrap().flatten();
    let mut all: Vec<(String, String)> = files
        .map(|file| {
            let text = std::fs::read_to_string(file.path()).unwrap();
            (file.file_name().to_string_lossy().into_owned(), text)
        })
        .collect();
    all.sort();
    all
}

fn text(folder: &Path, name: &str) -> String {
    std::fs::read_to_string(folder.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// An LED on pin 8, where the blink example blinks, after its resistor.
fn lamp(path: &Path) -> Value {
    json!({
        "path": path,
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    })
}

const C: &str = "int main(void) { for (;;) {} }\n";

#[test]
fn a_path_that_is_no_project_file_is_refused() {
    let folder = folder("endings");
    for name in ["a.c", "b.hex", "c.ino", "d.txt", "lamp.v2"] {
        let mut asked = lamp(&folder.join(name));
        for tool in ["build", "read", "run"] {
            if tool != "build" {
                asked = json!({"path": folder.join(name)});
            }
            let (told, wrong) = call(tool, &asked);
            assert!(wrong && told.contains("ends in .json"), "{tool}: {told}");
        }
    }
    assert_eq!(all(&folder), []);
    // With no ending it means .json, which may be written in capitals.
    let (told, wrong) = call("build", &lamp(&folder.join("lamp")));
    assert!(!wrong, "{told}");
    let (told, wrong) = call("build", &lamp(&folder.join("OTHER.JSON")));
    assert!(!wrong, "{told}");
    let names: Vec<String> = all(&folder).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["OTHER.JSON", "OTHER.hex", "lamp.hex", "lamp.json"]);
}

#[test]
fn a_file_that_is_no_project_is_never_replaced() {
    let folder = folder("package");
    let path = folder.join("package.json");
    for theirs in ["{\"name\": \"site\", \"version\": \"1.0.0\"}", "", "{"] {
        std::fs::write(&path, theirs).unwrap();
        std::fs::write(folder.join("package.c"), "// Mine.\n").unwrap();
        for asked in [lamp(&path), json!({"path": path, "name": "Lamp"})] {
            let (told, wrong) = call("build", &asked);
            assert!(wrong && told.contains("no Protobench project"), "{told}");
        }
        let kept = [("package.c", "// Mine.\n"), ("package.json", theirs)];
        let kept = kept.map(|(name, text)| (name.to_owned(), text.to_owned()));
        assert_eq!(all(&folder), kept);
    }
}

/// The two that were lost: the files of a package, and a sketch written by
/// hand.
#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn what_a_person_wrote_is_kept_when_firmware_is_built_beside_it() {
    let folder = folder("by-hand");
    std::fs::write(folder.join("package.json"), "{\"name\": \"site\"}").unwrap();
    std::fs::write(folder.join("package.c"), "// Mine.\n").unwrap();
    std::fs::write(folder.join("package.ino"), "// Mine too.\n").unwrap();
    let before = all(&folder);
    let asked = json!({"path": folder.join("package.json"), "parts": [], "nets": [], "code": C});
    let (told, wrong) = call("build", &asked);
    assert!(wrong, "{told}");
    assert_eq!(all(&folder), before);

    std::fs::write(folder.join("mine.ino"), "// A sketch.\n").unwrap();
    std::fs::write(folder.join("mine.c"), "// And C.\n").unwrap();
    std::fs::write(folder.join("mine.hex"), "nothing\n").unwrap();
    let asked = json!({"path": folder.join("mine"), "parts": [], "code": C});
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    for (name, was) in [
        ("mine.before.ino", "// A sketch.\n"),
        ("mine.before.c", "// And C.\n"),
        ("mine.before.hex", "nothing\n"),
    ] {
        assert!(told.contains(name), "{told}");
        assert_eq!(text(&folder, name), was);
    }
    assert_eq!(text(&folder, "mine.c"), C);
    assert!(!folder.join("mine.ino").exists());
    // Built again, what is there is of the project, and nothing is kept aside.
    let again = "int main(void) { for (;;) ; }\n";
    let asked = json!({"path": folder.join("mine"), "code": again});
    let (told, wrong) = call("build", &asked);
    assert!(!wrong && !told.contains("before"), "{told}");
    assert_eq!(text(&folder, "mine.c"), again);
}

#[test]
fn a_circuit_built_again_keeps_the_firmware_the_project_names() {
    let folder = folder("named");
    let path = folder.join("lampA.json");
    let [.., blink] = &EXAMPLES;
    let (told, wrong) = call("build", &lamp(&path));
    assert!(!wrong, "{told}");
    let named = text(&folder, "lampA.json").replace("lampA.hex", "blink_lampA.hex");
    std::fs::write(&path, named).unwrap();
    std::fs::remove_file(folder.join("lampA.hex")).unwrap();
    std::fs::write(folder.join("blink_lampA.hex"), blink.hex).unwrap();

    let (told, wrong) = call("build", &lamp(&path));
    assert!(
        !wrong && told.contains("Firmware as it was, in blink_lampA.hex"),
        "{told}"
    );
    assert!(!folder.join("lampA.hex").exists());
    assert_eq!(text(&folder, "blink_lampA.hex"), blink.hex);
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 1200}]}));
    assert!(!wrong && told.contains("came on"), "{told}");

    // With the firmware gone, a new name says so and makes none.
    std::fs::remove_file(folder.join("blink_lampA.hex")).unwrap();
    let (told, wrong) = call("build", &json!({"path": path, "name": "Lamp A"}));
    assert!(
        !wrong && told.contains("There is no firmware: blink_lampA.hex"),
        "{told}"
    );
    assert!(!folder.join("blink_lampA.hex").exists());
    let (told, wrong) = call("run", &json!({"path": path}));
    assert!(
        wrong && told.contains("blink_lampA.hex: the firmware the project names is not there"),
        "{told}"
    );
    // A circuit laid again gets one that does nothing, and says that too.
    let (told, wrong) = call("build", &lamp(&path));
    assert!(!wrong && told.contains("does nothing"), "{told}");
    let project = Project::read(&text(&folder, "lampA.json")).unwrap();
    assert_eq!(project.firmware, "blink_lampA.hex");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 5}]}));
    assert!(!wrong, "{told}");
}

#[test]
fn a_rebuild_keeps_what_it_does_not_set() {
    let path = folder("linked").join("lamp.json");
    let mut asked = lamp(&path);
    asked["name"] = json!("Lamp");
    asked["author"] = json!("Ada");
    asked["license"] = json!("MIT");
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let on_file =
        || -> Value { serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap() };
    let mut linked = on_file();
    linked["repository"] = json!("ada/lamp");
    linked["source"] = json!("lamp.c");
    std::fs::write(&path, linked.to_string()).unwrap();

    let (told, wrong) = call("read", &json!({"path": path}));
    assert!(!wrong, "{told}");
    let mut again: Value = serde_json::from_str(told.split_once("\n\n").unwrap().0).unwrap();
    again["path"] = json!(path);
    let (told, wrong) = call("build", &again);
    assert!(!wrong, "{told}");
    assert_eq!(on_file(), linked);

    // Told less, it keeps more: only the circuit is another.
    let (told, wrong) = call("build", &json!({"path": path, "parts": []}));
    assert!(!wrong, "{told}");
    for key in ["name", "author", "license", "repository", "source"] {
        assert_eq!(on_file()[key], linked[key], "{key}");
    }
    assert_eq!(on_file()["parts"], json!([]));
}
