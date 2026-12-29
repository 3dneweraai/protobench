//! Every part passes the engine checks.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Engine, Input, Ohm, PinId, Span, Time, Volt};
use protobench_parts::{
    Button, Dht, Dial, I2c, Lcd, Load, Motion, Oled, Panel, Pixels, Ranger, Screen, ServoEar, Sort,
    Strip,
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

#[test]
fn lcd() {
    let (ground, supply) = (I2c::<Lcd>::GND, I2c::<Lcd>::VCC);
    let (sda, scl) = (I2c::<Lcd>::SDA, I2c::<Lcd>::SCL);
    let us = |us| Time::ZERO + Span::from_us(us);
    let mut script = wires::Script::default();
    script.wait(Span::from_ms(20));
    // Still taking eight bits at a time, where 0x0F turns it on with a
    // cursor that blinks: that is something it does by itself.
    script.write(Lcd::ADDRESS, &[0x0c, 0x08]);
    script.read(Lcd::ADDRESS, 2);
    // Somebody else is called, and then power goes in the middle of an answer.
    script.write(0x3c, &[0xa5]);
    script.wait(Span::from_ms(600));
    let cut = script.at + wires::quarters(35);
    script.write(Lcd::ADDRESS, &[0x00]);
    script.wait(Span::from_ms(300));
    script.start();
    script.send(0x4e);
    script.again();
    script.send(0x4f);
    script.receive(false);
    script.stop();
    let mut inputs = vec![
        volts(ground, us(5), 0.0),
        volts(supply, us(10), 5.0),
        volts(sda, us(20), 5.0),
        volts(scl, us(20), 5.0),
        volts(supply, cut, 0.0),
        volts(supply, cut + Span::from_ms(100), 5.0),
    ];
    inputs.extend(script.inputs(sda, scl));
    inputs.sort_by_key(|(at, _)| *at);
    let scenario = Scenario {
        length: script.at - Time::ZERO,
        inputs,
    };
    let screen = Screen::new();
    check(|| Box::new(Lcd::on_bus(screen.clone())), &scenario).unwrap();
    assert!(scenario.length > Span::from_ms(900));
    // It ended fed, lit, and as it starts: with nothing on the glass.
    assert!(screen.is_lit());
    assert_eq!(screen.lines(), [" ".repeat(16), " ".repeat(16)]);
}

#[test]
fn oled() {
    let (ground, supply) = (I2c::<Oled>::GND, I2c::<Oled>::VCC);
    let (sda, scl) = (I2c::<Oled>::SDA, I2c::<Oled>::SCL);
    let us = |us| Time::ZERO + Span::from_us(us);
    let mut script = wires::Script::default();
    script.wait(Span::from_ms(2));
    // On, a few bytes of the picture, and what it says of itself.
    script.write(Oled::ADDRESS, &[0x00, 0x8d, 0x14, 0x20, 0x00, 0xaf]);
    script.write(Oled::ADDRESS, &[0x40, 0xff, 0x81, 0x00, 0x18]);
    script.read(Oled::ADDRESS, 1);
    // Somebody else is called, and then power goes in the middle of a byte.
    script.write(0x27, &[0x08]);
    script.wait(Span::from_ms(3));
    let cut = script.at + wires::quarters(35);
    script.write(Oled::ADDRESS, &[0x40, 0xaa, 0x55]);
    script.wait(Span::from_ms(30));
    script.start();
    script.send(0x78);
    script.send(0x80);
    script.send(0xa7);
    script.again();
    script.send(0x79);
    script.receive(false);
    script.stop();
    let mut inputs = vec![
        volts(ground, us(5), 0.0),
        volts(supply, us(10), 5.0),
        volts(sda, us(20), 5.0),
        volts(scl, us(20), 5.0),
        volts(supply, cut, 0.0),
        volts(supply, cut + Span::from_ms(10), 5.0),
    ];
    inputs.extend(script.inputs(sda, scl));
    inputs.sort_by_key(|(at, _)| *at);
    let scenario = Scenario {
        length: script.at - Time::ZERO,
        inputs,
    };
    let panel = Panel::new();
    check(|| Box::new(Oled::on_bus(panel.clone())), &scenario).unwrap();
    // It ended fed and as power leaves it: off, whatever is in its memory.
    assert!(!panel.is_on());
    assert_eq!(panel.count(), 0);
}

#[test]
fn dht() {
    for (sort, held) in [(Sort::Dht11, 18_000), (Sort::Dht22, 1_000)] {
        let us = |us| Time::ZERO + Span::from_us(us);
        // The wire is up; it is asked, too early and then in time; the wire
        // follows what the sensor does to it for a while; and power goes in
        // the middle of the answer and comes back.
        let asked = 1_200_000;
        let let_go = asked + held;
        let mut inputs = vec![
            volts(Dht::GND, us(5), 0.0),
            volts(Dht::VCC, us(10), 5.0),
            volts(Dht::DATA, us(20), 5.0),
            volts(Dht::DATA, us(400_000), 0.0),
            volts(Dht::DATA, us(400_000 + held), 5.0),
            volts(Dht::DATA, us(asked), 0.0),
            volts(Dht::DATA, us(let_go), 5.0),
            volts(Dht::DATA, us(let_go + 30), 0.0),
            volts(Dht::DATA, us(let_go + 110), 5.0),
            volts(Dht::DATA, us(let_go + 190), 0.0),
            volts(Dht::VCC, us(let_go + 1_000), 0.0),
            volts(Dht::VCC, us(let_go + 50_000), 5.0),
            volts(Dht::DATA, us(let_go + 50_000), 5.0),
        ];
        inputs.sort_by_key(|(at, _)| *at);
        let scenario = Scenario {
            length: Span::from_ms(1_400),
            inputs,
        };
        let make = || Box::new(Dht::new(sort, Dial::new(21.0), Dial::new(45.0))) as Box<_>;
        check(make, &scenario).unwrap();
    }
}

#[test]
fn strip() {
    let ns = |ns| Time::ZERO + Span::from_ns(ns);
    // It is fed; a color and a half come, a 1 and then a 0 over and over;
    // the wire rests and it shows; more comes, and power goes in the middle.
    let mut inputs = vec![
        volts(Strip::GND, ns(5), 0.0),
        volts(Strip::VCC, ns(10), 5.0),
        volts(Strip::DIN, ns(20), 0.0),
    ];
    for start in [1_000, 200_000] {
        for bit in 0..36 {
            let rises = start + bit * 1_250;
            let high = if bit % 2 == 0 { 800 } else { 400 };
            inputs.push(volts(Strip::DIN, ns(rises), 5.0));
            inputs.push(volts(Strip::DIN, ns(rises + high), 0.0));
        }
    }
    inputs.push(volts(Strip::VCC, ns(600_000), 0.0));
    inputs.push(volts(Strip::VCC, ns(700_000), 5.0));
    inputs.sort_by_key(|(at, _)| *at);
    // It has no output to compare, only what it shows: the same however
    // time is cut up, at each of these moments.
    let moments = [100_000, 300_000, 650_000, 1_000_000].map(ns);
    let seen = |slice: Span| {
        let pixels = Pixels::new();
        let mut strip = Strip::new(pixels.clone());
        let (mut out, mut now, mut all) = (Vec::new(), Time::ZERO, Vec::new());
        let mut inputs = inputs.iter().peekable();
        for moment in moments {
            while now < moment {
                let next = inputs.peek().map_or(moment, |(at, _)| *at);
                now = (now + slice).min(next).min(moment);
                strip.advance(now, &mut out).unwrap();
                while let Some((_, input)) = inputs.next_if(|(at, _)| *at == now) {
                    strip.apply(now, *input).unwrap();
                }
            }
            all.push((pixels.colors(), pixels.shows()));
        }
        assert_eq!(out.len(), 0);
        all
    };
    let whole = seen(Span::from_ms(1));
    let first = [0xaa; 3];
    assert_eq!((whole[0].0[0], whole[0].1), (first, 1));
    assert_eq!((whole[1].0[0], whole[1].1), (first, 2));
    assert_eq!(whole[2], ([[0; 3]; 8], 0));
    assert_eq!(whole[3], ([[0; 3]; 8], 0));
    for slice in [Span::from_us(7), Span::from_ns(333)] {
        assert_eq!(seen(slice), whole);
    }
}
