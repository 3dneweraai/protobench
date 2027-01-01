//! Every part passes the engine checks.

use protobench_conformance::{Scenario, check, trace};
use protobench_contracts::{Engine, EngineError, Input, Ohm, PinId, Span, State, Time, Volt};
use protobench_parts::{
    Adapter, Button, Card, Clock, ClockChip, Dht, Dial, Disk, Ear, Eye, Hand, I2c, Lcd, Load,
    Moment, Motion, Mpu6050, Oled, Panel, Pixels, Ranger, Remote, Screen, ServoEar, Sort, Spi,
    Strip, Tone,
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
fn supply() {
    // Joined to the ground, then with too much on it, then with nothing.
    let scenario = Scenario {
        length: Span::from_ms(1_500),
        inputs: vec![
            volts(Adapter::MINUS, at_ms(2), 0.0),
            volts(Adapter::PLUS, at_ms(2), 11.8),
            volts(Adapter::PLUS, at_ms(30), 0.0),
            volts(Adapter::PLUS, at_ms(1_100), 12.0),
        ],
    };
    check(|| Box::new(Adapter::new(12.0)), &scenario).unwrap();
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

/// What an engine is at.
fn state(engine: &dyn Engine) -> Vec<u8> {
    let mut kept = Vec::new();
    engine.snapshot(&mut kept).unwrap();
    kept
}

/// For those that say nothing on their pins, so that the checks above have
/// nothing to go by: every instant of a script is gone back to from its end,
/// in another engine too, and done again from there.
fn goes_back(make: impl Fn() -> Box<dyn Engine>, inputs: &[(Time, Input)]) {
    let mut engine = make();
    let mut kept = vec![state(&*engine)];
    for (at, input) in inputs {
        let mut out = Vec::new();
        engine.advance(*at, &mut out).unwrap();
        assert_eq!(out, []);
        engine.apply(*at, *input).unwrap();
        kept.push(state(&*engine));
    }
    for (done, before) in kept.iter().enumerate() {
        for engine in [&mut engine, &mut make()] {
            engine.rewind(&mut &before[..]).unwrap();
            assert_eq!(&state(&**engine), before, "after {done} inputs");
            for (n, (at, input)) in inputs.iter().enumerate().skip(done) {
                engine.advance(*at, &mut Vec::new()).unwrap();
                engine.apply(*at, *input).unwrap();
                assert_eq!(state(&**engine), kept[n + 1], "{n} from {done}");
            }
        }
    }
}

#[test]
fn a_servo_and_a_coil_go_back_to_where_they_were() {
    let us = |us| Time::ZERO + Span::from_us(us);
    let mut inputs = vec![volts(ServoEar::VCC, us(10), 5.0)];
    for (n, width) in [(1, 700), (2, 1_500), (3, 2_100)] {
        let rises = n * 20_000;
        inputs.push(volts(ServoEar::SIGNAL, us(rises), 5.0));
        inputs.push(volts(ServoEar::SIGNAL, us(rises + width), 0.0));
    }
    let target = Dial::new(0.0);
    goes_back(|| Box::new(ServoEar::new(target.clone())), &inputs);
    assert!(target.get() > 100.0, "{}", target.get());

    let mut inputs = vec![volts(PinId(1), us(5), 0.0)];
    for n in 1..9 {
        let up = if n % 2 == 1 { 5.0 } else { 0.0 };
        inputs.push(volts(PinId(0), us(n * n * 300), up));
    }
    let tone = Tone::new();
    goes_back(|| Box::new(Ear::new(tone.clone())), &inputs);
    assert_eq!(tone.rises(), 4);
}

#[test]
fn a_state_is_put_back_where_it_is_looked_at() {
    // Whoever holds the dial of a sensor goes on turning that sensor.
    let dial = Dial::new(20.0);
    let mut sensor = Ranger::new(dial.clone());
    let kept = state(&sensor);
    dial.set(300.0);
    sensor.rewind(&mut &kept[..]).unwrap();
    assert!((dial.get() - 20.0).abs() < 1e-9);
    // Of another part it is refused, and so is half of one.
    let unfit = EngineError::from(protobench_contracts::Unfit);
    let half = &kept[..kept.len() / 2];
    assert_eq!(sensor.rewind(&mut &half[..]), Err(unfit));
    let mut out = Vec::new();
    dial.save(&mut out);
    assert_eq!(out, 20.0_f64.to_le_bytes());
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
    let pixels = Pixels::new();
    goes_back(|| Box::new(Strip::new(pixels.clone())), &inputs);
}
