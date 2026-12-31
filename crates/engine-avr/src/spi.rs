//! The SPI as a master: a byte goes out on MOSI while another comes in on
//! MISO, a bit at each tick of SCK.
//!
//! It knows cycles, not time, and nothing calls it per clock: it is told a
//! cycle and catches up, edge by edge. MISO is read at the edge that samples
//! it, so the chip tells it of that pin before the level it keeps changes.
//!
//! A byte written to `SPDR` in the cycle `w`, with SCK at the clock divided
//! by `n`, has its sixteen edges at `w + n/2`, `w + n`, and so on to
//! `w + 8n`. The byte that came in can be read from the last edge that
//! samples, and `SPIF` goes up at `w + 8n + 1`.
//!
//! The datasheet draws the edges and says the write starts the clock; it
//! gives no cycle for any of it. At the clock divided by two these are the
//! cycles people measured on an `ATmega32U4`, whose SPI is the same: a
//! program that reads the flag, reads the byte or writes the next one 16,
//! 17 or 18 cycles after a write finds here what they found there, and a
//! scope on a 328P shows the same 18 cycles from byte to byte. At the
//! slower rates, and with the second edge sampling, nobody seems to have
//! measured, and the same rule is taken to hold. So is it for the level of
//! MOSI between bytes: high when the first edge samples, the last bit sent
//! when the second does, which is what logic analyzers show; high before
//! the first byte, which no one shows.
//!
//! SS as an input and low takes it out of master mode for as long as it is
//! low, not only as it falls, and the byte under way is lost: the datasheet
//! says neither, and this is the reading that fits what it does say.

use protobench_contracts::state;

use crate::{Port, chip::SpiPins, cpu::Unsupported};

/// `SPCR`: the interrupt, the SPI itself, the last bit first, master, the
/// clock high between bytes, the second edge sampling, and the rate.
const SPIE: u8 = 1 << 7;
const SPE: u8 = 1 << 6;
const DORD: u8 = 1 << 5;
const MSTR: u8 = 1 << 4;
const CPOL: u8 = 1 << 3;
const CPHA: u8 = 1 << 2;
const RATE: u8 = 0x03;
/// `SPSR`: a byte is over, a byte was written over another, twice as fast.
const SPIF: u8 = 1 << 7;
const WCOL: u8 = 1 << 6;
const SPI2X: u8 = 1 << 0;

/// The two of its pins it goes by as they are, in what it keeps of them.
const SS: u8 = 1 << 0;
const MISO: u8 = 1 << 1;
/// Edges of the clock in a byte.
const EDGES: u8 = 16;
/// Cycles from the last of them to the flag.
const FLAG: u64 = 1;

/// A slave is not simulated: nothing on the bench is a master to talk to it.
const SLAVE: &str = "the SPI as a slave";
const FELL: &str = "the SPI as a slave, which it became when SS was an input and low";

/// The SPI of the `ATmega328P`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spi {
    /// `SPCR`, and `SPI2X` of `SPSR`.
    control: u8,
    double: bool,
    /// `SPIF` and `WCOL`, and those of them the program has read while they
    /// were up: touching `SPDR` then takes them down.
    flags: u8,
    seen: u8,
    /// The byte on its way out, which the one coming in pushes along.
    shift: u8,
    /// The last byte that came in whole, which is what `SPDR` reads.
    received: u8,
    /// The bit taken from MISO at the last sampling edge.
    taken: bool,
    /// The level it wants on MOSI.
    mosi: bool,
    /// Edges of the clock so far in the byte under way; `None` between bytes.
    edges: Option<u8>,
    /// The cycle that byte was written in.
    since: u64,
    /// Which of MISO and SS their input buffers read high now.
    high: u8,
}
state!(value Spi {
    control, double, flags, seen, shift, received, taken, mosi, edges,
    since, high,
});

impl Spi {
    pub(crate) fn new() -> Self {
        Self {
            control: 0,
            double: false,
            flags: 0,
            seen: 0,
            shift: 0,
            received: 0,
            taken: false,
            mosi: true,
            edges: None,
            since: 0,
            high: 0,
        }
    }

    /// As after a reset, with its pins where they are.
    pub(crate) fn restart(&mut self) {
        *self = Self {
            high: self.high,
            ..Self::new()
        };
    }

    /// Whether no byte is on its way.
    pub(crate) fn rests(&self) -> bool {
        self.edges.is_none()
    }

    pub(crate) fn is_on(&self) -> bool {
        self.is(SPE)
    }

    fn is(&self, bits: u8) -> bool {
        self.control & bits == bits
    }

