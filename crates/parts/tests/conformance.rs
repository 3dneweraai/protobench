//! Every engine of the bench that is not in a library passes the engine checks.

use protobench_conformance::{Scenario, check, trace};
use protobench_contracts::{Engine, Input, Ohm, PinId, Span, Time, Volt};
use protobench_parts::{
    Button, Card, Clock, ClockChip, Disk, Eye, Hand, I2c, Load, Moment, Mpu6050, Remote, Spi,
};

mod wires;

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

fn volts(pin: PinId, at: Time, volts: f64) -> (Time, Input) {
    let voltage = Some(Volt(volts));
    (at, Input::Pin { pin, voltage })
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
    // itself with nothing typed.
    let line = Line::new(move || framing);
    let heard = line.clone();
    let make = || Box::new(UsbSerial::new(line.clone(), Volt(5.0))) as Box<dyn Engine>;
    check(make, &scenario).unwrap();
    // What it hears is on the line.
    drop(heard.take());
    trace(make().as_mut(), &scenario, scenario.length).unwrap();
    assert_eq!(heard.take(), b"U");
}

#[test]
fn clocks() {
    type Bus = I2c<Clock>;
    let start = Moment {
        year: 2026,
        month: 12,
        day: 31,
        hour: 23,
        minute: 59,
        second: 58,
    };
    // Where each keeps what makes its pin move: 1,024 times a second, and
    // 4,096.
    for (chip, control) in [
        (ClockChip::Ds3231, [0x0e, 0x08]),
        (ClockChip::Ds1307, [0x07, 0x11]),
    ] {
        let us = |us| Time::ZERO + Span::from_us(us);
        let mut script = wires::Script::default();
        script.wait(Span::from_ms(2));
        script.write(Clock::ADDRESS, &[0x00]);
        script.read(Clock::ADDRESS, 7);
        script.write(Clock::ADDRESS, &control);
        script.wait(Span::from_ms(5));
        // Power goes in the middle of a byte, and it goes on by its battery.
        let cut = script.at + wires::quarters(35);
        script.write(Clock::ADDRESS, &[0x00, 0x30]);
        script.wait(Span::from_ms(20));
        script.write(Clock::ADDRESS, &[0x00]);
        script.read(Clock::ADDRESS, 3);
        let mut inputs = vec![
            volts(Bus::GND, us(5), 0.0),
            volts(Bus::VCC, us(10), 5.0),
            volts(Bus::SDA, us(20), 5.0),
            volts(Bus::SCL, us(20), 5.0),
            volts(Bus::VCC, cut, 0.0),
            volts(Bus::VCC, cut + Span::from_ms(10), 5.0),
        ];
        inputs.extend(script.inputs(Bus::SDA, Bus::SCL));
        inputs.sort_by_key(|(at, _)| *at);
        let scenario = Scenario {
            length: script.at - Time::ZERO,
            inputs,
        };
        let make = || Box::new(Bus::new("clock", Clock::new(chip, Some(start)))) as Box<_>;
        check(make, &scenario).unwrap();
    }
}

#[test]
fn mpu6050() {
    type Bus = I2c<Mpu6050>;
    let us = |us| Time::ZERO + Span::from_us(us);
    let mut script = wires::Script::default();
    script.wait(Span::from_ms(2));
    // Awake, with a sample each millisecond that INT tells of, and read.
    for told in [[0x6b, 0x00], [0x1a, 0x03], [0x1c, 0x01], [0x38, 0x41]] {
        script.write(Mpu6050::ADDRESS, &told);
    }
    script.wait(Span::from_ms(5));
    script.write(Mpu6050::ADDRESS, &[0x3a]);
    script.read(Mpu6050::ADDRESS, 15);
    // Until it is read; then power goes.
    script.write(Mpu6050::ADDRESS, &[0x37, 0xa0]);
    script.wait(Span::from_ms(2));
    let cut = script.at + Span::from_ms(1);
    script.wait(Span::from_ms(20));
    script.write(Mpu6050::ADDRESS + 1, &[0x75]);
    script.read(Mpu6050::ADDRESS + 1, 1);
    let mut inputs = vec![
        volts(Bus::GND, us(5), 0.0),
        volts(Bus::VCC, us(10), 5.0),
        volts(Bus::SDA, us(20), 5.0),
        volts(Bus::SCL, us(20), 5.0),
        volts(Bus::VCC, cut, 0.0),
        volts(Bus::VCC, cut + Span::from_ms(10), 5.0),
        volts(Bus::STRAP, cut + Span::from_ms(12), 5.0),
    ];
    inputs.extend(script.inputs(Bus::SDA, Bus::SCL));
    inputs.sort_by_key(|(at, _)| *at);
    let scenario = Scenario {
        length: script.at - Time::ZERO,
        inputs,
    };
    let make = || {
        let hand = Hand::default();
        hand.turns[0].set(30.0);
        Box::new(Bus::new("mpu6050", Mpu6050::new(hand))) as Box<_>
    };
    check(make, &scenario).unwrap();
}

#[test]
fn infrared() {
    let us = |us| Time::ZERO + Span::from_us(us);
    let scenario = Scenario {
        length: Span::from_ms(260),
        inputs: vec![
            volts(Eye::GND, us(5), 0.0),
            volts(Eye::VCC, us(10), 5.0),
            volts(Eye::VCC, us(150_000), 0.0),
            volts(Eye::VCC, us(170_000), 3.3),
        ],
    };
    // Held down from after it is made, so that each run has it anew.
    let make = || {
        let remote = Remote::default();
        let eye = Eye::new(remote.clone());
        remote.press(0x45);
        Box::new(eye) as Box<_>
    };
    check(make, &scenario).unwrap();
}

#[test]
fn card() {
    type Bus = Spi<Card>;
    let us = |us| Time::ZERO + Span::from_us(us);
    let mut inputs = vec![
        volts(Bus::GND, us(5), 0.0),
        volts(Bus::VCC, us(10), 5.0),
        volts(Bus::CS, us(10), 5.0),
    ];
    // At 1 MHz: it is woken and asked what it is, and answers; and power goes
    // in the middle of a byte.
    let mut at = us(100);
    inputs.push(volts(Bus::CS, at, 0.0));
    let sent = [
        0x40, 0, 0, 0, 0, 0x95, 0xff, 0xff, 0x48, 0, 0, 1, 0xaa, 0x87,
    ];
    for byte in sent.into_iter().chain([0xff; 9]) {
        for bit in (0..8).rev() {
            let high = if byte >> bit & 1 == 1 { 5.0 } else { 0.0 };
            inputs.push(volts(Bus::MOSI, at, high));
            inputs.push(volts(Bus::SCK, at + Span::from_ns(500), 5.0));
            at = at + Span::from_us(1);
            inputs.push(volts(Bus::SCK, at, 0.0));
        }
    }
    inputs.push(volts(Bus::CS, at + Span::from_us(5), 5.0));
    let last = at + Span::from_us(20);
    inputs.push(volts(Bus::CS, last, 0.0));
    inputs.push(volts(Bus::SCK, last + Span::from_us(1), 5.0));
    inputs.push(volts(Bus::VCC, last + Span::from_us(2), 0.0));
    let scenario = Scenario {
        length: last + Span::from_us(10) - Time::ZERO,
        inputs,
    };
    let make = || Box::new(Bus::new("card", Card::new(Disk::new([]).unwrap()))) as Box<_>;
    check(make, &scenario).unwrap();
}
