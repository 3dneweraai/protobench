//! What a run tells is what happens on the bench: each of these once was not.

use protobench_project::{Terminal, Trouble};

use super::*;

/// The numbers the board said, a line each.
fn numbers(told: &str) -> Vec<f64> {
    let said = lines(told, "serial said");
    let (_, said) = said
        .first()
        .and_then(|l| l.split_once(": "))
        .unwrap_or_else(|| panic!("{told}"));
    let said: String = serde_json::from_str(said).unwrap();
    said.lines()
        .map(|line| line.trim().parse().unwrap())
        .collect()
}

/// Ten kilohms from pin 7 into a capacitor, looked at by A0 and pin 2.
fn charging(farads: f64) -> (Value, Value) {
    (
        json!([
            {"id": "R1", "kind": "resistor", "ohms": 10_000},
            {"id": "C1", "kind": "electrolytic", "farads": farads},
        ]),
        json!([
            ["D7", "R1.1"],
            ["R1.2", "C1.+", "A0", "D2"],
            ["GND", "C1.-"]
        ]),
    )
}

#[test]
#[ignore = "needs arduino-cli, or docker with the image of tools/avr-tools"]
fn a_sketch_measures_a_capacitor_by_how_long_it_takes_to_charge() {
    let code = "void setup() {
  Serial.begin(9600);
  pinMode(7, OUTPUT);
  digitalWrite(7, HIGH);
  unsigned long t = micros();
  while (analogRead(A0) < 648);
  Serial.println(micros() - t);
}
void loop() {}
";
    let steps = json!([{"ms": 2000}]);
    for farads in [1e-7, 1e-6, 2.2e-6, 1e-5] {
        let told = sketched("capacitance", charging(farads), code, &steps);
        let us = numbers(&told)[0];
        // 648 of 1024 is 63.3% of the way: a time constant, and a little. It
        // is told a conversion late, 112 µs, and looked for once in each.
        let paper = 1.0021 * 10_025.0 * farads * 1e6;
        let late = us - paper;
        assert!(
            late > 0.0 && late < paper * 0.02 + 230.0,
            "{us} for {paper}"
        );
    }
}

#[test]
#[ignore = "needs arduino-cli, or docker with the image of tools/avr-tools"]
fn a_sketch_sees_a_slow_voltage_cross_the_threshold_of_a_pin() {
    let code = "void setup() {
  Serial.begin(9600);
  pinMode(7, OUTPUT);
  digitalWrite(7, HIGH);
  unsigned long t = micros();
  while (!digitalRead(2));
  Serial.println(micros() - t);
}
void loop() {}
";
    let told = sketched("threshold", charging(1e-5), code, &json!([{"ms": 500}]));
    let us = numbers(&told)[0];
    // A high is 3 V: 0.916 time constants up from ground.
    assert!((us / 91_860.0 - 1.0).abs() < 0.02, "{us}");
}

/// The window runs the same bench, a picture at a time.
#[test]
#[ignore = "needs arduino-cli, or docker with the image of tools/avr-tools"]
fn the_window_shows_a_slow_voltage_to_the_program_as_it_moves() {
    let code = "void setup() {
  Serial.begin(9600);
  pinMode(7, OUTPUT);
  digitalWrite(7, HIGH);
}
void loop() {
  delay(50);
  Serial.println(analogRead(A0));
}
";
    let path = bench("window");
    let (parts, nets) = charging(1e-5);
    let asked = json!({"path": path, "parts": parts, "nets": nets, "code": code});
    let (told, wrong) = call("build", &asked);
    assert!(!wrong, "{told}");
    let (opened, _) = open(Place::Local, &json!({"path": path})).unwrap();
    let mut sim = Sim::new(opened).unwrap();
    sim.budget = f64::INFINITY;
    for _ in 0..24 {
        sim.frame(1.0 / 60.0);
    }
    assert!((sim.seconds() - 0.4).abs() < 0.002, "{}", sim.seconds());
    let read: Vec<f64> = sim
        .heard
        .said()
        .lines()
        .map(|line| line.trim().parse().unwrap())
        .collect();
    assert!(read.len() >= 6, "{read:?}");
    for (n, read) in (1..).zip(read) {
        let paper = 1023.0 * (1.0 - (-0.05 * f64::from(n) / 0.100_25).exp());
        assert!((read - paper).abs() < 4.0, "{read} for {paper}");
    }
}

/// A project file with that in it, and a program that does nothing.
fn written(name: &str, parts: &Value, wires: &Value) -> String {
    let path = bench(name);
    let project = json!({
        "format": 2, "name": "x", "license": "MIT", "firmware": "a.hex",
        "parts": parts, "wires": wires,
    });
    std::fs::write(&path, project.to_string()).unwrap();
    let hex = std::path::Path::new(&path).with_file_name("a.hex");
    std::fs::write(hex, crate::IDLE).unwrap();
    path
}

