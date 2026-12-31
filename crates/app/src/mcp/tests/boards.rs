use protobench_project::Board;

use super::*;

/// Each example, taken apart and laid again on a Nano: the names of those that
/// fit on the columns it leaves, which come out as the same circuit.
#[test]
fn the_examples_that_fit_are_laid_on_a_nano() {
    let nano = Board::named("nano").unwrap();
    let mut fit = Vec::new();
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
        asked["board"] = json!("nano");
        if !before.project.breadboard {
            asked["layout"] = json!("loose");
        }
        let after = match circuit::lay(&asked, "again", &before.project.firmware) {
            Ok(after) => after,
            Err(why) => {
                assert!(
                    why.contains("no room left") || why.contains("nothing free"),
                    "{name}: {why}"
                );
                continue;
            }
        };
        assert_eq!(after.board, nano);
        assert!(after.breadboard);
        assert_eq!(nets(&after), nets(&before.project), "{name}");
        // Nothing is under it, on its pins, or on anything else.
        for (n, part) in after.parts.iter().enumerate() {
            let there = after.takes(part.kind, &part.legs, Some(n));
            assert_eq!(there, Ok(()), "{name} {}", part.id);
        }
        // And both do the same for half a second.
        let currents = |project: &Project| {
            let mut built = protobench_project::build(project, &before.program).unwrap();
            let end = built.bench.now() + Span::from_ms(500);
            built.run_until(end).unwrap();
            let parts = 0..project.parts.len();
            let all = parts.flat_map(|part| built.branch_charges(part));
            all.map(Option::unwrap_or_default).collect::<Vec<_>>()
        };
        for (was, is) in currents(&before.project).iter().zip(currents(&after)) {
            let far = (was - is).abs();
            assert!(far <= 1e-9 + was.abs() * 0.01, "{name}: {was} {is}");
        }
        fit.push(name);
    }
    for name in ["blink-with-a-button", "dimmer", "thermometer"] {
        assert!(fit.iter().any(|one| one == name), "{name}: only {fit:?}");
    }
}

#[test]
fn a_pin_of_a_nano_is_its_column() {
    let asked = json!({
        "board": "nano",
        "parts": [
            {"id": "R1", "kind": "resistor", "ohms": 220},
            {"id": "D1", "kind": "led", "color": "red"},
            {"id": "R2", "kind": "resistor", "ohms": 1000}
        ],
        "nets": [["D9", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"], ["3V3", "R2.1"], ["R2.2", "GND"]]
    });
    let project = circuit::lay(&asked, "nano", "nano.hex").unwrap();
    let mut told = nets(&project);
    for net in &mut told {
        net.retain(|name| !name.contains('.'));
    }
    told.retain(|net| !net.is_empty());
    told.sort_unstable();
    assert_eq!(told, [["3V3"], ["D9"], ["GND"]]);
    // As `read` tells it, it is laid the same.
    let again = circuit::lay(&circuit::told(&project), "nano", "nano.hex").unwrap();
    assert_eq!((again.board, &again.wires), (project.board, &project.wires));

    // A wire told to a pin goes in a hole of its column.
    let mut asked = json!({
        "board": "nano",
        "parts": [{"id": "R1", "kind": "resistor", "legs": ["b20", "b24"]}],
        "wires": [["D9", "a20"], ["GND", "a24"]]
    });
    let project = circuit::lay(&asked, "nano", "nano.hex").unwrap();
    let ends: Vec<String> = project
        .wires
        .iter()
        .map(|wire| wire.from.to_string())
        .collect();
    assert_eq!(ends, ["h4", "b14"]);
    // What is not there is said by the board that was told.
    for (end, told) in [
        ("D14", "the pins are D0 to D13, A0 to A5, 3V3, 5V and GND"),
        ("A7", "the pins are D0 to D13"),
        ("VIN", "there is no VIN on this bench"),
        ("3.3V", "3.3V is 3V3 here"),
    ] {
        asked["nets"] = json!([[end, "R1.1"]]);
        let said = circuit::lay(&asked, "nano", "nano.hex").unwrap_err();
        assert!(said.contains(told), "{said}");
    }
    asked["nets"] = json!([]);
    asked["board"] = json!("uno");
    asked["nets"] = json!([["3V3", "R1.1"]]);
    let said = circuit::lay(&asked, "uno", "uno.hex").unwrap_err();
    assert!(said.contains("there is no 3V3 on this bench"), "{said}");
    asked["board"] = json!("due");
    let said = circuit::lay(&asked, "due", "due.hex").unwrap_err();
    assert!(said.contains("there are uno, nano"), "{said}");
}
