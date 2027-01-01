/// How a program gets to a board: what its bootloaders speak at, and how much
/// they leave for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Way {
    /// What the board is called.
    pub board: &'static str,
    /// Bits a second of its bootloaders, the likeliest first: a board may have
    /// come with either of two.
    pub bauds: &'static [u32],
    /// The bytes a program may take: the flash but what is kept for the
    /// bootloader.
    pub largest: usize,
}

/// Bits a second of the bootloader of an Uno, in frames of eight bits with no
/// parity and one stop bit. A port is at it when it is given to this crate, and
/// when it is given back.
pub const BAUD: u32 = 115_200;

/// Every board there is a way to.
const WAYS: [(&str, Way); 2] = [("uno", Way::UNO), ("nano", Way::NANO)];

impl Way {
    /// An Uno has optiboot in the last 512 bytes of its 32 KB.
    pub const UNO: Self = Self {
        board: "Arduino Uno",
        bauds: &[BAUD],
        largest: 0x7e00,
    };

    /// A Nano is sold with one of two bootloaders, and nothing on it says
    /// which: the optiboot of an Uno, since 2018, or the one of before, which
    /// is slower and is what most clones have. Either way the last 2 KB are
    /// not for the program: the chip starts there after a reset, and with
    /// optiboot, which takes less, it runs over what is erased until it is in
    /// it.
    pub const NANO: Self = Self {
        board: "Arduino Nano",
        bauds: &[BAUD, 57_600],
        largest: 0x7800,
    };

    /// The way to a board by its name in a project, such as `uno`.
    pub fn to(id: &str) -> Option<Self> {
        let known = WAYS.iter().find(|(name, _)| *name == id);
        known.map(|(_, way)| *way)
    }
}
