use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::Project;
use serde_json::{Value, json};

use super::*;

fn ask(method: &str, params: &Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params});
    let reply = answer(&message).unwrap();
    assert_eq!(reply["id"], 7);
    reply
}

/// What a tool answers, and whether it said that something is wrong.
fn call(name: &str, args: &Value) -> (String, bool) {
    let reply = ask("tools/call", &json!({"name": name, "arguments": args}));
    let result = &reply["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_owned();
    (text, result["isError"] == true)
}

/// A folder of its own for a test, and a project file in it.
fn bench(name: &str) -> String {
    let folder =
        std::env::temp_dir().join(format!("protobench-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder.join("bench.json").to_string_lossy().into_owned()
}

/// The points of a project with more than one name at them, in an order that
/// does not depend on where things are.
fn nets(project: &Project) -> Vec<Vec<String>> {
    let mut nets: Vec<Vec<String>> = circuit::points(project)
        .into_iter()
        .filter(|names| names.len() > 1)
        .collect();
    for names in &mut nets {
        names.sort();
    }
    nets.sort();
    nets
}

#[test]
fn it_speaks_the_protocol() {
    let hello = ask("initialize", &json!({"protocolVersion": "2025-03-26"}));
    assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(hello["result"]["serverInfo"]["name"], "protobench");
    // One it does not know gets the newest it does.
    let hello = ask("initialize", &json!({"protocolVersion": "1999-01-01"}));
    assert_eq!(hello["result"]["protocolVersion"], VERSIONS[0]);
    assert_eq!(ask("ping", &Value::Null)["result"], json!({}));
    assert_eq!(ask("resources/list", &Value::Null)["error"]["code"], -32601);
    let no_tool = ask("tools/call", &json!({"name": "solder"}));
    assert_eq!(no_tool["error"]["code"], -32602);
    // What only tells is not answered.
    let told = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    assert_eq!(answer(&told), None);

    let tools = ask("tools/list", &Value::Null);
    let tools = tools["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["parts", "read", "build", "run", "show"]);
    for tool in tools {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert!(tool["description"].as_str().unwrap().len() > 40);
        assert!(tool["title"].is_string(), "{tool}");
    }
    // What changes nothing says so, for a client to let it go with no asking.
    let reads: Vec<&str> = tools
        .iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] == true)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(reads, ["parts", "read", "run"]);

    // An example has no file for a window to follow.
    let (told, wrong) = call("show", &json!({"path": "example:crossing"}));
    assert!(wrong && told.contains("`build`"), "{told}");
}

#[test]
fn every_kind_is_told_with_a_note() {
    let (told, wrong) = call("parts", &Value::Null);
    assert!(!wrong);
    for kind in library::kinds() {
        let name = circuit::tag(kind);
        let line = told
            .lines()
            .find(|line| line.starts_with(&format!("  {name}: ")));
        let line = line.unwrap_or_else(|| panic!("{name} is not told"));
        assert!(line.contains(" — "), "{name} has no note in NOTES");
        assert!(line.contains(&circuit::legs_of(kind)), "{line}");
    }
    for example in &EXAMPLES {
        assert!(told.contains(&format!("example:{} ", slug(example))));
    }
}

#[test]
fn examples_are_read_with_their_source() {
    let (told, wrong) = call("read", &json!({"path": "example:dimmer"}));
    assert!(!wrong, "{told}");
    let (project, joined) = told.split_once("\n\n").unwrap();
    let project: Value = serde_json::from_str(project).unwrap();
    assert_eq!(project["parts"][1]["id"], "R2");
    assert!(project["code"].as_str().unwrap().contains("TCCR1A"));
    assert!(joined.contains("D9 — R2.1"), "{joined}");
    assert!(joined.contains("R2.2 — D1.+"), "{joined}");
    let (told, wrong) = call("read", &json!({"path": "example:toaster"}));
    assert!(wrong && told.contains("no example"), "{told}");
}

/// Each example taken apart and laid again from what is joined alone comes
/// out as the same circuit, and does the same.
#[test]
fn every_example_is_laid_again_from_what_is_joined() {
    for example in &EXAMPLES {
        let name = slug(example);
        let before = Opened::read(example.project, |_| Ok(example.hex.to_owned())).unwrap();
        let mut asked = circuit::told(&before.project);
        for part in asked["parts"].as_array_mut().unwrap() {
            let part = part.as_object_mut().unwrap();
            part.remove("legs");
            part.remove("stand");
        }
        asked["wires"] = json!([]);
        asked["nets"] = json!(nets(&before.project));
        if !before.project.breadboard {
            asked["layout"] = json!("loose");
        }
        let after = circuit::lay(&asked, "again", &before.project.firmware);
        let after = after.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(nets(&after), nets(&before.project), "{name}");
        assert_eq!(after.breadboard, before.project.breadboard, "{name}");
        // Nothing lands on anything: every hole is taken once.
        for (n, part) in after.parts.iter().enumerate() {
            assert_eq!(
                after.allows(&part.legs, Some(n)),
                Ok(()),
                "{name} {}",
                part.id
            );
        }

        // And both do the same for half a second.
        let currents = |project: &Project| {
            let mut built = protobench_project::build(project, &before.program).unwrap();
            let end = built.bench.now() + Span::from_ms(500);
            built.run_until(end).unwrap();
            let parts = 0..project.parts.len();
            parts
                .flat_map(|part| built.branch_charges(part))
                .collect::<Vec<_>>()
        };
        for (was, is) in currents(&before.project).iter().zip(currents(&after)) {
            let (was, is) = (was.unwrap_or(0.0), is.unwrap_or(0.0));
            assert!(
                (was - is).abs() <= 1e-9 + was.abs() * 0.01,
                "{name}: {was} {is}"
            );
        }
    }
}

#[test]
fn a_circuit_is_built_from_what_is_joined_and_run() {
    let path = bench("lamp");
    let asked = json!({
        "path": path,
        "name": "Lamp",
        "parts": [
            {"id": "R1", "kind": "resistor", "ohms": 330},
            {"id": "D1", "kind": "led", "color": "green"},
            {"id": "S1", "kind": "button"},
        ],
        "nets": [["5V", "S1.1"], ["S1.2", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    assert!(
        told.contains("5V — S1.1") && told.contains("R1.2 — D1.+"),
        "{told}"
    );
    assert!(!told.contains("Joined to nothing"), "{told}");
    // What it wrote opens as any project does, with a program that does nothing.
    let text = std::fs::read_to_string(&path).unwrap();
    let project = Project::read(&text).unwrap();
    assert_eq!(
        (project.name.as_str(), project.firmware.as_str()),
        ("Lamp", "bench.hex")
    );
    let hex = std::fs::read_to_string(path.replace(".json", ".hex")).unwrap();
    assert_eq!(parse_hex(&hex).unwrap(), [0xCFFF]);

    // The light is off until the button is held.
    let steps = json!([{"ms": 50}, {"press": "S1"}, {"ms": 50}, {"release": "S1"}, {"ms": 50}]);
    let (told, wrong) = call("run", &json!({"path": path, "steps": steps}));
    assert!(!wrong, "{told}");
    let leds: Vec<&str> = told
        .lines()
        .filter(|line| line.contains("D1 led"))
        .collect();
    assert_eq!(leds.len(), 3, "{told}");
    assert!(
        leds[0].contains(": 0 A") && leds[2].contains(": 0 A"),
        "{told}"
    );
    assert!(
        leds[1].contains("mA") && told.contains("S1 button: "),
        "{told}"
    );
    assert!(
        told.contains(", held") && !told.contains("DANGER"),
        "{told}"
    );

    // Read back, it is what `build` takes, and builds the same again.
    let (told, _) = call("read", &json!({"path": path}));
    let mut again: Value = serde_json::from_str(told.split_once("\n\n").unwrap().0).unwrap();
    again["path"] = json!(path);
    let (told, wrong) = call("build", &again);
    assert!(!wrong, "{told}");
    assert_eq!(
        Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap(),
        project
    );
}

#[test]
fn what_is_wrong_is_said_and_nothing_is_written() {
    let path = bench("wrong");
    let wrong = |asked: Value, said: &str| {
        let mut asked = asked;
        asked["path"] = json!(path);
        let (told, wrong) = call("build", &asked);
        assert!(wrong && told.contains(said), "{told}");
        assert!(!std::path::Path::new(&path).exists());
    };
    let led = json!({"id": "D1", "kind": "led"});
    wrong(
        json!({"parts": [{"id": "D1", "kind": "lamp"}]}),
        "no kind called",
    );
    wrong(json!({"parts": [led, led]}), "an `id` of its own");
    wrong(
        json!({"parts": [led], "nets": [["D9", "D1.anode"]]}),
        "the legs of a led are + -",
    );
    wrong(
        json!({"parts": [led], "nets": [["D9", "D2.+"]]}),
        "no part called D2",
    );
    wrong(
        json!({"parts": [led], "nets": [["D99", "D1.+"]]}),
        "no pin, hole or leg",
    );
    wrong(
        json!({"parts": [{"id": "R1", "kind": "resistor", "ohms": -5}]}),
        "impossible value",
    );
    wrong(
        json!({"parts": [{"id": "R1", "kind": "resistor", "legs": ["a1"]}]}),
        "legs of a resistor",
    );
    let two = json!([{"id": "R1", "kind": "resistor", "legs": ["a1", "a5"]}, {"id": "D1", "kind": "led", "legs": ["a5", "a6"]}]);
    wrong(json!({"parts": two}), "a5 is taken");
    // Legs given in holes that are one point join what was told apart.
    let joined = json!([{"id": "R1", "kind": "resistor", "legs": ["a1", "a5"]}, {"id": "D1", "kind": "led", "legs": ["b5", "b6"]}]);
    wrong(
        json!({"parts": joined, "nets": [["D2", "R1.2"], ["D3", "D1.+"]]}),
        "told apart",
    );

    let (told, wrong) = call("run", &json!({"path": path}));
    assert!(wrong, "{told}");
}

#[test]
fn a_run_tells_what_a_table_would_not_forgive() {
    let path = bench("burnt");
    let asked = json!({
        "path": path,
        "parts": [{"id": "D1", "kind": "led"}, {"id": "R1", "kind": "potentiometer"}],
        "nets": [["5V", "D1.+", "R1.1"], ["GND", "D1.-", "R1.2"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
    assert!(!wrong && told.contains("DANGER: D1 took"), "{told}");
    assert!(
        told.contains("R1 potentiometer ohms=10000.0 turn=0.5"),
        "{told}"
    );

    let step = |step: Value, said: &str| {
        let (told, wrong) = call("run", &json!({"path": path, "steps": [step]}));
        assert!(wrong && told.contains(said), "{told}");
    };
    step(json!({"set": "R1", "turn": 7}), "impossible value");
    step(
        json!({"set": "R1", "volume": 1}),
        "no setting called volume",
    );
    step(json!({"press": "R1"}), "no button");
    step(json!({"press": "S9"}), "no part called S9");
    step(json!({"ms": 0}), "above 0");
    step(json!({"ms": 999_999}), "at most");
    step(json!({"wait": 5}), "a step is");

    // A short is seen before anything runs.
    let asked = json!({"path": path, "parts": [], "nets": [["5V", "GND"]]});
    let (told, wrong) = call("build", &asked);
    assert!(
        !wrong && told.contains("DANGER: 5V is joined straight to GND"),
        "{told}"
    );
}

#[test]
fn a_run_tells_what_the_board_says_and_shows() {
    let steps = json!([{"ms": 300}, {"type": "on"}, {"ms": 300}]);
    let (told, wrong) = call("run", &json!({"path": "example:talk", "steps": steps}));
    assert!(!wrong, "{told}");
    let said: Vec<&str> = told.lines().filter(|l| l.contains("serial said")).collect();
    assert_eq!(said.len(), 2, "{told}");
    assert!(
        said[0].contains("Hello") && said[1].contains("The light is on."),
        "{told}"
    );

    let steps = json!([{"ms": 400}]);
    let (told, wrong) = call(
        "run",
        &json!({"path": "example:thermometer", "steps": steps}),
    );
    assert!(
        !wrong && told.contains("it shows, lit: |") && told.contains("23.0°C"),
        "{told}"
    );
}

#[test]
fn parts_lie_loose_when_asked() {
    let asked = json!({
        "layout": "loose",
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D7", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    });
    let project = circuit::lay(&asked, "loose", "loose.hex").unwrap();
    assert!(!project.breadboard && project.parts.iter().all(protobench_project::Part::is_loose));
    assert_eq!(project.wires.len(), 3);
    assert_eq!(nets(&project).len(), 3);
}

#[test]
fn bytes_are_told_in_base64() {
    let told = |text: &str| base64(text.as_bytes());
    assert_eq!(told(""), "");
    assert_eq!(told("f"), "Zg==");
    assert_eq!(told("fo"), "Zm8=");
    assert_eq!(told("foo"), "Zm9v");
    assert_eq!(told("foobar"), "Zm9vYmFy");
    assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
}

#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn firmware_is_compiled_from_its_source() {
    let path = bench("blinks");
    let code = "#include <avr/io.h>\n#include <util/delay.h>\nint main(void) {\n    DDRB = 1 << PB0;\n    \
                for (;;) {\n        PORTB ^= 1 << PB0;\n        _delay_ms(100);\n    }\n}\n";
    let asked = json!({
        "path": path,
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
        "code": code,
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong && told.contains("Firmware compiled"), "{told}");
    assert_eq!(
        std::fs::read_to_string(path.replace(".json", ".c")).unwrap(),
        code
    );
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 1000}]}));
    assert!(!wrong, "{told}");
    // On, off, on: five times in a second.
    let led = told.lines().find(|line| line.contains("D1 led")).unwrap();
    assert!(
        led.contains("came on 5 times") || led.contains("came on 4 times"),
        "{told}"
    );

    let mut broken = asked.clone();
    broken["code"] = json!("int main(void) { return nothing; }");
    let (told, wrong) = call("build", &broken);
    assert!(
        wrong && told.contains("does not compile") && told.contains("main.c:1"),
        "{told}"
    );
}
