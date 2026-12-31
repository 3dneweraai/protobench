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

/// The only address there is in what it is told is the one of our page, with
/// what is to be bought and nothing else.
#[test]
fn an_assistant_is_given_the_kit_with_no_shop_in_it() {
    let page = protobench_publish::SHOP;
    for example in &crate::EXAMPLES {
        let mut told = tables(&format!("example:{}", slug(example)));
        let kit = told["kit"].take();
        let project = Project::read(example.project).unwrap();
        assert_eq!(kit, protobench_publish::shop(&project.shopping()));
        assert!(kit.as_str().unwrap().starts_with(page), "{kit}");
        let told = told.to_string();
        for shop in ["http", "www", "amazon", "mercado", "shopee", "aliexpress"] {
            assert!(!told.to_lowercase().contains(shop), "{told}");
        }
    }
    let (told, wrong) = call("shopping", &json!({"path": "/nowhere/at-all.json"}));
    assert!(wrong && told.contains("`build` makes one"), "{told}");
}

#[test]
fn what_the_person_has_is_not_bought() {
    let ask = |have: Value| {
        call(
            "shopping",
            &json!({"path": "example:crossing", "have": have}),
        )
    };
    let (told, wrong) = ask(json!(["uno", "resistor:220 Ω"]));
    assert!(!wrong, "{told}");
    let told: Value = serde_json::from_str(&told).unwrap();
    let kit = told["kit"].as_str().unwrap();
    assert!(!kit.contains("uno=") && !kit.contains("220"), "{kit}");
    assert!(kit.contains("resistor:10%20k%CE%A9=1"), "{kit}");
    let buy = told["buy"].as_array().unwrap();
    assert!(buy.iter().all(|line| line["kind"] != "uno"), "{told}");
    // The wiring is of all of it.
    let whole = tables("example:crossing");
    assert_eq!(told["wiring"], whole["wiring"]);
    // With all of it at home there is nothing to open.
    let all = whole["buy"].as_array().unwrap().iter();
    let all = all.map(|line| match line["value"].as_str() {
        Some(value) => format!("{}:{value}", line["kind"].as_str().unwrap()),
        None => line["kind"].as_str().unwrap().to_owned(),
    });
    let (told, wrong) = ask(json!(all.collect::<Vec<_>>()));
    assert!(!wrong, "{told}");
    let told: Value = serde_json::from_str(&told).unwrap();
    assert_eq!((&told["kit"], &told["buy"]), (&Value::Null, &json!([])));
    for strange in [json!(["laser"]), json!(["resistor"]), json!([7])] {
        let (told, wrong) = ask(strange);
        assert!(wrong && told.contains("resistor:220 Ω"), "{told}");
    }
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
