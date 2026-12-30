//! A generator keeps to what every engine on the bench has to.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Engine, Input, PinId, Span, Time, Volt};
use protobench_instruments::{Player, Wave};

#[test]
fn a_generator_is_an_engine_like_any_other() {
    let waves = [
        Wave::Square {
            hertz: 12_345.0,
            duty: 0.3,
        },
        Wave::Sine {
            hertz: 1_000.0,
            low: 0.0,
            high: 5.0,
        },
        Wave::Serial {
            text: "hello".to_owned(),
            baud: 115_200.0,
            every: Some(1e-3),
        },
        Wave::I2c {
            address: 0x27,
            write: vec![1, 2, 3],
            read: 1,
            hertz: 400_000.0,
            every: Some(5e-4),
        },
    ];
    let input = Input::Pin {
        pin: PinId(0),
        voltage: Some(Volt(1.0)),
    };
    let scenario = Scenario {
        length: Span::from_ms(3),
        inputs: vec![(Time::from_ps(777_777_777), input)],
    };
    for wave in waves {
        let make = || Box::new(Player::new(&wave, 5.0, 50.0, true)) as Box<dyn Engine>;
        check(make, &scenario).unwrap();
    }
}
