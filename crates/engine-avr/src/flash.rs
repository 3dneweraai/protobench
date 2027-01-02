//! SPM: the program writing to its own flash, which is how a bootloader puts
//! another program in the chip.
//!
//! `SPMCSR` says what the next SPM does, within four cycles: put a word in a
//! buffer as long as a page, erase a page, write the buffer to a page, or let
//! the program back in the part of the flash it was writing to. Erasing and
//! writing take 4.5 ms each, the most the datasheet gives. In most of the
//! flash the program goes on meanwhile, from the last few KB, and what is
//! there can neither be run nor read until it is let in again. In those last
//! few, 4 on an `ATmega328P` and 8 on an `ATmega2560`, the processor stops until
//! it is done.
//!
//! It also makes the next LPM, when that begins within three cycles, read what
//! is not in the flash: what the chip says it is, or its fuses and lock bits.
//!
//! The datasheet does not say how many cycles SPM itself takes: here it is
//! one. What it leaves undefined stops the run.

use crate::{
    chip::{Chip, Many, kept},
    cpu::Unsupported,
};

const SPMIE: u8 = 1 << 7;
const RWWSB: u8 = 1 << 6;
const SIGRD: u8 = 1 << 5;
const RWWSRE: u8 = 1 << 4;
const BLBSET: u8 = 1 << 3;
const PGWRT: u8 = 1 << 2;
const PGERS: u8 = 1 << 1;
const SPMEN: u8 = 1 << 0;

const FILL: u8 = SPMEN;
const ERASE: u8 = PGERS | SPMEN;
const WRITE: u8 = PGWRT | SPMEN;
const OPEN: u8 = RWWSRE | SPMEN;
/// The next LPM reads the signature row, or the fuses and the lock bits.
const ROW: u8 = SIGRD | SPMEN;
const BITS: u8 = BLBSET | SPMEN;

/// Cycles SPM has to come within.
const ARMED: u64 = 4;
/// Microseconds to erase a page, and to write one.
const TIME: u64 = 4_500;

/// What an SPM does to the flash, for who holds it to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Struck<W> {
    /// Nothing to the flash itself.
    Nothing,
    /// The page that starts at this word is erased.
    Erased(usize),
    /// And written, which only takes bits down.
    Written(usize, W),
    /// The program is let back in what it was writing to.
    Opened,
}

#[derive(Debug, Clone)]
pub(crate) struct Burner<C: Chip> {
    /// What the next SPM does, and the cycle it has to be over by; zero when
    /// nothing was asked for.
    asked: u8,
    armed: u64,
    /// The cycle the page under way is done in.
    busy: u64,
    /// `RWWSB`: what it is not run from can be neither run nor read.
    closed: bool,
    /// The words put in the buffer.
    buffer: C::Page<Option<u16>>,
    /// Cycles a page takes.
    time: u64,
}
kept!(struct Burner { asked, armed, busy, closed, time } many { buffer } leaves {});

impl<C: Chip> Burner<C> {
    pub(crate) fn new(hertz: u64) -> Self {
        Self {
            asked: 0,
            armed: 0,
            busy: 0,
            closed: false,
            buffer: C::Page::each(|_| None),
            time: TIME * hertz / 1_000_000,
        }
    }

    /// Any reset.
    pub(crate) fn restart(&mut self) {
        (self.asked, self.armed, self.busy) = (0, 0, 0);
        (self.closed, self.buffer) = (false, C::Page::each(|_| None));
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed
    }

    pub(crate) fn is_busy(&self, when: u64) -> bool {
        when < self.busy
    }

    /// The cycle the page under way is done in.
    pub(crate) fn done(&self) -> u64 {
        self.busy
    }

    /// `SPMCSR` at the cycle `when`.
    pub(crate) fn read(&self, when: u64) -> u8 {
        let asked = if when < self.busy.max(self.armed) {
            self.asked
        } else {
            0
        };
        asked | if self.closed { RWWSB } else { 0 }
    }

