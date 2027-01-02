//! The examples whose program can also be written as an Arduino sketch with a
//! library, the way most tutorials do. Each of these sketches runs on the
//! circuit of its example, as it is.

/// A sketch for the circuit of an example.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sketch {
    /// The example whose circuit it runs on.
    pub(crate) example: &'static str,
    /// What it is written with.
    pub(crate) with: &'static str,
    pub(crate) code: &'static str,
}

macro_rules! sketch {
    ($example:literal, $file:literal, $with:literal) => {
        Sketch {
            example: $example,
            with: $with,
            code: include_str!(concat!("../../../examples/sketches/", $file, ".ino")),
        }
    };
}

pub(crate) const SKETCHES: [Sketch; 18] = [
    sketch!("fan", "fan", "Servo"),
    sketch!("turntable", "turntable", "Stepper"),
    sketch!("conveyor", "conveyor", "AccelStepper"),
    sketch!("alarm", "alarm", "RTClib and LiquidCrystal I2C"),
    sketch!("parking", "parking", "NewPing"),
    sketch!("weather", "weather", "DHT sensor library"),
    sketch!("volume", "volume", "Encoder"),
    sketch!("safe", "safe", "Keypad"),
    sketch!("rainbow", "rainbow", "Adafruit NeoPixel"),
    sketch!("rainbow", "rainbow-fastled", "FastLED"),
    sketch!("plotter", "plotter", "Adafruit SSD1306 and GFX"),
    sketch!("plotter", "plotter-u8g2", "U8g2"),
    sketch!("thermometer", "thermometer", "LiquidCrystal I2C"),
    sketch!("level", "level", "Adafruit MPU6050 and Servo"),
    sketch!("remote", "remote", "IRremote"),
    sketch!("melody", "melody", "tone()"),
    sketch!("chaser", "chaser", "SPI"),
    sketch!("dimmer", "dimmer", "analogWrite() and millis()"),
];

/// The sketches there are for the circuit of an example.
pub(crate) fn of(example: &str) -> impl Iterator<Item = &'static Sketch> {
    SKETCHES
        .iter()
        .filter(move |sketch| sketch.example == example)
}

#[cfg(test)]
mod tests {
    use protobench_arrange::change_board;
    use protobench_contracts::Span;
    use protobench_engine_avr::parse_hex;
    use protobench_project::{Board, Built, Kind, Project, Terminal, build};

    use super::*;
    use crate::{EXAMPLES, firmware};

    /// The circuit of an example with the firmware a sketch was compiled to.
    struct Table {
        project: Project,
        built: Built,
    }

    impl Table {
        /// The sketch of an example that is written with this, on this board.
        fn of(on: Board, example: &str, with: &str) -> Self {
            let sketch = of(example).find(|sketch| sketch.with == with).unwrap();
            Self::with(on, example, sketch.code)
        }

        fn with(on: Board, example: &str, code: &str) -> Self {
            Self::new(on, circuit(example), code)
        }

        fn new(on: Board, project: &str, code: &str) -> Self {
            let mut project = Project::read(project).unwrap();
            if project.parts.is_empty() {
                // A wire that ends in nothing is laid nowhere else.
                project = project.on(on);
            } else if on != project.board {
                project = change_board(&project, on).unwrap().project;
            }
            if code.contains("SPI.transfer") {
                // The pins of the SPI are for whoever builds it to change.
                let (here, there) = (Board::default().spi(), on.spi());
                let ends = project.wires.iter_mut();
                for end in ends.flat_map(|wire| [&mut wire.from, &mut wire.to]) {
                    // Its `SS` is any pin, which the sketch names.
                    if let Some(line) = here[..3].iter().position(|pin| pin == end) {
                        *end = there[line];
                    }
                }
            }
            let (hex, said) = firmware::compile(on, code).unwrap_or_else(|error| panic!("{error}"));
            // Nor does the compiler have anything to warn of.
            assert_eq!(said, "");
            let program = parse_hex(&hex).unwrap();
            assert!(program.len() * 2 <= on.flash());
            let built = build(&project, &program).unwrap();
            Self { project, built }
        }

        fn part(&self, id: &str) -> usize {
            self.project.parts.iter().position(|p| p.id == id).unwrap()
        }

        fn wait_us(&mut self, us: u64) {
            let until = self.built.bench.now() + Span::from_us(us);
            self.built.run_until(until).unwrap();
        }

        fn wait(&mut self, ms: u64) {
            self.wait_us(ms * 1_000);
        }

        /// The share of the time its one lamp shines, over 20 turns of the
        /// timer of a pin.
        fn shines(&mut self) -> f64 {
            let mut on = 0;
            for _ in 0..1_000 {
                self.wait_us(41);
                on += self.lit(1).len();
            }
            f64::from(u32::try_from(on).unwrap()) / 1_000.0
        }

        fn set(&mut self, id: &str, kind: Kind) {
            self.built.set(self.part(id), kind).unwrap();
        }

        fn milliamps(&self, id: &str) -> Vec<f64> {
            let all = self.built.currents(self.part(id));
            all.into_iter().map(|i| i * 1e3).collect()
        }

        /// Which of the LEDs `D1`, `D2` and on shine.
        fn lit(&self, leds: usize) -> Vec<usize> {
            (1..=leds)
                .filter(|n| self.milliamps(&format!("D{n}"))[0] > 1.0)
                .collect()
        }

