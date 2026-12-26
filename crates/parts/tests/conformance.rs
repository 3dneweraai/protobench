//! Every part passes the engine checks.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Input, Ohm, PinId, Span, Time, Volt};
use protobench_parts::{Button, Load};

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
