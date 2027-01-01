use protobench_contracts::{State, Unfit};

use super::{Block, Kept, bits};

/// Some bits of a register that are, one for one, those of another of the
/// block that is given another layout.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bits {
    /// The register the program sees, the first of its bits, and how many.
    pub(crate) at: u32,
    pub(crate) from: u32,
    pub(crate) count: u32,
    /// The register of the block, and the first of its bits.
    pub(crate) to_at: u32,
    pub(crate) to: u32,
}

/// Where the registers of a block are in another chip, which has the same
/// block with its registers in other places.
#[derive(Debug)]
pub(crate) struct Table {
    /// Registers that are the same but for where they are: the first and the
    /// last, and where the first of them is in the block.
    pub(crate) whole: &'static [(u32, u32, u32)],
    /// Those of which only some bits are, and elsewhere.
    pub(crate) bits: &'static [Bits],
    /// Bits that ask for what is not simulated.
    pub(crate) never: &'static [(u32, u32)],
}

/// A block in the layout of another chip. What the table does not say is kept
/// as it was written, where `kept` has a place for it.
#[derive(Debug)]
pub(crate) struct Moved<B> {
    pub(crate) block: B,
    pub(crate) kept: Kept,
    table: &'static Table,
}

impl<B: State> State for Moved<B> {
    fn save(&self, to: &mut Vec<u8>) {
        self.block.save(to);
        self.kept.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.block.restore(from)?;
        self.kept.restore(from)
    }
}

impl<B> Moved<B> {
    pub(crate) fn new(block: B, kept: Kept, table: &'static Table) -> Self {
        Self { block, kept, table }
    }

    fn whole(&self, at: u32) -> Option<u32> {
        let found = self
            .table
            .whole
            .iter()
            .find(|one| (one.0..=one.1).contains(&at))?;
        Some(at - found.0 + found.2)
    }
}

impl<B: Block> Block for Moved<B> {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        if let Some(to) = self.whole(at) {
            return self.block.read(to, now);
        }
        let mut word = self.kept.has(at).then(|| self.kept.get(at));
        for one in self.table.bits.iter().filter(|one| one.at == at) {
            let mask = bits(!0, 0, one.count);
            let part = self.block.read(one.to_at, now)? >> one.to & mask;
            word = Some(word.unwrap_or(0) & !(mask << one.from) | part << one.from);
        }
        word
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let mut never = self.table.never.iter();
        if never.any(|one| one.0 == at && value & one.1 != 0) {
            return None;
        }
        if let Some(to) = self.whole(at) {
            return self.block.write(to, value, now);
        }
        let mut is_there = self.kept.has(at);
        if is_there {
            self.kept.set(at, value);
        }
        // All that goes to one register goes there at once.
        let parts = self.table.bits;
        for (n, first) in parts.iter().enumerate().filter(|one| one.1.at == at) {
            is_there = true;
            let to_at = first.to_at;
            let is_same = |one: &&Bits| one.at == at && one.to_at == to_at;
            if parts[..n].iter().any(|one| is_same(&one)) {
                continue;
            }
            let was = self.block.read(to_at, now)?;
            let word = parts.iter().filter(is_same).fold(was, |word, one| {
                let mask = bits(!0, 0, one.count);
                word & !(mask << one.to) | (value >> one.from & mask) << one.to
            });
            self.block.write(to_at, word, now)?;
        }
        is_there.then_some(())
    }

    fn next(&self) -> u64 {
        self.block.next()
    }

    fn turn(&mut self, now: u64) {
        self.block.turn(now);
    }

    fn asks(&self) -> bool {
        self.block.asks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TABLE: Table = Table {
        whole: &[(0x00, 0x04, 0x20)],
        bits: &[
            Bits {
                at: 0x10,
                from: 0,
                count: 4,
                to_at: 0x20,
                to: 8,
            },
            Bits {
                at: 0x10,
                from: 31,
                count: 1,
                to_at: 0x20,
                to: 0,
            },
            Bits {
                at: 0x10,
                from: 4,
                count: 8,
                to_at: 0x28,
                to: 24,
            },
        ],
        never: &[(0x14, 1 << 3)],
    };

    #[test]
    fn each_bit_is_where_the_table_says() {
        let block = Kept::new(&[(0x20, 0x28)], &[]);
        let mut moved = Moved::new(block, Kept::new(&[(0x10, 0x14)], &[]), &TABLE);
        assert_eq!(moved.write(0x04, 0x1234_5678, 0), Some(()));
        assert_eq!(moved.block.get(0x24), 0x1234_5678);
        assert_eq!(moved.write(0x00, !0, 0), Some(()));
        assert_eq!(moved.write(0x10, 0x4000_0a53, 0), Some(()));
        assert_eq!(moved.block.get(0x20), 0xffff_f3fe);
        assert_eq!(moved.block.get(0x28), 0xa500_0000);
        assert_eq!(moved.read(0x10, 0), Some(0x4000_0a53));
        moved.block.set(0x20, 1);
        assert_eq!(moved.read(0x10, 0), Some(0xc000_0a50));
        // What is not there, and what is there and not simulated.
        assert_eq!(moved.write(0x18, 0, 0), None);
        assert_eq!(moved.read(0x18, 0), None);
        assert_eq!(moved.write(0x14, 8, 0), None);
        assert_eq!(moved.write(0x14, 7, 0), Some(()));
    }
}
