//! A rotary encoder on a breadboard, with nothing but power: what its three
//! wires do while a hand turns it and presses it.

use protobench_contracts::Span;
use protobench_project::{Built, Kind, Project, Terminal, build};

const PROJECT: &str = r##"{
    "format": 1, "name": "Knob", "license": "CERN-OHL-P-2.0", "author": "Test",
    "firmware": "none.hex",
    "parts": [
        {"id": "ENC1", "kind": "encoder", "position": 0,
         "legs": ["c10", "c11", "c12", "c13", "c14"]},
        {"id": "R1", "kind": "resistor", "ohms": 10000, "legs": ["e12", "e20"]}
    ],
    "wires": [
        {"from": "a10", "to": "B-10", "color": "#2b2d31"},
        {"from": "a11", "to": "B+11", "color": "#d83a34"},
        {"from": "a20", "to": "B+20", "color": "#d83a34"},
        {"from": "GND", "to": "B-1", "color": "#2b2d31"},
        {"from": "5V", "to": "B+2", "color": "#d83a34"}
    ]
}"##;

struct Desk {
    built: Built,
}

impl Desk {
    fn new() -> Self {
        let project = Project::read(PROJECT).unwrap();
        // A program that does nothing.
        let built = build(&project, &[0xCFFF]).unwrap();
        Self { built }
    }

    fn wait(&mut self, ms: u64) {
        let until = self.built.bench.now() + Span::from_ms(ms);
        self.built.run_until(until).unwrap();
    }

    /// Whether `CLK`, `DT` and `SW` are up.
    fn wires(&self) -> [bool; 3] {
        [14, 13, 12].map(|column| {
            let hole = Terminal::Hole { row: 2, column };
            let net = self.built.net(hole).unwrap();
            self.built.bench.voltage(net).unwrap().0 > 2.5
        })
    }

    fn turn_to(&mut self, position: i32) {
        self.built
            .set(
                0,
                Kind::ours("encoder").with("position", f64::from(position)),
            )
            .unwrap();
    }

    /// What `CLK` and `DT` do, each time one of them changes, until the knob
    /// is at rest.
    fn turned(&mut self) -> Vec<[bool; 2]> {
        let mut seen: Vec<[bool; 2]> = Vec::new();
        let mut last = self.wires();
        while self.built.knob(0).unwrap().is_turning() {
            self.wait(1);
            let now = self.wires();
            if now != last {
                seen.push([now[0], now[1]]);
                last = now;
            }
        }
        seen
    }
}

const UP: [bool; 2] = [true, true];
const CLK: [bool; 2] = [false, true];
const BOTH: [bool; 2] = [false, false];
const DT: [bool; 2] = [true, false];

#[test]
fn at_rest_its_resistors_hold_all_three_wires_up() {
    let mut desk = Desk::new();
    desk.wait(50);
    assert_eq!(desk.wires(), [true; 3]);
    // And nothing comes in by its `+`: both contacts are open.
    assert!(desk.built.current(0).abs() < 1e-6);
}

#[test]
fn clockwise_clk_falls_first_and_the_other_way_dt_does() {
    let mut desk = Desk::new();
    desk.wait(10);
    desk.turn_to(2);
    assert_eq!(desk.turned(), [CLK, BOTH, DT, UP, CLK, BOTH, DT, UP]);
    desk.turn_to(1);
    assert_eq!(desk.turned(), [DT, BOTH, CLK, UP]);
    // Which is what a program looks at: when `CLK` falls, `DT` is still up
    // if it went clockwise.
}

#[test]
fn a_click_takes_sixteen_milliseconds_and_a_milliampere_at_its_most() {
    let mut desk = Desk::new();
    desk.wait(10);
    desk.turn_to(5);
    let before = desk.built.bench.now();
    desk.wait(9);
    // Both contacts closed: 5 V over each 10 kΩ.
    assert_eq!(desk.wires(), [false, false, true]);
    assert!((desk.built.current(0) - 1e-3).abs() < 1e-5);
    desk.turned();
    let took = desk.built.bench.now() - before;
    assert_eq!(took, Span::from_ms(80));
    assert!((desk.built.moves(0).angle - 90.0).abs() < 1e-9);
}

#[test]
fn its_button_pulls_sw_down_while_it_is_held_and_turns_nothing() {
    let mut desk = Desk::new();
    desk.wait(10);
    desk.built.press(0, true).unwrap();
    desk.wait(5);
    assert_eq!(desk.wires(), [true, true, false]);
    desk.built.press(0, false).unwrap();
    desk.wait(5);
    assert_eq!(desk.wires(), [true; 3]);
}

#[test]
fn one_saved_turned_starts_at_rest_where_it_was_left() {
    let project = PROJECT.replace("\"position\": 0", "\"position\": -7");
    let project = Project::read(&project).unwrap();
    let mut built = build(&project, &[0xCFFF]).unwrap();
    built
        .run_until(built.bench.now() + Span::from_ms(100))
        .unwrap();
    let knob = built.knob(0).unwrap();
    assert_eq!((knob.click(), knob.is_turning()), (-7, false));
    assert!((built.moves(0).angle + 126.0).abs() < 1e-9);
}
