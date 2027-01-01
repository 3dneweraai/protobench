//! The library that comes with the program: a copy of
//! `3dneweraai/protobench-parts`, one file, fixed by its hash.
//!
//! Which version of it this is, is said beside it, in `library/ours.json`, as a
//! project says it of any other. `library/update.sh` brings a newer one.

use std::sync::LazyLock;

use crate::{Library, Package, Pin};

const FILE: &[u8] = include_bytes!("../../../library/protobench.library");
const PIN: &str = include_str!("../../../library/ours.json");

static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
    Library::read(FILE).unwrap_or_else(|wrong| panic!("the library that comes with this: {wrong}"))
});

static NAMES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| ours().iter().map(|package| package.id.as_str()).collect());

/// What our parts say of themselves, in the order they are listed in.
///
/// # Panics
///
/// When the file that is built into the program is not a library, which its
/// tests do not let by.
pub fn ours() -> &'static [Package] {
    &LIBRARY.parts
}

/// The name each of our parts has in a project, in the same order.
pub fn names() -> &'static [&'static str] {
    &NAMES
}

/// Which version of our library this is.
///
/// # Panics
///
/// As [`ours`].
pub fn our_pin() -> Pin {
    serde_json::from_str(PIN).unwrap_or_else(|wrong| panic!("library/ours.json: {wrong}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_file_that_is_named_beside_it() {
        let pin = our_pin();
        pin.check().unwrap();
        assert_eq!(pin.from, "3dneweraai/protobench-parts");
        assert_eq!(crate::hash(FILE), pin.sha256);
    }

    #[test]
    fn every_part_there_was_is_in_it() {
        // A project that opened yesterday opens today: a name goes only when
        // no project can have it.
        let was = [
            "resistor",
            "potentiometer",
            "capacitor",
            "electrolytic",
            "diode",
            "transistor",
            "button",
            "switch",
            "encoder",
            "keypad",
            "light_sensor",
            "temperature_sensor",
            "distance_sensor",
            "motion_sensor",
            "dht11",
            "dht22",
            "ds1307",
            "ds3231",
            "rgb_led",
            "seven_segment",
            "lcd",
            "oled",
            "ws2812",
            "buzzer",
            "passive_buzzer",
            "servo",
            "stepper",
            "nema17",
            "a4988",
            "supply",
            "motor",
            "relay",
            "shift_register",
            "led",
        ];
        for id in was {
            assert!(names().contains(&id), "{id}");
        }
    }
}
