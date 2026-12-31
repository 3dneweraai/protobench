use protobench_contracts::state;

use super::{Block, Flags, bit, bits};
use crate::memory::Memory;

/// What carries bytes between the memory and other blocks by itself, the GDMA:
/// three ways out of the memory and three into it (chapter 2 of the manual).
///
/// Who a way is joined to asks for its bytes, and has them at once. The cipher
/// and the hash block do that here. A way that is set going for another one, or
/// from memory to memory, stops the run.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dma {
    flags: [Flags; 3],
    out: [Way; 3],
    back: [Way; 3],
    misc: u32,
}

/// One way, and where it is in its list.
#[derive(Debug, Clone, Copy)]
struct Way {
    first: u32,
    second: u32,
    link: u32,
    rank: u32,
    who: u32,
    /// The piece of the list it is at, or 0 when it does not go.
    piece: u32,
    /// How many bytes of the piece were carried.
    done: u32,
    /// The last piece of what was carried last.
    last: u32,
}

state!(struct Dma { flags, out, back, misc } leaves {});
state!(value Way { first, second, link, rank, who, piece, done, last });

/// Who a way may be joined to.
pub(crate) const AES: u32 = 6;
pub(crate) const SHA: u32 = 7;

/// Where the lists are: a register has the rest of the address.
const LISTS: u32 = 0x3fc0_0000;

/// What it can reach.
const REACH: std::ops::Range<u32> = 0x3fc8_0000..0x3fce_0000;

/// The most bytes carried at once, which is more than there is to reach.
const MOST: u32 = 1 << 19;

const BACK_DONE: u32 = 1 << 0;
const BACK_END: u32 = 1 << 1;
const OUT_DONE: u32 = 1 << 3;
const OUT_END: u32 = 1 << 4;
const OUT_ALL: u32 = 1 << 8;

/// In the first word of a piece: it is for the DMA, and the bytes end there.
const OWNED: u32 = 1 << 31;
const END: u32 = 1 << 30;

impl Default for Way {
    fn default() -> Self {
        Self {
            first: 0,
            second: 0,
            link: 0,
            rank: 0,
            who: 0x3f,
            piece: 0,
            done: 0,
            last: 0,
        }
    }
}

/// A piece of a list, as it is in the memory.
struct Piece {
    head: u32,
    from: u32,
    next: u32,
}

fn piece(memory: &Memory, at: u32) -> Option<Piece> {
    if !REACH.contains(&at) || at % 4 != 0 {
        return None;
    }
    let word = |n: u32| memory.near(at + 4 * n).map(u32::from_le_bytes);
    Some(Piece {
        head: word(0)?,
        from: word(1)?,
        next: word(2)?,
    })
}

fn reaches(from: u32, len: u32) -> bool {
    REACH.contains(&from) && from + len <= REACH.end
}

impl Way {
    /// The piece it is at. One that is not for the DMA, when the way looks at
    /// that, stops the run and so does a list that ended.
    fn piece(&self, memory: &Memory) -> Option<Piece> {
        let piece = piece(memory, self.piece)?;
        (piece.head & OWNED != 0 || !bit(self.second, 12)).then_some(piece)
    }

    fn read(&self, at: u32) -> Option<u32> {
        Some(match at {
            0x00 => self.first,
            0x04 => self.second,
            0x10 => self.link,
            0x18 => self.last,
            0x2c => self.rank,
            0x30 => self.who,
            _ => return None,
        })
    }

    /// `start` is the bit that sets it going, with the one that stops it below
    /// and the one that goes on with a longer list above.
    fn write(&mut self, at: u32, value: u32, start: u32) -> Option<()> {
        match at {
            0x00 => {
                self.first = value;
                if bit(value, 0) {
                    (self.piece, self.done) = (0, 0);
                }
            }
            0x04 => self.second = value,
            0x10 => {
                let (stops, starts) = (bit(value, start - 1), bit(value, start));
                if bit(value, start + 1) || starts && !matches!(self.who, AES | SHA) {
                    return None;
                }
                self.link = value & !(0xf << (start - 1));
                if stops {
                    self.piece = 0;
                }
                if starts {
                    (self.piece, self.done) = (LISTS | bits(value, 0, 20), 0);
                }
            }
            0x2c => self.rank = value,
            0x30 => self.who = value & 0x3f,
            _ => return None,
        }
        Some(())
    }
}

