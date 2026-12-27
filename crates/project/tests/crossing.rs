//! The crossing example, from the button to the lights.

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Kind, Project, build};

const PROJECT: &str = include_str!("../../../examples/crossing/crossing.json");
const FIRMWARE: &str = include_str!("../../../examples/crossing/crossing.hex");

struct Crossing {
    project: Project,
    built: Built,
}

impl Crossing {
    fn new() -> Self {
        let project = Project::read(PROJECT).unwrap();
        let built = build(&project, &parse_hex(FIRMWARE).unwrap()).unwrap();
        Self { project, built }
    }

    fn part(&self, id: &str) -> usize {
        self.project.parts.iter().position(|p| p.id == id).unwrap()
    }

    fn wait(&mut self, ms: u64) {
        let until = self.built.bench.now() + Span::from_ms(ms);
        self.built.run_until(until).unwrap();
    }

    /// Which LEDs are lit, as `D1` to `D5`.
    fn lit(&self) -> Vec<&str> {
        let on = |n: &usize| self.built.current(*n) > 0.005;
        let parts = &self.project.parts;
        let leds = (0..parts.len()).filter(|n| matches!(parts[*n].kind, Kind::Led { .. }));
        leds.filter(on).map(|n| parts[n].id.as_str()).collect()
    }
}

#[test]
fn a_press_stops_the_cars() {
    let mut crossing = Crossing::new();
    crossing.wait(500);
    // Green for cars and red for people.
    assert_eq!(crossing.lit(), ["D3", "D4"]);
    let button = crossing.part("S1");
    crossing.built.press(button, true).unwrap();
    crossing.wait(100);
    crossing.built.press(button, false).unwrap();
    // The cars had their three seconds: yellow, and then red.
    crossing.wait(3_200);
    assert_eq!(crossing.lit(), ["D2", "D4"]);
    crossing.wait(900);
    assert_eq!(crossing.lit(), ["D1", "D4"]);
    crossing.wait(550);
    assert_eq!(crossing.lit(), ["D1", "D5"]);
    // And no part takes more than it can.
    for (n, part) in crossing.project.parts.iter().enumerate() {
        let current = crossing.built.current(n).abs();
        assert!(current < part.kind.limit().unwrap_or(0.040), "{}", part.id);
    }
}

#[test]
fn in_the_dark_yellow_flashes_alone() {
    let mut crossing = Crossing::new();
    let sensor = crossing.part("R6");
    crossing.wait(100);
    let dark = Kind::LightSensor { light: 0.1 };
    crossing.built.set(sensor, dark).unwrap();
    crossing.wait(250);
    assert_eq!(crossing.lit(), ["D2"]);
    crossing.wait(500);
    assert_eq!(crossing.lit(), Vec::<&str>::new());
}

#[test]
fn nothing_shares_a_hole() {
    let project = Project::read(PROJECT).unwrap();
    let wires = project.wires.iter().flat_map(|w| [w.from, w.to]);
    let mut holes: Vec<_> = wires
        .chain(project.parts.iter().flat_map(|p| p.legs.iter().copied()))
        .collect();
    let all = holes.len();
    holes.sort_unstable();
    holes.dedup();
    assert_eq!(holes.len(), all);
}
