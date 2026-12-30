use std::cmp::Ordering::{Equal, Greater, Less};

use protobench_project::{Part, Terminal};

use super::*;

/// The parts of a circuit laid from this, with what joins them.
fn laid(parts: &Value, nets: &Value, layout: &str) -> Vec<Part> {
    let asked = json!({"parts": parts, "nets": nets, "layout": layout});
    let project = circuit::lay(&asked, "sides", "sides.hex").unwrap();
    project.parts
}

/// Where a leg is: its row from the front, and its column.
fn hole(part: &Part, leg: usize) -> (u8, u8) {
    match part.legs[leg] {
        Terminal::Hole { row, column } => (row, column),
        other => panic!("{other} is no hole"),
    }
}

#[test]
fn a_part_nobody_turned_faces_who_opens_the_bench() {
    let parts = json!([
        {"id": "U1", "kind": "distance_sensor"},
        {"id": "U2", "kind": "lcd"},
        {"id": "R1", "kind": "resistor", "ohms": 220},
        {"id": "D1", "kind": "led"},
    ]);
    let nets = json!([
        ["5V", "U1.VCC", "U2.VCC"],
        ["GND", "U1.GND", "U2.GND", "D1.-"],
        ["D9", "R1.1"],
        ["R1.2", "D1.+"],
    ]);
    let on_board = laid(&parts, &nets, "breadboard");
    assert!(hole(&on_board[0], 0).1 < hole(&on_board[0], 3).1);
    assert!(on_board.iter().all(|part| part.turn == 0));
    let loose = laid(&parts, &nets, "loose");
    assert!(loose.iter().all(|part| part.is_loose() && part.turn == 0));
}

#[test]
fn a_part_is_laid_on_the_side_it_is_asked_on() {
    let on = |kind: &str, quarters: u8, layout: &str| {
        let parts = json!([{"id": "X1", "kind": kind, "quarters": quarters}]);
        laid(&parts, &json!([]), layout).remove(0)
    };
    // In the breadboard its legs say it.
    let sensor = on("distance_sensor", 2, "breadboard");
    assert!(hole(&sensor, 0).1 > hole(&sensor, 3).1);
    assert_eq!(sensor.turn, 0);
    let digit = on("seven_segment", 2, "breadboard");
    assert!(hole(&digit, 0).0 > 4 && hole(&digit, 5).0 < 5);
    for kind in ["resistor", "led", "diode"] {
        let ways = [0, 1, 2, 3].map(|quarters| {
            let part = on(kind, quarters, "breadboard");
            let ((row, column), (to_row, to_column)) = (hole(&part, 0), hole(&part, 1));
            (to_column.cmp(&column), to_row.cmp(&row))
        });
        let round = [
            (Greater, Equal),
            (Equal, Greater),
            (Less, Equal),
            (Equal, Less),
        ];
        assert_eq!(ways, round, "{kind}");
    }
    // Those in a row have two ways.
    let sensor = on("distance_sensor", 1, "breadboard");
    assert!(hole(&sensor, 0).1 < hole(&sensor, 3).1);
    // On the desk it is the part that turns, and its cable goes in as it does.
    let display = on("lcd", 3, "breadboard");
    assert_eq!(display.turn, 3);
    assert!(hole(&display, 0).1 < hole(&display, 3).1);
    assert_eq!(on("led", 3, "loose").turn, 3);
}

#[test]
fn legs_that_are_given_say_the_side_whatever_is_best() {
    let parts = json!([
        {"id": "U1", "kind": "distance_sensor", "legs": ["c15", "c14", "c13", "c12"]},
        {"id": "U2", "kind": "lcd", "legs": ["a23", "a22", "a21", "a20"], "quarters": 2},
    ]);
    let given = laid(&parts, &json!([["GND", "U1.GND"]]), "breadboard");
    assert_eq!((hole(&given[0], 0), hole(&given[0], 3)), ((2, 15), (2, 12)));
    assert_eq!((hole(&given[1], 0), hole(&given[1], 3)), ((0, 23), (0, 20)));
    assert_eq!(given[1].turn, 2);
}
