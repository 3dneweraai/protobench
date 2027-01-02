//! Every example does what it says, from its firmware to what a person sees.

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Kind, Project, Terminal, build};

struct Table {
    project: Project,
    built: Built,
}

macro_rules! example {
    ($name:literal) => {
        Table::new(
            include_str!(concat!("../../../examples/", $name, "/", $name, ".json")),
            include_str!(concat!("../../../examples/", $name, "/", $name, ".hex")),
        )
    };
}

impl Table {
    fn new(project: &str, firmware: &str) -> Self {
        let project = Project::read(project).unwrap();
        for part in &project.parts {
            assert_eq!(part.legs.len(), part.kind.legs().len(), "{}", part.id);
        }
        // Every hole takes one thing.
        let wires = project.wires.iter().flat_map(|w| [w.from, w.to]);
        let legs = project.parts.iter().flat_map(|p| p.legs.iter().copied());
        let mut holes: Vec<Terminal> = wires.chain(legs).collect();
        holes.sort_unstable();
        for pair in holes.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
        let built = build(&project, &parse_hex(firmware).unwrap()).unwrap();
        Self { project, built }
    }

    fn part(&self, id: &str) -> usize {
        self.project.parts.iter().position(|p| p.id == id).unwrap()
    }

    fn wait(&mut self, ms: u64) {
        let until = self.built.bench.now() + Span::from_ms(ms);
        self.built.run_until(until).unwrap();
    }

    fn set(&mut self, id: &str, kind: Kind) {
        self.built.set(self.part(id), kind).unwrap();
    }

