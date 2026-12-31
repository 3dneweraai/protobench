//! Parts that are not on the bench yet, each with the library most people use
//! for it: the sketch as a tutorial has it, compiled and run by the chip, with
//! the part wired to its pins.
//!
//! Once a part has its folder and an example, what is here goes there.

use protobench_contracts::{Element, Engine, Hertz, NodeId, Ohm, PinId, Span, Volt};
use protobench_core::{Bench, EngineId, NetId, PartId};
use protobench_engine_avr::{Atmega328p, parse_hex, pb};
use protobench_parts::{GearedStepper, Load};

use crate::firmware;

/// A chip that runs a sketch, and what is wired to it.
struct Table {
    bench: Bench,
    chip: EngineId,
    ground: NetId,
    supply: NetId,
}

impl Table {
    /// With the rails of a board, and nothing on its pins.
    fn new(code: &str) -> Self {
        // What a library is warned of is its own business.
        let (hex, _) = firmware::compile(protobench_project::Board::default(), code)
            .unwrap_or_else(|error| panic!("{error}"));
        let clock = Hertz::new(16_000_000).unwrap();
        let chip = Atmega328p::new(&parse_hex(&hex).unwrap(), clock, Volt(5.0)).unwrap();
        let mut bench = Bench::new();
        let chip = bench.add(chip);
        let mut rail = |name, volts| {
            let net = bench.net(name);
            let rail = bench.add(Load::new(Volt(volts), Ohm(0.05)));
            bench.connect(net, rail, Load::PIN).unwrap();
            net
        };
        let (ground, supply) = (rail("GND", 0.0), rail("5V", 5.0));
        Self {
            bench,
            chip,
            ground,
            supply,
        }
    }

    /// Puts a part on the table, fed, with these of its pins on these of the
    /// chip's.
    fn put(
        &mut self,
        part: impl Engine + 'static,
        [ground, supply]: [PinId; 2],
        wires: &[(PinId, PinId)],
    ) -> EngineId {
        let part = self.bench.add(part);
        self.bench.connect(self.ground, part, ground).unwrap();
        self.bench.connect(self.supply, part, supply).unwrap();
        for (n, (pin, to)) in wires.iter().enumerate() {
            let net = self.bench.net(format!("wire {n}"));
            self.bench.connect(net, self.chip, *to).unwrap();
            self.bench.connect(net, part, *pin).unwrap();
        }
        part
    }

    /// What a part takes from the supply, as a resistance.
    fn load(&mut self) -> PartId {
        let element = Element::Resistor {
            a: NodeId(0),
            b: NodeId(0),
            resistance: Ohm(1e6),
        };
        self.bench.part(element, self.supply, self.ground).unwrap()
    }

    fn wait(&mut self, ms: u64) {
        let until = self.bench.now() + Span::from_ms(ms);
        self.bench.run_until(until).unwrap();
    }
}

/// The geared motor on pins 8 to 11, IN1 on 8.
struct Turning {
    table: Table,
    motor: EngineId,
    load: PartId,
}

impl Turning {
    fn new(code: &str) -> Self {
        let mut table = Table::new(code);
        let wires: Vec<(PinId, PinId)> =
            GearedStepper::IN.into_iter().zip((0..4).map(pb)).collect();
        let feet = [GearedStepper::GND, GearedStepper::VCC];
        let motor = table.put(GearedStepper::new(), feet, &wires);
        let load = table.load();
        Self { table, motor, load }
    }

    fn motor(&self) -> &GearedStepper {
        self.table.bench.engine(self.motor).unwrap()
    }

    /// What it takes changes with its coils, and is felt by the supply.
    fn wait(&mut self, ms: u64) {
        for _ in 0..ms {
            self.table.wait(1);
            let amperes = self.motor().amperes().max(5e-6);
            let bench = &mut self.table.bench;
            bench.set_resistance(self.load, Ohm(5.0 / amperes)).unwrap();
        }
    }
}

/// The sketch of every tutorial, with its pins in the order it asks for.
fn stepped(pins: &str, turns_a_minute: u32) -> String {
    format!(
        "#include <Stepper.h>\nStepper motor(2048, {pins});\nvoid setup() {{\n  \
         motor.setSpeed({turns_a_minute});\n  motor.step(512);\n  delay(300);\n  \
         motor.step(-256);\n}}\nvoid loop() {{}}\n"
    )
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_stepper_library_turns_the_geared_motor_and_brings_it_back() {
    // 512 steps at 341 a second.
    let mut table = Turning::new(&stepped("8, 10, 9, 11", 10));
    table.wait(1_700);
    let quarter = table.motor().degrees();
    // A tutorial says 2,048 steps to a turn, and it has some 2,038.
    assert!((quarter - 90.4).abs() < 0.5, "{quarter}°");
    let takes = table.motor().amperes();
    assert!((0.15..0.18).contains(&takes), "{takes} A");
    table.wait(1_200);
    let back = table.motor().degrees();
    assert!((back - quarter / 2.0).abs() < 0.5, "{back}°");
    assert!(table.motor().lost().abs() < 0.1);
    assert!(table.motor().fought() < Span::from_ms(10));
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_stepper_library_with_the_pins_as_printed_makes_its_coils_fight() {
    let mut table = Turning::new(&stepped("8, 9, 10, 11", 10));
    table.wait(1_500);
    // Every other step of them all.
    let fought = table.motor().fought().as_secs_f64();
    assert!((0.7..0.8).contains(&fought), "{fought} s");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_stepper_library_asked_for_too_much_loses_steps() {
    // 683 a second, from a standstill.
    let mut table = Turning::new(&stepped("8, 10, 9, 11", 20));
    table.wait(1_000);
    let (steps, lost) = (table.motor().steps(), table.motor().lost());
    assert!(steps < 400.0 && lost > 100.0, "{steps} taken, {lost} lost");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn accel_stepper_takes_it_past_the_speed_it_starts_at() {
    let code = "#include <AccelStepper.h>\nAccelStepper motor(AccelStepper::FULL4WIRE, 8, 10, 9, \
                11);\nvoid setup() {\n  motor.setMaxSpeed(850);\n  motor.setAcceleration(800);\n  \
                motor.moveTo(2038);\n}\nvoid loop() { motor.run(); }\n";
    let mut table = Turning::new(code);
    table.wait(1_700);
    let before = table.motor().steps();
    table.wait(100);
    let speed = (table.motor().steps() - before) * 10.0;
    assert!((800.0..900.0).contains(&speed), "{speed} steps a second");
    table.wait(2_200);
    let turned = table.motor().degrees();
    assert!((turned - 360.0).abs() < 0.5, "{turned}°");
    assert!(table.motor().lost().abs() < 0.1);
}
