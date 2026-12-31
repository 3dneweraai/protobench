use std::path::{Path, PathBuf};
use std::time::Duration;

use protobench_project::Project;
use serde_json::{Value, json};

use super::super::inside::Source;
use super::super::kept::Runs;
use super::{EXAMPLES, Opened, Place, Sim, bench, call, library, open, run, slug};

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

#[test]
fn a_hole_that_was_meant_as_a_pin_is_told() {
    let folder = folder("hole");
    let mut asked = lamp(&folder.join("lamp"));
    asked["nets"][0] = json!(["d9", "R1.1"]);
    let (told, wrong) = call("build", &asked);
    assert!(
        !wrong && told.contains("d9 is a hole of the breadboard") && told.contains("Pin D9"),
        "{told}"
    );
    // A hole that something else uses is meant as one, and so is one that is
    // called like no pin.
    let mut asked = lamp(&folder.join("lamp"));
    asked["parts"][0]["legs"] = json!(["b9", "b13"]);
    asked["nets"] = json!([
        ["D8", "d9"],
        ["R1.2", "D1.+"],
        ["D1.-", "GND"],
        ["5V", "d25"]
    ]);
    let (told, wrong) = call("build", &asked);
    assert!(!wrong && !told.contains("is a hole of"), "{told}");
}

/// What `build` says of something it refuses.
fn refused(folder: &Path, change: Value) -> String {
    let mut asked = lamp(&folder.join("lamp"));
    let Value::Object(change) = change else {
        panic!("{change}");
    };
    asked.as_object_mut().unwrap().extend(change);
    let (told, wrong) = call("build", &asked);
    assert!(wrong, "{told}");
    assert_eq!(all(folder), []);
    told
}

#[test]
fn a_net_that_joins_nothing_is_refused() {
    let folder = folder("one-end");
    for net in [json!(["D9"]), json!([]), json!(["D9", "D9"])] {
        let told = refused(&folder, json!({"nets": [["D8", "R1.1"], net]}));
        assert!(told.contains("a net joins two ends or more"), "{told}");
    }
}

#[test]
fn an_argument_of_the_wrong_type_is_refused() {
    let folder = folder("types");
    for (change, said) in [
        (json!({"code": 5}), "`code` is a text, not 5"),
        (json!({"name": 5}), "`name` is a text, not 5"),
        (json!({"author": ["Ada"]}), "`author` is a text, not"),
        (json!({"layout": true}), "`layout` is a text, not true"),
        (json!({"nets": "D9"}), "`nets` is a list, not \"D9\""),
        (json!({"code": ""}), "`code` is empty"),
        (json!({"code": " \n"}), "`code` is empty"),
    ] {
        let told = refused(&folder, change);
        assert!(told.contains(said), "{told}");
    }
    let asked = json!({"path": "example:dimmer", "steps": [{"ms": 5}], "picture": "yes"});
    let (told, wrong) = call("run", &asked);
    assert!(
        wrong && told.contains("`picture` is true or false, not \"yes\""),
        "{told}"
    );
    let (told, wrong) = call("read", &json!({"path": 5}));
    assert!(wrong && told.contains("`path` is a text, not 5"), "{told}");
}

#[test]
fn every_setting_is_held_to_its_range() {
    let folder = folder("ranges");
    for cm in [-5.0, 1.9, 500.0] {
        let part = json!([{"id": "U1", "kind": "distance_sensor", "cm": cm}]);
        let told = refused(&folder, json!({"parts": part, "nets": []}));
        let said = format!("U1: `cm` is from 2 to 400, not {cm}");
        assert!(told.contains(&said), "{told}");
    }
    let steps = json!([{"set": "U1", "cm": 500}, {"ms": 5}]);
    let asked = json!({"path": "example:parking-sensor", "steps": steps});
    let (told, wrong) = call("run", &asked);
    assert!(wrong && told.contains("from 2 to 400"), "{told}");
    // No number a part is set to goes without: one far below what any takes
    // is refused for every kind.
    for kind in library::kinds() {
        let told = serde_json::to_value(kind).unwrap();
        for (key, usual) in told.as_object().unwrap() {
            if !usual.is_number() {
                continue;
            }
            let mut part = told.clone();
            part["id"] = json!("X1");
            part[key] = json!(-1_000_000);
            let told = refused(&folder, json!({"parts": [part], "nets": []}));
            assert!(told.contains(&format!("X1: `{key}` is ")), "{told}");
        }
    }
}