    /// Half a period of SCK, in cycles.
    fn half(&self) -> u64 {
        [2, 8, 32, 64][usize::from(self.control & RATE)] >> u8::from(self.double)
    }

    /// The cycle of the `n`th edge of the byte under way, from 1.
    fn edge_at(&self, n: u8) -> u64 {
        self.since + u64::from(n) * self.half()
    }

    /// The cycle the byte under way is over in, and the flag goes up.
    fn over_at(&self) -> u64 {
        self.edge_at(EDGES) + FLAG
    }

    /// The bit that goes out next.
    fn out(&self) -> bool {
        let bit = if self.is(DORD) { 0x01 } else { 0x80 };
        self.shift & bit != 0
    }

    /// The byte pushed along by the bit that came in.
    fn pushed(&self) -> u8 {
        let bit = u8::from(self.taken);
        if self.is(DORD) {
            self.shift >> 1 | bit << 7
        } else {
            self.shift << 1 | bit
        }
    }

    /// Runs up to `cycle`. It never goes back.
    pub(crate) fn run_to(&mut self, cycle: u64) {
        while let Some(edges) = self.edges {
            if edges == EDGES {
                if self.over_at() > cycle {
                    return;
                }
                self.flags |= SPIF;
                self.edges = None;
            } else if self.edge_at(edges + 1) > cycle {
                return;
            } else {
                self.tick(edges + 1);
            }
        }
    }

    /// The `n`th edge of a byte. The odd ones leave the level SCK rests at,
    /// the even ones come back to it; one kind samples MISO and the other
    /// puts the next bit on MOSI, and `CPHA` says which is which.
    fn tick(&mut self, n: u8) {
        let leaves = n % 2 == 1;
        if leaves != self.is(CPHA) {
            self.taken = self.high & MISO != 0;
            // With the eighth bit the byte is whole, and can be read.
            if n >= EDGES - 1 {
                self.received = self.pushed();
            }
        } else if self.is(CPHA) {
            // The first bit goes out at the first edge.
            if n > 1 {
                self.shift = self.pushed();
            }
            self.mosi = self.out();
        } else {
            // The first bit was out since the write, and after the last
            // one the pin goes back up.
            self.shift = self.pushed();
            self.mosi = n == EDGES || self.out();
        }
        self.edges = Some(n);
    }

    /// As it will be at `cycle`.
    fn ahead(&self, cycle: u64) -> Self {
        let mut ahead = *self;
        ahead.run_to(cycle);
        ahead
    }

    /// `SPCR`, `SPSR` or `SPDR`, as it is at the cycle `when`.
    pub(crate) fn look(&self, which: u16, when: u64) -> u8 {
        let spi = self.ahead(when);
        match which {
            0 => spi.control,
            1 => spi.flags | u8::from(spi.double),
            _ => spi.received,
        }
    }

    /// What reading a register at the cycle `when` does besides giving its
    /// value. Answers whether a flag went down.
    pub(crate) fn read(&mut self, which: u16, when: u64) -> bool {
        self.run_to(when);
        match which {
            1 => self.seen = self.flags,
            2 => return self.touch(),
            _ => {}
        }
        false
    }

    /// `SPDR` was read or written: the flags the program has seen go down.
    fn touch(&mut self) -> bool {
        let seen = std::mem::take(&mut self.seen);
        self.flags &= !seen;
        seen != 0
    }

    /// Writes a register at the cycle `when`. `ddr` says which pins of its
    /// port are outputs.
    pub(crate) fn write(
        &mut self,
        pins: SpiPins,
        which: u16,
        value: u8,
        when: u64,
        ddr: u8,
    ) -> Result<(), Unsupported> {
        // A byte written finds another on its way if it was so a cycle
        // before.
        self.run_to(when.saturating_sub(1));
        let early = self.edges.is_some();
        // And it takes down the flags the program has seen before a byte
        // that ends in this very cycle raises its own.
        if which == 2 {
            self.touch();
        }
        self.run_to(when);
        let busy = self.edges.is_some();
        match which {
            0 => {
                // The interrupt is the only thing that can change with a
                // byte on its way: the chip does not say what the rest does.
                if busy && (self.control ^ value) & !SPIE != 0 {
                    return Err("the SPI set up again in the middle of a byte".into());
                }
                if value & (SPE | MSTR) == SPE {
                    return Err(SLAVE.into());
                }
                self.control = value;
                // With nothing on its way, the pin rests high if the first
                // edge is the one that samples.
                self.mosi |= !busy && !self.is(CPHA);
                self.held(pins, ddr, when)
            }
            1 => {
                let double = value & SPI2X != 0;
                if busy && double != self.double {
                    return Err("the SPI set up again in the middle of a byte".into());
                }
                self.double = double;
                Ok(())
            }
            _ => {
                if !self.is(SPE) {
                    // Off, it keeps the byte and sends nothing.
                    self.shift = value;
                } else if !self.is(MSTR) {
                    return Err(FELL.into());
                } else if busy {
                    // The byte on its way goes on, and this one is lost.
                    self.flags |= WCOL;
                } else {
                    // In the very cycle the flag goes up it is too early
                    // still, and yet a byte starts: of zeros, as measured.
                    let byte = if early { 0 } else { value };
                    self.flags |= u8::from(early) * WCOL;
                    (self.shift, self.since, self.edges) = (byte, when, Some(0));
                    if !self.is(CPHA) {
                        self.mosi = self.out();
                    }
                }
                Ok(())
            }
        }
    }

