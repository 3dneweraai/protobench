/// Whether the program looks at the level of a pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Reads {
    /// It never did.
    #[default]
    No,
    /// It read many pins at once, and what it looks at among them is not
    /// known.
    Perhaps,
    /// It did, or an interrupt waits for it.
    Yes,
}

/// What the program of a chip does with a pin, since power came on: for who
/// looks from outside to say what is wired where the program does not expect
/// it.
// Each is so or not, and none says anything of another.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PinUse {
    /// Whether it is an output now.
    pub is_output: bool,
    /// Whether it is an input held high by the pull-up of the chip now.
    pub is_pulled_up: bool,
    /// Whether it ever was an output.
    pub was_output: bool,
    /// Whether the program ever set it high, or had it pulled up.
    pub was_raised: bool,
    /// Whether the program looks at its level.
    pub reads: Reads,
    /// Whether the converter measured its voltage.
    pub is_measured: bool,
    /// Whether the serial port, the SPI or the two-wire interface has it.
    /// What it is then, an output or not, is not told: it changes with every
    /// bit.
    pub is_on_bus: bool,
}

impl PinUse {
    /// Whether the program did anything with it, as far as is known.
    pub fn is_used(self) -> bool {
        self.was_output
            || self.was_raised
            || self.reads != Reads::No
            || self.is_measured
            || self.is_on_bus
    }
}