#[test]
fn a_whole_number_may_be_written_with_a_point() {
    let run = |steps: Value| call("run", &json!({"path": "example:volume", "steps": steps}));
    let (told, wrong) = run(json!([{"set": "ENC1", "position": 1.0}, {"ms": 50.0}]));
    assert!(!wrong && told.contains("after 50 ms"), "{told}");
    assert!(told.contains("position=1:"), "{told}");
    for ms in [json!(0.5), json!(0.0), json!(-5.0), json!("5")] {
        let (told, wrong) = run(json!([{"ms": ms}]));
        assert!(wrong && told.contains("a whole number above 0"), "{told}");
    }
    let (told, wrong) = run(json!([{"ms": 1e30}]));
    assert!(wrong, "{told}");
}

#[test]
fn a_wire_of_no_color_is_refused() {
    let folder = folder("colors");
    for color in ["notacolor", "red", "#12", "#gggggg", ""] {
        let told = refused(&folder, json!({"wires": [["D9", "a20", color]]}));
        assert!(told.contains("such as #d83a34, a red"), "{told}");
    }
    let mut asked = lamp(&folder.join("lamp"));
    asked["wires"] = json!([["D9", "a20", "#12aBef"]]);
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
}

#[test]
fn a_project_that_is_not_there_is_told_with_what_makes_one() {
    let path = folder("nowhere").join("lamp.json");
    for tool in ["read", "check", "run", "show"] {
        let (told, wrong) = call(tool, &json!({"path": path}));
        assert!(
            wrong && told.contains("there is no project there: `build` makes one"),
            "{tool}: {told}"
        );
        assert!(!told.contains("os error"), "{told}");
    }
}

