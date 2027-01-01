//! The slot of a memory card, in the memory of a module that has one.
//!
//! A card has far more than a module has room for, so the bench keeps it and the
//! module asks for a block at a time. It says where its slot is, by `slot`, and
//! there are, little endian:
//!
//! - a `u32`, how often a card was put in and taken out, which the bench writes
//!   before each call: with an odd number there is none;
//! - a `u32`, what it asks for, which is done as its call ends: 1 to have a
//!   block read, 2 to have it written and 3 to have some made zeros of. The
//!   bench makes it 0 again;
//! - two `u32`, the block and, of those to make zeros of, the last;
//! - the 512 bytes of the block that was read, or is to be written.

use protobench_contracts::EngineError;

use crate::disk::{BLOCK, Disk};

const ASKS: usize = 4;
const WHICH: usize = 8;
const LAST: usize = 12;
const BYTES: usize = 16;
/// How long it is.
pub(super) const SIZE: usize = BYTES + BLOCK;

const READ: u32 = 1;
const WRITE: u32 = 2;
const ERASE: u32 = 3;

pub(super) struct Slot {
    pub disk: Disk,
    /// Where it is in the memory of the module.
    pub at: usize,
}

impl Slot {
    /// Writes whether there is a card, and whether it is still the same.
    pub fn tell(&self, memory: &mut [u8]) {
        if let Some(to) = memory[self.at..].first_chunk_mut() {
            // The lowest bits of it: nobody puts a card in 2³² times.
            let [a, b, c, d, ..] = self.disk.turns().to_le_bytes();
            *to = [a, b, c, d];
        }
    }

    /// Does what it was asked for.
    pub fn heed(&self, memory: &mut [u8]) -> Result<(), EngineError> {
        let slot = &mut memory[self.at..];
        let word = |at| u32::from_le_bytes(super::number(slot, at));
        let (asks, first, last) = (word(ASKS), word(WHICH), word(LAST));
        if asks == 0 {
            return Ok(());
        }
        slot[ASKS..ASKS + 4].fill(0);
        let end = if asks == ERASE { last } else { first };
        if first > end || end >= Disk::BLOCKS {
            return Err(EngineError::Failed(format!(
                "it asks for the blocks {first} to {end} of a card that has {}",
                Disk::BLOCKS
            )));
        }
        let Some(bytes) = slot[BYTES..].first_chunk_mut::<BLOCK>() else {
            return Ok(());
        };
        match asks {
            READ => *bytes = self.disk.block(first),
            WRITE => self.disk.write(first, bytes),
            ERASE => self.disk.erase(first..=last),
            _ => {
                let wrong = format!("it asks its slot for {asks}, which is nothing it does");
                return Err(EngineError::Failed(wrong));
            }
        }
        Ok(())
    }
}
