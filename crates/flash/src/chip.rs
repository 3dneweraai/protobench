use std::fmt;

/// A chip, by the three bytes it carries to be told from the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chip(pub [u8; 3]);

/// The chips of the boards a person is likely to have, and which boards.
const KNOWN: [(Chip, &str, &str); 13] = [
    (Chip::UNO, "ATmega328P", "Arduino Uno or Nano"),
    (Chip([0x1e, 0x95, 0x14]), "ATmega328", ""),
    (Chip([0x1e, 0x95, 0x16]), "ATmega328PB", ""),
    (Chip([0x1e, 0x94, 0x06]), "ATmega168", ""),
    (Chip([0x1e, 0x94, 0x0b]), "ATmega168P", ""),
    (Chip([0x1e, 0x93, 0x07]), "ATmega8", ""),
    (Chip([0x1e, 0x93, 0x0a]), "ATmega88", ""),
    (Chip([0x1e, 0x93, 0x0f]), "ATmega88P", ""),
    (Chip::MEGA, "ATmega2560", "Arduino Mega 2560"),
    (Chip([0x1e, 0x97, 0x03]), "ATmega1280", "Arduino Mega"),
    (Chip([0x1e, 0x97, 0x05]), "ATmega1284P", ""),
    (Chip([0x1e, 0x95, 0x87]), "ATmega32U4", "Arduino Leonardo"),
    (Chip([0x1e, 0x96, 0x51]), "ATmega4809", "Arduino Nano Every"),
];

impl Chip {
    /// The `ATmega328P` of an Uno, and of a Nano.
    pub const UNO: Self = Self([0x1e, 0x95, 0x0f]);
    /// The `ATmega2560` of a Mega 2560.
    pub const MEGA: Self = Self([0x1e, 0x98, 0x01]);

    /// The name on it, when it is one of those a board is likely to have.
    pub fn name(self) -> Option<&'static str> {
        let known = KNOWN.iter().find(|(chip, ..)| *chip == self);
        known.map(|(_, name, _)| *name)
    }

    /// The Arduino board that has it, when there is one everybody knows.
    pub fn board(self) -> Option<&'static str> {
        let known = KNOWN.iter().find(|(chip, ..)| *chip == self);
        known
            .map(|(.., board)| *board)
            .filter(|board| !board.is_empty())
    }
}

/// Its name, or its three bytes when it has none here.
impl fmt::Display for Chip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.0;
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "{a:02X} {b:02X} {c:02X}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chip_is_told_by_its_name_and_a_stranger_by_its_bytes() {
        assert_eq!(Chip::UNO.to_string(), "ATmega328P");
        assert_eq!(Chip([0x1e, 0x95, 0x16]).to_string(), "ATmega328PB");
        assert_eq!(Chip::MEGA.board(), Some("Arduino Mega 2560"));
        assert_eq!(Chip([0x1e, 0x95, 0x87]).board(), Some("Arduino Leonardo"));
        assert_eq!(Chip([0x1e, 0x95, 0x16]).board(), None);
        let stranger = Chip([0x1e, 0x0a, 0xff]);
        assert_eq!(
            (stranger.name(), stranger.to_string()),
            (None, "1E 0A FF".to_owned())
        );
    }
}