impl Dma {
    /// The next `count` blocks of `size` bytes that `who` takes out of the
    /// memory. The cipher fills its last block with 0 when the list ends in it.
    pub(crate) fn take(
        &mut self,
        memory: &mut Memory,
        who: u32,
        (count, size): (u32, u32),
    ) -> Option<Vec<u8>> {
        let len = count.checked_mul(size).filter(|len| *len <= MOST)?;
        let n = (0..3).find(|n| self.out[*n].who == who && self.out[*n].piece != 0)?;
        let (way, flags) = (&mut self.out[n], &mut self.flags[n]);
        let mut bytes = Vec::with_capacity(len as usize);
        while bytes.len() < len as usize {
            if way.piece == 0 {
                if who != AES || len as usize - bytes.len() >= 16 {
                    return None;
                }
                bytes.resize(len as usize, 0);
                break;
            }
            let piece = way.piece(memory)?;
            let whole = bits(piece.head, 12, 12);
            let count = (whole.checked_sub(way.done)?).min(len - bytes.len() as u32);
            let from = piece.from.checked_add(way.done)?;
            if count == 0 || !reaches(from, count) {
                return None;
            }
            for at in from..from + count {
                bytes.extend(memory.near::<1>(at)?);
            }
            way.done += count;
            if way.done == whole {
                if bit(way.first, 2) && !bit(way.first, 1) {
                    memory.write(way.piece, &(piece.head & !OWNED).to_le_bytes());
                }
                flags.raw |= OUT_DONE;
                if piece.head & END != 0 {
                    flags.raw |= OUT_END;
                    way.last = way.piece;
                }
                if piece.next == 0 {
                    flags.raw |= OUT_ALL;
                }
                (way.piece, way.done) = (piece.next, 0);
            }
        }
        Some(bytes)
    }

    /// Puts in the memory what `who` made, all of it: it ends where the last
    /// byte is.
    pub(crate) fn give(&mut self, memory: &mut Memory, who: u32, mut bytes: &[u8]) -> Option<()> {
        let n = (0..3).find(|n| self.back[*n].who == who && self.back[*n].piece != 0)?;
        let (way, flags) = (&mut self.back[n], &mut self.flags[n]);
        while !bytes.is_empty() {
            let piece = way.piece(memory)?;
            let count = bits(piece.head, 0, 12).min(bytes.len() as u32);
            if count == 0 || !reaches(piece.from, count) {
                return None;
            }
            let (these, rest) = bytes.split_at(count as usize);
            bytes = rest;
            let mut head = piece.head & !(0xfff << 12 | END | OWNED) | count << 12;
            if bit(way.first, 1) {
                head |= piece.head & OWNED;
            }
            flags.raw |= BACK_DONE;
            if bytes.is_empty() {
                head |= END;
                flags.raw |= BACK_END;
                way.last = way.piece;
            }
            if !memory.write(piece.from, these) || !memory.write(way.piece, &head.to_le_bytes()) {
                return None;
            }
            way.piece = piece.next;
        }
        Some(())
    }

    /// Which of the three pairs ask, a bit for each.
    pub(crate) fn which_ask(&self) -> u8 {
        (0..3).fold(0, |which, n| {
            which | u8::from(self.flags[n].shown() != 0) << n
        })
    }

    /// The way whose registers are at an offset, the bit that sets it going,
    /// and the offset from the first of them.
    const fn way(&mut self, at: u32) -> Option<(&mut Way, u32, u32)> {
        if at < 0x70 || at >= 0x2b0 {
            return None;
        }
        let (n, at) = (((at - 0x70) / 0xc0) as usize, (at - 0x70) % 0xc0);
        Some(if at < 0x60 {
            (&mut self.back[n], 22, at)
        } else {
            (&mut self.out[n], 21, at - 0x60)
        })
    }
}

