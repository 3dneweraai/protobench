//! What every engine with pins says of them and hears at them.

use protobench_contracts::{Descriptor, EngineError, Fidelity, Input, PinInfo};

pub(crate) fn describe(name: &str, pins: &[&str]) -> Descriptor {
    let pin = |name: &&str| PinInfo {
        name: (*name).into(),
    };
    Descriptor {
        name: name.into(),
        fidelity: Fidelity::Behaviour,
        capabilities: Vec::new(),
        pins: pins.iter().map(pin).collect(),
    }
}

/// Takes the voltage of a pin. One that nothing holds counts as 0 V.
pub(crate) fn hear(volts: &mut [f64], input: Input) -> Result<usize, EngineError> {
    match input {
        Input::Pin { pin, voltage } if usize::from(pin.0) < volts.len() => {
            let pin = usize::from(pin.0);
            volts[pin] = voltage.map_or(0.0, |v| v.0);
            Ok(pin)
        }
        other => Err(EngineError::Unsupported(format!("{other:?}"))),
    }
}
