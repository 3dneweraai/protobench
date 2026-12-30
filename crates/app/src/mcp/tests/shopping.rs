use super::*;

/// What `shopping` answers for something that is there.
fn tables(path: &str) -> Value {
    let (told, wrong) = call("shopping", &json!({"path": path}));
    assert!(!wrong, "{told}");
    serde_json::from_str(&told).unwrap()
}

#[test]
fn an_assistant_is_told_what_to_buy_and_how_to_wire_it() {
    let told = tables("example:crossing");
    let buy = told["buy"].as_array().unwrap();
    let of = |kind: &str, value: &Value| {
        let line = buy
            .iter()
            .find(|l| l["kind"] == kind && l["value"] == *value);
        line.unwrap_or_else(|| panic!("no {kind} {value}: {told}"))
    };
    assert_eq!(of("uno", &Value::Null)["count"], 1);
    assert_eq!(of("breadboard", &Value::Null)["count"], 1);
    let resistors = of("resistor", &json!("220 Ω"));
    assert_eq!(resistors["count"], 5);
    assert_eq!(resistors["for"], json!(["R1", "R2", "R3", "R4", "R5"]));
    assert_eq!(resistors["name"], "Resistor 220 Ω");
    assert_eq!(of("resistor", &json!("10 kΩ"))["count"], 1);
    assert_eq!(of("led", &json!("red"))["for"], json!(["D1", "D4"]));
    let wires = of("jumper", &json!("male-male"));
    assert_eq!(
        (&wires["count"], &wires["colors"]["black"]),
        (&json!(21), &json!(9))
    );

    let legs = told["wiring"]["legs"].as_array().unwrap();
    let leg = |name: &str| legs.iter().find(|l| l["leg"] == name).unwrap();
    let first = json!({"leg": "R1.1", "in": "f3", "joined_to": ["D2"]});
    assert_eq!(*leg("R1.1"), first);
    assert_eq!(leg("R1.2")["joined_to"], json!(["D1.+"]));
    assert_eq!(leg("D1.-")["joined_to"], json!(["GND"]));
    let wire = json!({"from": "D2", "to": "j3", "color": "orange"});
    assert_eq!(told["wiring"]["wires"][0], wire);
}

#[test]
fn an_assistant_is_given_no_shop() {
    for example in &crate::EXAMPLES {
        let told = tables(&format!("example:{}", slug(example))).to_string();
        for shop in ["http", "www", "amazon", "mercado", "shopee", "aliexpress"] {
            assert!(!told.to_lowercase().contains(shop), "{told}");
        }
    }
    let (told, wrong) = call("shopping", &json!({"path": "/nowhere/at-all.json"}));
    assert!(wrong && told.contains("`build` makes one"), "{told}");
}

#[test]
fn every_part_of_every_example_is_bought_and_placed_once() {
    for example in &crate::EXAMPLES {
        let project = Project::read(example.project).unwrap();
        let told = tables(&format!("example:{}", slug(example)));
        let of = |line: &Value| line["for"].as_array().map_or(0, Vec::len);
        let parts = told["buy"].as_array().unwrap().iter();
        let parts = parts.filter(|line| line["kind"] != "jumper");
        let bought: usize = parts.map(of).sum();
        assert_eq!(bought, project.parts.len(), "{}", example.name[0]);
        let legs: usize = project.parts.iter().map(|part| part.legs.len()).sum();
        let placed = told["wiring"]["legs"].as_array().unwrap().len();
        assert_eq!(placed, legs, "{}", example.name[0]);
    }
}