#[test]
fn a_press_on_what_is_no_button_names_what_is_set() {
    let folder = folder("switch");
    let path = folder.join("lamp.json");
    let asked = json!({
        "path": path,
        "parts": [{"id": "S1", "kind": "switch"}, {"id": "D1", "kind": "diode"}],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let press = |id: &str| {
        let steps = json!([{"press": id}, {"ms": 5}]);
        let (told, wrong) = call("run", &json!({"path": path, "steps": steps}));
        assert!(wrong, "{told}");
        told
    };
    let told = press("S1");
    assert!(
        told.contains("{\"set\": \"S1\", \"closed\": true}"),
        "{told}"
    );
    let told = press("D1");
    assert!(told.contains("nothing on it is set"), "{told}");
}

/// Every test here is one who asks, and only one run is kept for them all:
/// what goes on from it is told in one test, on runs of its own.
#[test]
fn a_run_goes_on_from_where_the_last_one_ended() {
    let folder = folder("goes-on");
    let path = folder.join("lamp.json");
    let (told, wrong) = call("build", &lamp(&path));
    assert!(!wrong, "{told}");
    let [.., blink] = &EXAMPLES;
    std::fs::write(folder.join("lamp.hex"), blink.hex).unwrap();
    let (opened, _) = open(Place::Local, &json!({"path": path})).unwrap();
    let runs = Runs::new(1);
    let steps = [json!({"ms": 700}), json!({"ms": 300})];

    // Stopped by the clock, and gone on with, it is where it would be.
    let mut sim = Sim::new(opened.clone()).unwrap();
    let told = run::run(
        &mut sim,
        &steps[..1],
        &Source::default(),
        &Value::Null,
        Duration::ZERO,
    )
    .unwrap();
    assert!(told.contains("\"continue\": true"), "{told}");
    runs.keep("ada", path.clone(), opened.clone(), sim);
    let mut sim = runs.take("ada", &path, &opened).unwrap();
    let left = [json!({"ms": 700 - 21}), json!({"ms": 300})];
    let on = run::run(
        &mut sim,
        &left,
        &Source::default(),
        &Value::Null,
        Duration::from_secs(60),
    )
    .unwrap();
    let mut whole = Sim::new(opened.clone()).unwrap();
    let whole = run::run(
        &mut whole,
        &steps,
        &Source::default(),
        &Value::Null,
        Duration::from_secs(60),
    )
    .unwrap();
    let last = |told: &str| told[told.rfind("At 1.000 s").unwrap()..].to_owned();
    assert_eq!(last(&on), last(&whole));

    // It is of who asked, of that project as it was, and taken once.
    let refused = |who: &str, path: &Path, opened: &Opened| {
        let taken = runs.take(who, path, opened);
        taken.map(|_| ()).unwrap_err()
    };
    let keep = |who: &str| {
        let sim = Sim::new(opened.clone()).unwrap();
        runs.keep(who, path.clone(), opened.clone(), sim);
    };
    assert!(refused("ada", &path, &opened).contains("no run of this project"));
    keep("ada");
    assert!(refused("bob", &path, &opened).contains("no run of this project"));
    assert!(refused("ada", &folder, &opened).contains("no run of this project"));
    let mut other = opened.clone();
    other.project.parts.pop();
    assert!(refused("ada", &path, &other).contains("the project changed"));
    assert!(refused("ada", &path, &opened).contains("no run of this project"));
    // Only so many are kept: the oldest is let go.
    keep("ada");
    keep("bob");
    assert!(refused("ada", &path, &opened).contains("no run of this project"));
    assert!(runs.take("bob", &path, &opened).is_ok());
}

/// What a build of code that does not compile says.
fn broken(folder: &Path, code: &str) -> String {
    let told = refused(folder, json!({"code": code}));
    for hidden in ["/work", "/opt/", "/usr/", "/tmp/", "http"] {
        assert!(!told.contains(hidden), "{hidden}: {told}");
    }
    told
}

#[test]
#[ignore = "needs arduino-cli and avr-gcc, or the container of tools/avr-tools"]
fn what_a_compiler_says_is_told_by_its_cause() {
    let folder = folder("causes");
    let told = broken(&folder, "int x;\n");
    assert!(told.contains("there is no main()"), "{told}");
    let told = broken(&folder, "#include <Arduino.h>\nvoid setup() {}\n");
    assert!(told.contains("there is no loop()"), "{told}");
    let told = broken(&folder, "#include <Arduino.h>\nvoid loop() {}\n");
    assert!(told.contains("there is no setup()"), "{told}");

    // More than the chip holds, in numbers.
    let big = "char big[3000];\nvoid setup() { big[millis() % 3000] = 1; Serial.begin(9600); \
               Serial.println(big[5]); }\nvoid loop() {}\n";
    let told = broken(&folder, big);
    assert!(
        told.contains("bytes of RAM, and the Arduino Uno has 2048")
            && told.contains("take 3188 bytes"),
        "{told}"
    );
    let big = "#include <avr/io.h>\nchar big[3000];\nint main(void) { big[PINB] = 1; for (;;) PORTB \
               = big[PINC]; }\n";
    let told = broken(&folder, big);
    assert!(
        told.contains("take 3000 bytes of RAM, and the Arduino Uno has 2048"),
        "{told}"
    );
    let two = "const char a[20000] PROGMEM = {1};\nconst char b[20000] PROGMEM = {1};\n";
    let sketch = format!(
        "{two}void setup() {{ Serial.begin(9600); Serial.println(pgm_read_byte(&a[millis()]) + \
         pgm_read_byte(&b[millis()])); }}\nvoid loop() {{}}\n"
    );
    let c = format!(
        "#include <avr/io.h>\n#include <avr/pgmspace.h>\n{two}int main(void) {{ for (;;) PORTB = \
         pgm_read_byte(&a[PINC]) + pgm_read_byte(&b[PINC]); }}\n"
    );
    for code in [sketch, c] {
        let told = broken(&folder, &code);
        assert!(
            told.contains("bytes of flash, and the Arduino Uno has 32256"),
            "{told}"
        );
        assert!(told.contains("takes 4"), "{told}");
    }

    // The file and the line of the person, and none of the folders.
    let told = broken(
        &folder,
        "#include <Wire.h>\nvoid setup() { Serial.begin(\"a\"); foo(); }\nvoid loop() {}\n",
    );
    assert!(
        told.contains("sketch.ino:2:35: error: 'foo' was not declared"),
        "{told}"
    );
    assert!(!told.contains("sketch.ino.cpp"), "{told}");
    let told = broken(&folder, "void h(void);\nint main(void) { h(); }\n");
    assert!(told.contains("undefined reference to `h'"), "{told}");
}

#[test]
fn an_example_is_opened_by_its_name() {
    for example in &EXAMPLES {
        let opened = crate::Opened::from_example(&slug(example)).unwrap();
        assert_eq!(opened.project, Project::read(example.project).unwrap());
    }
    let wrong = crate::Opened::from_example("toaster").unwrap_err();
    assert!(wrong.contains("crossing"), "{wrong}");
}

#[test]
fn what_is_told_of_the_bench_is_what_a_run_shows() {
    let (told, wrong) = call("parts", &json!({}));
    assert!(!wrong && !told.contains("not the note"), "{told}");
    assert!(told.contains("a run tells its note in Hz"), "{told}");
    // The melody is played on the passive buzzer: the run says the note.
    let (told, wrong) = call(
        "run",
        &json!({"path": "example:melody", "steps": [{"ms": 100}]}),
    );
    assert!(!wrong && told.contains(" Hz"), "{told}");
}
