use std::fmt;

use serde::{Deserialize, Serialize, de};

/// Columns of the breadboard, a half-size one.
pub const COLUMNS: u8 = 30;

/// Somewhere a leg or a wire can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Terminal {
    /// `D0` and on, on the board: `D13` is the last of an Uno. Which of them
    /// there are is for the [`Board`](crate::Board) to say.
    Digital(u8),
    /// `A0` and on, on the board: `A5` is the last of an Uno.
    Analog(u8),
    /// `GND` on the board.
    Ground,
    /// `GND2` and on: the board has more of the same.
    GroundAlso(u8),
    /// `5V` on the board.
    Five,
    /// `5V2` and on: the board has more of the same.
    FiveAlso(u8),
    /// `3V3` on the board.
    Three,
    /// `a1` to `j30` on the breadboard.
    Hole {
        /// 0 for `a` to 9 for `j`.
        row: u8,
        /// From 1.
        column: u8,
    },
    /// `T+1`, `T-1`, `B+1`, `B-1` and on: the rails at the top, beside row `j`,
    /// and at the bottom, beside row `a`.
    Rail {
        /// Beside row `j`.
        top: bool,
        /// The red one.
        plus: bool,
        /// From 1.
        column: u8,
    },
    /// `~1` and on: the end of a leg that lies on the desk, plugged in nothing.
    /// Any number of wires can be clipped to it.
    Loose(u16),
}

/// The last pins any board has.
const LAST_DIGITAL: u8 = 53;
const LAST_ANALOG: u8 = 15;
const LAST_GROUND: u8 = 9;
const LAST_FIVE: u8 = 9;

impl Terminal {
    /// Reads the name of a terminal.
    pub fn parse(text: &str) -> Option<Self> {
        let number = |digits: &str, max: u8| -> Option<u8> {
            let plain = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
            digits.parse().ok().filter(|n| plain && *n <= max)
        };
        let column = |digits| number(digits, COLUMNS).filter(|n| *n > 0);
        match text {
            "GND" => return Some(Self::Ground),
            "5V" => return Some(Self::Five),
            "3V3" => return Some(Self::Three),
            _ => {}
        }
        if let Some(rest) = text.strip_prefix("GND") {
            let more = number(rest, LAST_GROUND).filter(|n| *n > 1);
            return more.map(Self::GroundAlso);
        }
        if let Some(rest) = text.strip_prefix("5V") {
            let more = number(rest, LAST_FIVE).filter(|n| *n > 1);
            return more.map(Self::FiveAlso);
        }
        if let Some(rest) = text.strip_prefix('~') {
            let plain = !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
            return rest.parse().ok().filter(|_| plain).map(Self::Loose);
        }
        for (prefix, top, plus) in [
            ("T+", true, true),
            ("T-", true, false),
            ("B+", false, true),
            ("B-", false, false),
        ] {
            if let Some(rest) = text.strip_prefix(prefix) {
                let column = column(rest)?;
                return Some(Self::Rail { top, plus, column });
            }
        }
        let first = *text.as_bytes().first()?;
        let rest = text.get(1..)?;
        match first {
            b'D' => number(rest, LAST_DIGITAL).map(Self::Digital),
            b'A' => number(rest, LAST_ANALOG).map(Self::Analog),
            b'a'..=b'j' => column(rest).map(|column| Self::Hole {
                row: first - b'a',
                column,
            }),
            _ => None,
        }
    }
}

impl fmt::Display for Terminal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Digital(n) => write!(f, "D{n}"),
            Self::Analog(n) => write!(f, "A{n}"),
            Self::Ground => f.write_str("GND"),
            Self::GroundAlso(n) => write!(f, "GND{n}"),
            Self::Loose(n) => write!(f, "~{n}"),
            Self::Five => f.write_str("5V"),
            Self::FiveAlso(n) => write!(f, "5V{n}"),
            Self::Three => f.write_str("3V3"),
            Self::Hole { row, column } => write!(f, "{}{column}", char::from(b'a' + row)),
            Self::Rail { top, plus, column } => {
                let side = if top { 'T' } else { 'B' };
                let sign = if plus { '+' } else { '-' };
                write!(f, "{side}{sign}{column}")
            }
        }
    }
}

impl Serialize for Terminal {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Terminal {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| de::Error::custom(format!("no terminal called {text:?}")))
    }
}
