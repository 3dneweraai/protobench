//! The library that comes with the program.

use std::sync::LazyLock;

use crate::{Files, Package};

macro_rules! parts {
    ($($id:literal),* $(,)?) => {
        /// The parts of our library, by the name each has in a project.
        pub const OURS: &[&str] = &[$($id),*];

        const FILES: &[Files<'_>] = &[$(Files {
            part: include_str!(concat!("../../../library/parts/", $id, "/part.json")),
            symbol: include_str!(concat!("../../../library/parts/", $id, "/symbol.json")),
            drawing: include_str!(concat!("../../../library/parts/", $id, "/drawing.json")),
        }),*];
    };
}

// A part is added by its folder and by its line here.
parts![
    "resistor",
    "led",
    "button",
    "diode",
    "switch",
    "light_sensor",
    "buzzer",
    "potentiometer",
    "capacitor",
    "electrolytic",
    "transistor",
    "temperature_sensor",
    "distance_sensor",
    "motion_sensor",
    "rgb_led",
    "seven_segment",
    "servo",
    "motor",
    "relay",
    "lcd",
    "shift_register",
    "oled",
    "dht11",
    "dht22",
    "encoder",
    "keypad",
    "ws2812",
    "passive_buzzer",
];

static PACKAGES: LazyLock<Vec<Package>> = LazyLock::new(|| {
    let read = |(id, files): (&&str, &Files)| {
        Package::read(files).unwrap_or_else(|wrong| panic!("the part `{id}` of ours: {wrong}"))
    };
    OURS.iter().zip(FILES).map(read).collect()
});

/// What our parts say of themselves, in the order of [`OURS`].
///
/// # Panics
///
/// When a file that is built into the program is not a part, which its tests
/// do not let by.
pub fn ours() -> &'static [Package] {
    &PACKAGES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_of_ours_is_a_part_with_the_name_of_its_folder() {
        assert_eq!(ours().len(), OURS.len());
        for (package, id) in ours().iter().zip(OURS) {
            assert_eq!(package.id, *id);
        }
    }

    #[test]
    fn every_folder_of_the_library_is_in_the_list() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library/parts");
        let mut there: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|one| one.unwrap().file_name().into_string().unwrap())
            .collect();
        there.sort_unstable();
        let mut listed = OURS.to_vec();
        listed.sort_unstable();
        assert_eq!(there, listed);
    }
}