    /// Writes `SPMCSR` at the cycle `when`.
    pub(crate) fn write(&mut self, value: u8, when: u64) -> Result<(), Unsupported> {
        if value & SPMIE != 0 {
            return Err("the interrupt of a page that was written".into());
        }
        // Under way, nothing else can be asked for.
        if self.is_busy(when) {
            return Ok(());
        }
        (self.asked, self.armed) = (0, 0);
        if value & SPMEN == 0 {
            return Ok(());
        }
        // Any other mix of them has no effect.
        let asked = value & 0x3f;
        if matches!(asked, FILL | ERASE | WRITE | OPEN | ROW | BITS) {
            (self.asked, self.armed) = (asked, when + ARMED);
        }
        Ok(())
    }

    /// Whether an LPM that begins at the cycle `when` reads what is not in the
    /// flash.
    pub(crate) fn is_aside(&self, when: u64) -> bool {
        matches!(self.asked, ROW | BITS) && when < self.armed
    }

    /// What that LPM reads, with what Z holds, in a chip whose fuses leave
    /// `boot` bytes for the bootloader: the other fuses are those of the board
    /// it comes on.
    pub(crate) fn aside(&mut self, z: usize, boot: usize) -> Result<u8, Unsupported> {
        let asked = std::mem::take(&mut self.asked);
        self.armed = 0;
        match (asked, z) {
            (ROW, 0 | 2 | 4) => Ok(C::SIGNATURE[z / 2]),
            (ROW, 1) => Err("the calibration of the chip's own clock read by the program".into()),
            // Low: a crystal, from the slowest start.
            (BITS, 0) => Ok(0xff),
            // The lock bits: SPM cannot write where the bootloader is.
            (BITS, 1) => Ok(0xcf),
            // Extended: it resets with less than 2.7 V.
            (BITS, 2) => Ok(0xfd),
            // High: written by SPI, and it starts in the bootloader, as long
            // as the two bits of BOOTSZ say.
            (BITS, 3) => {
                let most = (C::FLASH - C::RESIDENT) * 2;
                let halves = u8::try_from((most / boot).max(1).ilog2()).unwrap_or(3);
                Ok(0xd8 | halves << 1)
            }
            _ => Err("what the datasheet says nothing of, in the signature row".into()),
        }
    }

    /// SPM, over at the cycle `when`, with the address in bytes that Z holds,
    /// after `RAMPZ` where there is one, and the word in r1 and r0.
    pub(crate) fn strike(
        &mut self,
        z: usize,
        word: u16,
        when: u64,
    ) -> Result<Struck<C::Page<u16>>, Unsupported> {
        if self.is_busy(when) {
            return Err("SPM with the last page still under way".into());
        }
        let asked = if when <= self.armed { self.asked } else { 0 };
        (self.asked, self.armed) = (0, 0);
        let page = z / 2 % C::FLASH / C::PAGE * C::PAGE;
        match asked {
            FILL => {
                let place = &mut self.buffer[z / 2 % C::PAGE];
                if place.is_some() {
                    return Err("a word put twice in the buffer of a page".into());
                }
                *place = Some(word);
                Ok(Struck::Nothing)
            }
            ERASE => {
                self.begin(asked, page, when);
                Ok(Struck::Erased(page))
            }
            WRITE => {
                self.begin(asked, page, when);
                let words = std::mem::replace(&mut self.buffer, C::Page::each(|_| None));
                Ok(Struck::Written(
                    page,
                    C::Page::each(|n| words[n].unwrap_or(0xffff)),
                ))
            }
            OPEN => {
                (self.closed, self.buffer) = (false, C::Page::each(|_| None));
                Ok(Struck::Opened)
            }
            BITS => Err("the lock bits written by the program".into()),
            _ => Ok(Struck::Nothing),
        }
    }

