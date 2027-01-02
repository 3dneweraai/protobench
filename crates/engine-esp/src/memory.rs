//! The memory a processor sees: the ROM, what is written, and the flash
//! through its cache.

use std::ops::Range;

use protobench_contracts::{State, Unfit};

/// Bytes of a page of the table, and how many pages the addresses of memory
/// make: those of `0x3000_0000` to `0x5fff_ffff`.
const PAGE: u32 = 0x2000;
const FIRST: u32 = 0x3000_0000;
const PAGES: usize = 0x3000_0000 / PAGE as usize;
/// Nothing is there. Any address in the page it would be of is past the end.
const NOTHING: u32 = 0xff00_0000;
/// Bytes that are noticed together when code among them is written.
const LINE: usize = 256;
/// Bytes of the flash that are kept together.
const SECTOR: usize = 0x1000;

/// All of the memory one after the other, and a table of what is where.
pub(crate) struct Memory {
    bytes: Vec<u8>,
    /// Where each page is in `bytes`.
    pages: Vec<u32>,
    /// Whether code was run from each line.
    is_run: Vec<bool>,
    was_run: bool,
    /// What can be written, and the flash, in `bytes`.
    written: Range<usize>,
    flash: Range<usize>,
    /// The sectors of the flash that are not as they first were, and the
    /// flash as it was.
    changed: Vec<bool>,
    first: Vec<u8>,
}

impl std::fmt::Debug for Memory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Memory").finish_non_exhaustive()
    }
}

/// The flash is kept as what changed in it: the rest is where it came from.
/// The table goes with who maps the flash.
impl State for Memory {
    fn save(&self, to: &mut Vec<u8>) {
        to.extend_from_slice(&self.bytes[self.written.clone()]);
        self.changed[..].save(to);
        for (sector, _) in self.changed.iter().enumerate().filter(|one| *one.1) {
            to.extend_from_slice(&self.bytes[self.sector(sector)]);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        fn fill(place: &mut [u8], from: &mut &[u8]) -> Result<(), Unfit> {
            let (bytes, rest) = from.split_at_checked(place.len()).ok_or(Unfit)?;
            place.copy_from_slice(bytes);
            *from = rest;
            Ok(())
        }
        fill(&mut self.bytes[self.written.clone()], from)?;
        let was = self.changed.clone();
        self.changed[..].restore(from)?;
        for (sector, was) in was.into_iter().enumerate() {
            let place = self.sector(sector);
            if self.changed[sector] {
                fill(&mut self.bytes[place], from)?;
            } else if was {
                let first = &self.first[sector * SECTOR..][..SECTOR];
                self.bytes[place].copy_from_slice(first);
            }
        }
        self.was_run = true;
        Ok(())
    }
}

impl Memory {
    /// The ROM, `len` bytes that can be written, and the flash. The length of
    /// each is a whole number of pages.
    pub(crate) fn new(rom: &[u8], len: usize, flash: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(rom.len() + len + flash.len());
        bytes.extend_from_slice(rom);
        bytes.resize(rom.len() + len, 0);
        let written = rom.len()..bytes.len();
        bytes.extend_from_slice(flash);
        let flash_at = written.end..bytes.len();
        Self {
            pages: vec![NOTHING; PAGES],
            is_run: vec![false; bytes.len() / LINE],
            was_run: false,
            written,
            changed: vec![false; flash.len() / SECTOR],
            first: flash.to_vec(),
            flash: flash_at,
            bytes,
        }
    }

    fn sector(&self, sector: usize) -> Range<usize> {
        let from = self.flash.start + sector * SECTOR;
        from..from + SECTOR
    }

    /// `len` bytes from the address `at` on are those from `from` on.
    pub(crate) fn map(&mut self, at: u32, len: u32, from: usize) {
        for n in 0..len / PAGE {
            let to = from + (n * PAGE) as usize;
            self.point(at + n * PAGE, u32::try_from(to).unwrap_or(NOTHING));
        }
    }

    /// Where what can be written begins among all the bytes.
    pub(crate) const fn written(&self) -> usize {
        self.written.start
    }

    /// `len` bytes from `at` on are those of the flash from `from` on, or
    /// nothing.
    pub(crate) fn show(&mut self, at: u32, len: u32, from: Option<usize>) {
        for n in 0..len / PAGE {
            let to = from
                .map(|from| self.flash.start + from + (n * PAGE) as usize)
                .filter(|to| *to < self.flash.end)
                .and_then(|to| u32::try_from(to).ok());
            self.point(at + n * PAGE, to.unwrap_or(NOTHING));
        }
    }

