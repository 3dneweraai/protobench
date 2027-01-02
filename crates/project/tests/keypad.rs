//! A keypad on a breadboard, with a resistor that pulls each column up and
//! a wire that pulls its second row down: what the columns do as keys are
//! held.

use protobench_contracts::Span;
use protobench_project::{Built, Kind, Project, Terminal, build};

const PROJECT: &str = r##"{
    "format": 1, "name": "Keys", "license": "CERN-OHL-P-2.0", "author": "Test",
    "firmware": "none.hex",
    "parts": [
        {"id": "KP1", "kind": "keypad",
         "legs": ["c10", "c11", "c12", "c13", "c14", "c15", "c16", "c17"]},
        {"id": "R1", "kind": "resistor", "ohms": 10000, "legs": ["e14", "f14"]},
        {"id": "R2", "kind": "resistor", "ohms": 10000, "legs": ["e15", "f15"]},
        {"id": "R3", "kind": "resistor", "ohms": 10000, "legs": ["e16", "f16"]},
        {"id": "R4", "kind": "resistor", "ohms": 10000, "legs": ["e17", "f17"]}
    ],
    "wires": [
        {"from": "a11", "to": "B-11", "color": "#2b2d31"},
        {"from": "j14", "to": "T+14", "color": "#d83a34"},
        {"from": "j15", "to": "T+15", "color": "#d83a34"},
        {"from": "j16", "to": "T+16", "color": "#d83a34"},
        {"from": "j17", "to": "T+17", "color": "#d83a34"},
        {"from": "T+30", "to": "B+30", "color": "#d83a34"},
        {"from": "GND", "to": "B-1", "color": "#2b2d31"},
        {"from": "5V", "to": "B+2", "color": "#d83a34"}
    ]
}"##;

fn named(name: char) -> usize {
    let keys = &Kind::ours("keypad").package().keys;
    keys.named(&name.to_string()).unwrap()
}

struct Desk {
    built: Built,
}

impl Desk {
    fn new() -> Self {
        let project = Project::read(PROJECT).unwrap();
        // A program that does nothing.
        let mut built = build(&project, &[0xCFFF]).unwrap();
        built
            .run_until(built.bench.now() + Span::from_ms(1))
            .unwrap();
        Self { built }
    }

    fn hold(&mut self, name: char, is_down: bool) {
        let key = named(name);
        self.built.press_key(0, key, is_down).unwrap();
        let until = self.built.bench.now() + Span::from_ms(1);
        self.built.run_until(until).unwrap();
    }

    /// The voltage of each column.
    fn columns(&self) -> [f64; 4] {
        [14, 15, 16, 17].map(|column| {
            let hole = Terminal::Hole { row: 2, column };
            let net = self.built.net(hole).unwrap();
            self.built.bench.voltage(net).unwrap().0
        })
    }

    /// Which columns are down.
    fn low(&self) -> [bool; 4] {
        self.columns().map(|volts| volts < 2.5)
    }
}

#[test]
fn a_key_of_the_row_that_is_low_takes_its_column_down() {
    let mut desk = Desk::new();
    assert_eq!(desk.low(), [false; 4]);
    desk.hold('5', true);
    assert_eq!(desk.low(), [false, true, false, false]);
    // Through the 100 Ω of its membrane, against the 10 kΩ that pull up.
    let volts = desk.columns()[1];
    assert!((volts - 5.0 * 100.0 / 10_100.0).abs() < 1e-3, "{volts}");
    assert!((desk.built.current(0).abs() - 5.0 / 10_100.0).abs() < 1e-6);
    desk.hold('B', true);
    assert_eq!(desk.low(), [false, true, false, true]);
    desk.hold('5', false);
    assert_eq!(desk.low(), [false, false, false, true]);
    assert_eq!(desk.built.keys(0).unwrap().held().collect::<Vec<_>>(), [7]);
}

#[test]
fn a_key_of_another_row_does_nothing_by_itself() {
    let mut desk = Desk::new();
    for name in ['1', '9', '#', 'D'] {
        desk.hold(name, true);
    }
    assert_eq!(desk.low(), [false; 4]);
}

#[test]
fn three_keys_at_the_corners_of_a_rectangle_read_as_a_fourth() {
    let mut desk = Desk::new();
    // The second row is the one that is low: 4 is held, and nothing of 5.
    desk.hold('4', true);
    assert_eq!(desk.low(), [true, false, false, false]);
    // 1 is above 4, and 2 beside 1: the second column comes down too, the
    // long way around, as if 5 were held.
    desk.hold('1', true);
    desk.hold('2', true);
    assert_eq!(desk.low(), [true, true, false, false]);
    let read = desk.built.keys(0).unwrap().read();
    assert!(read.is_held(named('5')));
    // Through three membranes instead of one.
    let volts = desk.columns()[1];
    assert!(volts > 0.1 && volts < 0.2, "{volts}");
}

#[test]
fn a_key_that_is_not_there_is_refused() {
    let mut desk = Desk::new();
    assert!(desk.built.press_key(0, 16, true).is_err());
    assert!(desk.built.press_key(1, 0, true).is_err());
}
