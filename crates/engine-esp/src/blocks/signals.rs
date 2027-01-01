use protobench_contracts::state;

/// The signals between the peripherals and the pins: the level of each, and
/// whether whoever makes it drives it now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Signals {
    level: [u64; 4],
    driven: [u64; 4],
}

state!(value Signals { level, driven });

impl Signals {
    pub(crate) const fn put(&mut self, signal: u8, level: bool, driven: bool) {
        let (word, at) = ((signal / 64) as usize, signal % 64);
        self.level[word] = self.level[word] & !(1 << at) | (level as u64) << at;
        self.driven[word] = self.driven[word] & !(1 << at) | (driven as u64) << at;
    }

    pub(crate) const fn get(&self, signal: u32) -> (bool, bool) {
        let (word, at) = (signal as usize / 64 % 4, signal % 64);
        (
            self.level[word] >> at & 1 != 0,
            self.driven[word] >> at & 1 != 0,
        )
    }
}