        /// What the board said since the last time, a line in each.
        fn said(&self) -> Vec<String> {
            let said = String::from_utf8(self.built.serial.take()).unwrap();
            said.lines().map(str::to_owned).collect()
        }

        fn is_high(&self, pin: &str) -> bool {
            let net = self.built.net(Terminal::parse(pin).unwrap()).unwrap();
            // One that nothing holds, before the sketch does, is at no voltage.
            let volts = self.built.bench.voltage(net);
            volts.is_some_and(|volts| volts.0 > 2.5)
        }

        /// Nothing on the table is about to burn.
        fn is_safe(&self) {
            for (n, part) in self.project.parts.iter().enumerate() {
                let (worst, limit) = (self.built.worst(n), part.kind.limit());
                assert!(limit.is_none_or(|limit| worst < limit), "{}", part.id);
            }
            let (pin, current) = self.built.busiest_pin().unwrap();
            assert!(current < 0.040, "{pin}: {current} A");
        }
    }

    /// The same on an Uno, and on a Mega, which has another chip.
    fn on_both(test: impl Fn(Board)) {
        for id in ["uno", "mega"] {
            println!("on the board `{id}`");
            test(Board::named(id).unwrap());
        }
    }

    /// Nothing but wires, from each pin to a column of its own, or to where
    /// another one is.
    fn wires(pins: &[(&str, u8)]) -> String {
        let mut used = [0; 31];
        let wires = pins.iter().map(|(pin, column)| {
            let row = ["a", "b", "c"][used[usize::from(*column)]];
            used[usize::from(*column)] += 1;
            format!(r##"{{"from": "{pin}", "to": "{row}{column}", "color": "#e0a526"}}"##)
        });
        let wires = wires.collect::<Vec<_>>().join(", ");
        format!(
            r#"{{"format": 1, "name": "Wires", "license": "CERN-OHL-P-2.0", "author": "Test",
                "firmware": "none.hex", "parts": [], "wires": [{wires}]}}"#
        )
    }

    fn circuit(example: &str) -> &'static str {
        let hex = format!("{example}.hex");
        let found = EXAMPLES.iter().find(|one| one.firmware == hex);
        found.unwrap().project
    }

    #[test]
    fn every_sketch_is_for_an_example_and_is_taken_for_a_sketch() {
        for sketch in &SKETCHES {
            assert!(Project::read(circuit(sketch.example)).is_ok());
            assert_eq!(
                firmware::Written::of(sketch.code),
                firmware::Written::Sketch,
                "{}",
                sketch.with
            );
        }
        assert_eq!(of("rainbow").count(), 2);
        assert_eq!(of("blink").count(), 0);
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn servo_turns_the_servo_to_the_angle_it_is_asked_for() {
        on_both(|on| {
            let mut table = Table::of(on, "fan", "Servo");
            let servo = table.part("M2");
            for (turn, degrees) in [(0.35, 63.0), (0.0, 0.0), (1.0, 180.0), (0.5, 90.0)] {
                table.set(
                    "R1",
                    Kind::ours("potentiometer")
                        .with("ohms", 10e3)
                        .with("turn", turn),
                );
                table.wait(700);
                let angle = table.built.moves(servo).angle;
                assert!((angle - degrees).abs() < 2.0, "{angle}°, not {degrees}°");
            }
            // And the motor runs while it is warm.
            let running = table.milliamps("M1")[0];
            assert!((50.0..90.0).contains(&running), "{running} mA");
            table.set("R2", Kind::ours("temperature_sensor").with("celsius", 22.0));
            table.wait(200);
            assert!(table.milliamps("M1")[0].abs() < 0.1);
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn stepper_takes_the_turntable_a_quarter_of_a_turn_for_each_press() {
        on_both(|on| {
            let mut table = Table::of(on, "turntable", "Stepper");
            let [motor, button] = ["M1", "S1"].map(|id| table.part(id));
            table.wait(100);
            for degrees in [90.0, 180.0] {
                table.built.press(button, true).unwrap();
                table.wait(100);
                table.built.press(button, false).unwrap();
                // While it turns its coils take what the data sheet says.
                let taken = table.milliamps("M1")[0];
                assert!((140.0..190.0).contains(&taken), "{taken} mA");
                // 510 steps at 340 a second.
                table.wait(1_700);
                let moves = table.built.moves(motor);
                assert!((moves.angle - degrees).abs() < 0.5, "{}°", moves.angle);
                let steps = table.built.steps(motor).unwrap();
                assert!(steps.lost.abs() < 0.1 && !steps.is_clashing);
            }
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn accelstepper_takes_the_conveyor_three_turns_on_for_each_press() {
        on_both(|on| {
            let mut table = Table::of(on, "conveyor", "AccelStepper");
            let [motor, button] = ["M1", "S1"].map(|id| table.part(id));
            table.wait(100);
            for degrees in [1_080.0, 2_160.0] {
                table.built.press(button, true).unwrap();
                table.wait(100);
                table.built.press(button, false).unwrap();
                table.wait(1_500);
                let angle = table.built.moves(motor).angle;
                // The driver starts half a step from where the motor was.
                assert!((angle - degrees).abs() < 1.0, "{angle}°");
                assert!(table.built.steps(motor).unwrap().lost.abs() < 0.1);
                // At rest the driver lets go of it.
                assert!(table.milliamps("M1")[0] < 1.0);
            }
            table.is_safe();
        });
    }

    /// The sketch of every tutorial, with its pins in this order.
    fn stepped(pins: &str, turns_a_minute: u32) -> String {
        format!(
            "#include <Stepper.h>\nStepper motor(2048, {pins});\nvoid setup() {{\n  \
             motor.setSpeed({turns_a_minute});\n  motor.step(512);\n}}\nvoid loop() {{}}\n"
        )
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn stepper_with_the_pins_as_printed_makes_the_coils_fight() {
        on_both(|on| {
            let mut table = Table::with(on, "turntable", &stepped("8, 9, 10, 11", 10));
            let motor = table.part("M1");
            table.wait(1_000);
            let steps = table.built.steps(motor).unwrap();
            assert!(
                steps.is_clashing && steps.lost.abs() > 100.0,
                "{}",
                steps.lost
            );
            // Half of its steps are to the other side, as near one way as the
            // other, and the pin that is written first tips it. It is alone for
            // 4 µs on an Uno, where the motor stays, and for 6 on a Mega, which
            // is enough for it to swing over and go on.
            let angle = table.built.moves(motor).angle;
            assert!(on.id() != "uno" || angle.abs() < 5.0, "{angle}°");
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn stepper_asked_for_too_much_loses_steps() {
        on_both(|on| {
            // 683 a second, from a standstill.
            let mut table = Table::with(on, "turntable", &stepped("8, 10, 9, 11", 20));
            let motor = table.part("M1");
            table.wait(1_000);
            let steps = table.built.steps(motor).unwrap();
            assert!(steps.lost > 100.0 && !steps.is_clashing, "{}", steps.lost);
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn accelstepper_takes_the_motor_past_the_speed_it_starts_at() {
        on_both(|on| {
            let code = "#include <AccelStepper.h>\nAccelStepper motor(AccelStepper::FULL4WIRE, 8, \
                    10, 9, 11);\nvoid setup() {\n  motor.setMaxSpeed(850);\n  \
                    motor.setAcceleration(800);\n  motor.moveTo(1529);\n}\nvoid loop() { \
                    motor.run(); }\n";
            let mut table = Table::with(on, "turntable", code);
            let motor = table.part("M1");
            table.wait(1_400);
            let before = table.built.moves(motor).angle;
            table.wait(100);
            // Of 2,038 a turn.
            let speed = (table.built.moves(motor).angle - before) / 360.0 * 20_380.0;
            assert!((800.0..900.0).contains(&speed), "{speed} steps a second");
            table.wait(1_500);
            let angle = table.built.moves(motor).angle;
            assert!((angle - 270.1).abs() < 0.5, "{angle}°");
            assert!(table.built.steps(motor).unwrap().lost.abs() < 0.1);
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn new_ping_measures_how_far_the_wall_is() {
        on_both(|on| {
            let mut table = Table::of(on, "parking", "NewPing");
            for (cm, shown, red, green) in [
                (35.0, 0x4f, true, true),
                (75.0, 0x07, false, true),
                (12.0, 0x06, true, false),
                (5.0, 0x3f, true, false),
                (180.0, 0x40, false, true),
                // Past the 200 cm it waits for, which it tells as nothing there.
                (350.0, 0x40, false, true),
            ] {
                table.set("U1", Kind::ours("distance_sensor").with("cm", cm));
                table.wait(250);
                table.is_safe();
                let segments = table.milliamps("D1").into_iter().take(7);
                let digit: u8 = (0..)
                    .zip(segments)
                    .map(|(n, i)| u8::from(i > 1.0) << n)
                    .sum();
                assert_eq!(digit, shown, "at {cm} cm");
                let color = table.milliamps("D2");
                assert_eq!((color[0] > 5.0, color[1] > 5.0), (red, green), "at {cm} cm");
            }
        });
    }

    /// The centimeters themselves, of `NewPing` and of a sketch with none.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn the_echo_is_as_long_for_new_ping_as_for_pulse_in() {
        on_both(|on| {
            let code = "#include <NewPing.h>\nNewPing sonar(2, 3, 400);\nvoid setup() {\n  \
                    Serial.begin(115200);\n  pinMode(2, OUTPUT);\n}\nvoid loop() {\n  \
                    Serial.println(sonar.ping());\n  delay(60);\n  digitalWrite(2, HIGH);\n  \
                    delayMicroseconds(10);\n  digitalWrite(2, LOW);\n  \
                    Serial.println(pulseIn(3, HIGH));\n  delay(60);\n}\n";
            let mut table = Table::with(on, "parking", code);
            for cm in [10.0, 100.0, 300.0] {
                table.set("U1", Kind::ours("distance_sensor").with("cm", cm));
                table.wait(200);
                table.said();
                table.wait(400);
                let said = table.said();
                assert!(said.len() >= 4, "{said:?}");
                // There and back at 343 m/s. pulseIn() counts turns of a loop, and
                // misses the ones that the clock of millis() takes: 0.6%.
                let meant = cm * 2.0 / 0.0343;
                for told in &said[..4] {
                    let told: f64 = told.parse().unwrap();
                    assert!(
                        (told - meant).abs() < 20.0 + meant / 100.0,
                        "{told} µs, not {meant}"
                    );
                }
            }
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn dht_reads_how_warm_and_how_damp_it_is() {
        on_both(|on| {
            let mut table = Table::of(on, "weather", "DHT sensor library");
            let sensor = table.part("U1");
            table.wait(2_100);
            assert_eq!(table.said(), ["24.0 C, 50.0 %"]);
            assert_eq!(table.lit(1), [0_usize; 0]);
            table.set(
                "U1",
                Kind::ours("dht11")
                    .with("celsius", 31.0)
                    .with("humidity", 72.0),
            );
            table.wait(4_100);
            assert_eq!(table.said().last().unwrap(), "31.0 C, 72.0 %");
            assert_eq!(table.lit(1), [1]);
            let asked = table.built.asked(sensor).unwrap();
            assert_eq!((asked.too_short(), asked.too_soon()), (0, 0));
            table.is_safe();
        });
    }

    /// The other one tells tenths, and what is below zero.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn dht_reads_a_dht22_with_its_tenths() {
        on_both(|on| {
            let sketch = of("weather").next().unwrap();
            let project = circuit("weather").replace("dht11", "dht22");
            let mut table = Table::new(on, &project, &sketch.code.replace("DHT11", "DHT22"));
            table.set(
                "U1",
                Kind::ours("dht22")
                    .with("celsius", -7.4)
                    .with("humidity", 61.3),
            );
            table.wait(4_300);
            assert_eq!(table.said().last().unwrap(), "-7.4 C, 61.3 %");
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn encoder_counts_each_click_both_ways() {
        on_both(|on| {
            let mut table = Table::of(on, "volume", "Encoder");
            let knob = table.part("ENC1");
            table.wait(50);
            assert_eq!(table.said(), ["0"]);
            for (position, level) in [(3, 3), (2, 2), (12, 4), (11, 3), (-9, 0), (-8, 1)] {
                table.set(
                    "ENC1",
                    Kind::ours("encoder").with("position", f64::from(position)),
                );
                table.wait(400);
                assert_eq!(table.lit(4).len(), level, "at {position}");
            }
            let said = table.said();
            assert_eq!(said.join(" "), "1 2 3 2 3 4 3 2 1 0 1");
            table.built.press(knob, true).unwrap();
            table.wait(50);
            table.built.press(knob, false).unwrap();
            table.wait(50);
            assert_eq!(table.said(), ["0"]);
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn keypad_tells_each_key_once() {
        on_both(|on| {
            let mut table = Table::of(on, "safe", "Keypad");
            let keypad = table.part("KP1");
            let type_in = |table: &mut Table, keys: &str| {
                let printed = &table.project.parts[keypad].kind.package().keys;
                for key in printed.typed(keys).unwrap() {
                    table.built.press_key(keypad, key, true).unwrap();
                    table.wait(80);
                    table.built.press_key(keypad, key, false).unwrap();
                    table.wait(80);
                }
                table.said().concat()
            };
            table.wait(50);
            assert_eq!(type_in(&mut table, "1234"), "1234");
            assert_eq!(table.lit(2), [1]);
            assert_eq!(type_in(&mut table, "*9"), "*9");
            assert_eq!(table.lit(2), [0_usize; 0]);
            assert_eq!(type_in(&mut table, "999"), "999");
            assert_eq!(table.lit(2), [2]);
            // Every one of them is where it is.
            let all = "123A456B789C*0#D";
            assert_eq!(type_in(&mut table, all), all);
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn neo_pixel_sends_each_light_its_color() {
        on_both(|on| {
            let mut table = Table::of(on, "rainbow", "Adafruit NeoPixel");
            let strip = table.part("PX1");
            table.wait(5);
            let pixels = table.built.pixels(strip).unwrap().clone();
            // Around the circle in eight steps, at 60 of 255.
            assert_eq!(
                pixels.colors().to_vec(),
                [
                    [60, 0, 0],
                    [60, 45, 0],
                    [30, 60, 0],
                    [0, 60, 15],
                    [0, 60, 60],
                    [0, 15, 60],
                    [30, 0, 60],
                    [60, 0, 45],
                ]
            );
            table.wait(1_000);
            assert!((28..=34).contains(&pixels.shows()), "{}", pixels.shows());
            assert_eq!(pixels.strays(), 0);
            // The first has gone some of the way to yellow.
            let [red, green, blue] = pixels.colors()[0];
            assert!(red == 60 && green > 40 && blue == 0, "{red} {green} {blue}");
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn fast_led_sends_each_light_its_color() {
        on_both(|on| {
            let mut table = Table::of(on, "rainbow", "FastLED");
            let strip = table.part("PX1");
            table.wait(1_000);
            let pixels = table.built.pixels(strip).unwrap().clone();
            assert!((25..=34).contains(&pixels.shows()), "{}", pixels.shows());
            assert_eq!(pixels.strays(), 0);
            // Some 30 steps of 256 from red: its rainbow has orange there, and
            // each light an eighth further around.
            let colors = pixels.colors().to_vec();
            let [red, green, blue] = colors[0];
            assert!(
                red > 30 && green > 15 && red > green && blue < 5,
                "{colors:?}"
            );
            let [red, green, blue] = colors[3];
            assert!(blue > red && green > red, "{colors:?}");
            let most = colors.iter().flatten().max().unwrap();
            assert!((50..=61).contains(most), "{colors:?}");
            table.is_safe();
        });
    }

    /// The letters `Adafruit_GFX` draws: five columns of dots each, the top
    /// one in the lowest bit.
    const K: [u8; 5] = [0x7f, 0x08, 0x14, 0x22, 0x41];

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn adafruit_ssd1306_draws_on_the_display() {
        on_both(|on| {
            let mut table = Table::of(on, "plotter", "Adafruit SSD1306 and GFX");
            let oled = table.part("OLED1");
            table.wait(1_000);
            assert_eq!(table.said(), [""; 0]);
            let panel = table.built.panel(oled).unwrap().clone();
            assert!(panel.is_on());
            for (x, column) in K.into_iter().enumerate() {
                for y in 0..8 {
                    assert_eq!(panel.dot(x, y), column >> y & 1 == 1, "{x} {y}");
                }
            }
            // Half of the way up from row 63 to row 16, where it was last drawn.
            let line = |panel: &protobench_project::Panel, x: usize| {
                let dots: Vec<usize> = (16..64).filter(|y| panel.dot(x, *y)).collect();
                assert_eq!(dots.len(), 1, "{x}: {dots:?}");
                dots[0]
            };
            for x in 120..128 {
                assert_eq!(line(&panel, x), 40);
            }
            table.set(
                "R1",
                Kind::ours("potentiometer")
                    .with("ohms", 10e3)
                    .with("turn", 1.0),
            );
            table.wait(600);
            for x in 120..128 {
                assert_eq!(line(&panel, x), 16);
            }
            table.is_safe();
        });
    }

    /// What the example that comes with the library does after its drawings.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn adafruit_ssd1306_scrolls_the_display_by_itself() {
        on_both(|on| {
            let code = "#include <Adafruit_SSD1306.h>\nAdafruit_SSD1306 display(128, 64, &Wire, \
                    -1);\nvoid setup() {\n  display.begin(SSD1306_SWITCHCAPVCC, 0x3C);\n  \
                    display.clearDisplay();\n  display.fillRect(10, 0, 4, 8, \
                    SSD1306_WHITE);\n  display.display();\n  \
                    display.startscrollright(0x00, 0x0F);\n  delay(2000);\n  \
                    display.stopscroll();\n  delay(1000);\n  display.startscrollleft(0x00, \
                    0x0F);\n  delay(2000);\n  display.stopscroll();\n}\nvoid loop() {}\n";
            let mut table = Table::with(on, "plotter", code);
            let oled = table.part("OLED1");
            table.wait(2_500);
            let panel = table.built.panel(oled).unwrap().clone();
            // A column every five pictures, of which it shows 87.6 a second: 35
            // of them in 2 s.
            let [left, top, right, bottom] = panel.bounds().unwrap();
            assert!((44..=45).contains(&left), "{left}");
            assert_eq!((top, right, bottom), (0, left + 3, 7));
            // And as many back.
            table.wait(3_000);
            let [back, ..] = panel.bounds().unwrap();
            assert!((9..=11).contains(&back), "{back}");
        });
    }

    /// The first sketch of whoever has a display that stays dark: which
    /// addresses answer.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn wire_finds_who_is_on_the_bus() {
        on_both(|on| {
            let code = "#include <Wire.h>\nvoid setup() {\n  Wire.begin();\n  \
                    Serial.begin(9600);\n  for (byte at = 1; at < 127; at++) {\n    \
                    Wire.beginTransmission(at);\n    if (Wire.endTransmission() == 0) \
                    Serial.println(at, HEX);\n  }\n  Serial.println(\"done\");\n}\nvoid \
                    loop() {}\n";
            for (example, address) in [("plotter", "3C"), ("thermometer", "27")] {
                let mut table = Table::with(on, example, code);
                table.wait(200);
                assert_eq!(table.said(), [address, "done"], "{example}");
            }
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn u8g2_draws_on_the_display() {
        on_both(|on| {
            let mut table = Table::of(on, "plotter", "U8g2");
            let oled = table.part("OLED1");
            table.wait(1_000);
            let panel = table.built.panel(oled).unwrap().clone();
            assert!(panel.is_on());
            // How long the bar is, in the row at its middle, between the two
            // sides of its frame.
            let bar = |panel: &protobench_project::Panel| {
                assert!(panel.dot(0, 48) && panel.dot(103, 48));
                (2..102).filter(|x| panel.dot(*x, 48)).count()
            };
            assert_eq!(bar(&panel), 50);
            // The number above it.
            let text = |panel: &protobench_project::Panel| {
                let dots = (0..128).flat_map(|x| (0..24).map(move |y| (x, y)));
                dots.filter(|(x, y)| panel.dot(*x, *y)).count()
            };
            assert!(text(&panel) > 60, "{}", text(&panel));
            table.set(
                "R1",
                Kind::ours("potentiometer")
                    .with("ohms", 10e3)
                    .with("turn", 0.0),
            );
            table.wait(500);
            assert_eq!(bar(&panel), 0);
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn liquid_crystal_i2c_writes_on_the_display() {
        on_both(|on| {
            let mut table = Table::of(on, "thermometer", "LiquidCrystal I2C");
            let lcd = table.part("LCD1");
            table.wait(1_500);
            let glass = table.built.screen(lcd).unwrap().clone();
            assert!(glass.is_lit());
            let [first, second] = glass.lines();
            assert_eq!(first, "\u{fffd} 23.0°C        ");
            assert_eq!(second, format!("{}{}", "█".repeat(9), " ".repeat(7)));
            table.set("R1", Kind::ours("temperature_sensor").with("celsius", -7.5));
            table.wait(500);
            let [first, second] = glass.lines();
            assert!(first.starts_with("\u{fffd} -7."), "{first}");
            assert_eq!(second, " ".repeat(16));
            table.is_safe();
        });
    }

    /// The other library, for a display with no I2C on its back, which there
    /// is none of on the bench: what its wires say is read from the pins.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn liquid_crystal_writes_over_four_wires() {
        on_both(|on| {
            let code = "#include <LiquidCrystal.h>\nLiquidCrystal lcd(12, 11, 5, 4, 3, 2);\nvoid \
                    setup() {\n  lcd.begin(16, 2);\n  lcd.print(\"Hello\");\n  \
                    lcd.setCursor(3, 1);\n  lcd.print(42);\n}\nvoid loop() {}\n";
            let pins = [
                ("D2", 2),
                ("D3", 3),
                ("D4", 4),
                ("D5", 5),
                ("D11", 11),
                ("D12", 12),
            ];
            let mut table = Table::new(on, &wires(&pins), code);
            // Half a byte each time E, on 11, falls: with RS, on 12, high it is
            // of a character.
            let (mut halves, mut was) = (Vec::new(), false);
            for _ in 0..50_000 {
                table.wait_us(2);
                let is = table.is_high("D11");
                if was && !is {
                    let bits = ["D2", "D3", "D4", "D5"].map(|pin| u8::from(table.is_high(pin)));
                    let half = bits.iter().fold(0, |half, bit| half << 1 | bit);
                    halves.push((table.is_high("D12"), half));
                }
                was = is;
            }
            // Four alone, that take it to four wires, and then bytes.
            assert_eq!(
                halves[..4],
                [(false, 3), (false, 3), (false, 3), (false, 2)]
            );
            let bytes: Vec<(bool, u8)> = halves[4..]
                .chunks(2)
                .map(|pair| (pair[0].0, pair[0].1 << 4 | pair[1].1))
                .collect();
            // It starts it for one line by itself, and again when begin() says
            // two: four wires, lines of 5 by 8, on, clear, left to right. Then
            // where to write.
            let orders: Vec<u8> = bytes.iter().filter(|b| !b.0).map(|b| b.1).collect();
            assert_eq!(orders[..4], [0x20, 0x0c, 0x01, 0x06]);
            assert_eq!(orders[4..], [0x33, 0x32, 0x28, 0x0c, 0x01, 0x06, 0xc3]);
            let text: Vec<u8> = bytes.iter().filter(|b| b.0).map(|b| b.1).collect();
            assert_eq!(text, b"Hello42");
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn tone_gives_the_buzzer_each_note() {
        on_both(|on| {
            let mut table = Table::of(on, "melody", "tone()");
            let buzzer = table.part("B1");
            let note = |table: &Table| {
                let tone = table.built.tone(buzzer).unwrap();
                tone.hertz(table.built.bench.now())
            };
            table.wait(100);
            for hertz in [330.0, 330.0, 349.0, 392.0, 392.0, 349.0] {
                let heard = note(&table).unwrap();
                // As near as its timer goes.
                assert!((heard - hertz).abs() < 1.5, "{heard}, not {hertz}");
                // And a rest at the end of each.
                table.wait(280);
                assert_eq!(note(&table), None);
                table.wait(120);
            }
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn spi_fills_the_shift_register() {
        on_both(|on| {
            let mut table = Table::of(on, "chaser", "SPI");
            table.wait(40);
            let mut seen = Vec::new();
            for _ in 0..15 {
                seen.extend(table.lit(8));
                table.wait(80);
            }
            assert_eq!(seen, [1, 2, 3, 4, 5, 6, 7, 8, 7, 6, 5, 4, 3, 2, 1]);
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn analog_write_dims_the_led_as_the_knob_says() {
        on_both(|on| {
            let mut table = Table::of(on, "dimmer", "analogWrite() and millis()");
            table.wait(50);
            for turn in [0.3, 0.8] {
                table.set(
                    "R1",
                    Kind::ours("potentiometer")
                        .with("ohms", 10e3)
                        .with("turn", turn),
                );
                table.wait(50);
                let share = table.shines();
                assert!((share - turn).abs() < 0.03, "{share}, not {turn}");
            }
            // It breathes: up to the top, and down past where the knob is.
            let button = table.part("S1");
            table.built.press(button, true).unwrap();
            table.wait(60);
            table.built.press(button, false).unwrap();
            table.wait(820);
            let share = table.shines();
            assert!(share < 0.7, "{share}");
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn eeprom_keeps_what_is_put_in_it() {
        on_both(|on| {
            let code = "#include <EEPROM.h>\nvoid setup() {\n  Serial.begin(9600);\n  \
                    Serial.println(EEPROM.read(10));\n  EEPROM.put(10, 3.25f);\n  \
                    EEPROM.update(20, 7);\n  float kept = 0;\n  EEPROM.get(10, kept);\n  \
                    Serial.println(kept);\n  Serial.println(EEPROM[20] + \
                    EEPROM.length());\n}\nvoid loop() {}\n";
            let mut table = Table::with(on, "weather", code);
            table.wait(100);
            // Never written, it reads as 255.
            // And each chip has as much of it as it has.
            let all = if on == Board::default() {
                "1031"
            } else {
                "4103"
            };
            assert_eq!(table.said(), ["255", "3.25", all]);
        });
    }

    /// What the board says goes to a second port on two other pins, which
    /// answers in capitals.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn software_serial_listens_and_talks() {
        on_both(|on| {
            let code = "#include <SoftwareSerial.h>\nSoftwareSerial other(10, 11);\nvoid setup() {\n  \
                    Serial.begin(9600);\n  other.begin(9600);\n  \
                    Serial.print(\"ping\");\n}\nvoid loop() {\n  static char heard[5];\n  static \
                    int n = 0;\n  while (other.available()) heard[n++] = \
                    toupper(other.read());\n  if (n == 4) {\n    other.print(heard);\n    n = \
                    5;\n  }\n}\n";
            let mut table = Table::new(on, &wires(&[("D1", 1), ("D10", 1), ("D11", 11)]), code);
            let mut heard = Vec::new();
            while !table.is_high("D11") {
                table.wait_us(100);
            }
            for _ in 0..4 {
                // A bit is 104.2 µs: from the edge of the first, at the middle of
                // each.
                let mut waited = 0;
                while table.is_high("D11") {
                    table.wait_us(4);
                    waited += 1;
                    assert!(waited < 10_000, "{heard:?}");
                }
                table.wait_us(156);
                let mut byte = 0;
                for bit in 0..8 {
                    byte |= u8::from(table.is_high("D11")) << bit;
                    table.wait_us(104);
                }
                heard.push(byte);
            }
            assert_eq!(heard, b"PING");
            assert_eq!(table.said(), ["ping"]);
        });
    }

    /// Its base in a hand, and the tray that stays as it was.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn adafruit_mpu6050_keeps_the_tray_level() {
        on_both(|on| {
            let mut table = Table::of(on, "level", "Adafruit MPU6050 and Servo");
            let [sensor, tray] = ["U1", "M1"].map(|id| table.part(id));
            let held = table.project.parts[sensor].kind;
            for roll in [0.0, 30.0, -45.0] {
                table.set("U1", held.with("roll", roll));
                table.wait(1_500);
                let angle = table.built.moves(tray).angle;
                assert!((angle - (90.0 - roll)).abs() < 2.0, "{angle}°, at {roll}°");
            }
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn two_libraries_read_how_the_motion_sensor_is_held() {
        on_both(|on| {
            let text = circuit("level").replace("\"roll\": 0", "\"roll\": 30");
            let text = text.replace("\"celsius\": 25", "\"celsius\": 24");
            // Of 9.80665 m/s², half on Y and the rest on Z.
            let code = "#include <Adafruit_MPU6050.h>\nAdafruit_MPU6050 mpu;\nvoid setup() {\n  \
                        Serial.begin(9600);\n  if (!mpu.begin()) { Serial.println(\"none\"); return; \
                        }\n  mpu.setAccelerometerRange(MPU6050_RANGE_8_G);\n  \
                        mpu.setGyroRange(MPU6050_RANGE_500_DEG);\n  \
                        mpu.setFilterBandwidth(MPU6050_BAND_21_HZ);\n  delay(100);\n  \
                        sensors_event_t a, g, t;\n  mpu.getEvent(&a, &g, &t);\n  \
                        Serial.println(a.acceleration.x);\n  Serial.println(a.acceleration.y);\n  \
                        Serial.println(a.acceleration.z);\n  Serial.println(g.gyro.x);\n  \
                        Serial.println(t.temperature);\n}\nvoid loop() {}\n";
            let mut table = Table::new(on, &text, code);
            table.wait(1_000);
            assert_eq!(table.said(), ["0.00", "4.90", "8.49", "0.00", "24.00"]);

            let code = "#include <Wire.h>\n#include <MPU6050.h>\nMPU6050 mpu;\nvoid setup() {\n  \
                        Serial.begin(9600);\n  Wire.begin();\n  mpu.initialize();\n  \
                        Serial.println(mpu.testConnection() ? \"found\" : \"none\");\n  delay(50);\n  \
                        int16_t ax, ay, az, gx, gy, gz;\n  mpu.getMotion6(&ax, &ay, &az, &gx, &gy, \
                        &gz);\n  Serial.println(ax);\n  Serial.println(ay);\n  Serial.println(az);\n  \
                        Serial.println(gz);\n}\nvoid loop() {}\n";
            let mut table = Table::new(on, &text, code);
            table.wait(500);
            assert_eq!(table.said(), ["found", "0", "8192", "14189", "0"]);
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn rtclib_reads_the_clock_and_is_told_of_its_alarm() {
        on_both(|on| {
            let mut table = Table::of(on, "alarm", "RTClib and LiquidCrystal I2C");
            let [clock, lcd, button] = ["U1", "LCD1", "S1"].map(|id| table.part(id));
            let lines = |table: &Table| table.built.screen(lcd).unwrap().lines();
            table.wait(1_500);
            assert_eq!(lines(&table), ["    06:59:56    ", "   2027-01-01   "]);
            assert!(table.milliamps("B1")[0] < 0.1);
            table.wait(4_000);
            assert_eq!(lines(&table), ["    07:00:00    ", "  Good morning! "]);
            assert!(table.milliamps("B1")[0] > 10.0);
            table.built.press(button, true).unwrap();
            table.wait(200);
            table.built.press(button, false).unwrap();
            table.wait(200);
            assert!(table.milliamps("B1")[0] < 0.1);
            // And of what a hand sets.
            let kind = table.project.parts[clock].kind;
            let hours = 86_400.0 * 59.0 + 3_600.0 * 12.0;
            table.set("U1", kind.with("time", kind.at("time").unwrap() + hours));
            table.wait(300);
            assert_eq!(lines(&table), ["    18:59:55    ", "   2027-03-01   "]);
            table.is_safe();
        });
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn rtclib_knows_a_clock_that_has_no_battery() {
        on_both(|on| {
            let sketch = of("alarm").next().unwrap();
            let text = circuit("alarm").replace("\"battery\": true", "\"battery\": false");
            let mut table = Table::new(on, &text, sketch.code);
            let lcd = table.part("LCD1");
            table.wait(1_500);
            let [_, second] = table.built.screen(lcd).unwrap().lines();
            assert_eq!(second, " Set the clock  ");
        });
    }

    /// The older clock in the place of the other: it has no alarm, and stands
    /// still once it forgot.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn rtclib_reads_the_older_clock_and_knows_that_it_stopped() {
        on_both(|on| {
            let code = "#include <LiquidCrystal_I2C.h>\n#include <RTClib.h>\nRTC_DS1307 rtc;\n\
                    LiquidCrystal_I2C lcd(0x27, 16, 2);\nvoid setup() {\n  lcd.init();\n  \
                    rtc.begin();\n}\nvoid loop() {\n  lcd.setCursor(0, 0);\n  \
                    lcd.print(rtc.isrunning() ? \"runs  \" : \"stands\");\n  \
                    lcd.setCursor(0, 1);\n  \
                    lcd.print(rtc.now().timestamp(DateTime::TIMESTAMP_TIME));\n  delay(100);\n}\n";
            let older = circuit("alarm")
                .replace("ds3231", "ds1307")
                .replace(", \"celsius\": 25", "")
                .replace(", \"c26\"]", "]");
            let forgot = older.replace("\"battery\": true", "\"battery\": false");
            for (text, shows) in [
                (older, ["runs            ", "06:59:56        "]),
                (forgot, ["stands          ", "00:00:00        "]),
            ] {
                let mut table = Table::new(on, &text, code);
                let lcd = table.part("LCD1");
                table.wait(1_500);
                assert_eq!(table.built.screen(lcd).unwrap().lines(), shows);
                table.is_safe();
            }
        });
    }

    /// A button of the remote goes down, and up again after so long.
    fn push(table: &mut Table, key: &str, ms: u64) {
        let receiver = table.part("U1");
        let keys = &table.project.parts[receiver].kind.package().keys;
        let key = keys.named(key).unwrap();
        table.built.press_key(receiver, key, true).unwrap();
        table.wait(ms);
        table.built.press_key(receiver, key, false).unwrap();
        table.wait(200);
    }

    /// On an Uno alone: on a Mega the timer of pin 9 is the one `IRremote` takes,
    /// there as on a real one.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn irremote_turns_the_lamp_on_and_sets_it() {
        let mut table = Table::of(Board::default(), "remote", "IRremote");
        table.wait(100);
        let is_about = |table: &mut Table, share: f64| {
            let shines = table.shines();
            assert!((shines - share).abs() < 0.03, "{shines}, not {share}");
        };
        is_about(&mut table, 0.0);
        push(&mut table, ">||", 60);
        is_about(&mut table, 0.5);
        // Held, it says so again and again: brighter until it can no more.
        push(&mut table, "+", 700);
        is_about(&mut table, 1.0);
        push(&mut table, "-", 60);
        is_about(&mut table, 7.0 / 8.0);
        push(&mut table, ">||", 60);
        is_about(&mut table, 0.0);
        table.is_safe();
    }

    /// Every button of the remote of the kits, by what its guide says it sends.
    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn irremote_tells_the_buttons_of_the_remote() {
        let code = "#include <IRremote.hpp>\nvoid setup() {\n  Serial.begin(9600);\n  \
                    IrReceiver.begin(2);\n}\nvoid loop() {\n  if (!IrReceiver.decode()) return;\n  if \
                    (IrReceiver.decodedIRData.protocol != NEC) Serial.print(\"other \");\n  \
                    Serial.print(IrReceiver.decodedIRData.command, HEX);\n  \
                    Serial.println(IrReceiver.decodedIRData.flags & IRDATA_FLAGS_IS_REPEAT ? \" \
                    still\" : \"\");\n  IrReceiver.resume();\n}\n";
        on_both(|on| {
            let mut table = Table::new(on, circuit("remote"), code);
            table.wait(100);
            let sent = [
                0x45, 0x46, 0x47, 0x44, 0x40, 0x43, 0x07, 0x15, 0x09, 0x16, 0x19, 0x0d, 0x0c, 0x18,
                0x5e, 0x08, 0x1c, 0x5a, 0x42, 0x52, 0x4a,
            ];
            let receiver = table.part("U1");
            let names = table.project.parts[receiver]
                .kind
                .package()
                .keys
                .names
                .clone();
            assert_eq!(names.len(), sent.len());
            for (name, command) in names.iter().zip(sent) {
                push(&mut table, name, 30);
                assert_eq!(table.said(), [format!("{command:X}")], "{name}");
            }
            push(&mut table, "+", 300);
            assert_eq!(table.said(), ["15", "15 still", "15 still"]);
        });
    }
}
