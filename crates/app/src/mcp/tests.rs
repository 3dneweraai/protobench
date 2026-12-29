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
    for (tool, (name, takes)) in tools.iter().zip(TAKES) {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert!(tool["description"].as_str().unwrap().len() > 40);
        assert!(tool["title"].is_string(), "{tool}");
        // What it says it takes is what it takes, and nothing else.
        let told = tool["inputSchema"]["properties"].as_object().unwrap();
        let mut told: Vec<&str> = told.keys().map(String::as_str).collect();
        let mut takes = takes.to_vec();
        told.sort_unstable();
        takes.sort_unstable();
        assert_eq!((tool["name"].as_str(), told), (Some(name), takes));
    }
    // Only the file is needed to build: with no parts, the circuit is kept.
    assert_eq!(tools[2]["inputSchema"]["required"], json!(["path"]));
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
fn a_line_that_is_not_text_is_answered_and_the_next_one_is_read() {
    let mut asked = b"\xff\xfe{\n\n{nonsense\n".to_vec();
    asked.extend_from_slice(b"{\"jsonrpc\": \"2.0\", \"id\": 4, \"method\": \"ping\"}\n");
    let mut out = Vec::new();
    serve_on(&asked[..], &mut out).unwrap();
    let out = String::from_utf8(out).unwrap();
    let replies: Vec<Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 3, "{out}");
    assert_eq!(replies[0]["error"]["code"], -32700, "{out}");
    assert!(replies[0]["id"].is_null(), "{out}");
    assert_eq!(replies[1]["error"]["code"], -32700, "{out}");
    assert_eq!(replies[2], json!({"jsonrpc": "2.0", "id": 4, "result": {}}));
}

#[test]
fn what_is_no_request_is_answered_as_none() {
    // Many in a list, a bare value, and one with an id that asks for nothing.
    let many = json!([{"jsonrpc": "2.0", "id": 1, "method": "ping"}]);
    for (message, id) in [
        (many, Value::Null),
        (json!(5), Value::Null),
        (json!({"jsonrpc": "2.0", "id": 3}), json!(3)),
        (json!({"jsonrpc": "2.0", "id": 3, "method": 7}), json!(3)),
    ] {
        let reply = answer(&message).unwrap_or_else(|| panic!("{message} got no answer"));
        assert_eq!(reply["error"]["code"], -32600, "{message}: {reply}");
        assert_eq!(reply["id"], id, "{message}: {reply}");
    }
    // An answer to something nobody asked is let go.
    assert_eq!(
        answer(&json!({"jsonrpc": "2.0", "id": 3, "result": {}})),
        None
    );
}

#[test]
fn a_path_from_home_is_in_the_home_folder() {
    let home = Path::new("/home/ada");
    let at = |path: &str| at_home(path, Some(home));
    assert_eq!(at("~/bench/lamp.json"), home.join("bench/lamp.json"));
    assert_eq!(at("~"), home);
    // Somebody else's home, and a name that only starts like it, are left.
    assert_eq!(at("~bob/lamp.json"), Path::new("~bob/lamp.json"));
    assert_eq!(at("/tmp/~/lamp.json"), Path::new("/tmp/~/lamp.json"));
    assert_eq!(at_home("~/lamp.json", None), Path::new("~/lamp.json"));
    if let Some(home) = std::env::home_dir() {
        let files = files(&json!({"path": "~/bench/lamp"})).unwrap();
        assert_eq!(files.project, home.join("bench/lamp.json"));
    }
}

#[test]
fn an_argument_a_tool_does_not_have_is_refused() {
    let path = bench("misspelled");
    let asked = json!({"path": path, "parts": [], "firmware": "int main(void) {}"});
    let (told, wrong) = call("build", &asked);
    assert!(
        wrong && told.contains("no argument called `firmware`"),
        "{told}"
    );
    assert!(told.contains("code"), "{told}");
    assert!(!Path::new(&path).exists());
    let asked = json!({"path": "example:dimmer", "step": [{"ms": 5}]});
    let (told, wrong) = call("run", &asked);
    assert!(
        wrong && told.contains("it takes path, steps, picture"),
        "{told}"
    );
}

