//! The EEPROM, which the program reads at once and writes slowly.
//!
//! A write is armed with `EEMPE` and started with `EEPE` within four cycles.
//! It takes 3.4 ms, or 1.8 ms to only erase or only write, timed by an
//! oscillator of its own and so the same on any clock. `EEPE` reads as one
//! until it is over, and from then on `EE_READY` asks for as long as `EERIE`
//! lets it.

use crate::{
    chip::{Chip, Many, kept},
    cpu::Unsupported,
};

const EERE: u8 = 1 << 0;
const EEPE: u8 = 1 << 1;
const EEMPE: u8 = 1 << 2;
const EERIE: u8 = 1 << 3;
/// `EEPM1` and `EEPM0`: erase and write, erase only, write only.
const MODE: u8 = 3 << 4;

/// Cycles `EEMPE` stays up for.
const ARMED: u64 = 4;
/// Cycles the processor stops for when a write begins, and after a read.
const HALT_WRITING: u64 = 2;
const HALT_READING: u64 = 4;
/// Microseconds to erase and write, and to do either alone.
const BOTH: u64 = 3_400;
const ONE: u64 = 1_800;

#[derive(Debug, Clone)]
pub(crate) struct Eeprom<C: Chip> {
    bytes: Box<C::Eeprom>,
    /// `EEAR` and `EEDR`.
    address: u16,
    data: u8,
    /// `EEPM` and `EERIE`.
    control: u8,
    /// The cycle `EEMPE` goes down in, and the one the write under way is
    /// over in.
    armed: u64,
    busy: u64,
    /// Cycles of the clock in a second.
    hertz: u64,
}
kept!(struct Eeprom {
    address, data, control, armed, busy, hertz,
} many { bytes } leaves {});

impl<C: Chip> Eeprom<C> {
    /// Erased, as it leaves the factory.
    pub(crate) fn new(hertz: u64) -> Self {
        Self {
            bytes: Box::new(C::Eeprom::each(|_| 0xff)),
            address: 0,
            data: 0,
            control: 0,
            armed: 0,
            busy: 0,
            hertz,
        }
    }

    /// All it holds.
    pub(crate) fn bytes(&self) -> &C::Eeprom {
        &self.bytes
    }

    /// As it leaves the factory again.
    pub(crate) fn erase(&mut self) {
        self.bytes.all_mut().fill(0xff);
    }

    /// A reset: its registers start over, and what is written stays.
    pub(crate) fn restart(&mut self) {
        (self.address, self.data, self.control) = (0, 0, 0);
        (self.armed, self.busy) = (0, 0);
    }

    /// One of its registers, counted from `EECR`, at the cycle `when`.
    pub(crate) fn read(&self, which: u16, when: u64) -> u8 {
        let [low, high] = self.address.to_le_bytes();
        match which {
            0 => {
                let armed = if when < self.armed { EEMPE } else { 0 };
                let busy = if when < self.busy { EEPE } else { 0 };
                self.control | armed | busy
            }
            1 => self.data,
            2 => low,
            _ => high,
        }
    }

    /// Writes one of its registers at the cycle `when`, and answers the
    /// cycles the processor stops for after it.
    pub(crate) fn write(&mut self, which: u16, value: u8, when: u64) -> Result<u64, Unsupported> {
        let busy = when < self.busy;
        let [low, high] = self.address.to_le_bytes();
        match which {
            0 => return self.control(value, when),
            1 => self.data = value,
            // The address cannot change under a write.
            _ if busy => {}
            2 => self.address = u16::from_le_bytes([value, high]),
            _ => self.address = u16::from_le_bytes([low, value]) & C::EEPROM,
        }
        Ok(0)
    }

    /// Writes `EECR`.
    fn control(&mut self, value: u8, when: u64) -> Result<u64, Unsupported> {
        let busy = when < self.busy;
        let armed = self.armed != 0 && when <= self.armed;
        // The mode cannot change under a write either.
        let mode = if busy { self.control } else { value } & MODE;
        self.control = mode | value & EERIE;
        let at = usize::from(self.address);
        if value & EEPE != 0 && armed && !busy {
            let time = match mode >> 4 {
                0 => {
                    self.bytes[at] = self.data;
                    BOTH
                }
                1 => {
                    self.bytes[at] = 0xff;
                    ONE
                }
                // Writing can only take bits down.
                2 => {
                    self.bytes[at] &= self.data;
                    ONE
                }
                _ => return Err("an EEPROM write in a mode the chip has not (EEPM 3)".into()),
            };
            self.busy = when + time * self.hertz / 1_000_000;
            self.armed = 0;
            return Ok(HALT_WRITING);
        }
        if value & EEMPE != 0 {
            self.armed = when + ARMED;
        }
        // Nothing can be read while a write is under way.
        if value & EERE != 0 && !busy {
            self.data = self.bytes[at];
            return Ok(HALT_READING);
        }
        Ok(0)
    }

