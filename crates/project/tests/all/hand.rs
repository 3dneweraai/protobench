//! A hand on the bench: the same things done at the same steps, whoever runs
//! them.

use super::{BenchError, Built, Kind, Project};

/// The same part after a hand did something to it, the `n`th time.
fn touched(kind: Kind, n: u32) -> Kind {
    let (is_odd, share) = (n % 2 == 1, f64::from(n % 10) / 10.0);
    let on = f64::from(u8::from(is_odd));
    match kind.package().id.as_str() {
        "switch" => kind.with("closed", on),
        "motion_sensor" => kind.with("moving", on),
        "encoder" => kind.with(
            "position",
            kind.at("position").unwrap() + if is_odd { 3.0 } else { -2.0 },
        ),
        "light_sensor" => kind.with("light", share),
        "potentiometer" => kind.with("turn", share),
        "temperature_sensor" => kind.with("celsius", 10.0 + 40.0 * share),
        "distance_sensor" => kind.with("cm", 5.0 + 200.0 * share),
        "mpu6050" => {
            let tilted = kind.with("roll", 90.0 * share - 45.0);
            tilted.with("push_z", share)
        }
        "dht11" | "dht22" => {
            let damp = kind.with("humidity", 50.0 + share);
            damp.with("celsius", 10.0 + share)
        }
        _ => kind,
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
        if part.kind.is("button") || part.kind.is("encoder") {
            built.press(at, turn.is_multiple_of(3))?;
        }
        let keys = part.kind.package().keys.len();
        if keys > 0 {
            built.press_key(at, turn as usize / 2 % keys, turn.is_multiple_of(2))?;
        }
    }
    Ok(())
}