#[test]
fn a_file_with_what_no_table_could_have_is_refused_by_name() {
    let wire = |from: &str, to: &str| json!([{"from": from, "to": to, "color": "#ffffff"}]);
    let resistor = |id: &str, ohms: f64, legs: [&str; 2]| json!({"id": id, "kind": "resistor", "ohms": ohms, "legs": legs});
    let good = || resistor("R1", 220.0, ["a1", "a5"]);
    for (parts, wires, said) in [
        (
            json!([]),
            wire("a1", "a1"),
            "the wire from a1 to a1 goes nowhere",
        ),
        (json!([]), wire("~1", "a1"), "no part has a leg called ~1"),
        (
            json!([]),
            wire("a1", "e1"),
            "the wire from a1 to e1 joins what is joined already",
        ),
        (json!([good(), good()]), json!([]), "two are called"),
        (
            json!([good(), resistor("R1", 220.0, ["b1", "b5"])]),
            json!([]),
            "two are called \"R1\"",
        ),
        (
            json!([resistor("R1", -5.0, ["a1", "a5"])]),
            json!([]),
            "R1: `ohms` is",
        ),
        (
            json!([resistor("R.1", 5.0, ["a1", "a5"])]),
            json!([]),
            "a text with no dot",
        ),
        (
            json!([resistor("R1", 220.0, ["a1", "b1"])]),
            json!([]),
            "R1 has two legs",
        ),
        (
            json!([{"id": "D1", "kind": "led", "color": "red", "legs": ["a1"]}]),
            json!([]),
            "D1 has 2 legs, and 1 are placed",
        ),
    ] {
        let path = written("nowhere", &parts, &wires);
        for tool in ["read", "run"] {
            let (told, wrong) = call(tool, &json!({"path": path}));
            assert!(wrong && told.contains(said), "{tool}: {told}");
        }
    }
}

#[test]
fn a_call_that_panics_is_answered_and_so_is_the_next() {
    let told = shielded(|| panic!("a hole in the bench")).unwrap_err();
    assert!(told.contains("a hole in the bench"), "{told}");
    assert_eq!(shielded(|| Ok(Vec::new())), Ok(Vec::new()));
}

/// Files nobody would write, of parts and wires put anywhere: each is refused
/// or is drawn and run, and none breaks the program.
#[test]
fn whatever_is_in_a_file_it_is_refused_or_drawn() {
    // The same numbers every time.
    let mut state = 1_u32;
    let mut next = |below: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 16) as usize % below
    };
    let kinds = library::kinds();
    let mut taken = 0;
    for _ in 0..400 {
        let mut project = Project::empty("x", "a.hex");
        project.breadboard = next(2) == 0;
        let kind = next(kinds.len());
        let mut end = || match next(6) {
            0 => format!("~{}", next(9)),
            1 => format!("D{}", next(14)),
            2 => ["5V", "GND", "GND2", "GND3", "A0", "A5"][next(6)].to_owned(),
            3 => format!("{}{}", ["T+", "T-", "B+", "B-"][next(4)], next(30) + 1),
            _ => format!(
                "{}{}",
                char::from(b'a' + u8::try_from(next(10)).unwrap()),
                next(30) + 1
            ),
        };
        let mut end = || Terminal::parse(&end()).unwrap();
        for n in 0..3 {
            let kind = kinds[(kind + n * 7) % kinds.len()];
            let legs = kind.legs().iter().map(|_| end()).collect();
            project.add_part(kind, legs);
        }
        for _ in 0..4 {
            let (from, to) = (end(), end());
            project.add_wire(from, to);
        }
        let Ok(project) = Project::read(&project.write().unwrap()) else {
            continue;
        };
        taken += 1;
        let program = vec![0xCFFF];
        let opened = Opened { project, program };
        let mut sim = Sim::new(opened).unwrap();
        sim.run_for(protobench_contracts::Span::from_ms(1));
    }
    assert!(taken > 60, "{taken}");
}

/// Builds a circuit with its firmware, plain C or a sketch, and runs it.
fn tried(name: &str, circuit: &(Value, Value), code: &str, steps: &Value) -> String {
    let path = bench(name);
    let (parts, nets) = circuit;
    let asked = json!({"path": path, "parts": parts, "nets": nets, "code": code});
    let (told, wrong) = call("build", &asked);
    assert!(!wrong && told.contains("Firmware compiled"), "{told}");
    let (told, wrong) = call("run", &json!({"path": path, "steps": steps}));
    assert!(!wrong, "{told}");
    told
}

/// A pin that is high for `on` of every `top` ticks of half a microsecond.
fn pulses(top: u32, on: u32) -> String {
    format!(
        "#include <avr/io.h>
int main(void) {{
  DDRB = 2;
  TCCR1A = (1 << COM1A1) | (1 << WGM11);
  TCCR1B = (1 << WGM13) | (1 << WGM12) | (1 << CS11);
  ICR1 = {};
  OCR1A = {};
  for (;;);
}}
",
        top - 1,
        on - 1
    )
}