    /// From which cycle it asks for an interrupt; `u64::MAX` if it does not.
    /// Ready, it goes on asking until `EERIE` is taken down.
    pub(crate) fn asks(&self) -> u64 {
        if self.control & EERIE == 0 {
            u64::MAX
        } else {
            self.busy
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chip::M328p;

    type Eeprom = super::Eeprom<M328p>;

    const EECR: u16 = 0;
    const EEDR: u16 = 1;
    const EEARL: u16 = 2;
    const EEARH: u16 = 3;
    /// 3.4 ms and 1.8 ms at 16 MHz.
    const LONG: u64 = 54_400;
    const SHORT: u64 = 28_800;

    fn eeprom() -> Eeprom {
        Eeprom::new(16_000_000)
    }

    /// Writes `data` at `address` in the mode `mode`, from the cycle `when`,
    /// two cycles apart as `sbi` and `sbi` are.
    fn store(eeprom: &mut Eeprom, address: u16, data: u8, mode: u8, when: u64) {
        let [low, high] = address.to_le_bytes();
        eeprom.write(EEARL, low, when).unwrap();
        eeprom.write(EEARH, high, when).unwrap();
        eeprom.write(EEDR, data, when).unwrap();
        eeprom.write(EECR, mode << 4 | EEMPE, when).unwrap();
        let halt = eeprom.write(EECR, mode << 4 | EEPE, when + 2).unwrap();
        assert_eq!(halt, 2);
    }

    fn load(eeprom: &mut Eeprom, address: u16, when: u64) -> u8 {
        let [low, high] = address.to_le_bytes();
        eeprom.write(EEARL, low, when).unwrap();
        eeprom.write(EEARH, high, when).unwrap();
        assert_eq!(eeprom.write(EECR, EERE, when).unwrap(), 4);
        eeprom.read(EEDR, when)
    }

    #[test]
    fn it_starts_erased_and_reads_back_what_was_written() {
        let mut eeprom = eeprom();
        for address in [0, 1, 0x1ff, 0x3ff] {
            assert_eq!(load(&mut eeprom, address, 0), 0xff, "{address}");
        }
        store(&mut eeprom, 0x3ff, 0x5a, 0, 100);
        store(&mut eeprom, 0x012, 0xc3, 0, 100_000);
        assert_eq!(load(&mut eeprom, 0x3ff, 200_000), 0x5a);
        assert_eq!(load(&mut eeprom, 0x012, 200_000), 0xc3);
        assert_eq!(load(&mut eeprom, 0x013, 200_000), 0xff);
        // The address has ten bits.
        eeprom.write(EEARH, 0xff, 200_000).unwrap();
        assert_eq!(eeprom.read(EEARH, 200_000), 0x03);
    }

    #[test]
    fn a_write_keeps_eepe_up_for_3400_microseconds() {
        let mut eeprom = eeprom();
        store(&mut eeprom, 7, 0x11, 0, 100);
        // It began at 102.
        assert_eq!(eeprom.read(EECR, 102 + LONG - 1) & EEPE, EEPE);
        assert_eq!(eeprom.read(EECR, 102 + LONG) & EEPE, 0);
        // And half of that to only erase, or only write.
        store(&mut eeprom, 7, 0x11, 1, 200_000);
        assert_eq!(eeprom.read(EECR, 200_002 + SHORT - 1) & EEPE, EEPE);
        assert_eq!(eeprom.read(EECR, 200_002 + SHORT) & EEPE, 0);
        // On a slower clock it is as long, in fewer cycles.
        let mut slow = Eeprom::new(1_000_000);
        store(&mut slow, 7, 0x11, 0, 100);
        assert_eq!(slow.read(EECR, 102 + 3_399) & EEPE, EEPE);
        assert_eq!(slow.read(EECR, 102 + 3_400) & EEPE, 0);
    }

    #[test]
    fn eepe_does_nothing_unless_eempe_went_up_in_the_four_cycles_before() {
        let mut eeprom = eeprom();
        eeprom.write(EEDR, 0x22, 0).unwrap();
        // Not armed at all.
        assert_eq!(eeprom.write(EECR, EEPE, 10).unwrap(), 0);
        assert_eq!(eeprom.read(EECR, 11) & EEPE, 0);
        // Both at once is not armed either: it only arms.
        assert_eq!(eeprom.write(EECR, EEMPE | EEPE, 20).unwrap(), 0);
        assert_eq!(eeprom.read(EECR, 21), EEMPE);
        assert_eq!(eeprom.read(EECR, 23), EEMPE);
        assert_eq!(eeprom.read(EECR, 24), 0);
        // Five cycles later is too late, four is in time.
        eeprom.write(EECR, EEMPE, 100).unwrap();
        assert_eq!(eeprom.write(EECR, EEPE, 105).unwrap(), 0);
        assert_eq!(load(&mut eeprom, 0, 110), 0xff);
        // Reading put what was there in EEDR.
        eeprom.write(EEDR, 0x22, 200).unwrap();
        eeprom.write(EECR, EEMPE, 200).unwrap();
        assert_eq!(eeprom.write(EECR, EEPE, 204).unwrap(), 2);
        assert_eq!(load(&mut eeprom, 0, 204 + LONG), 0x22);
    }

    #[test]
    fn erasing_and_writing_apart_do_what_each_says() {
        let mut eeprom = eeprom();
        store(&mut eeprom, 5, 0xf0, 0, 0);
        // Only writing takes bits down and never up.
        store(&mut eeprom, 5, 0x3c, 2, 100_000);
        assert_eq!(load(&mut eeprom, 5, 200_000), 0x30);
        // Only erasing leaves it all ones, whatever EEDR has.
        store(&mut eeprom, 5, 0x00, 1, 300_000);
        assert_eq!(load(&mut eeprom, 5, 400_000), 0xff);
        // The fourth mode is none.
        eeprom.write(EECR, 0x30 | EEMPE, 500_000).unwrap();
        let error = eeprom.write(EECR, 0x30 | EEPE, 500_002).unwrap_err();
        assert_eq!(error, "an EEPROM write in a mode the chip has not (EEPM 3)");
    }

    #[test]
    fn under_a_write_nothing_is_read_and_the_address_stays() {
        let mut eeprom = eeprom();
        store(&mut eeprom, 9, 0x77, 0, 0);
        eeprom.write(EEARL, 3, 10).unwrap();
        assert_eq!(eeprom.read(EEARL, 10), 9);
        eeprom.write(EEDR, 0x01, 10).unwrap();
        assert_eq!(eeprom.write(EECR, EERE, 10).unwrap(), 0);
        assert_eq!(eeprom.read(EEDR, 10), 0x01);
        // Nor does another write begin.
        eeprom.write(EECR, EEMPE, 20).unwrap();
        assert_eq!(eeprom.write(EECR, EEPE, 22).unwrap(), 0);
        assert_eq!(load(&mut eeprom, 9, 100_000), 0x77);
    }

    #[test]
    fn ready_it_asks_for_as_long_as_eerie_is_up() {
        let mut eeprom = eeprom();
        assert_eq!(eeprom.asks(), u64::MAX);
        // With nothing under way it is ready, and asks at once.
        eeprom.write(EECR, EERIE, 5).unwrap();
        assert_eq!(eeprom.asks(), 0);
        eeprom.write(EECR, EERIE | EEMPE, 10).unwrap();
        eeprom.write(EECR, EERIE | EEPE, 12).unwrap();
        assert_eq!(eeprom.asks(), 12 + LONG);
        eeprom.write(EECR, 0, 20).unwrap();
        assert_eq!(eeprom.asks(), u64::MAX);
    }

    #[test]
    fn a_reset_keeps_what_was_written() {
        let mut eeprom = eeprom();
        store(&mut eeprom, 0x155, 0x99, 0, 0);
        eeprom.restart();
        assert_eq!(eeprom.read(EECR, 1), 0);
        assert_eq!(load(&mut eeprom, 0x155, 1), 0x99);
    }
}