impl Block for Dma {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        let n = at as usize / 0x10;
        match at {
            0x00..0x30 => match at % 0x10 {
                0x0 => Some(self.flags[n].raw),
                0x4 => Some(self.flags[n].shown()),
                0x8 => Some(self.flags[n].let_through),
                _ => Some(0),
            },
            0x44 => Some(self.misc),
            0x48 => Some(0x0200_8250),
            _ => {
                let (way, _, at) = self.way(at)?;
                way.read(at)
            }
        }
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        let n = at as usize / 0x10;
        match at {
            0x00..0x30 => match at % 0x10 {
                0x8 => self.flags[n].let_through = value,
                0xc => self.flags[n].raw &= !value,
                _ => {}
            },
            0x44 => self.misc = value,
            // From memory to memory.
            0x70 | 0x130 | 0x1f0 if bit(value, 4) => return None,
            _ => {
                let (way, start, at) = self.way(at)?;
                way.write(at, value, start)?;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u32 = 0x3fc8_0000;

    /// The words of a piece at an address.
    fn put(memory: &mut Memory, at: u32, words: [u32; 3]) {
        for (n, word) in (0..).zip(words) {
            assert!(memory.write(at + 4 * n, &word.to_le_bytes()));
        }
    }

    #[test]
    fn it_follows_its_lists_out_and_back() {
        let mut memory = Memory::new(&[], 0x1_0000, &[]);
        let written = memory.written();
        memory.map(AT, 0x1_0000, written);
        let text: Vec<u8> = (1..=40).collect();
        memory.write(AT + 0x100, &text);
        let piece = |len: u32, size: u32| OWNED | len << 12 | size;
        // Out: 25 bytes and then 15, from places that are no whole words.
        put(&mut memory, AT, [piece(25, 25), AT + 0x100, AT + 12]);
        let last = END | piece(15, 15);
        put(&mut memory, AT + 12, [last, AT + 0x119, 0]);
        // Back: 32 bytes, and 16 where there is room for 24.
        put(&mut memory, AT + 24, [piece(0, 32), AT + 0x200, AT + 36]);
        put(&mut memory, AT + 36, [piece(0, 24), AT + 0x300, 0]);

        let mut dma = Dma::default();
        for (at, value) in [
            (0x100, AES),
            (0xa0, AES),
            (0xe0, 1 << 21 | 0x8_0000),
            (0x80, 1 << 22 | 0x8_0018),
        ] {
            dma.write(at, value, 0).unwrap();
        }
        let mut taken = dma.take(&mut memory, AES, (2, 16)).unwrap();
        taken.extend(dma.take(&mut memory, AES, (1, 16)).unwrap());
        assert_eq!(taken[..40], text);
        assert_eq!(taken[40..], [0; 8]);
        assert_eq!(dma.take(&mut memory, AES, (1, 16)), None);
        assert_eq!(dma.take(&mut memory, AES, (!0, 16)), None);

        dma.give(&mut memory, AES, &taken).unwrap();
        assert_eq!(memory.near(AT + 0x200), Some([1_u8, 2, 3, 4]));
        assert_eq!(memory.near(AT + 0x300), Some([33_u8, 34, 35, 36]));
        let head = |at| memory.near(at).map(u32::from_le_bytes);
        assert_eq!(head(AT + 24), Some(piece(32, 32) & !OWNED));
        assert_eq!(head(AT + 36), Some(END | piece(16, 24) & !OWNED));
        let all = OUT_DONE | OUT_END | OUT_ALL | BACK_DONE | BACK_END;
        assert_eq!(dma.read(0, 0), Some(all));
        assert_eq!(dma.which_ask(), 0);
        dma.write(8, BACK_END, 0).unwrap();
        assert_eq!(dma.which_ask(), 1);
    }

    #[test]
    fn a_way_for_who_does_not_use_it_here_does_not_start() {
        let mut dma = Dma::default();
        assert_eq!(dma.write(0xe0, 1 << 21, 0), None);
        dma.write(0x100, 0, 0).unwrap();
        assert_eq!(dma.write(0xe0, 1 << 21, 0), None);
    }
}