#[test]
#[ignore = "needs avr-gcc, or docker with the image of tools/avr-tools"]
fn a_pulse_in_step_with_the_milliseconds_is_told_and_so_is_its_danger() {
    let straight = (
        json!([{"id": "D1", "kind": "led"}]),
        json!([["D9", "D1.+"], ["GND", "D1.-"]]),
    );
    let steps = json!([{"ms": 500}]);
    // A thousand times a second.
    let told = tried("in-step", &straight, &pulses(2000, 500), &steps);
    assert!(
        told.contains("on about 25% of the time, peak 107 mA"),
        "{told}"
    );
    assert!(
        told.contains("DANGER: D1 took 107 mA with no resistor on its way"),
        "{told}"
    );
    // And the window marks it.
    let (opened, _) = open(Place::Local, &json!({"path": bench("in-step")})).unwrap();
    let mut sim = Sim::new(opened).unwrap();
    for _ in 0..10 {
        sim.frame(1.0 / 60.0);
        assert!(sim.burns(0));
        let danger = sim.danger().map(|danger| danger.trouble);
        let took = danger.and_then(Trouble::most);
        assert!(took.is_some_and(|most| most > 0.1), "{danger:?}");
    }

    let told = tried("in-step", &led("D9"), &pulses(2000, 1000), &steps);
    assert!(
        told.contains("on about 50% of the time, peak 13.3 mA"),
        "{told}"
    );
    assert!(!told.contains("DANGER"), "{told}");
}

/// The line of a run about a part.
fn line<'a>(told: &'a str, id: &str) -> &'a str {
    let id = format!("  {id} ");
    let found = told.lines().find(|line| line.starts_with(&id));
    found.unwrap_or_else(|| panic!("{told}"))
}

#[test]
fn what_starts_with_a_rush_is_told_as_on_all_the_time() {
    let asked = json!({"path": "example:automatic-fan", "steps": [{"ms": 3000}]});
    let (told, wrong) = call("run", &asked);
    assert!(!wrong, "{told}");
    for part in ["M1", "Q1"] {
        let line = line(&told, part);
        assert!(line.ends_with("on all the time, peak 246 mA"), "{told}");
    }
    let servo = line(&told, "M2");
    assert!(servo.ends_with("on all the time, peak 178 mA"), "{told}");
}

#[test]
#[ignore = "needs arduino-cli, or docker with the image of tools/avr-tools"]
fn a_motor_on_half_of_the_time_is_told_so() {
    let motor = (
        json!([
            {"id": "M1", "kind": "motor"},
            {"id": "Q1", "kind": "transistor"},
            {"id": "R1", "kind": "resistor", "ohms": 1000},
            {"id": "D1", "kind": "diode"},
        ]),
        json!([
            ["5V", "M1.1", "D1.-"],
            ["M1.2", "Q1.C", "D1.+"],
            ["Q1.E", "GND"],
            ["D9", "R1.1"],
            ["R1.2", "Q1.B"],
        ]),
    );
    let code = "void setup() { analogWrite(9, 128); }\nvoid loop() {}\n";
    let told = tried("half", &motor, code, &json!([{"ms": 1000}]));
    for part in ["M1", "Q1", "R1"] {
        let line = line(&told, part);
        assert!(line.contains("too fast to see, on about 50%"), "{told}");
    }
}

#[test]
#[ignore = "needs arduino-cli, or docker with the image of tools/avr-tools"]
fn a_part_on_for_a_piece_of_the_run_is_told_for_how_long() {
    let code = "void setup() {
  pinMode(9, OUTPUT);
  digitalWrite(9, HIGH);
  delay(500);
  digitalWrite(9, LOW);
}
void loop() {}
";
    let steps = json!([{"ms": 200}, {"ms": 800}]);
    let told = tried("piece", &led("D9"), code, &steps);
    let (first, second) = told.split_once("At 1.000 s").unwrap();
    assert!(!line(first, "D1").contains(" — "), "{told}");
    let line = line(second, "D1");
    assert!(
        line.contains("on for 300 ms of the 800 ms, off at the end, 13.3 mA while on"),
        "{told}"
    );
}

#[test]
fn a_light_that_goes_out_once_is_not_told_as_dim() {
    let steps =
        json!([{"ms": 1000}, {"press": "S1"}, {"ms": 300}, {"release": "S1"}, {"ms": 6000}]);
    let (told, wrong) = call("run", &json!({"path": "example:crossing", "steps": steps}));
    assert!(!wrong, "{told}");
    let (_, last) = told.split_once("At 7.300 s").unwrap();
    for (part, said) in [
        ("D1", "ms of the 6000 ms, on at the end, 13.3 mA while on"),
        ("D2", "ms of the 6000 ms, off at the end, 12.5 mA while on"),
    ] {
        assert!(line(last, part).ends_with(said), "{told}");
    }
}
