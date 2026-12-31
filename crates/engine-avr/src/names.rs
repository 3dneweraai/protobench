//! The names of the chip's registers, for a refusal to say which one it was.

use crate::chip::Chip;

/// A register nothing here simulates, read or written: `doing` is "read of"
/// or "write to".
pub(crate) fn unknown<C: Chip>(doing: &str, at: u16) -> String {
    match C::register(at) {
        Some((_, name, of, _)) => format!("{doing} {name}, of {of}, at {at:#04x}"),
        None => format!("{doing} the I/O address {at:#04x}, where the chip has no register"),
    }
}

/// What a write asked for that is not simulated, with the register it was
/// written to.
pub(crate) fn written<C: Chip>(what: &str, at: u16) -> String {
    match C::register(at) {
        Some((_, name, ..)) => format!("{what}, written to {name} at {at:#04x}"),
        None => what.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chip::M328p;

    #[test]
    fn a_register_is_told_by_its_name_what_it_is_of_and_where_it_is() {
        assert_eq!(
            unknown::<M328p>("write to", 0x57),
            "write to SPMCSR, of the program writing to its own flash, at 0x57"
        );
        assert_eq!(
            unknown::<M328p>("read of", 0x61),
            "read of CLKPR, of the clock divided for the whole chip, at 0x61"
        );
        assert_eq!(
            unknown::<M328p>("write to", 0x83),
            "write to the I/O address 0x83, where the chip has no register"
        );
        assert_eq!(
            written::<M328p>("timer 0 in mode 4, which the chip has not", 0x45),
            "timer 0 in mode 4, which the chip has not, written to TCCR0B at 0x45"
        );
    }

    #[test]
    fn every_register_of_the_datasheet_has_a_name_and_no_other_address_has() {
        // The gaps of the register summary, from 0x23 to 0xC6.
        let named = (0x20..0x100)
            .filter(|at| M328p::register(*at).is_some())
            .count();
        assert_eq!(named, 87);
        for at in [
            0x20, 0x2c, 0x38, 0x49, 0x4f, 0x56, 0x62, 0x83, 0xb5, 0xc3, 0xff,
        ] {
            assert_eq!(M328p::register(at), None, "{at:#04x}");
        }
        // No name twice.
        let mut names: Vec<_> = (0x20..0x100)
            .filter_map(M328p::register)
            .map(|r| r.1)
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 87);
    }
}