#[test]
fn an_example_is_read_and_run_and_not_written() {
    let (told, wrong) = call("build", &json!({"path": "example:dimmer", "parts": []}));
    assert!(wrong && told.contains("only read and run"), "{told}");
    // Its name alone is no file: the answer says how it is asked for.
    let (told, wrong) = call("read", &json!({"path": "dimmer"}));
    assert!(wrong && told.contains("`example:dimmer`"), "{told}");
    let (told, wrong) = call(
        "run",
        &json!({"path": "example:dimmer", "steps": [{"ms": 5}]}),
    );
    assert!(!wrong && told.contains("At 0.005 s"), "{told}");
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

/// What a part does that its name does not say, as the bench does it.
#[test]
fn the_notes_say_what_the_bench_does() {
    let (told, _) = call("parts", &Value::Null);
    for said in [
        // A servo, a motion sensor and a potentiometer.
        "from 0.5 ms for 0° to 2.5 ms for 180°",
        "OUT is at 3.3 V while something is `moving`, and for 2.5 s after",
        "OUT slides from 1 (`turn` 0) to 2 (`turn` 1)",
        // The adapter behind a display.
        "bit 0 RS, 1 RW, 2 E, 3 the backlight, 4 to 7 its data D4 to D7",
        // The board and the breadboard.
        "GND2 and GND3 are the same ground",
        "d13 is a hole and D13 is a pin",
        "about 15 LEDs each with its resistor",
        "Not yet: the chip as a slave on a bus",
    ] {
        assert!(told.contains(said), "{said}");
    }
    // The servo is where its note says, and the knob slides as its note says.
    let path = bench("knob");
    let asked = json!({
        "path": path,
        "parts": [{"id": "P1", "kind": "potentiometer", "turn": 0.2}],
        "nets": [["GND", "P1.1"], ["A0", "P1.OUT"], ["5V", "P1.2"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 5}]}));
    assert!(!wrong && told.contains("A0 1.00 V"), "{told}");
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
    wrong(
        json!({"parts": [led], "nets": [["D9", "D1.anode"]]}),
        "the legs of a led are + -",
    );
    // An id that is no text is shown as it came.
    wrong(
        json!({"parts": [{"id": 5, "kind": "led"}]}),
        "an `id` of its own, a text with no dot such as \"R1\": one has 5",
    );
    wrong(json!({"parts": [led, led]}), "two are called \"D1\"");
    // A part that is not there, with the ones that are.
    wrong(
        json!({"parts": [led], "nets": [["D9", "D2.+"]]}),
        "no part called D2: there is D1",
    );
    // A pin that is not there, with the ones that are.
    wrong(
        json!({"parts": [led], "nets": [["D99", "D1.+"]]}),
        "no pin, hole or leg: the pins are D0 to D13, A0 to A5, 5V and GND",
    );
    wrong(
        json!({"parts": [led], "nets": [["3.3V", "D1.+"]]}),
        "\"3.3V\" is no pin, hole or leg",
    );
    wrong(
        json!({"parts": [led], "nets": [["PB5", "D1.+"]]}),
        "PB5 is D13 here",
    );
    // A setting out of what it takes, of the wrong sort, or that its kind has
    // not.
    let resistor = |ohms: Value| json!({"parts": [{"id": "R1", "kind": "resistor", "ohms": ohms}]});
    wrong(resistor(json!(-5)), "R1: `ohms` is above 0, not -5");
    wrong(resistor(json!("330")), "R1: `ohms` is a number");
    wrong(
        json!({"parts": [{"id": "R1", "kind": "resistor", "ohm": 330}]}),
        "R1 has no setting called ohm: it has ohms",
    );
    wrong(
        json!({"parts": [{"id": "D1", "kind": "led", "colour": "blue"}]}),
        "D1 has no setting called colour: it has color",
    );
    wrong(
        json!({"parts": [{"id": "D1", "kind": "led", "color": "purple"}]}),
        "`color` is one of red, yellow, green, blue, white",
    );
    wrong(
        json!({"parts": [{"id": "P1", "kind": "potentiometer", "turn": 7}]}),
        "`turn` is from 0 to 1, not 7",
    );
    // The legs of a knob go by their names: its second is not its `2`.
    let knob = json!({"id": "P1", "kind": "potentiometer"});
    wrong(
        json!({"parts": [knob], "nets": [["5V", "P1.1"], ["A0", "P1.2"], ["GND", "P1.3"]]}),
        "\"P1.3\": the legs of a potentiometer are 1 OUT 2",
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

    // With no parts told and no file to keep the circuit of.
    wrong(json!({"name": "Lamp"}), "`parts` is needed");

    let (told, wrong) = call("run", &json!({"path": path}));
    assert!(wrong, "{told}");
}

#[test]
fn a_build_with_no_parts_keeps_the_circuit() {
    let path = bench("kept");
    let asked = json!({
        "path": path,
        "name": "Lamp",
        "author": "Ada",
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let read = || Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let before = read();
    let (told, wrong) = call("build", &json!({"path": path, "name": "Night light"}));
    assert!(
        !wrong && told.contains("The circuit is as it was"),
        "{told}"
    );
    assert!(told.contains("R1.2 — D1.+"), "{told}");
    let after = read();
    assert_eq!(after.name, "Night light");
    assert_eq!(after.author.as_deref(), Some("Ada"));
    assert_eq!((&after.parts, &after.wires), (&before.parts, &before.wires));
    // What is joined is told with the parts it joins.
    let (told, wrong) = call("build", &json!({"path": path, "nets": [["5V", "GND"]]}));
    assert!(wrong && told.contains("`nets` goes with `parts`"), "{told}");
    assert_eq!(read(), after);
    // No parts at all is told with a list of none.
    let (told, wrong) = call("build", &json!({"path": path, "parts": []}));
    assert!(!wrong && read().parts.is_empty(), "{told}");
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
    step(
        json!({"set": "R1", "turn": 7}),
        "R1: `turn` is from 0 to 1, not 7",
    );
    step(
        json!({"set": "R1", "volume": 1}),
        "R1 has no setting called volume: it has ohms, turn",
    );
    step(json!({"set": "R1"}), "says what to set");
    // What a part is, and where, is not set.
    step(
        json!({"set": "R1", "kind": "resistor"}),
        "R1 has no setting called kind",
    );
    step(json!({"press": "R1"}), "no button");
    step(json!({"press": "S9"}), "no part called S9: there is D1, R1");
    step(json!({"ms": 0}), "above 0");
    step(json!({"ms": 999_999}), "at most");
    step(json!({"wait": 5}), "a step is");
    // A step does one thing, and has nothing that is not of it.
    step(
        json!({"set": "R1", "turn": 0.2, "ms": 200}),
        "a step does one thing, and this one has `ms` and `set`",
    );
    step(json!({"ms": 20, "speed": 2}), "also has `speed`");
    // The last one runs, or what the ones before did is never told.
    step(json!({"set": "R1", "turn": 0.2}), "add an `ms` step");

    // Every step is checked before the first one runs: this would take long.
    let steps = |last: Value| json!({"path": path, "steps": [{"ms": 60_000}, last]});
    let started = std::time::Instant::now();
    let (told, wrong) = call("run", &steps(json!({"press": "S9"})));
    assert!(wrong && told.contains("step 2 of 2"), "{told}");
    let (told, wrong) = call("run", &steps(json!({"ms": 60_001})));
    assert!(wrong && told.contains("at most"), "{told}");
    assert!(started.elapsed().as_secs() < 5, "it ran before it checked");

    // One line for what burns, the worst of it, however long it goes on.
    let asked = json!({
        "path": path,
        "parts": [{"id": "D1", "kind": "led"}, {"id": "C1", "kind": "electrolytic", "farads": 0.001}],
        "nets": [["5V", "D1.+"], ["D1.-", "C1.+"], ["C1.-", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 500}]}));
    assert!(!wrong, "{told}");
    assert_eq!(told.matches("DANGER: D1 took").count(), 1, "{told}");

    // What has no limit of its own shorts the supply.
    let asked = json!({
        "path": path,
        "parts": [{"id": "S1", "kind": "button"}],
        "nets": [["5V", "S1.1"], ["S1.2", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let steps = json!([{"press": "S1"}, {"ms": 50}]);
    let (told, wrong) = call("run", &json!({"path": path, "steps": steps}));
    assert!(!wrong && told.contains("DANGER: S1 took"), "{told}");
    assert!(told.contains("a short circuit through it"), "{told}");

    // An LED the wrong way around is said to be.
    let asked = json!({
        "path": path,
        "parts": [{"id": "D1", "kind": "led"}, {"id": "R1", "kind": "resistor"}],
        "nets": [["5V", "R1.1"], ["R1.2", "D1.-"], ["D1.+", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
    assert!(
        !wrong && told.contains("D1 led color=red: 0 A, -5.00 V, the wrong way around"),
        "{told}"
    );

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

/// Each stretch tells what the board said in it, and nothing of before: also
/// when it said more than the monitor keeps.
#[test]
fn a_stretch_tells_only_what_is_new_on_the_serial_port() {
    let mut steps = vec![json!({"ms": 100})];
    for _ in 0..300 {
        steps.extend([json!({"type": "knob"}), json!({"ms": 50})]);
    }
    let (told, wrong) = call("run", &json!({"path": "example:talk", "steps": steps}));
    assert!(!wrong, "{told}");
    let said: Vec<&str> = told.lines().filter(|l| l.contains("serial said")).collect();
    assert_eq!(said.len(), 301, "{}", said.join("\n"));
    for said in &said[1..] {
        assert_eq!(*said, "  serial said: \"The knob is at 307 of 1023.\"");
    }

    // More in one stretch than is kept: the end of it, and a word of that.
    let (opened, _) = open(&json!({"path": "example:talk"})).unwrap();
    let mut sim = Sim::new(opened).unwrap();
    sim.heard.hear(b"before\n");
    sim.heard.typed("");
    sim.heard.hear(b"one\ntwo\n");
    assert_eq!(run::said(&sim), ("one\ntwo".to_owned(), true));
    for n in 0..500 {
        sim.heard.hear(format!("line {n}\n").as_bytes());
    }
    let (said, is_whole) = run::said(&sim);
    assert!(
        !is_whole && said.ends_with("line 499") && !said.contains("one"),
        "{said}"
    );
}

#[test]
fn a_run_stops_when_it_takes_too_long_and_says_how_far_it_got() {
    let (opened, _) = open(&json!({"path": "example:dimmer"})).unwrap();
    let mut sim = Sim::new(opened).unwrap();
    let steps = [
        json!({"ms": 5000}),
        json!({"press": "S1"}),
        json!({"ms": 1000}),
    ];
    // With no time at all, it still ends the stretch it is in as any other.
    let told = run::run(&mut sim, &steps, Duration::ZERO).unwrap();
    assert!(told.contains("after 21 ms of the 5000 asked for"), "{told}");
    assert!(told.contains("D1 led color=white: "), "{told}");
    assert!(told.contains("STOPPED at 0.021 s"), "{told}");
    assert!(
        told.contains("The 5979 ms that were left are for another call"),
        "{told}"
    );
    assert!(!told.contains(", held"), "{told}");
    // With time enough, it does not.
    let mut sim = Sim::new(open(&json!({"path": "example:dimmer"})).unwrap().0).unwrap();
    let told = run::run(&mut sim, &steps, Duration::from_secs(60)).unwrap();
    assert!(
        !told.contains("STOPPED") && told.contains("At 6.000 s, after 1000 ms:"),
        "{told}"
    );
}

/// What flickers a thousand times a second and what blinks slowly look the
/// same to a reading a millisecond. What went through in each tells them
/// apart.
#[test]
fn a_fast_flicker_is_not_told_as_a_slow_blink() {
    use run::{Window, pulse};
    // 976 pulses a second, a quarter of each on, read every millisecond: ten
    // readings on and thirty-one off, over and over.
    let is_on = |ms: u64| ms % 41 < 10;
    let end = |ms: u64| if is_on(ms) { 10.0 } else { 0.0 };
    let flicker: Vec<Window> = (0..1000)
        .map(|ms| Window {
            ms: 1,
            mean: 2.5,
            end: end(ms),
        })
        .collect();
    let told = pulse(&flicker);
    assert!(
        told.contains("pulsed too fast to see, on about 25% of the time"),
        "{told}"
    );
    // A blink that slow lets all or nothing through in each millisecond.
    let blink: Vec<Window> = (0..1000)
        .map(|ms| Window {
            ms: 1,
            mean: end(ms),
            end: end(ms),
        })
        .collect();
    let told = pulse(&blink);
    assert!(
        told.contains("came on 24 times, on 25% of the time"),
        "{told}"
    );
    // Once is one time.
    let once: Vec<Window> = (0..1000)
        .map(|ms| if (100..300).contains(&ms) { 10.0 } else { 0.0 })
        .map(|now| Window {
            ms: 1,
            mean: now,
            end: now,
        })
        .collect();
    assert!(
        pulse(&once).contains("came on 1 time, on 20%"),
        "{}",
        pulse(&once)
    );
    // Nor did what fills a capacitor, beside another or not.
    let path = bench("fills");
    let asked = json!({
        "path": path,
        "parts": [
            {"id": "C1", "kind": "electrolytic", "farads": 0.00047},
            {"id": "C2", "kind": "capacitor"},
            {"id": "R1", "kind": "resistor", "ohms": 470},
        ],
        "nets": [["5V", "R1.1"], ["R1.2", "C1.+", "C2.1"], ["C1.-", "C2.2", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 300}]}));
    assert!(
        !wrong && told.contains("C1 electrolytic") && !told.contains("pulsed"),
        "{told}"
    );
    // What is steady, or only ripples, did not pulse.
    let steady = |ms: u64| Window {
        ms: 1,
        mean: 9.5,
        end: if ms % 2 == 0 { 10.0 } else { 9.0 },
    };
    assert_eq!(pulse(&(0..1000).map(steady).collect::<Vec<_>>()), "");
}

#[test]
fn a_run_tells_how_things_end_up() {
    // A digit that changed is told as it is at the end, not as all it showed.
    let steps = json!([{"ms": 500}, {"set": "U1", "cm": 5}, {"ms": 500}]);
    let run = |steps: Value| {
        let (told, wrong) = call(
            "run",
            &json!({"path": "example:parking-sensor", "steps": steps}),
        );
        assert!(!wrong, "{told}");
        told
    };
    let segments = |told: &str| {
        let lines = told
            .lines()
            .filter(|line| line.contains("D1 seven_segment"));
        let lit = lines.map(|line| line.rsplit_once(": ").unwrap().1.to_owned());
        lit.collect::<Vec<_>>()
    };
    let changed = run(steps);
    let near = run(json!([{"set": "U1", "cm": 5}, {"ms": 1000}]));
    assert_eq!(segments(&changed)[1], segments(&near)[0], "{changed}");
    assert_ne!(segments(&changed)[0], segments(&changed)[1], "{changed}");
    assert!(changed.contains("segments lit at the end: "), "{changed}");
    // The buzzer says whether it is heard, and the LED of the board has a line.
    let buzzer: Vec<&str> = changed
        .lines()
        .filter(|l| l.contains("B1 buzzer"))
        .collect();
    assert!(
        buzzer[0].contains("sounded for") && buzzer[1].contains("sounding"),
        "{changed}"
    );
    assert!(
        changed.contains("  the board's own LED, on D13: "),
        "{changed}"
    );
    assert!(!near.contains("the board's own LED"), "{near}");

    // A shift register tells what is on its outputs.
    let (told, wrong) = call(
        "run",
        &json!({"path": "example:running-light", "steps": [{"ms": 300}]}),
    );
    assert!(!wrong, "{told}");
    let chip = told
        .lines()
        .find(|line| line.contains("U1 shift_register"))
        .unwrap();
    let outputs = chip
        .split_once(", Q7 to Q0: ")
        .unwrap_or_else(|| panic!("{told}"))
        .1;
    assert_eq!(outputs.matches('1').count(), 1, "{told}");
    // Each LED is on when its output is high: the lit one is the one told.
    let pins = ["Q0", "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7"];
    let bits: String = outputs.chars().filter(|c| *c != ' ').collect();
    let high = pins[7 - bits.find('1').unwrap()];
    let (read, _) = call("read", &json!({"path": "example:running-light"}));
    assert!(read.contains(high), "{read}");
}

#[test]
fn a_sketch_is_told_from_firmware() {
    let sketch = "void setup() { pinMode(13, OUTPUT); }\nvoid loop() { digitalWrite(13, HIGH); }";
    assert!(firmware::sketch(sketch).contains("plain C"));
    let plain = "#include <avr/io.h>\nint main(void) { DDRB = 1 << PB5; for (;;) {} }";
    assert_eq!(firmware::sketch(plain), "");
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
    assert!(!told.contains("Arduino sketch"), "{told}");
    // A sketch is told what firmware is here, before the errors it gets.
    broken["code"] = json!("void setup() { pinMode(8, OUTPUT); }\nvoid loop() {}\n");
    let (told, wrong) = call("build", &broken);
    assert!(
        wrong && told.starts_with("This looks like an Arduino sketch"),
        "{told}"
    );
    assert!(told.contains("does not compile"), "{told}");
}

/// With no parts told, only the firmware changes.
#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn firmware_alone_is_changed_when_no_parts_are_told() {
    let path = bench("firmware-alone");
    let code = |pin: &str| {
        format!(
            "#include <avr/io.h>\nint main(void) {{\n    DDRB = 1 << {pin};\n    PORTB = 1 << \
             {pin};\n    for (;;) {{}}\n}}\n"
        )
    };
    let asked = json!({
        "path": path,
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
        "code": code("PB1"),
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let before = std::fs::read_to_string(&path).unwrap();
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
    assert!(!wrong && told.contains("D1 led color=red: 0 A"), "{told}");
    // The right pin, and nothing said of the circuit.
    let (told, wrong) = call("build", &json!({"path": path, "code": code("PB0")}));
    assert!(!wrong && told.contains("Firmware compiled"), "{told}");
    assert!(told.contains("The circuit is as it was"), "{told}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert_eq!(
        std::fs::read_to_string(path.replace(".json", ".c")).unwrap(),
        code("PB0")
    );
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
    assert!(!wrong && told.contains("D1 led color=red: 13."), "{told}");
}

/// PWM at 976 Hz, which a reading a millisecond takes for a slow blink, and
/// the LED of the board, which is no part.
#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn firmware_that_flickers_is_told_from_firmware_that_blinks() {
    let path = bench("flickers");
    // Timer 0, fast PWM on D6 with a prescaler of 64: 976.6 Hz, a quarter on.
    // And D13 on for 100 ms and off for 100 ms.
    let code = "#include <avr/io.h>\n#include <util/delay.h>\nint main(void) {\n    DDRD = 1 << PD6;\n    \
                DDRB = 1 << PB5;\n    OCR0A = 63;\n    TCCR0A = (1 << COM0A1) | (1 << WGM01) | (1 << \
                WGM00);\n    TCCR0B = (1 << CS01) | (1 << CS00);\n    for (;;) {\n        PORTB ^= 1 << \
                PB5;\n        _delay_ms(100);\n    }\n}\n";
    let asked = json!({
        "path": path,
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D6", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
        "code": code,
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 1000}]}));
    assert!(!wrong, "{told}");
    let led = told.lines().find(|line| line.contains("D1 led")).unwrap();
    assert!(
        led.contains("pulsed too fast to see, on about 25% of the time"),
        "{told}"
    );
    let board = told
        .lines()
        .find(|line| line.contains("the board's own LED"));
    let board = board.unwrap_or_else(|| panic!("{told}"));
    assert!(
        board.contains("came on 5 times") || board.contains("came on 4 times"),
        "{told}"
    );
}