    fn begin(&mut self, asked: u8, page: usize, when: u64) {
        (self.asked, self.busy) = (asked, when + self.time);
        self.closed |= page < C::RESIDENT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chip::M328p;

    type Burner = super::Burner<M328p>;
    const PAGE: usize = 64;

    /// 4.5 ms at 16 MHz.
    const LONG: u64 = 72_000;

    fn burner() -> Burner {
        Burner::new(16_000_000)
    }

    /// Asks for something at the cycle `when` and strikes right after it.
    fn strike(burner: &mut Burner, asked: u8, z: u16, word: u16, when: u64) -> Struck<[u16; PAGE]> {
        burner.write(asked, when).unwrap();
        burner.strike(z.into(), word, when + 1).unwrap()
    }

    #[test]
    fn a_page_is_what_was_put_in_the_buffer_and_ones_where_nothing_was() {
        let mut burner = burner();
        // The lowest bit of the address says nothing, and those above the
        // page neither: they are of the write.
        assert_eq!(strike(&mut burner, FILL, 0x0002, 1, 10), Struck::Nothing);
        assert_eq!(strike(&mut burner, FILL, 0x12ff, 2, 20), Struck::Nothing);
        let mut words = [0xffff; PAGE];
        (words[1], words[63]) = (1, 2);
        let written = strike(&mut burner, WRITE, 0x1280, 0, 30);
        assert_eq!(written, Struck::Written(0x0940, words));
        // Written, the buffer is empty again.
        let again = strike(&mut burner, WRITE, 0x1280, 0, 100_000);
        assert_eq!(again, Struck::Written(0x0940, [0xffff; PAGE]));
    }

    #[test]
    fn a_page_takes_4500_microseconds_and_closes_what_it_is_in() {
        let mut burner = burner();
        assert_eq!(
            strike(&mut burner, ERASE, 0x0080, 0, 99),
            Struck::Erased(64)
        );
        // It began at 100.
        assert_eq!(burner.read(100 + LONG - 1), RWWSB | ERASE);
        assert_eq!(burner.read(100 + LONG), RWWSB);
        // Nothing else can be asked for meanwhile, and SPM cannot run.
        burner.write(OPEN, 200).unwrap();
        assert!(burner.strike(0, 0, 201).is_err());
        assert!(burner.is_closed());
        let opened = strike(&mut burner, OPEN, 0, 0, 100 + LONG);
        assert_eq!((opened, burner.read(200_000)), (Struck::Opened, 0));
        // The last 4 KB are never closed.
        strike(&mut burner, ERASE, 0x7000, 0, 200_000);
        assert_eq!(burner.read(200_002), ERASE);
        assert!(!burner.is_closed());
    }

    #[test]
    fn spm_does_nothing_unless_it_was_asked_for_in_the_four_cycles_before() {
        let mut burner = burner();
        assert_eq!(burner.strike(0, 0, 5), Ok(Struck::Nothing));
        burner.write(ERASE, 10).unwrap();
        assert_eq!((burner.read(13), burner.read(14)), (ERASE, 0));
        assert_eq!(burner.strike(0, 0, 15), Ok(Struck::Nothing));
        burner.write(ERASE, 20).unwrap();
        assert_eq!(burner.strike(0, 0, 24), Ok(Struck::Erased(0)));
        // Two things at once are none.
        let mut burner = self::burner();
        burner.write(PGERS | PGWRT | SPMEN, 10).unwrap();
        assert_eq!(burner.strike(0, 0, 11), Ok(Struck::Nothing));
    }

    #[test]
    fn what_is_not_in_the_flash_is_read_within_three_cycles() {
        let mut burner = burner();
        assert!(!burner.is_aside(0));
        let mut read = |asked, z, boot| {
            burner.write(asked, 10).unwrap();
            assert!(burner.is_aside(10) && burner.is_aside(13) && !burner.is_aside(14));
            let read = burner.aside(z, boot);
            assert!(!burner.is_aside(11));
            read
        };
        assert_eq!(
            [0, 2, 4].map(|z| read(ROW, z, 512).unwrap()),
            [0x1e, 0x95, 0x0f]
        );
        assert!(read(ROW, 1, 512).is_err() && read(ROW, 14, 512).is_err());
        // As an Uno is fused, and a Nano.
        let fuses = [0, 1, 2, 3].map(|z| read(BITS, z, 512).unwrap());
        assert_eq!(fuses, [0xff, 0xcf, 0xfd, 0xde]);
        assert_eq!(read(BITS, 3, 2_048), Ok(0xda));
    }

    #[test]
    fn what_is_not_simulated_is_refused() {
        let mut burner = burner();
        for (value, what) in [(SPMIE, "the interrupt of a page that was written")] {
            assert_eq!(burner.write(value, 10), Err(what.to_owned()));
        }
        burner.write(BITS, 10).unwrap();
        assert!(burner.strike(1, 0, 11).is_err());
        strike(&mut burner, FILL, 4, 1, 20);
        burner.write(FILL, 30).unwrap();
        assert!(burner.strike(4, 1, 31).is_err());
    }
}
