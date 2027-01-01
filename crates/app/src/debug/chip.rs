//! What the pieces of the chip are called on the board, and how they are set
//! up, read out of its registers.

use protobench_contracts::PinId;
use protobench_engine_avr::Model;
use protobench_project::Board;

use super::Held;

/// What the board has written at the pin of the chip that starts it again.
pub(crate) const RESET: &str = "RST";

/// A port of the chip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Port {
    pub(crate) letter: char,
    /// What the board has written at each of its pins, from bit 0: `13`, `A0`,
    /// or nothing where the pin goes to no place of the board. Two of an Uno
    /// hold the crystal, and one is the reset.
    pub(crate) pins: [String; 8],
    /// Where `PINx` is, with `DDRx` and `PORTx` after it.
    at: u16,
}

/// The ports of the chip of a board: none of one that is no AVR.
pub(crate) fn ports(board: Board) -> Vec<Port> {
    let Some(model) = board.chip().avr() else {
        return Vec::new();
    };
    let port = |letter: char| {
        let name = format!("PIN{letter}");
        let (at, _) = model.registers().find(|(_, its)| *its == name)?;
        let pins = [0, 1, 2, 3, 4, 5, 6, 7].map(|bit| {
            if (model, letter, bit) == (Model::Atmega328p, 'C', 6) {
                return RESET.to_owned();
            }
            let pin = model.pin(letter, bit);
            pin.map_or_else(String::new, |pin| number(board, pin))
        });
        Some(Port { letter, pins, at })
    };
    model.ports().into_iter().filter_map(port).collect()
}

/// A pin as it is written on the board, with no `D` before a number. Nothing
/// for one that is not there.
pub(crate) fn number(board: Board, pin: PinId) -> String {
    let at = board.at(pin).map(|at| at.to_string());
    at.map_or_else(String::new, |at| at.trim_start_matches('D').to_owned())
}

impl Port {
    /// `PINx`, `DDRx` and `PORTx`.
    pub(crate) fn read(&self, chip: &impl Held) -> [u8; 3] {
        [0, 1, 2].map(|n| chip.data(self.at + n).unwrap_or(0))
    }
}

/// What the converter reads, by the number of its input.
pub(crate) fn input(n: u8) -> String {
    match n {
        0..=7 => format!("A{n}"),
        14 => "1.1 V".into(),
        15 => "GND".into(),
        _ => "?".into(),
    }
}

/// What it compares that to.
pub(crate) fn reference(n: u8) -> &'static str {
    match n {
        0 => "AREF",
        1 => "5 V",
        3 => "1.1 V",
        _ => "?",
    }
}

/// How far down the stack goes: bytes in it now.
pub(crate) fn stack(model: Model, pointer: u16) -> u16 {
    (model.ram().end - 1).saturating_sub(pointer)
}

/// Bytes of RAM a chip has.
pub(crate) fn ram(model: Model) -> u16 {
    model.ram().end - model.ram().start
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pins_of_an_uno_are_called_as_they_are_written_on_it() {
        let ports = ports(Board::default());
        let told: Vec<(char, String, u16)> = ports
            .iter()
            .map(|port| (port.letter, port.pins.join(" "), port.at))
            .collect();
        assert_eq!(
            told,
            [
                ('B', "8 9 10 11 12 13  ".to_owned(), 0x23),
                ('C', "A0 A1 A2 A3 A4 A5 RST ".to_owned(), 0x26),
                ('D', "0 1 2 3 4 5 6 7".to_owned(), 0x29),
            ]
        );
        let on = |timer| {
            let outputs = Model::Atmega328p.outputs(timer).into_iter();
            outputs
                .map(|pin| number(Board::default(), pin))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            [on(0), on(1), on(2)],
            [["6", "5"], ["9", "10"], ["11", "3"]]
        );
    }

    #[test]
    fn the_stack_goes_down_from_the_end_of_the_ram() {
        assert_eq!(stack(Model::Atmega328p, 0x8fd), 2);
        assert_eq!(stack(Model::Atmega2560, 0x21fc), 3);
        assert_eq!(
            [Model::Atmega328p, Model::Atmega2560].map(ram),
            [2_048, 8_192]
        );
    }
}
