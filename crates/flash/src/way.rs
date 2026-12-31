use crate::Chip;

/// How a program gets to a board: what its bootloaders speak at, and how much
/// they leave for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Way {
    /// What the board is called.
    pub board: &'static str,
    /// The chip it has.
    pub chip: Chip,
    /// Bits a second of its bootloaders, the likeliest first: a board may have
    /// come with either of two.
    pub bauds: &'static [u32],
    /// The bytes a program may take: the flash but what is kept for the
    /// bootloader.
    pub largest: usize,
    /// Bytes in a page of its flash, which is written a page at a time.
    pub(crate) page: usize,
    pub(crate) speech: Speech,
}

/// The version of the STK500 protocol its bootloaders speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speech {
    First,
    Second,
}

/// Bits a second of the bootloader of an Uno, in frames of eight bits with no
/// parity and one stop bit. A port is at it when it is given to this crate, and
/// when it is given back.
pub const BAUD: u32 = 115_200;

/// Every board there is a way to.
const WAYS: [(&str, Way); 3] = [("uno", Way::UNO), ("nano", Way::NANO), ("mega", Way::MEGA)];

impl Way {
    /// An Uno has optiboot in the last 512 bytes of its 32 KB.
    pub const UNO: Self = Self {
        board: "Arduino Uno",
        chip: Chip::UNO,
        bauds: &[BAUD],
        largest: 0x7e00,
        page: 128,
        speech: Speech::First,
    };

    /// A Nano is sold with one of two bootloaders, and nothing on it says
    /// which: the optiboot of an Uno, since 2018, or the one of before, which
    /// is slower and is what most clones have. Either way the last 2 KB are
    /// not for the program: the chip starts there after a reset, and with
    /// optiboot, which takes less, it runs over what is erased until it is in
    /// it.
    pub const NANO: Self = Self {
        board: "Arduino Nano",
        chip: Chip::UNO,
        bauds: &[BAUD, 57_600],
        largest: 0x7800,
        page: 128,
        speech: Speech::First,
    };

    /// A Mega 2560 has its own in the last 8 KB of 256.
    pub const MEGA: Self = Self {
        board: "Arduino Mega 2560",
        chip: Chip::MEGA,
        bauds: &[BAUD],
        largest: 0x3_e000,
        page: 256,
        speech: Speech::Second,
    };

    /// The way to a board by its name in a project, such as `uno`.
    pub fn to(id: &str) -> Option<Self> {
        let known = WAYS.iter().find(|(name, _)| *name == id);
        known.map(|(_, way)| *way)
    }
}