    fn point(&mut self, at: u32, to: u32) {
        // An instruction may have begun at the end of the page before.
        let before = self.place(at.wrapping_sub(1)) / LINE;
        let is_run = self.is_run.get(before).copied().unwrap_or(false);
        let page = &mut self.pages[((at - FIRST) / PAGE) as usize];
        if *page != to {
            // Code may have been run there, as something else.
            self.was_run |= *page != NOTHING || is_run;
            *page = to;
        }
    }

    /// Where the byte at an address is; past the end for nothing.
    #[inline]
    fn place(&self, at: u32) -> usize {
        let page = at.wrapping_sub(FIRST) / PAGE;
        let page = self.pages.get(page as usize).copied().unwrap_or(NOTHING);
        (page + at % PAGE) as usize
    }

    #[inline]
    pub(crate) fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        if at % PAGE > PAGE - N as u32 {
            return self.across(at);
        }
        self.bytes.get(self.place(at)..)?.first_chunk().copied()
    }

    #[cold]
    fn across<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        for (n, byte) in bytes.iter_mut().enumerate() {
            *byte = *self.bytes.get(self.place(at.wrapping_add(n as u32)))?;
        }
        Some(bytes)
    }

    /// Writes where it can be written and no code was run from.
    #[inline]
    pub(crate) fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool {
        let to = self.place(at);
        if at % PAGE > PAGE - N as u32
            || to < self.written.start
            || to >= self.written.end
            || self.is_run[to / LINE]
            || self.is_run[(to + N - 1) / LINE]
        {
            return false;
        }
        match self.bytes.get_mut(to..).and_then(<[u8]>::first_chunk_mut) {
            Some(place) => {
                *place = bytes;
                true
            }
            None => false,
        }
    }

    /// Writes over code, or across pages; `false` where nothing is written.
    pub(crate) fn write(&mut self, at: u32, bytes: &[u8]) -> bool {
        for (n, byte) in bytes.iter().enumerate() {
            let to = self.place(at.wrapping_add(n as u32));
            if !self.written.contains(&to) {
                return false;
            }
            self.was_run |= self.is_run[to / LINE] && self.bytes[to] != *byte;
            self.bytes[to] = *byte;
        }
        true
    }

    /// The bytes of the flash, to be read or written by its controller.
    pub(crate) fn flash(&mut self) -> &mut [u8] {
        &mut self.bytes[self.flash.clone()]
    }

    /// Those of the flash in `range` are others.
    pub(crate) fn flash_changed(&mut self, range: Range<usize>) {
        self.changed[range.start / SECTOR..range.end.div_ceil(SECTOR)].fill(true);
        let lines = &self.is_run[(self.flash.start + range.start) / LINE..];
        self.was_run |= lines[..(range.end - range.start).div_ceil(LINE)].contains(&true);
    }

    /// Code is run from there.
    pub(crate) fn runs(&mut self, from: u32, to: u32) {
        for at in (from..to).step_by(2) {
            let place = self.place(at);
            if let Some(line) = self.is_run.get_mut(place / LINE) {
                *line = true;
            }
        }
    }

    /// Whether code that was run is another, once. Nothing counts as run
    /// after that until it is again.
    pub(crate) fn rewritten(&mut self) -> bool {
        let was = std::mem::take(&mut self.was_run);
        if was {
            self.is_run.fill(false);
        }
        was
    }

    /// Whether [`Memory::rewritten`] would say so.
    pub(crate) const fn is_rewritten(&self) -> bool {
        self.was_run
    }

    /// As when power comes, but for the flash and for the last `kept` bytes of
    /// what can be written.
    pub(crate) fn clear(&mut self, kept: usize) {
        let written = self.written.start..self.written.end - kept;
        self.bytes[written].fill(0);
        self.was_run = true;
    }

    /// The flash as it first was.
    pub(crate) fn first_flash(&mut self) {
        for sector in 0..self.changed.len() {
            if std::mem::take(&mut self.changed[sector]) {
                let place = self.sector(sector);
                self.bytes[place].copy_from_slice(&self.first[sector * SECTOR..][..SECTOR]);
            }
        }
        self.was_run = true;
    }
}
