//! What a run tells is what happens on the bench: each of these once was not.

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