    fn milliamps(&self, id: &str) -> Vec<f64> {
        let all = self.built.currents(self.part(id));
        all.into_iter().map(|i| i * 1e3).collect()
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

/// Which segments are lit, A in the lowest bit.
fn digit(table: &Table) -> u8 {
    let lit = table.milliamps("D1").into_iter().take(7);
    (0..).zip(lit).map(|(n, i)| u8::from(i > 1.0) << n).sum()
}

#[test]
fn the_parking_sensor_shows_how_far_it_is() {
    let mut table = example!("parking");
    for (cm, shown, red, green, noise) in [
        (35.0, 0x4f, true, true, None),
        (75.0, 0x07, false, true, Some(false)),
        (12.0, 0x06, true, false, None),
        (5.0, 0x3f, true, false, Some(true)),
        (180.0, 0x40, false, true, Some(false)),
    ] {
        table.set("U1", Kind::ours("distance_sensor").with("cm", cm));
        table.wait(250);
        table.is_safe();
        assert_eq!(digit(&table), shown, "at {cm} cm");
        let color = table.milliamps("D2");
        assert_eq!((color[0] > 5.0, color[1] > 5.0), (red, green), "at {cm} cm");
        if let Some(noise) = noise {
            assert_eq!(table.milliamps("B1")[0] > 8.0, noise, "at {cm} cm");
        }
    }
}

#[test]
fn the_fan_turns_when_it_is_warm_and_the_knob_turns_the_servo() {
    let mut table = example!("fan");
    let (motor, servo) = (table.part("M1"), table.part("M2"));
    table.wait(900);
    table.is_safe();
    // 33 °C: it runs, on some 70 mA, which the pin alone could not give.
    let running = table.milliamps("M1")[0];
    assert!((50.0..90.0).contains(&running), "{running} mA");
    let base = table.milliamps("Q1")[1];
    assert!((3.0..5.0).contains(&base), "{base} mA into the base");
    let before = table.built.moves(motor).angle;
    table.wait(10);
    assert!((table.built.moves(motor).angle - before).abs() > 5.0);

    for (turn, degrees) in [(0.35, 63.0), (0.0, 0.0), (1.0, 180.0), (0.5, 90.0)] {
        table.set(
            "R1",
            Kind::ours("potentiometer")
                .with("ohms", 10e3)
                .with("turn", turn),
        );
        table.wait(700);
        let angle = table.built.moves(servo).angle;
        assert!((angle - degrees).abs() < 6.0, "{angle}°, not {degrees}°");
    }

    table.set("R2", Kind::ours("temperature_sensor").with("celsius", 22.0));
    table.wait(200);
    assert!(table.milliamps("M1")[0].abs() < 0.1);
}

#[test]
fn the_light_turns_on_when_someone_walks_by() {
    let mut table = example!("nightlight");
    let relay = table.part("K1");
    table.wait(300);
    assert!(table.milliamps("D2")[0] < 0.1);
    assert!(!table.built.moves(relay).is_pulled);
    table.set("U1", Kind::ours("motion_sensor").with("moving", 1.0));
    table.wait(400);
    table.is_safe();
    assert!(table.built.moves(relay).is_pulled);
    assert!(table.milliamps("D2")[0] > 5.0);
    assert!(table.milliamps("K1")[0] > 60.0);
    // It stays a while, and goes off by itself.
    table.set("U1", Kind::ours("motion_sensor").with("moving", 0.0));
    table.wait(2_000);
    assert!(table.milliamps("D2")[0] > 5.0);
    table.wait(4_500);
    assert!(table.milliamps("D2")[0] < 0.1);
}

#[test]
fn the_thermometer_writes_how_warm_it_is_on_the_display() {
    let mut table = example!("thermometer");
    let lcd = table.part("LCD1");
    // The display starts with its light on, and the program lets it start.
    table.wait(40);
    let glass = table.built.screen(lcd).unwrap().clone();
    assert!(glass.is_lit());
    assert_eq!(glass.lines(), [" ".repeat(16), " ".repeat(16)]);
    let lit = table.milliamps("LCD1");
    assert!((21.0..23.0).contains(&lit[0]), "{} mA", lit[0]);

    for (celsius, bar) in [
        (23.0, "█████████\u{fffd}      "),
        (-7.5, "                "),
        (0.6, "\u{fffd}               "),
        (36.6, "██████████████\u{fffd} "),
        (104.0, "████████████████"),
    ] {
        table.set(
            "R1",
            Kind::ours("temperature_sensor").with("celsius", celsius),
        );
        table.wait(300);
        table.is_safe();
        let lines = glass.lines();
        let (first, second) = (&lines[0], &lines[1]);
        // Its own drawing, the number, the degree sign.
        let number = first
            .strip_prefix("   \u{fffd}")
            .and_then(|rest| rest.strip_suffix("°C    "));
        let shown: f64 = number
            .unwrap_or_else(|| panic!("{first:?}"))
            .trim()
            .parse()
            .unwrap();
        // A step of the converter is a tenth of a degree, or more far from 25 °C.
        let near = if celsius > 60.0 { 1.0 } else { 0.15 };
        assert!((shown - celsius).abs() < near, "{shown} at {celsius} °C");
        assert_eq!(second, bar, "at {celsius} °C");
    }
    // The bus rests high, pulled up by the two resistors of the display.
    for pin in [Terminal::Analog(4), Terminal::Analog(5)] {
        let net = table.built.net(pin).unwrap();
        let volts = table.built.bench.voltage(net).unwrap().0;
        assert!((volts - 5.0).abs() < 0.01, "{volts} V");
    }
    assert!(table.milliamps("LCD1")[1].abs() < 0.01);
}

#[test]
fn a_shift_register_runs_a_light_along_eight_leds() {
    let mut table = example!("chaser");
    let chip = table.part("U1");
    // Each stays 80 ms: from the first to the last, and back.
    table.wait(40);
    let mut seen = Vec::new();
    for _ in 0..15 {
        table.is_safe();
        let leds: Vec<f64> = (1..=8)
            .map(|n| table.milliamps(&format!("D{n}"))[0])
            .collect();
        let lit: Vec<usize> = (0..8).filter(|n| leds[*n] > 1.0).collect();
        assert_eq!(lit.len(), 1, "{leds:?}");
        // 5 V less the 1.6 V of the LED, over 470 Ω and what the output has.
        let through = leds[lit[0]];
        assert!((6.5..6.8).contains(&through), "{through} mA");
        let dark = leds.iter().filter(|i| i.abs() < 0.01).count();
        assert_eq!(dark, 7, "{leds:?}");
        // The chip gives it by that output, and takes it in by VCC with the
        // little it uses itself.
        let ways = table.built.currents(chip);
        assert_eq!(ways.len(), Kind::ours("shift_register").branches().len());
        assert!((ways[0] * 1e6 - 50.0).abs() < 1.0, "{} A", ways[0]);
        for (way, amps) in ways.iter().enumerate().skip(1) {
            let given = if way == 1 + lit[0] { through } else { 0.0 };
            assert!((amps * 1e3 - given).abs() < 0.01, "way {way}: {amps} A");
        }
        seen.push(lit[0]);
        table.wait(80);
    }
    assert_eq!(seen, [0, 1, 2, 3, 4, 5, 6, 7, 6, 5, 4, 3, 2, 1, 0]);
}

#[test]
fn a_shift_register_with_no_resistors_gives_more_than_it_can() {
    let project = include_str!("../../../examples/chaser/chaser.json");
    let firmware = include_str!("../../../examples/chaser/chaser.hex");
    // The first of the resistors, as good as a wire.
    let mut table = Table::new(&project.replacen("470", "1", 1), firmware);
    let first = table.part("D1");
    table.wait(40);
    // An output is not a wire: it loses a volt and a half at 50 mA.
    let through = table.milliamps("D1")[0];
    assert!((80.0..95.0).contains(&through), "{through} mA");
    let chip = table.part("U1");
    let limit = Kind::ours("shift_register").limit().unwrap();
    assert!(table.built.worst(chip) > limit && table.built.worst(first) > limit);
}

#[test]
fn the_rainbow_reaches_the_strip_bit_by_bit_and_goes_around() {
    let mut table = example!("rainbow");
    let strip = table.part("PX1");
    // What the program means each light to show, as red, green and blue.
    let meant = |turn: u32| -> Vec<[u8; 3]> {
        let color = |light: u32| {
            let hue = (light * 30 + turn) % 240;
            let step = hue % 80;
            let up = u8::try_from(step + step / 2).unwrap();
            let down = 120 - up;
            match hue / 80 {
                0 => [down, up, 0],
                1 => [0, down, up],
                _ => [up, 0, down],
            }
        };
        (0..8).map(color).collect()
    };
    // The first picture is sent as it starts, 240 µs of bits, and shows 50
    // µs after the last.
    table.wait(1);
    let pixels = table.built.pixels(strip).unwrap().clone();
    assert_eq!(pixels.colors().to_vec(), meant(0));
    // Every pulse was a 0 or a 1 by the datasheet, through the resistor.
    assert_eq!((pixels.shows(), pixels.strays()), (1, 0));
    // One every two turns of the timer, 32.768 ms, each a little further.
    table.wait(33);
    assert_eq!(pixels.colors().to_vec(), meant(2));
    table.wait(1_000);
    assert_eq!((pixels.shows(), pixels.strays()), (32, 0));
    assert_eq!(pixels.colors().to_vec(), meant(62));
    // A third of the light they could give: 8 mA for the chips, and 120 of
    // 255 of 20 mA for each light, less the little that 5 V sag under it.
    let takes = 8.0 + 8.0 * 20.0 * 120.0 / 255.0;
    let took = table.milliamps("PX1")[0];
    assert!((took - takes).abs() < 0.3, "{took} mA, not {takes}");
    table.is_safe();
}

#[test]
fn the_melody_gives_the_buzzer_each_note_and_a_rest_between_two() {
    let mut table = example!("melody");
    let buzzer = table.part("B1");
    let note = |table: &Table| {
        let tone = table.built.tone(buzzer).unwrap();
        tone.hertz(table.built.bench.now())
    };
    let near = |heard: Option<f64>, hertz: f64| heard.is_some_and(|h| (h - hertz).abs() < 0.05);
    assert_eq!(note(&table), None);
    // A beat is 409.6 ms, 400 turns of timer 0: the note for all of it but
    // the last 51.2 ms. E, E, F and G come first.
    table.wait(100);
    assert!(near(note(&table), 329.71), "{:?}", note(&table));
    table.wait(280);
    assert_eq!(note(&table), None);
    table.wait(120);
    assert!(near(note(&table), 329.71), "{:?}", note(&table));
    table.wait(400);
    assert!(near(note(&table), 349.28), "{:?}", note(&table));
    table.wait(400);
    assert!(near(note(&table), 392.0), "{:?}", note(&table));
    // Through 100 Ω the coil swings by about half a volt, and the pin gives
    // less than it may.
    let swing = table.built.tone(buzzer).unwrap().swing();
    assert!((0.5..0.7).contains(&swing), "{swing} V");
    table.is_safe();
    // Fifteen notes, the last two long, and a second of rest: then again.
    table.wait(5_664);
    assert_eq!(note(&table), None);
    table.wait(1_100);
    assert!(near(note(&table), 329.71), "{:?}", note(&table));
}
