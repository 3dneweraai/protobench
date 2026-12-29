//! Every part passes the engine checks.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Engine, Input, Ohm, PinId, Span, Time, Volt};
use protobench_parts::{Button, Dial, Load, Motion, Ranger, ServoEar};

fn at_ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

fn scenario() -> Scenario {
    let input = Input::Pin {
        pin: PinId(0),
        voltage: Some(Volt(5.0)),
    };
    Scenario {
        length: Span::from_ms(10),
        inputs: vec![(at_ms(3), input), (at_ms(4), input)],
    }
}

#[test]
fn load() {
    check(|| Box::new(Load::new(Volt(0.0), Ohm(220.0))), &scenario()).unwrap();
}

#[test]
fn button() {
    let make = || Box::new(Button::new(vec![at_ms(2), at_ms(4), at_ms(10)])) as Box<_>;
    check(make, &scenario()).unwrap();
}

fn volts(pin: PinId, at: Time, volts: f64) -> (Time, Input) {
    let voltage = Some(Volt(volts));
    (at, Input::Pin { pin, voltage })
}

#[test]
fn ranger() {
    let us = |us| Time::ZERO + Span::from_us(us);
    let scenario = Scenario {
        length: Span::from_ms(20),
        inputs: vec![
            volts(Ranger::VCC, us(10), 5.0),
            volts(Ranger::TRIG, us(100), 5.0),
            volts(Ranger::TRIG, us(110), 0.0),
            volts(Ranger::TRIG, us(9_000), 5.0),
            volts(Ranger::TRIG, us(9_020), 0.0),
        ],
    };
    check(|| Box::new(Ranger::new(Dial::new(20.0))), &scenario).unwrap();
}

#[test]
fn motion() {
    let scenario = Scenario {
        length: Span::from_ms(60),
        inputs: vec![
            volts(Motion::VCC, at_ms(5), 5.0),
            volts(Motion::VCC, at_ms(40), 0.0),
        ],
    };
    check(|| Box::new(Motion::new(Dial::new(1.0))), &scenario).unwrap();
}

#[test]
fn a_pulse_says_where_a_servo_goes() {
    // It says nothing on its pins, so there is no trace to compare.
    let target = Dial::new(0.0);
    let mut servo = ServoEar::new(target.clone());
    for (at, input) in [
        volts(ServoEar::VCC, at_ms(1), 5.0),
        volts(ServoEar::SIGNAL, at_ms(2), 5.0),
        volts(ServoEar::SIGNAL, at_ms(4), 0.0),
    ] {
        servo.apply(at, input).unwrap();
    }
    assert!((target.get() - 135.0).abs() < 1e-6);
}

#[test]
fn usb_serial() {
    use protobench_parts::{Framing, Line, UsbSerial};
    // 9600 baud, 8N1, and a "U" from the chip: a bit low, a bit high, and on.
    let bit = Span::from_us(104);
    let framing = Framing {
        bit,
        bits: 8,
        odd: None,
        stops: 1,
        sends: true,
        listens: true,
    };
    let from = at_ms(2);
    let levels = (0..10).map(|n| {
        let after = Span::from_ps(bit.as_ps() * n);
        volts(
            UsbSerial::RX,
            from + after,
            if n % 2 == 0 { 0.0 } else { 5.0 },
        )
    });
    let scenario = Scenario {
        length: Span::from_ms(10),
        inputs: levels.collect(),
    };
    // It holds its own line high from the start, which is all it does by
    // itself with nothing typed. What it heard is on the line.
    let line = Line::new(move || framing);
    let heard = line.clone();
    check(
        move || Box::new(UsbSerial::new(line.clone(), Volt(5.0))),
        &scenario,
    )
    .unwrap();
    assert_eq!(heard.take(), b"U".repeat(6));
}
