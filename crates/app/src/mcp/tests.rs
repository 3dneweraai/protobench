use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::Project;
use serde_json::{Value, json};

use super::*;

/// A circuit on another board than an Uno.
mod boards;
/// What is wrong with a circuit is told as data, and cured by its name.
mod problems;
/// What is of a person is not lost, and what is wrong is said.
mod safety;
/// What to buy, and how to wire it by hand.
mod shopping;
/// Which side a part is laid on, asked for or not.
mod sides;
/// A person at the window and an assistant on one project.
mod together;
mod truth;

pub(crate) fn ask(method: &str, params: &Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params});
    let reply = answer(&message).unwrap();
    assert_eq!(reply["id"], 7);
    reply
}

/// What a tool answers, and whether it said that something is wrong.
pub(crate) fn call(name: &str, args: &Value) -> (String, bool) {
    let reply = ask("tools/call", &json!({"name": name, "arguments": args}));
    let result = &reply["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_owned();
    (text, result["isError"] == true)
}

/// A folder of its own for a test, and a project file in it.
pub(super) fn bench(name: &str) -> String {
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
    let named = |tool: &Value| tool["name"].as_str().map(str::to_owned);
    let names: Vec<String> = tools.iter().filter_map(named).collect();
    let all: Vec<&str> = tool::all().iter().map(|tool| tool.name).collect();
    assert_eq!(names, all);
    for (told, tool) in tools.iter().zip(tool::all()) {
        assert_eq!(told["inputSchema"]["type"], "object", "{told}");
        assert!(told["description"].as_str().unwrap().len() > 40);
        assert!(told["title"].is_string(), "{told}");
        assert!(told["annotations"]["readOnlyHint"].is_boolean(), "{told}");
        // What it says it takes is what it takes, and nothing else.
        let schema = told["inputSchema"]["properties"].as_object().unwrap();
        assert_eq!(schema.len(), tool.takes.len(), "{told}");
        for takes in tool.takes {
            assert!(schema[takes.name]["description"].is_string(), "{told}");
        }
        let (said, wrong) = call(tool.name, &json!({"nothing_has_this": 1}));
        assert!(wrong && said.contains("`nothing_has_this`"), "{said}");
    }
    let one = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap();
    // Only the file is needed to build: with no parts, the circuit is kept.
    assert_eq!(one("build")["inputSchema"]["required"], json!(["path"]));
    // What changes nothing says so, for a client to let it go with no asking.
    for (name, reads) in [
        ("parts", true),
        ("read", true),
        ("build", false),
        ("run", true),
        ("show", false),
    ] {
        assert_eq!(one(name)["annotations"]["readOnlyHint"], reads, "{name}");
    }

    // An example has no file for a window to follow.
    let (told, wrong) = call("show", &json!({"path": "example:crossing"}));
    assert!(wrong && told.contains("`build`"), "{told}");
}

#[test]
fn a_real_board_is_not_touched_without_its_port() {
    let (told, wrong) = call("send", &json!({"path": "example:crossing"}));
    assert!(wrong && told.contains("`port` names the port"), "{told}");
    let asked = json!({"path": "example:crossing", "port": "/dev/no-such-port"});
    let (told, wrong) = call("send", &asked);
    assert!(wrong && told.contains("there is no port"), "{told}");
    let (told, wrong) = call("hear", &json!({"port": "/dev/no-such-port"}));
    assert!(wrong && told.contains("there is no port"), "{told}");
    let (told, wrong) = call("hear", &json!({"port": "COM3", "ms": "long"}));
    assert!(wrong && told.contains("`ms` is a whole number"), "{told}");
}

#[test]
fn a_report_is_written_for_the_person_and_says_that_nothing_was_sent() {
    let saw = "The LED stays dark at 5 V.\nIt should shine.";
    let (told, wrong) = call("report", &json!({ "saw": saw }));
    assert!(!wrong, "{told}");
    assert!(told.starts_with("Nothing was sent"), "{told}");
    let (_, event) = told.split_once("where they like:\n").unwrap();
    let event: Value = serde_json::from_str(event).unwrap();
    assert_eq!(event["logentry"]["formatted"], saw);
    assert_eq!(event["environment"], "mcp");
    // Of what was called only the names are there.
    let did = event["breadcrumbs"]["values"].as_array().unwrap();
    let last = did.last().unwrap()["message"].as_str().unwrap();
    assert!(last.starts_with("called a tool: "), "{last}");
    let issue = "https://github.com/3dneweraai/protobench/issues/new?title=The%20LED";
    assert!(told.contains(issue), "{told}");

    for nothing in [
        json!({}),
        json!({"saw": "  "}),
        json!({"saw": "é".repeat(4001)}),
    ] {
        let (told, wrong) = call("report", &nothing);
        assert!(wrong && told.contains("`saw` is"), "{told}");
    }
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
        let files = files(Place::Local, &json!({"path": "~/bench/lamp"})).unwrap();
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
        wrong && told.contains("it takes path, steps, watch, picture"),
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
        assert!(line.contains(" — "), "{name} has no note in its guide.json");
        assert!(line.contains(&circuit::legs_of(kind)), "{line}");
    }
    for example in &EXAMPLES {
        assert!(told.contains(&format!("example:{} ", slug(example))));
    }
}

