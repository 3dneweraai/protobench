use std::fmt;

use crate::{Chip, Lost, Way};

/// Why a program did not get to the board. The words are for a person who has
/// never heard of a bootloader: what happened, and what to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// There is no program to send.
    Empty,
    /// The program does not fit.
    TooLarge {
        /// The bytes it takes.
        bytes: usize,
        /// The board it was for.
        way: Way,
    },
    /// The file of the program is not Intel HEX.
    Unreadable {
        /// The line that cannot be read, from 1.
        line: usize,
    },
    /// The board was reset and asked, again and again, and nothing came back.
    NoAnswer,
    /// Something came back, and it was not a bootloader talking.
    Stranger,
    /// It answered, and its chip is not the one of the board.
    OtherChip {
        /// The chip it has.
        chip: Chip,
        /// The board the program was for.
        way: Way,
    },
    /// It was answering, and stopped.
    Stopped,
    /// It was answering, and then said what makes no sense there: bytes were
    /// lost or changed on the way.
    Garbled,
    /// What was read back is not what was sent.
    Differs {
        /// The first byte that is another, by its address in the flash.
        at: u32,
    },
    /// The port closed on the way: the board was unplugged.
    Unplugged,
}

impl From<Lost> for Problem {
    fn from(_: Lost) -> Self {
        Self::Unplugged
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("there is no program to send: write one, or open one"),
            Self::TooLarge { bytes, way } => write!(
                f,
                "the program takes {bytes} bytes, and an {} has room for {}: make it smaller",
                way.board, way.largest
            ),
            Self::Unreadable { line } => write!(
                f,
                "line {line} of the HEX file cannot be read: compile the program again"
            ),
            Self::NoAnswer => f.write_str(
                "nothing answered on this port: see that it is the board's, that the cable \
                 carries data and not only power, and that nothing is wired to pins 0 and 1",
            ),
            Self::Stranger => f.write_str(
                "something answered on this port, and not as the board of the project does: see \
                 that it is the right port, that the board is that one, and that nothing is \
                 wired to pins 0 and 1",
            ),
            Self::OtherChip { chip, way } => {
                match (chip.name(), chip.board()) {
                    (Some(name), Some(board)) => {
                        write!(f, "this board has an {name}, the chip of an {board}")?;
                    }
                    (Some(name), None) => write!(f, "this board has an {name}")?,
                    (None, _) => write!(f, "this board has a chip not known here ({chip})")?,
                }
                write!(
                    f,
                    ", and the program was made for the {} of an {}: plug one of those in",
                    way.chip,
                    way.chip.board().unwrap_or(way.board)
                )
            }
            Self::Stopped => f.write_str(
                "the board stopped answering on the way: see that the cable is firm, and send \
                 again",
            ),
            Self::Garbled => f.write_str(
                "what the board said got mixed up on the way: take off what is wired to pins 0 \
                 and 1, try another cable, and send again",
            ),
            Self::Differs { at } => write!(
                f,
                "the board does not have what was sent to it, from address {at:#06x} on: send \
                 again, and if it happens at the same place the chip is worn out there"
            ),
            Self::Unplugged => f.write_str(
                "the board was unplugged, or its port was closed: plug it in and send again",
            ),
        }
    }
}

impl std::error::Error for Problem {}

/// A program that did not get there, and how that left the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failure {
    /// What went wrong.
    pub problem: Problem,
    /// Whether the board was left with a part of the new program and not all
    /// of it. It is not broken: its bootloader is there, and sending again is
    /// all it takes. Otherwise it still has the program it had.
    pub is_halfway: bool,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.problem.fmt(f)?;
        if self.is_halfway {
            f.write_str(
                ". The board was left with only a part of the program, which does it no harm: \
                 it runs again once the whole of it is sent",
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for Failure {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_chip_is_refused_by_its_name_and_its_board() {
        let told = |bytes| {
            let chip = Chip(bytes);
            let way = Way::NANO;
            Problem::OtherChip { chip, way }.to_string()
        };
        let mega = told([0x1e, 0x98, 0x01]);
        assert!(mega.starts_with(
            "this board has an ATmega2560, the chip of an Arduino Mega 2560, and the program was \
             made for the ATmega328P of an Arduino Uno or Nano"
        ));
        let uno = Problem::OtherChip {
            chip: Chip::UNO,
            way: Way::MEGA,
        };
        let uno = uno.to_string();
        assert!(
            uno.contains("for the ATmega2560 of an Arduino Mega 2560"),
            "{uno}"
        );
        assert!(told([0x1e, 0x95, 0x16]).starts_with("this board has an ATmega328PB, and"));
        assert!(told([0, 1, 2]).starts_with("this board has a chip not known here (00 01 02), "));
    }

    #[test]
    fn a_board_left_halfway_is_said_to_be_fine() {
        let failure = |is_halfway| Failure {
            problem: Problem::Stopped,
            is_halfway,
        };
        assert!(failure(true).to_string().contains("no harm"));
        assert_eq!(failure(false).to_string(), Problem::Stopped.to_string());
    }
}
