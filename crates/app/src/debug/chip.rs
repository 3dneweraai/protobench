//! What the pieces of the chip are called on the board, and how they are set
//! up, read out of its registers.

use super::Held;

/// The pins of ports B, C and D, from bit 0, as the board has them written.
/// Two of B hold the crystal, and one of C is the reset.
pub(crate) const PINS: [[&str; 8]; 3] = [
    ["8", "9", "10", "11", "12", "13", "", ""],
    ["A0", "A1", "A2", "A3", "A4", "A5", "RST", ""],
    ["0", "1", "2", "3", "4", "5", "6", "7"],
];
/// The letters of the ports.
pub(crate) const PORTS: [char; 3] = ['B', 'C', 'D'];
/// The pins the two outputs of each timer are on.
pub(crate) const OUTPUTS: [[&str; 2]; 3] = [["6", "5"], ["9", "10"], ["11", "3"]];

/// `PINx`, `DDRx` and `PORTx` of a port.
pub(crate) fn port(chip: &impl Held, port: u16) -> [u8; 3] {
    [0, 1, 2].map(|n| chip.data(0x23 + 3 * port + n).unwrap_or(0))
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
pub(crate) fn stack(pointer: u16) -> u16 {
    0x8ff_u16.saturating_sub(pointer)
}
