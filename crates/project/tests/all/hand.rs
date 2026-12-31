//! A hand on the bench: the same things done at the same steps, whoever runs
//! them.

use super::{BenchError, Built, Kind, Project};

/// The same part after a hand did something to it, the `n`th time.
fn touched(kind: Kind, n: u32) -> Kind {
    let (is_odd, share) = (n % 2 == 1, f64::from(n % 10) / 10.0);
    match kind {
        Kind::Switch { .. } => Kind::Switch { closed: is_odd },
        Kind::MotionSensor { .. } => Kind::MotionSensor { moving: is_odd },
        Kind::Encoder { position } => Kind::Encoder {
            position: position + if is_odd { 3 } else { -2 },
        },
        Kind::LightSensor { .. } => Kind::LightSensor { light: share },
        Kind::Potentiometer { ohms, .. } => Kind::Potentiometer { ohms, turn: share },
        Kind::TemperatureSensor { .. } => Kind::TemperatureSensor {
            celsius: 10.0 + 40.0 * share,
        },
        Kind::DistanceSensor { .. } => Kind::DistanceSensor {
            cm: 5.0 + 200.0 * share,
        },
        Kind::Dht11 { .. } => Kind::Dht11 {
            celsius: 10.0 + share,
            humidity: 50.0 + share,
        },
        Kind::Dht22 { .. } => Kind::Dht22 {
            celsius: 10.0 + share,
            humidity: 50.0 + share,
        },
        other => other,
    }
}

/// What it does before the `n`th step.
pub(crate) fn does(n: u32, project: &Project, built: &mut Built) -> Result<(), BenchError> {
    if n % 11 == 5 {
        built.serial.send(built.bench.now(), b"on\nknob\n");
    }
    if n % 7 != 3 {
        return Ok(());
    }
    let turn = n / 7;
    for (at, part) in project.parts.iter().enumerate() {
        built.set(at, touched(built.kind(at).unwrap_or(part.kind), turn))?;
        if matches!(part.kind, Kind::Button | Kind::Encoder { .. }) {
            built.press(at, turn.is_multiple_of(3))?;
        }
        if part.kind == Kind::Keypad {
            built.press_key(at, turn as usize / 2 % 16, turn.is_multiple_of(2))?;
        }
    }
    Ok(())
}