/// The libraries a sketch may include, and how each part is driven with one.
#[test]
fn the_libraries_are_told_and_so_is_an_example_with_one() {
    let (told, _) = call("parts", &Value::Null);
    let there = lines(&told, "Libraries, by what a sketch includes: ")[0];
    for library in crate::libraries::kept(crate::firmware::Kit::Avr) {
        let is_for_others = library.header == "Adafruit_I2CDevice.h";
        assert_eq!(there.contains(library.header), !is_for_others, "{there}");
    }
    for (kind, with) in [
        ("servo", "attach(9, 500, 2500)"),
        ("keypad", "getKey()"),
        ("dht22", "DHT22)"),
        ("oled", "Adafruit_SSD1306 display(128, 64"),
    ] {
        assert!(lines(&told, &format!("  {kind}: "))[0].contains(with));
    }
    assert!(told.contains("; also as a sketch, with Adafruit NeoPixel, and with FastLED"));

    let (told, wrong) = call("read", &json!({"path": "example:rainbow"}));
    assert!(!wrong && told.contains("#include <Adafruit_NeoPixel.h>"));
    assert!(told.contains("with an Arduino sketch, by FastLED:\n\n// The rainbow"));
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

#[test]
fn the_schematic_comes_as_data_and_as_a_drawing() {
    let ask = |args: Value| {
        let params = json!({"name": "schematic", "arguments": args});
        let ask = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params});
        answer(&ask).unwrap()["result"].clone()
    };
    let told = ask(json!({"path": "example:dimmer"}));
    assert_eq!(told["isError"], false, "{told}");
    let [netlist, drawing] = [0, 1].map(|n| told["content"][n]["text"].as_str().unwrap());
    let netlist: Value = serde_json::from_str(netlist).unwrap();
    let nets = netlist["nets"].as_array().unwrap();
    let net = |name: &str| nets.iter().find(|net| net["name"] == name).unwrap();
    assert_eq!(net("GND")["kind"], "ground");
    assert_eq!(net("5V")["kind"], "supply");
    assert_eq!(net("D9")["pins"], json!(["D9"]));
    assert_eq!(net("D9")["legs"], json!(["R2.1"]));
    assert_eq!(net("N1")["legs"], json!(["R2.2", "D1.+"]));
    let resistor = json!({"id": "R2", "kind": "resistor", "value": "220 Ω"});
    assert_eq!(netlist["parts"][1], resistor);
    assert!(drawing.starts_with("<svg ") && drawing.ends_with("</svg>"));
    for part in ["R1", "R2", "D1", "S1"] {
        assert!(drawing.contains(&format!(">{part}</text>")), "{part}");
    }

    let told = ask(json!({"path": "example:dimmer", "svg": false}));
    assert_eq!(told["content"].as_array().unwrap().len(), 1);

    let told = ask(json!({"path": "example:dimmer", "format": "kicad"}));
    assert_eq!(told["isError"], false, "{told}");
    let texts = told["content"].as_array().unwrap();
    let texts: Vec<&str> = texts.iter().map(|t| t["text"].as_str().unwrap()).collect();
    let [_, names, files @ ..] = &texts[..] else {
        panic!("{texts:?}");
    };
    let names: Value = serde_json::from_str(names).unwrap();
    assert!(names["folder"].as_str().unwrap().ends_with("-kicad"));
    let names = names["files"].as_array().unwrap();
    assert_eq!(names.len(), files.len());
    let sheet = names
        .iter()
        .position(|name| name.as_str().unwrap().ends_with(".kicad_sch"));
    let sheet = files[sheet.unwrap()];
    assert!(sheet.starts_with("(kicad_sch") && sheet.ends_with(')'));
    assert!(sheet.contains("Device:LED"), "{sheet}");
    let (told, wrong) = call(
        "schematic",
        &json!({"path": "example:dimmer", "format": "gerber"}),
    );
    assert!(wrong && told.contains("gerber"), "{told}");
    let (told, wrong) = call("schematic", &json!({"path": "example:toaster"}));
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
fn a_button_is_built_on_its_four_legs() {
    let path = bench("four-legs");
    let build = |legs: Value, wires: Value| {
        let mut button = json!({"id": "S1", "kind": "button"});
        if !legs.is_null() {
            button["legs"] = legs;
        }
        let asked = json!({
            "path": path,
            "parts": [button],
            "nets": [["D2", "S1.1"], ["S1.2", "GND"]],
            "wires": wires,
        });
        call("build", &asked)
    };
    let (told, wrong) = build(Value::Null, json!([]));
    assert!(!wrong && told.contains("its other two legs in"), "{told}");
    let project = Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(project.parts[0].holes().len(), 4);

    // A wire on a leg with no name is on the button.
    let wires = json!([["D2", "j10"], ["a12", "GND"]]);
    let (told, wrong) = build(json!(["e10", "f12"]), wires);
    assert!(!wrong, "{told}");
    let there = "S1 e10 f12, and its other two legs in f10, joined to e10, and e12, joined to f12";
    assert!(told.contains(there), "{told}");
    assert!(told.contains("2 wires"), "{told}");

    // As in older projects, and it is told of.
    let (told, wrong) = build(json!(["e10", "f10"]), json!([]));
    assert!(
        !wrong && told.contains("S1 e10 f10, a button with two legs"),
        "{told}"
    );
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
        "no pin, hole or leg: the pins are D0 to D13, A0 to A5, 3V3, 5V and GND",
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

    // And all of what would burn is told, not only the first, with what to do.
    let asked = json!({
        "path": path,
        "parts": [{"id": "D1", "kind": "led"}, {"id": "D2", "kind": "led"}],
        "nets": [["D8", "D1.+"], ["D9", "D2.+"], ["GND", "D1.-", "D2.-"]],
    });
    let (built, wrong) = call("build", &asked);
    assert!(!wrong, "{built}");
    let (ran, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
    assert!(!wrong, "{ran}");
    for told in [built, ran] {
        for id in ["D1", "D2"] {
            let line = told.lines().map(str::trim);
            let mut line = line.filter(|line| line.starts_with(&format!("DANGER: {id} ")));
            let said = line.next().unwrap_or_else(|| panic!("{told}"));
            assert!(said.contains("Put a 220 Ω resistor"), "{said}");
            assert_eq!(line.next(), None, "{told}");
        }
    }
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
    let (opened, _) = open(Place::Local, &json!({"path": "example:talk"})).unwrap();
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
    let (opened, _) = open(Place::Local, &json!({"path": "example:dimmer"})).unwrap();
    let mut sim = Sim::new(opened).unwrap();
    let steps = [
        json!({"ms": 5000}),
        json!({"press": "S1"}),
        json!({"ms": 1000}),
    ];
    // With no time at all, it still ends the stretch it is in as any other.
    let nowhere = inside::Source::default();
    let told = run::run(&mut sim, &steps, &nowhere, &Value::Null, Duration::ZERO).unwrap();
    assert!(told.contains("after 21 ms of the 5000 asked for"), "{told}");
    assert!(told.contains("D1 led color=white: "), "{told}");
    assert!(told.contains("STOPPED at 0.021 s"), "{told}");
    assert!(
        told.contains("The 5979 ms that were left are for another call"),
        "{told}"
    );
    assert!(!told.contains(", held"), "{told}");
    // With time enough, it does not.
    let mut sim = Sim::new(
        open(Place::Local, &json!({"path": "example:dimmer"}))
            .unwrap()
            .0,
    )
    .unwrap();
    let minute = Duration::from_secs(60);
    let told = run::run(&mut sim, &steps, &nowhere, &Value::Null, minute).unwrap();
    assert!(
        !told.contains("STOPPED") && told.contains("At 6.000 s, after 1000 ms:"),
        "{told}"
    );
}

/// What flickers a thousand times a second is told from what blinks slowly.
#[test]
fn a_fast_flicker_is_not_told_as_a_slow_blink() {
    use protobench_project::Tally;
    use run::pulse;
    // A second, on for this long in so many goes.
    let did = |ms: u64, times: u32| Tally {
        span: Span::from_ms(1000),
        most: 0.010,
        sum: 0.010 * Span::from_ms(ms).as_secs_f64(),
        on: Span::from_ms(ms),
        rises: times,
        falls: times,
        ..Tally::default()
    };
    let told = pulse(&did(250, 976));
    assert!(
        told.contains("pulsed too fast to see, on about 25% of the time"),
        "{told}"
    );
    let told = pulse(&did(250, 24));
    assert!(
        told.contains("came on 24 times, on 25% of the time"),
        "{told}"
    );
    // Once is for how long, and with how much.
    assert_eq!(
        pulse(&did(200, 1)),
        " — on for 200 ms of the 1000 ms, off at the end, 10.0 mA while on"
    );
    // Nor did what fills a capacitor pulse, beside another or not.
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
    // What is steady did not pulse.
    assert_eq!(pulse(&did(1000, 0)), "");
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
fn a_run_tells_what_a_display_of_dots_shows_and_draws_it_once() {
    let steps = json!([{"ms": 10}, {"ms": 400}, {"set": "R1", "turn": 0.0}, {"ms": 300}]);
    let (told, wrong) = call("run", &json!({"path": "example:plotter", "steps": steps}));
    assert!(!wrong, "{told}");
    let oled: Vec<&str> = told
        .lines()
        .filter(|line| line.contains("OLED1 oled"))
        .collect();
    // Off until the program turns it on; then how much is lit, and where.
    assert!(oled[0].ends_with(", its glass is off"), "{told}");
    assert!(oled[1].contains(", its glass is on, "), "{told}");
    assert!(oled[1].contains(" dots lit, from x 0 to "), "{told}");
    // The picture comes once, at the end: the letters at the top, and the
    // line at the bottom row, where the knob was left.
    assert_eq!(told.matches("OLED1 shows at the end").count(), 1, "{told}");
    let rows: Vec<&str> = told
        .lines()
        .skip_while(|line| !line.starts_with("OLED1 shows at the end"))
        .skip(1)
        .collect();
    assert_eq!(rows.len(), 64, "{told}");
    assert!(rows.iter().all(|row| row.starts_with("  |")), "{told}");
    // "A0", as the program draws it: an A and a 0, each five dots wide.
    assert!(rows[0].starts_with("  |.###...###."), "{told}");
    assert!(rows[1].starts_with("  |#...#.#...#."), "{told}");
    assert!(rows[63].contains("####"), "{told}");
    assert!(told.contains("to 63 of its 128 x 64"), "{told}");
}

#[test]
fn a_run_tells_the_color_of_each_light_of_a_strip_and_what_was_no_bit() {
    let steps = json!([{"ms": 20}, {"ms": 80}]);
    let (told, wrong) = call("run", &json!({"path": "example:rainbow", "steps": steps}));
    assert!(!wrong, "{told}");
    let strip: Vec<&str> = told
        .lines()
        .filter(|line| line.contains("PX1 ws2812"))
        .collect();
    // The first picture, and the fourth: 32.768 ms from one to the next.
    let first = "showing #780000 #4b2d00 #1e5a00 #00690f #003c3c #000f69 #1e005a #4b002d from \
                 its first light, told to show 1 times";
    assert!(strip[0].contains(first), "{told}");
    assert!(strip[1].contains("showing #6f0900 #423600 "), "{told}");
    assert!(strip[1].contains("told to show 4 times"), "{told}");
    assert!(!told.contains("neither a 0"), "{told}");

    // On a pin that only blinks, twice a second, nothing it hears is a bit.
    // The blink is on pin 8.
    let path = bench("strip");
    let asked = json!({
        "path": path,
        "parts": [{"id": "PX1", "kind": "ws2812"}],
        "nets": [["5V", "PX1.VCC"], ["D8", "PX1.DIN"], ["GND", "PX1.GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let [.., blink] = &EXAMPLES;
    std::fs::write(path.replace(".json", ".hex"), blink.hex).unwrap();
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 1_200}]}));
    assert!(!wrong, "{told}");
    let said = ", dark: it was never told to show; 2 pulses were neither a 0, high for 0.25 to \
                0.55 µs, nor a 1, high for 0.65 to 0.95 µs: the last was high for 250.3 ms";
    assert!(told.contains(said), "{told}");
}

#[test]
fn a_run_tells_the_note_a_passive_buzzer_sounds() {
    let steps = json!([{"ms": 100}, {"ms": 280}, {"ms": 520}]);
    let (told, wrong) = call("run", &json!({"path": "example:melody", "steps": steps}));
    assert!(!wrong, "{told}");
    let buzzer: Vec<&str> = told
        .lines()
        .filter(|line| line.contains("B1 passive_buzzer"))
        .collect();
    assert!(buzzer[0].contains(", sounding at 330 Hz"), "{told}");
    let silent = ", silent: it sounds while its voltage goes up and down";
    assert!(buzzer[1].contains(silent), "{told}");
    assert!(buzzer[2].contains(", sounding at 349 Hz"), "{told}");
}

#[test]
fn a_press_step_names_a_key_of_a_keypad() {
    let run = |steps: Value| call("run", &json!({"path": "example:safe", "steps": steps}));
    let mut steps = vec![json!({"ms": 50})];
    for key in ["1", "2", "3", "4"] {
        steps.push(json!({"press": "KP1", "key": key}));
        steps.push(json!({"ms": 80}));
        steps.push(json!({"release": "KP1", "key": key}));
        steps.push(json!({"ms": 60}));
    }
    let (told, wrong) = run(json!(steps));
    assert!(!wrong, "{told}");
    let keypad: Vec<&str> = told
        .lines()
        .filter(|line| line.contains("KP1 keypad"))
        .collect();
    assert!(keypad[0].ends_with(", no key held"), "{told}");
    assert!(keypad[1].contains(", holding 1"), "{told}");
    assert!(keypad[2].ends_with(", no key held"), "{told}");
    assert!(keypad[7].contains(", holding 4"), "{told}");
    for said in ["1", "2", "3", "4"] {
        assert!(told.contains(&format!("serial said: \"{said}")), "{told}");
    }
    // It opened: the green light is on at the end, and the red one is not.
    let last = told.rsplit("At ").next().unwrap();
    let led = |id: &str| last.lines().find(|line| line.contains(id)).unwrap();
    assert!(led("D1 led").contains(" mA"), "{told}");
    assert!(led("D2 led").contains(": 0 A"), "{told}");

    // Three keys at the corners of a rectangle: a scan reads the fourth.
    let ghost = json!([
        {"press": "KP1", "key": "1"},
        {"press": "KP1", "key": "2"},
        {"press": "KP1", "key": "4"},
        {"ms": 30},
    ]);
    let (told, wrong) = run(ghost);
    assert!(!wrong, "{told}");
    assert!(
        told.contains(", holding 1 2 4: a scan reads 1 2 4 5, for"),
        "{told}"
    );

    // A keypad needs its key named, by one of the names it has; and only a
    // keypad has keys.
    for step in [json!({"press": "KP1"}), json!({"press": "KP1", "key": "E"})] {
        let (told, wrong) = run(json!([step, {"ms": 10}]));
        assert!(wrong, "{told}");
        let needs = "KP1 is a keypad: say which key, as {\"press\": \"KP1\", \"key\": \"5\"}. \
                     Its keys are 1 2 3 A 4 5 6 B 7 8 9 C * 0 # D";
        assert!(told.contains(needs), "{told}");
    }
    let (told, wrong) = call(
        "run",
        &json!({"path": "example:dimmer", "steps": [{"press": "S1", "key": "5"}, {"ms": 10}]}),
    );
    assert!(
        wrong && told.contains("S1 has no keys: `key` is for a keypad"),
        "{told}"
    );
    let (told, wrong) = run(json!([{"ms": 10, "key": "5"}]));
    assert!(
        wrong && told.contains("`ms` goes alone in its step"),
        "{told}"
    );
}

#[test]
fn a_run_turns_a_knob_by_clicks_and_holds_its_button() {
    let run = |steps: Value| call("run", &json!({"path": "example:volume", "steps": steps}));
    let steps = json!([
        {"ms": 50},
        {"set": "ENC1", "position": 3},
        {"ms": 20},
        {"ms": 100},
        {"press": "ENC1"},
        {"ms": 50},
        {"release": "ENC1"},
        {"ms": 20},
    ]);
    let (told, wrong) = run(steps);
    assert!(!wrong, "{told}");
    let knob: Vec<&str> = told
        .lines()
        .filter(|line| line.contains("ENC1 encoder"))
        .collect();
    let rests = ", at rest at click 0, its button not held";
    assert!(knob[0].ends_with(rests), "{told}");
    // While it turns, what comes in by its `+` pulses, and that is told too.
    // A click and a quarter in 20 ms.
    assert!(knob[1].contains("position=3"), "{told}");
    let turns = ", at click 1 on its way to 3: a click takes 16 ms, its button not held";
    assert!(knob[1].contains(turns), "{told}");
    assert!(knob[2].contains(", at rest at click 3, its button not held"));
    assert!(knob[3].ends_with(", at rest at click 3, its button held"));
    assert!(knob[4].ends_with(", at rest at click 3, its button not held"));
    for said in ["\"0\"", "\"1\"", "\"2\\n3\"", "\"0\""] {
        assert!(told.contains(&format!("serial said: {said}")), "{told}");
    }

    // A click is whole, and a hand does not turn it for ever.
    let (told, wrong) = run(json!([{"set": "ENC1", "position": 2.5}, {"ms": 10}]));
    assert!(wrong && told.contains("ENC1"), "{told}");
    let (told, wrong) = run(json!([{"set": "ENC1", "position": 5000}, {"ms": 10}]));
    assert!(wrong, "{told}");
    assert!(
        told.contains("`position` is from -1000 to 1000, not 5000"),
        "{told}"
    );
    // Only what has a button is pressed.
    let (told, wrong) = run(json!([{"press": "D1"}, {"ms": 10}]));
    assert!(
        wrong && told.contains("D1 is no button, nor an encoder with one"),
        "{told}"
    );
}

#[test]
fn a_run_tells_how_a_sensor_that_is_asked_got_on() {
    let run = |steps: Value| call("run", &json!({"path": "example:weather", "steps": steps}));
    let steps = json!([{"ms": 900}, {"ms": 400}, {"set": "U1", "humidity": 75}, {"ms": 2100}]);
    let (told, wrong) = run(steps);
    assert!(!wrong, "{told}");
    let sensor: Vec<&str> = told
        .lines()
        .filter(|line| line.contains("U1 dht11"))
        .collect();
    assert!(sensor[0].ends_with(", it has not answered yet"), "{told}");
    assert!(sensor[1].ends_with(", it has answered once"), "{told}");
    assert!(sensor[2].contains("humidity=75.0"), "{told}");
    assert!(sensor[2].ends_with(", it has answered 2 times"), "{told}");
    assert!(told.contains("serial said: \"24 C, 50 %\""), "{told}");
    assert!(told.contains("serial said: \"24 C, 75 %\""), "{told}");

    // What it does not measure is not set on it.
    let (told, wrong) = run(json!([{"set": "U1", "celsius": 70}, {"ms": 10}]));
    assert!(wrong, "{told}");
    assert!(told.contains("`celsius` is from 0 to 50, not 70"), "{told}");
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

/// What a run says of what it watched, a line each.
fn watched(path: &str, watch: &Value, steps: &Value) -> Vec<String> {
    let asked = json!({"path": path, "watch": watch, "steps": steps});
    let (told, wrong) = call("run", &asked);
    assert!(!wrong, "{told}");
    let lines = told.lines().filter(|line| line.starts_with("  watched "));
    lines
        .map(|line| line["  watched ".len()..].to_owned())
        .collect()
}

/// The filter asks for a tenth of 5 V, a thousand times a second, and then
/// for what its knob says.
#[test]
fn a_run_tells_how_a_watched_pin_moved() {
    let steps = json!([{"ms": 100}, {"ms": 500}, {"ms": 1000}]);
    let told = watched("example:filter", &json!(["D9", "C1.+", "a4"]), &steps);
    assert_eq!(told.len(), 9);
    assert_eq!(
        told[3],
        "D9: 1000 edges, 1.000 kHz, high 10.0% of the time, high pulses 100 µs, low pulses \
         900 µs, 737 µV to 4.99 V"
    );
    // What moves by little has no edges, and is told by how far it went.
    assert!(
        told[1].starts_with("C1.+: no edges, from 0 V to "),
        "{}",
        told[1]
    );
    let small = "C1.+: 1 edge through the middle of its swing up, ";
    assert!(told[4].starts_with(small), "{}", told[4]);
    assert_eq!(told[5], "a4: no edges, still at 4.00 V");
    // Up at 0.6 s and down at 1.2.
    assert!(told[6].contains(" high pulses 100 µs to "), "{}", told[6]);
    assert!(told[7].starts_with("C1.+: "), "{}", told[7]);
    assert!(told.iter().all(|line| line.len() < 200), "{told:?}");
}

#[test]
fn a_run_tells_what_a_watched_bus_said() {
    let steps = json!([{"ms": 100}, {"type": "on"}, {"ms": 60}, {"ms": 20}]);
    let watch = json!([{"uart": "D1"}, {"uart": "D0", "baud": 9600}]);
    let told = watched("example:talk", &watch, &steps);
    let one = "D1 as UART at 9600 baud: ";
    let other = "D0 as UART at 9600 baud: ";
    assert_eq!(told[0], format!(r#"{one}"Hello. Type on, off or knob.\n""#));
    assert_eq!(told[1], format!("{other}nothing moved"));
    assert_eq!(told[2], format!(r#"{one}"The light is on.\n""#));
    assert_eq!(told[3], format!(r#"{other}"on\n""#));
    // Told once.
    assert_eq!(told[4], format!("{one}nothing moved"));

    // A light that runs from end to end, a byte each 80 ms.
    let watch = json!([{"spi": ["D13", "D11"], "select": "D10", "mode": 0}, "D13"]);
    let steps = json!([{"ms": 200}, {"ms": 200}]);
    let told = watched("example:running-light", &watch, &steps);
    let bus = "D13, D11, D10 as SPI, mode 0: ";
    assert_eq!(told[0], format!("{bus}01; 02; 04"));
    assert_eq!(told[2], format!("{bus}08; 10"));
    assert!(
        told[3].starts_with("D13: 32 edges, no steady frequency "),
        "{}",
        told[3]
    );

    // Hundreds of talks, and the answer stays short.
    let watch = json!([{"i2c": ["A4", "A5"]}]);
    let told = watched(
        "example:thermometer",
        &watch,
        &json!([{"ms": 60}, {"ms": 300}]),
    );
    for line in &told {
        assert!(line.starts_with("A4, A5 as I²C: S 0x27 W "), "{line}");
        assert!(line.len() < 900, "{line}");
    }
    assert!(told[1].contains(" more"), "{}", told[1]);
}

/// What is told in stretches is what is told in one go, wherever they are
/// cut: a byte that was half said at the end of one is told in the next.
#[test]
fn a_bus_is_read_across_the_ends_of_stretches() {
    let words = |steps: &Value| {
        let told = watched("example:talk", &json!([{"uart": "D1"}]), steps);
        let said = told.iter().filter_map(|line| line.split_once('"'));
        said.map(|(_, said)| said.trim_end_matches('"'))
            .collect::<String>()
    };
    let whole = words(&json!([{"ms": 40}]));
    assert_eq!(whole, r"Hello. Type on, off or knob.\n");
    let cut: Vec<Value> = [3, 1, 7, 2, 5, 4, 1, 1, 9, 7]
        .map(|ms| json!({"ms": ms}))
        .into();
    assert_eq!(words(&json!(cut)), whole);
}

#[test]
fn what_cannot_be_watched_is_told_before_anything_runs() {
    for (watch, why) in [
        (json!(["D99"]), "is no pin, hole or leg"),
        (json!(["R9.1"]), "there is no part called R9"),
        (json!(["j1"]), "nothing is plugged in at j1"),
        (json!([7]), "`watch` is a list of points"),
        (json!([{"i2c": ["A4"]}]), "SDA, then SCL"),
        (
            json!([{"spi": ["D13", "D11"], "mode": 4}]),
            "`mode` is 0 to 3",
        ),
        (json!([{"uart": "D1", "speed": 9600}]), "no `speed` there"),
        (
            json!(["D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10"]),
            "8 is the most",
        ),
    ] {
        let (told, wrong) = call("run", &json!({"path": "example:talk", "watch": watch}));
        assert!(wrong && told.contains(why), "{watch}: {told}");
    }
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
    // Half a sketch is taken for C, and told so before the errors it gets.
    broken["code"] = json!("void setup() { pinMode(8, OUTPUT); }\n");
    let (told, wrong) = call("build", &broken);
    assert!(
        wrong && told.starts_with("This was compiled as plain C"),
        "{told}"
    );
    assert!(told.contains("does not compile"), "{told}");
}

/// Timer 1 compiled for real: 16 MHz over 8 and over 1000 is 2 kHz, on for
/// 250 of the 1000. And `analogWrite` as the Arduino core sets the same timer:
/// up and down in 510 of 4 µs, on for 64 of 255.
#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn the_pwm_a_program_sets_is_what_is_measured() {
    let code = "#include <avr/io.h>\nint main(void) {\n    DDRB = 1 << PB1;\n    \
                TCCR1A = 1 << COM1A1 | 1 << WGM11;\n    \
                TCCR1B = 1 << WGM13 | 1 << WGM12 | 1 << CS11;\n    \
                ICR1 = 999;\n    OCR1A = 249;\n    for (;;) {}\n}\n";
    let sketch = "void setup() { pinMode(9, OUTPUT); analogWrite(9, 64); }\nvoid loop() {}\n";
    for (name, code, measured) in [
        (
            "pwm",
            code,
            "D9: 400 edges, 2.000 kHz, high 25.0% of the time, high pulses 125 µs, low pulses \
             375 µs, ",
        ),
        (
            "pwm-sketch",
            sketch,
            ", 490.2 Hz, high 25.1% of the time, high pulses 512 µs, low pulses 1.53 ms, ",
        ),
    ] {
        let path = bench(name);
        let asked = json!({
            "path": path,
            "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
            "nets": [["D9", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
            "code": code,
        });
        let (told, wrong) = call("build", &asked);
        assert!(!wrong && told.contains("Firmware compiled"), "{told}");
        // The first stretch is that of the program getting ready.
        let steps = json!([{"ms": 20}, {"ms": 100}]);
        let told = watched(&path, &json!(["D9"]), &steps);
        assert!(told[1].contains(measured), "{told:?}");
    }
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

/// What `read` answers as the code is the sketch beside the project, when a
/// sketch is what is there.
#[test]
fn a_sketch_beside_a_project_is_read_as_its_code() {
    let path = bench("sketch-beside");
    let asked = json!({
        "path": path,
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let code = |path: &str| {
        let (told, wrong) = call("read", &json!({"path": path}));
        assert!(!wrong, "{told}");
        let (project, _) = told.split_once("\n\n").unwrap();
        serde_json::from_str::<Value>(project).unwrap()["code"].clone()
    };
    assert_eq!(code(&path), Value::Null);
    let sketch = "void setup() {}\nvoid loop() {}\n";
    std::fs::write(path.replace(".json", ".ino"), sketch).unwrap();
    assert_eq!(code(&path), sketch);
}

/// A red LED after its resistor, from a pin to ground.
fn led(pin: &str) -> (Value, Value) {
    (
        json!([{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}]),
        json!([[pin, "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]]),
    )
}

/// Builds a circuit with a sketch for its firmware and runs it: what the run
/// told.
fn sketched(name: &str, circuit: (Value, Value), code: &str, steps: &Value) -> String {
    let path = bench(name);
    let (parts, nets) = circuit;
    let asked = json!({"path": path, "parts": parts, "nets": nets, "code": code});
    let (told, wrong) = call("build", &asked);
    assert!(
        !wrong && told.contains("Firmware compiled, as an Arduino sketch"),
        "{told}"
    );
    let (told, wrong) = call("run", &json!({"path": path, "steps": steps}));
    assert!(!wrong && !told.contains("STOPPED"), "{told}");
    told
}

/// The lines of a run that are about one thing.
fn lines<'a>(told: &'a str, of: &str) -> Vec<&'a str> {
    told.lines().filter(|line| line.contains(of)).collect()
}

/// The number in a line that comes before a word of it.
fn number(line: &str, before: &str) -> f64 {
    let (start, _) = line.split_once(before).unwrap_or_else(|| panic!("{line}"));
    let digits = |letter: char| !letter.is_ascii_digit() && letter != '.';
    let number = start.rsplit(digits).next().unwrap_or_default();
    number.parse().unwrap_or_else(|_| panic!("{line}"))
}

#[test]
#[ignore = "needs arduino-cli and avr-gcc, or the container of tools/avr-tools"]
fn a_sketch_is_compiled_and_kept_beside_the_project() {
    let path = bench("sketch");
    let blink = "void setup() {\n  pinMode(8, OUTPUT);\n}\n\nvoid loop() {\n  digitalWrite(8, \
                 HIGH);\n  delay(100);\n  digitalWrite(8, LOW);\n  delay(100);\n}\n";
    let (parts, nets) = led("D8");
    let asked = json!({"path": path, "parts": parts, "nets": nets, "code": blink});
    let (told, wrong) = call("build", &asked);
    assert!(
        !wrong && told.contains("Firmware compiled, as an Arduino sketch"),
        "{told}"
    );
    let beside = |ending: &str| std::fs::read_to_string(path.replace(".json", ending)).ok();
    assert_eq!(beside(".ino").as_deref(), Some(blink));
    assert_eq!(beside(".c"), None);
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 1000}]}));
    assert!(!wrong, "{told}");
    let led = told.lines().find(|line| line.contains("D1 led")).unwrap();
    assert!(
        led.contains("came on 5 times") || led.contains("came on 4 times"),
        "{told}"
    );
    // It is read back as it was given, and is a sketch again when built from that.
    let (told, wrong) = call("read", &json!({"path": path}));
    assert!(!wrong, "{told}");
    let (project, _) = told.split_once("\n\n").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(project).unwrap()["code"],
        blink
    );

    // What does not compile is told by the lines of the sketch, and nothing is written.
    let broken = blink.replace("pinMode(8, OUTPUT);", "pinMode(8, OUTPUT)");
    let (told, wrong) = call("build", &json!({"path": path, "code": broken}));
    assert!(
        wrong && told.contains("does not compile") && told.contains("sketch.ino:3:1: error"),
        "{told}"
    );
    assert!(!told.contains("/sketch/"), "{told}");
    assert_eq!(beside(".ino").as_deref(), Some(blink));
    // A library that is not there is told with the ones that are.
    let fetched = format!("#include <PubSubClient.h>\n{blink}");
    let (told, wrong) = call("build", &json!({"path": path, "code": fetched}));
    assert!(
        wrong
            && told.starts_with("There is no library with PubSubClient.h")
            && told.contains("LiquidCrystal_I2C.h")
            && told.contains("PubSubClient.h: No such file"),
        "{told}"
    );
    // What the compiler warns of is told, and the firmware is made.
    let warned = blink.replace(
        "pinMode(8, OUTPUT);",
        "int x = 0; if (x = 8) pinMode(x, OUTPUT);",
    );
    let (told, wrong) = call("build", &json!({"path": path, "code": warned}));
    assert!(
        !wrong
            && told.contains("The compiler warns:\nsketch.ino:")
            && told.contains("-Wparentheses"),
        "{told}"
    );

    // The firmware written again in C is kept as C, and the sketch is not left beside it.
    let plain = "#include <avr/io.h>\nint main(void) {\n    DDRB = 1 << PB0;\n    PORTB = 1 << \
                 PB0;\n    for (;;) {}\n}\n";
    let (told, wrong) = call("build", &json!({"path": path, "code": plain}));
    assert!(
        !wrong && told.contains("Firmware compiled, as plain C"),
        "{told}"
    );
    assert_eq!(
        (beside(".c").as_deref(), beside(".ino")),
        (Some(plain), None)
    );
    // And the other way.
    let (told, wrong) = call("build", &json!({"path": path, "code": blink}));
    assert!(!wrong, "{told}");
    assert_eq!(
        (beside(".ino").as_deref(), beside(".c")),
        (Some(blink), None)
    );
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_reads_a_knob_and_says_it() {
    let code = "void setup() {\n  Serial.begin(9600);\n}\n\nvoid loop() {\n  int value = \
                analogRead(A0);\n  Serial.print(\"A0 = \");\n  Serial.println(value);\n  \
                delay(200);\n}\n";
    let knob = (
        json!([{"id": "P1", "kind": "potentiometer", "turn": 0.2}]),
        json!([["GND", "P1.1"], ["A0", "P1.OUT"], ["5V", "P1.2"]]),
    );
    let steps = json!([{"ms": 500}, {"set": "P1", "turn": 0.8}, {"ms": 500}]);
    let told = sketched("sketch-knob", knob, code, &steps);
    let said = lines(&told, "serial said");
    assert_eq!(said.len(), 2, "{told}");
    // A fifth and four fifths of 1023.
    assert!(said[0].contains("A0 = 204\\nA0 = 204"), "{told}");
    assert!(said[1].ends_with("A0 = 819\""), "{told}");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_fades_an_led() {
    let code = "int brightness = 0;\n\nvoid setup() {\n  pinMode(9, OUTPUT);\n}\n\nvoid loop() \
                {\n  analogWrite(9, brightness);\n  if (brightness < 255) brightness += \
                5;\n  delay(10);\n}\n";
    let steps = json!([{"ms": 100}, {"ms": 100}, {"ms": 100}, {"ms": 400}]);
    let told = sketched("sketch-fade", led("D9"), code, &steps);
    let led = lines(&told, "D1 led");
    assert_eq!(led.len(), 4, "{told}");
    // Brighter in each stretch: 0 to 50 of 255, then to 100, then to 150.
    let on: Vec<f64> = led[..3]
        .iter()
        .map(|line| {
            assert!(line.contains("pulsed too fast to see"), "{told}");
            number(line, "% of the time")
        })
        .collect();
    assert!((7.0..=11.0).contains(&on[0]), "{told}");
    assert!((26.0..=31.0).contains(&on[1]), "{told}");
    assert!((45.0..=51.0).contains(&on[2]), "{told}");
    // And on all the time at the end: analogWrite(9, 255).
    assert!(told.trim_end().ends_with("D9 4.67 V"), "{told}");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_reads_a_button_with_the_pull_up_of_its_pin() {
    let code = "void setup() {\n  pinMode(2, INPUT_PULLUP);\n  pinMode(8, OUTPUT);\n}\n\nvoid \
                loop() {\n  digitalWrite(8, digitalRead(2) == LOW ? HIGH : LOW);\n}\n";
    let (mut parts, mut nets) = led("D8");
    parts
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "S1", "kind": "button"}));
    let nets_more = [json!(["D2", "S1.1"]), json!(["S1.2", "GND"])];
    nets.as_array_mut().unwrap().extend(nets_more);
    let steps = json!([
        {"ms": 100}, {"press": "S1"}, {"ms": 100}, {"release": "S1"}, {"ms": 100},
    ]);
    let told = sketched("sketch-button", (parts, nets), code, &steps);
    let led = lines(&told, "D1 led");
    assert_eq!(led.len(), 3, "{told}");
    assert!(led[0].contains(": 0 A"), "{told}");
    assert!(led[1].contains(": 13."), "{told}");
    // The pin is held up by its own pull-up while nobody presses.
    let pins = lines(&told, "pins now");
    assert!(
        pins[0].contains("D2 5.00 V") && pins[2].contains("D2 5.00 V, D8 0 V"),
        "{told}"
    );
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_keeps_time_with_millis() {
    let code = "unsigned long before = 0;\nbool lit = false;\n\nvoid setup() {\n  pinMode(8, \
                OUTPUT);\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  unsigned long now = \
                millis();\n  if (now - before >= 100) {\n    before = now;\n    lit = \
                !lit;\n    digitalWrite(8, lit);\n    Serial.println(now);\n  }\n}\n";
    let told = sketched("sketch-millis", led("D8"), code, &json!([{"ms": 1000}]));
    let said = lines(&told, "serial said");
    assert!(
        said[0].contains("\"100\\n200\\n300\\n400\\n500\\n600\\n700\\n800\\n900"),
        "{told}"
    );
    assert!(
        lines(&told, "D1 led")[0].contains("came on 5 times"),
        "{told}"
    );
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_sweeps_a_servo() {
    let servo = || {
        (
            json!([{"id": "M1", "kind": "servo"}]),
            json!([["D9", "M1.SIG"], ["5V", "M1.VCC"], ["GND", "M1.GND"]]),
        )
    };
    let code = "#include <Servo.h>\n\nServo arm;\n\nvoid setup() {\n  arm.attach(9);\n}\n\nvoid \
                loop() {\n  for (int angle = 0; angle <= 180; angle += 90) {\n    \
                arm.write(angle);\n    delay(700);\n  }\n}\n";
    let steps = json!([{"ms": 690}, {"ms": 700}, {"ms": 700}]);
    let told = sketched("sketch-servo", servo(), code, &steps);
    let at: Vec<f64> = lines(&told, "M1 servo")
        .iter()
        .map(|line| number(line, "°"))
        .collect();
    // As the library comes, its pulses go from 544 to 2400 µs: not all the way.
    assert_eq!(at.len(), 3, "{told}");
    for (at, pulse) in at.iter().zip([544.0, 1472.0, 2400.0]) {
        let asked = (pulse - 500.0) / 2000.0 * 180.0;
        assert!((at - asked).abs() <= 1.5, "{told}");
    }
    // Told how long the pulses of this servo are, it goes from end to end.
    let code = code.replace("attach(9)", "attach(9, 500, 2500)");
    let told = sketched("sketch-servo-ends", servo(), &code, &steps);
    let at = lines(&told, "M1 servo");
    assert!(
        at[0].contains("at 0°") && at[1].contains("at 90°"),
        "{told}"
    );
    assert!(at[2].contains("at 180°"), "{told}");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_writes_on_the_display() {
    let code = "#include <Wire.h>\n#include <LiquidCrystal_I2C.h>\n\nLiquidCrystal_I2C lcd(0x27, \
                16, 2);\n\nvoid setup() {\n  lcd.init();\n  lcd.backlight();\n  \
                lcd.print(\"Hello, world!\");\n}\n\nvoid loop() {\n  lcd.setCursor(0, 1);\n  \
                lcd.print(millis() / 1000);\n  delay(250);\n}\n";
    let display = (
        json!([{"id": "LCD1", "kind": "lcd"}]),
        json!([
            ["GND", "LCD1.GND"],
            ["5V", "LCD1.VCC"],
            ["A4", "LCD1.SDA"],
            ["A5", "LCD1.SCL"]
        ]),
    );
    let steps = json!([{"ms": 1400}, {"ms": 1000}]);
    let told = sketched("sketch-display", display, code, &steps);
    let shown = lines(&told, "it shows");
    assert_eq!(shown.len(), 2, "{told}");
    assert!(
        shown[0].contains("lit: |Hello, world!   | |1               |"),
        "{told}"
    );
    assert!(
        shown[1].contains("lit: |Hello, world!   | |2               |"),
        "{told}"
    );
}

/// The pin that plays is joined to one that counts: a tone has as many
/// rises in a second as its note has hertz.
#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_plays_a_tone() {
    let code = "volatile unsigned int rises = 0;\n\nvoid count() {\n  rises++;\n}\n\nvoid \
                setup() {\n  Serial.begin(9600);\n  attachInterrupt(digitalPinToInterrupt(2), \
                count, RISING);\n  tone(8, 440);\n  delay(500);\n  noTone(8);\n  \
                Serial.println(rises);\n  tone(8, 1000, 100);\n  delay(300);\n  \
                Serial.println(rises);\n}\n\nvoid loop() {}\n";
    let buzzer = (
        json!([{"id": "BZ1", "kind": "buzzer"}]),
        json!([["D8", "BZ1.+", "D2"], ["GND", "BZ1.-"]]),
    );
    let told = sketched(
        "sketch-tone",
        buzzer,
        code,
        &json!([{"ms": 450}, {"ms": 550}]),
    );
    // 440 Hz for half a second, then 1000 Hz for a tenth of one.
    let said = lines(&told, "serial said");
    let said = said.last().unwrap_or_else(|| panic!("{told}"));
    let (first, both) = said
        .split_once('"')
        .and_then(|(_, counts)| counts.trim_end_matches('"').split_once("\\n"))
        .unwrap_or_else(|| panic!("{told}"));
    let (first, both): (i32, i32) = (first.parse().unwrap(), both.parse().unwrap());
    assert!((219..=221).contains(&first), "{told}");
    assert!((99..=101).contains(&(both - first)), "{told}");
    // The buzzer sounds while the pin plays, and is silent after.
    let buzzer = lines(&told, "BZ1 buzzer");
    assert!(
        buzzer[0].contains("sounding") && buzzer[0].contains("pulsed too fast"),
        "{told}"
    );
    assert!(buzzer[1].contains("silent at the end"), "{told}");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_measures_a_distance_with_pulse_in() {
    let code = "const int trig = 7, echo = 6;\n\nvoid setup() {\n  Serial.begin(9600);\n  \
                pinMode(trig, OUTPUT);\n  pinMode(echo, INPUT);\n}\n\nvoid loop() {\n  \
                digitalWrite(trig, HIGH);\n  delayMicroseconds(10);\n  digitalWrite(trig, \
                LOW);\n  long us = pulseIn(echo, HIGH);\n  Serial.print(us / 58);\n  \
                Serial.println(\" cm\");\n  delay(100);\n}\n";
    let sensor = (
        json!([{"id": "U1", "kind": "distance_sensor", "cm": 25}]),
        json!([
            ["5V", "U1.VCC"],
            ["GND", "U1.GND"],
            ["D7", "U1.TRIG"],
            ["D6", "U1.ECHO"]
        ]),
    );
    let told = sketched("sketch-distance", sensor, code, &json!([{"ms": 300}]));
    let said = lines(&told, "serial said");
    assert!(
        said[0].contains("25 cm") || said[0].contains("24 cm"),
        "{told}"
    );
}

/// A program that does not do what it says: it counts to 5 and never lights
/// its LED, for the limit is one it steps over.
const WRONG: &str = "#include <avr/io.h>
#include <util/delay.h>

volatile uint8_t count;
uint8_t seen[4];

__attribute__((noinline)) void next(void) {
    count += 2;
    seen[count & 3]++;
}

int main(void) {
    DDRB |= 1 << PB5;
    for (;;) {
        next();
        if (count == 5) {
            PORTB |= 1 << PB5;
        }
        _delay_ms(20);
    }
}
";

#[test]
fn a_program_with_no_source_is_looked_into_by_its_instructions() {
    let path = bench("inside-hex");
    let (told, wrong) = call(
        "build",
        &json!({"path": path, "parts": [{"id": "R1", "kind": "resistor"}]}),
    );
    assert!(!wrong, "{told}");
    let run = |steps: Value| call("run", &json!({"path": path, "steps": steps}));
    // It does one thing for ever: jump to where it is.
    let (told, wrong) = run(json!([
        {"until": "0x0"},
        {"step": "instruction", "times": 2},
        {"read": ["registers", "SP", "0x100:4", "program", "stack", "pins", "timers",
                  "peripherals", "variables"]},
    ]));
    assert!(!wrong, "{told}");
    for part in [
        "At 0.000000 s, stopped at 0x0000: next is 0x0000 rjmp 0x0000",
        "PC 0x0000, SP 0x08ff, SREG ········ (ITHSVNZC), 6 cycles",
        "SP = 0x08ff",
        "0x0100: 00 00 00 00",
        "the stack holds 0 bytes",
        "timer 1: stopped",
        "converter: off",
        "serial port: off",
        "D13 reads",
        "interrupts: off (cli)",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    // What cannot be done is said before anything is, and how to do it.
    for (steps, why) in [
        (
            json!([{"until": 12}]),
            "the source of this firmware is not beside it",
        ),
        (json!([{"until": "loop"}]), "`build` it with its `code`"),
        (json!([{"until": true}]), "`until` is a line"),
        (json!([{"until": "0x8000"}]), "below 0x8000"),
        (json!([{"until": "0x0", "for": 3}]), "`until` has no `for`"),
        (
            json!([{"until": "0x0", "times": 0}]),
            "`times` is a whole number",
        ),
        (json!([{"until": "0x0", "ms": 200_000}]), "ms left"),
        (
            json!([{"step": "line"}]),
            "`\"step\": \"instruction\"` works",
        ),
        (json!([{"step": "back"}]), "`step` is \"line\""),
        (
            json!([{"step": "instruction", "times": 1_000}]),
            "100 at most",
        ),
        (json!([{"read": []}]), "`read` is a name"),
        (json!([{"read": "count"}]), "nothing is called `count`"),
        (json!([{"read": "0x900"}]), "outside of what is there"),
    ] {
        let (told, wrong) = run(steps.clone());
        assert!(wrong && told.contains(why), "{steps}: {told}");
    }
}

#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn an_assistant_stops_at_a_line_and_reads_why() {
    let path = bench("inside-c");
    let parts = json!([{"id": "R1", "kind": "resistor"}]);
    let (told, wrong) = call(
        "build",
        &json!({"path": path, "parts": parts, "code": WRONG}),
    );
    assert!(!wrong, "{told}");
    let run = |steps: Value| call("run", &json!({"path": path, "steps": steps}));
    let line = |what: &str| crate::debug::tests::line(WRONG, what);
    let limit = line("count == 5");
    let (told, wrong) = run(json!([
        {"until": limit, "times": 3},
        {"read": ["count", "seen", "seen[2]", "PORTB"]},
    ]));
    assert!(!wrong, "{told}");
    for part in [
        format!("stopped at line {limit}: line {limit} in main()\n  {limit}: if (count == 5) {{"),
        "count = 6 (uint8_t)".to_owned(),
        "seen = {1, 0, 2, 0} (uint8_t[4])".to_owned(),
        "seen[2] = 2".to_owned(),
        "PORTB = 0x00 (0b00000000)".to_owned(),
    ] {
        assert!(told.contains(&part), "{part}: {told}");
    }
    // The line that lights it is never reached, and it is told so.
    let light = line("PORTB |=");
    let (told, wrong) = run(json!([{"until": light, "ms": 300}]));
    assert!(
        !wrong && told.contains(&format!("NOT REACHED: line {light}, in 300 ms")),
        "{told}"
    );

    // Into the function, by its name and by steps, and out of it.
    let (told, wrong) = run(json!([
        {"until": "next"},
        {"step": "line"},
        {"step": "out"},
        {"until": line("next();")},
        {"step": "line"},
        {"until": line("next();")},
        {"step": "into"},
        {"read": "variables"},
        {"ms": 50},
    ]));
    assert!(!wrong, "{told}");
    let calls = line("next();");
    for part in [
        "stopped at next(): ".to_owned(),
        format!("called from line {calls} in main()"),
        format!("  {}: seen[count & 3]++;", line("seen[count")),
        "count = 4 (uint8_t at 0x01".to_owned(),
        "after 50 ms:".to_owned(),
    ] {
        assert!(told.contains(&part), "{part}: {told}");
    }
    let (told, wrong) = run(json!([{"until": "nothing"}]));
    assert!(
        wrong && told.contains("no function `nothing`. Those of the source: next, main"),
        "{told}"
    );
    let (told, wrong) = run(json!([{"until": 99}]));
    assert!(
        wrong && told.contains("It can stop at the lines 8-9"),
        "{told}"
    );
    let (told, wrong) = run(json!([{"read": "cuont"}]));
    assert!(
        wrong && told.contains("the variables of the source: count, seen"),
        "{told}"
    );
}

#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn a_run_goes_on_from_the_line_it_stopped_at_and_watches_the_way() {
    const CODE: &str = "#include <avr/io.h>
#include <util/delay.h>

volatile uint8_t turns;

int main(void) {
    DDRB |= 1 << PB1;
    for (;;) {
        PINB = 1 << PB1;
        _delay_ms(5);
        turns++;
    }
}
";
    let path = bench("inside-goes-on");
    let parts = json!([{"id": "R1", "kind": "resistor"}]);
    let built = call(
        "build",
        &json!({"path": path, "parts": parts, "code": CODE}),
    );
    assert!(!built.1, "{}", built.0);
    let run = |steps: Value, goes_on: bool| {
        let args = json!({"path": path, "steps": steps, "watch": ["D9"], "continue": goes_on});
        let (told, wrong) = call("run", &args);
        assert!(!wrong, "{told}");
        told
    };
    let line = crate::debug::tests::line(CODE, "turns++");
    // Ten times there, every 5 ms: the pin moved once before each.
    let told = run(
        json!([{"until": line, "times": 10}, {"read": "turns"}]),
        false,
    );
    assert!(told.contains("At 0.050"), "{told}");
    assert!(told.contains("turns = 9 (uint8_t)"), "{told}");
    assert!(told.contains("  watched D9: 10 edges, 99.99 Hz"), "{told}");

    // It goes on from that line, and does not stop at it where it stands.
    let told = run(
        json!([{"step": "line"}, {"read": "turns"}, {"until": line}, {"ms": 100}]),
        true,
    );
    assert!(told.contains("turns = 10 (uint8_t)"), "{told}");
    assert!(
        told.contains("At 0.055")
            && told.contains(&format!("stopped at line {line}: line {line} in main()")),
        "{told}"
    );
    // And the stretch after it is watched by itself.
    assert!(told.contains("At 0.155 s, after 100 ms:"), "{told}");
    assert!(told.contains("  watched D9: 20 edges, 99.99 Hz"), "{told}");

    // What is misspelled runs nothing, and loses nothing.
    let args = json!({"path": path, "steps": [{"until": 99}], "continue": true});
    assert!(call("run", &args).1);
    let told = run(json!([{"read": "turns"}]), true);
    assert!(
        told.contains("At 0.155") && told.contains("turns = 30 (uint8_t)"),
        "{told}"
    );
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn an_assistant_goes_by_the_lines_of_a_sketch() {
    const CODE: &str = "int level = 3;
String word_said = \"go\";

void setup() {
  Serial.begin(9600);
  Serial.println(word_said);
}

void loop() {
  level = level * 2;
  if (level > 20) {
    level = 0;
  }
  delay(100);
}
";
    let path = bench("inside-sketch");
    let parts = json!([{"id": "R1", "kind": "resistor"}]);
    let (told, wrong) = call(
        "build",
        &json!({"path": path, "parts": parts, "code": CODE}),
    );
    assert!(!wrong, "{told}");
    let (told, wrong) = call(
        "run",
        &json!({"path": path, "steps": [
            {"until": 14, "times": 3},
            {"read": ["level", "word_said", "timers"]},
            {"step": "line"},
            {"until": 12},
        ]}),
    );
    assert!(!wrong, "{told}");
    for part in [
        "stopped at line 14: line 14 in loop()",
        "14: delay(100);",
        "serial said: \"go\"",
        "level = 0 (int)",
        "word_said = \"go\" (String)",
        "timer 0: fast PWM, clk/64",
        "10: level = level * 2;",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
}

#[test]
fn a_library_is_told_and_a_part_of_it_is_put_in_a_project() {
    let (told, wrong) = call("parts", &json!({"library": "ivy/lamps"}));
    assert!(wrong && told.contains("no library at ivy/lamps"), "{told}");
    crate::lent::tests::publish("ivy/lamps");
    let (told, wrong) = call("parts", &json!({"library": "ivy/lamps"}));
    assert!(!wrong && told.contains("  ivy/lamps:flasher: "), "{told}");
    assert!(told.contains("nothing in it is asked of you"), "{told}");
    assert!(!told.contains("  resistor: "), "{told}");

    let path = bench("lent");
    let asked = json!({
        "path": path,
        "parts": [
            {"id": "U1", "kind": "ivy/lamps:flasher", "ms": 20},
            {"id": "E1", "kind": "ivy/lamps:lamp"},
        ],
        "nets": [["5V", "U1.1"], ["U1.2", "E1.1"], ["U1.3", "E1.2", "GND"]],
    });
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    assert!(
        told.contains("names the library ivy/lamps now, v1.0.0"),
        "{told}"
    );
    let project = Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(project.libraries.len(), 1);
    assert!(project.is_whole());
    let (told, wrong) = call("run", &json!({"path": path, "steps": [{"ms": 50}]}));
    assert!(!wrong && told.contains("E1 "), "{told}");

    // One that is of it already is not said again, and one it does not have
    // is told by what there is.
    let (told, wrong) = call("build", &asked);
    assert!(!wrong && !told.contains("names the library"), "{told}");
    let asked = json!({"path": path, "parts": [{"id": "U1", "kind": "ivy/lamps:lantern"}]});
    let (told, wrong) = call("build", &asked);
    assert!(wrong && told.contains("ivy/lamps:lamp"), "{told}");
}

#[test]
fn a_run_sets_a_clock_by_its_date_and_tells_what_it_shows() {
    let run = |steps: Value| {
        call(
            "run",
            &json!({"path": "example:alarm-clock", "steps": steps}),
        )
    };
    let set = |to: Value| json!([{"set": "U1", "time": to}, {"ms": 1500}]);
    let (told, wrong) = run(set(json!("2028-02-28T23:59:59")));
    assert!(!wrong, "{told}");
    let clock = told.lines().find(|line| line.contains("U1 ds3231"));
    let clock = clock.unwrap();
    assert!(clock.contains("time=2028-02-28T23:59:59"), "{told}");
    assert!(
        clock.contains(", it shows 2028-02-29T00:00:00, read "),
        "{told}"
    );

    let (told, wrong) = run(set(json!("noon")));
    assert!(wrong && told.contains("`noon` is no date"), "{told}");
    let (told, wrong) = run(set(json!(12)));
    assert!(
        wrong && told.contains("`time` is a date, such as"),
        "{told}"
    );
    let (told, wrong) = run(set(json!("1999-12-31T23:59:59")));
    assert!(wrong && told.contains("from 2000-01-01T00:00:00"), "{told}");
}