    /// SS, when it is an input, has to stay high for the SPI to be a master:
    /// low, it is another master taking the bus, and the chip gives way. It
    /// stops being a master, lets go of MOSI and SCK, and raises the flag.
    #[inline]
    pub(crate) fn held(&mut self, pins: SpiPins, ddr: u8, when: u64) -> Result<(), Unsupported> {
        if !self.is(SPE) || self.high & SS != 0 {
            return Ok(());
        }
        if self.is(MSTR) && ddr & pins.ss == 0 {
            self.run_to(when);
            self.control &= !MSTR;
            self.flags |= SPIF;
            self.edges = None;
        }
        // Selected as a slave, it would answer on MISO.
        if !self.is(MSTR) && ddr & pins.miso != 0 {
            return Err(FELL.into());
        }
        Ok(())
    }

    /// A pin of its port went up or down at `cycle`. Answers whether that took
    /// it out of master mode.
    pub(crate) fn pin(
        &mut self,
        pins: SpiPins,
        bit: u16,
        rising: bool,
        cycle: u64,
        ddr: u8,
    ) -> Result<bool, Unsupported> {
        match 1 << bit {
            // What was sampled up to here was the level before this one.
            pin if pin == pins.miso => {
                self.run_to(cycle);
                self.high = self.high & !MISO | (u8::from(rising) * MISO);
            }
            pin if pin == pins.ss => {
                self.run_to(cycle);
                self.high = self.high & !SS | (u8::from(rising) * SS);
                let master = self.is(SPE | MSTR);
                self.held(pins, ddr, cycle)?;
                return Ok(master && !self.is(MSTR));
            }
            // A clock from outside would shift a bit in.
            pin if pin == pins.sck && self.is(SPE) && !self.is(MSTR) && self.high & SS == 0 => {
                return Err(FELL.into());
            }
            _ => {}
        }
        Ok(false)
    }

    /// From which cycle it asks for an interrupt; `u64::MAX` if it does not.
    pub(crate) fn asks(&self) -> u64 {
        if !self.is(SPIE) {
            u64::MAX
        } else if self.flags & SPIF != 0 {
            0
        } else if self.edges.is_some() {
            self.over_at()
        } else {
            u64::MAX
        }
    }

    /// Its interrupt was served, which takes the flag down.
    pub(crate) fn served(&mut self) {
        self.flags &= !SPIF;
        self.seen &= !SPIF;
    }

    /// Takes its pins from their port at the cycle `when`. A master puts its own
    /// levels on MOSI and SCK where they are outputs, and MISO is an input
    /// whatever its `DDR` says. `shared` says a timer has MOSI too:
    /// then the pin is high when either wants it high.
    pub(crate) fn take(&self, pins: SpiPins, when: u64, port: &mut Port, shared: bool) {
        if !self.is(SPE) {
            return;
        }
        let spi = self.ahead(when);
        if !spi.is(MSTR) {
            // Given way, all four are inputs.
            port.ddr &= !(pins.ss | pins.mosi | pins.miso | pins.sck);
            return;
        }
        let mosi = spi.mosi || shared && port.port & pins.mosi != 0;
        let sck = spi.is(CPOL) != spi.edges.is_some_and(|n| n % 2 == 1);
        let outputs = port.ddr & (pins.mosi | pins.sck);
        let levels = (u8::from(mosi) * pins.mosi) | (u8::from(sck) * pins.sck);
        port.port = port.port & !outputs | levels & outputs;
        port.ddr &= !pins.miso;
    }

    /// The first cycle after `after` at which it moves SCK or MOSI;
    /// `u64::MAX` when it will not.
    pub(crate) fn moves(&self, after: u64) -> u64 {
        if self.edges.is_none() {
            return u64::MAX;
        }
        let spi = self.ahead(after);
        match spi.edges {
            Some(n) if n < EDGES => spi.edge_at(n + 1),
            _ => u64::MAX,
        }
    }
}
