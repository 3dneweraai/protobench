//! The program Espressif put in the chip, read from the file it publishes.

use std::fmt;

/// Where the ROM of a chip is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Layout {
    /// Where its first byte is run from, and how many it has.
    pub(crate) code: u32,
    pub(crate) len: u32,
    /// Where it is read as data, and which of its bytes is the first there.
    pub(crate) data: u32,
    pub(crate) apart: u32,
    /// The memory it copies the first values of its data to.
    pub(crate) memory: (u32, u32),
}

/// A file that is no ROM of this chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RomError(&'static str);

impl fmt::Display for RomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the ROM cannot be read: {}", self.0)
    }
}

impl std::error::Error for RomError {}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn place(bytes: &[u8], at: usize) -> Option<usize> {
    word(bytes, at)?.try_into().ok()
}

/// What is in a section: where it goes, and its bytes.
fn sections(elf: &[u8]) -> Option<Vec<(u32, &[u8])>> {
    const PROGBITS: u32 = 1;
    let (table, count) = (place(elf, 32)?, place(elf, 48)? & 0xffff);
    let mut found = Vec::new();
    for header in (0..count).map(|n| table + 40 * n) {
        let (kind, to) = (word(elf, header + 4)?, word(elf, header + 12)?);
        if kind == PROGBITS && to != 0 {
            let (from, len) = (place(elf, header + 16)?, place(elf, header + 20)?);
            found.push((to, elf.get(from..from.checked_add(len)?)?));
        }
    }
    Some(found)
}

/// The bytes of a ROM, out of its ELF file.
///
/// The headers of that file do not tell all there is to load. The first values
/// of the ROM's data and the table that says where its things are, are only in
/// sections; and the values are where the data goes, while the program copies
/// them from the ROM when it starts. Where from is in a table of its own, of
/// where each part begins, ends and comes from.
pub(crate) fn read(elf: &[u8], layout: Layout) -> Result<Vec<u8>, RomError> {
    if !elf.starts_with(b"\x7fELF\x01\x01") {
        return Err(RomError("it is no ELF file of 32 bits"));
    }
    let sections = sections(elf).ok_or(RomError("it is cut short"))?;
    let len = layout.len as usize;
    let mut rom = vec![0; len];
    for (to, bytes) in &sections {
        let at = if to.wrapping_sub(layout.code) < layout.len {
            to - layout.code
        } else if to.wrapping_sub(layout.data) < layout.len - layout.apart {
            to - layout.data + layout.apart
        } else {
            continue;
        } as usize;
        rom.get_mut(at..at + bytes.len())
            .ok_or(RomError("it is longer than the chip's"))?
            .copy_from_slice(bytes);
    }
    let (from, to) = layout.memory;
    let is_there = |at: u32| (from..=to).contains(&at);
    let mut copies = Vec::new();
    for at in (0..len.saturating_sub(12)).step_by(4) {
        let entry = [at, at + 4, at + 8].map(|at| word(&rom, at).unwrap_or(0));
        let [start, end, source] = entry;
        if start < end && is_there(start) && is_there(end) {
            let source = source.wrapping_sub(layout.code);
            if source != 0 && source < layout.len {
                copies.push((start, end, source as usize));
            }
        }
    }
    for (start, end, source) in copies {
        for (to, bytes) in &sections {
            for (at, byte) in (*to..).zip(*bytes) {
                if (start..end).contains(&at)
                    && let Some(place) = rom.get_mut(source + (at - start) as usize)
                {
                    *place = *byte;
                }
            }
        }
    }
    Ok(rom)
}
