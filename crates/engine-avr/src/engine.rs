use std::fmt;

use protobench_contracts::{
    Capability, Clock, Descriptor, Engine, EngineError, Hertz, Input, Output, State, Stop, Time,
    Volt,
};

use crate::{
    Pads, Port, Serial,
    chip::{Chip, Many, kept},
    cpu::{Cpu, PULLED},
};

/// The furthest a program can say it goes, in bytes: the most flash a chip of
/// any family has here, for they all have their programs in this form. The
/// largest of this one has 256 KB, and the flash beside an ESP32 has 4 MB.
const FURTHEST: usize = 4 << 20;

/// Reads a program in Intel HEX, what avr-gcc and the Arduino IDE write, into
/// 16-bit words from address 0. One larger than the chip it is for is read all
/// the same, and refused when it is put in it.
pub fn parse_hex(text: &str) -> Result<Vec<u16>, HexError> {
    let mut bytes: Vec<u8> = Vec::new();
    // Where the addresses of the records count from.
    let mut base = 0;
    for (index, line) in text.lines().map(str::trim).enumerate() {
        let error = HexError { line: index + 1 };
        if line.is_empty() {
            continue;
        }
        let digits = line.strip_prefix(':').ok_or(error)?;
        let record: Option<Vec<u8>> = digits
            .as_bytes()
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
            .collect();
        let record = record.ok_or(error)?;
        let sum = record
            .iter()
            .fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        let [count, high, low, kind, data @ .., _] = &record[..] else {
            return Err(error);
        };
        if sum != 0 || data.len() != usize::from(*count) {
            return Err(error);
        }
        match kind {
            0 => {
                let at = base + usize::from(u16::from_be_bytes([*high, *low]));
                if at + data.len() > FURTHEST {
                    return Err(error);
                }
                if bytes.len() < at + data.len() {
                    bytes.resize(at + data.len(), 0xff);
                }
                bytes[at..at + data.len()].copy_from_slice(data);
            }
            1 => break,
            // A base in paragraphs of 16 bytes, or in blocks of 64 KB.
            2 | 4 => {
                let [high, low] = data else {
                    return Err(error);
                };
                let unit = if *kind == 2 { 4 } else { 16 };
                base = usize::from(u16::from_be_bytes([*high, *low])) << unit;
            }
            // Where to start, which is always the reset vector here.
            3 | 5 => {}
            _ => return Err(error),
        }
    }
    if bytes.len() % 2 == 1 {
        bytes.push(0xff);
    }
    Ok(bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect())
}

/// A program in Intel HEX that could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HexError {
    /// The line, from 1.
    pub line: usize,
}

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {} of the HEX file cannot be read", self.line)
    }
}

impl std::error::Error for HexError {}

/// The program does not fit in the flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashError {
    /// Its size, in 16-bit words.
    pub words: usize,
    /// And that of the flash.
    pub room: usize,
}

impl fmt::Display for FlashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} words do not fit in {}", self.words, self.room)
    }
}

impl std::error::Error for FlashError {}

/// A chip of the family, as [`crate::Atmega328p`] is one.
#[derive(Debug)]
pub(crate) struct Avr<C: Chip> {
    descriptor: Descriptor,
    pub(crate) clock: Clock,
    pads: Pads,
    pub(crate) cpu: Cpu<C>,
    /// Levels on the pins. An instruction sees them as they were when it began.
    levels: C::Ports<u8>,
    /// The ports as the pins outside last got them.
    shown: C::Ports<Port>,
    /// The cycle a timer next moves a pin by itself; `u64::MAX` when none
    /// will.
    edge: u64,
    /// The setup of each serial port, for whoever looks from outside, and
    /// what they were last told.
    serials: Vec<Serial>,
    told: C::Serials<u64>,
    now: Time,
}

// The processor goes aside, with its flash. What the serial ports tell outside
// is `told`.
kept!(struct Avr { edge, now } many { told, levels, shown } leaves {
    descriptor, clock, pads, cpu, serials,
});

impl<C: Chip> Avr<C> {
    /// A chip with `program` in its flash, in 16-bit words from address 0.
    pub(crate) fn new(program: &[u16], clock: Hertz, supply: Volt) -> Result<Self, FlashError> {
        if program.len() > C::FLASH {
            return Err(FlashError {
                words: program.len(),
                room: C::FLASH,
            });
        }
        let mut cpu = Cpu::new(program);
        cpu.power(supply.0, clock.0.get());
        let mut descriptor = Pads::described::<C>(C::NAME);
        descriptor.capabilities.extend([
            Capability::Adc,
            Capability::Timers,
            Capability::Pwm,
            Capability::Interrupts,
            Capability::Uart,
            Capability::I2c,
            Capability::Spi,
        ]);
        let told: C::Serials<u64> = cpu.serials();
        let serial = |setup: &u64| Serial::new(Clock::new(clock), *setup);
        Ok(Self {
            descriptor,
            clock: Clock::new(clock),
            pads: Pads::new(supply),
            serials: told.all().iter().map(serial).collect(),
            told,
            cpu,
            levels: C::Ports::each(|_| 0),
            shown: C::Ports::each(|_| Port::default()),
            edge: u64::MAX,
            now: Time::ZERO,
        })
    }

    /// The chip fused as the one of an Uno is, with a bootloader: every reset,
    /// and power coming on, starts in the last 512 bytes of the flash and not
    /// at address 0. The program it was given has to have one there.
    pub(crate) fn with_bootloader(self) -> Self {
        self.with_bootloader_of((C::FLASH - C::BOOT) * 2)
    }

    /// The same with this many bytes at the end of the flash for it.
    pub(crate) fn with_bootloader_of(mut self, bytes: usize) -> Self {
        self.fused_for(bytes);
        self.cpu.boot(bytes);
        self
    }

    /// With fuses that leave this many bytes for a bootloader, and none there.
    pub(crate) fn fused_for(&mut self, bytes: usize) {
        let sizes = [512, 1_024, 2_048, 4_096, 8_192];
        assert!(sizes.contains(&bytes) && bytes < C::FLASH, "{bytes}");
        self.cpu.keep_for_boot(bytes);
    }

    /// Pulls its pin RESET low and lets it go, now: what the button of an Uno
    /// does, and the computer at the other end of its cable. The program
    /// starts again with `EXTRF` up in `MCUSR`, which is how a bootloader
    /// knows somebody may want to talk to it; the RAM, the EEPROM and the
    /// flash keep what they held. The time the crystal is waited for, 65 ms on
    /// an Uno, is not counted.
    pub(crate) fn pull_reset(&mut self) {
        let cycle = self.clock.cycles_at(self.now).max(self.cpu.cycles);
        self.cpu.restart(cycle, PULLED);
        self.cpu.see(self.levels);
        self.tell();
        // What it was doing to its pins it no longer does, from the next
        // cycle on.
        self.edge = cycle + 1;
    }

    /// The chip's serial ports, to follow from outside the bench: how fast
    /// each is, how it makes its frames, whether it is on.
    pub(crate) fn serials(&self) -> &[Serial] {
        &self.serials
    }

    /// A port as the pins outside last got it.
    pub(crate) fn shown_port(&self, port: usize) -> Port {
        self.shown[port]
    }

    /// Tells whoever follows a serial port how it is set up, if that
    /// changed.
    fn tell(&mut self) {
        let setups = self.cpu.serials();
        for (n, setup) in setups.all().iter().enumerate() {
            if *setup != self.told[n] {
                self.told[n] = *setup;
                self.serials[n].keep(*setup);
            }
        }
    }

    /// Tells the pins what changed on them at `cycle`, if anything did. Says
    /// so too when the I²C bus stopped the run, for [`Self::told`] to tell.
    fn show(&mut self, cycle: u64, out: &mut Vec<Output>) -> bool {
        let ports = self.cpu.pads_at(cycle);
        self.edge = self.cpu.next_edge(cycle);
        self.put(ports, cycle, out)
    }

    /// The same when nothing but a port was written, and no timer or bus moves
    /// a pin at `cycle`: when one next does is as it was.
    fn show_ports(&mut self, cycle: u64, out: &mut Vec<Output>) -> bool {
        let ports = self.cpu.pads_at(cycle);
        self.put(ports, cycle, out)
    }

    fn put(&mut self, ports: C::Ports<Port>, cycle: u64, out: &mut Vec<Output>) -> bool {
        self.pads.changed::<C>(self.shown, ports, out);
        self.shown = ports;
        if out.is_empty() {
            return self.cpu.bus_stopped();
        }
        self.now = self.clock.time_of(cycle);
        true
    }

    /// Stops the run if something happened on the I²C bus that is not
    /// simulated.
    fn bus(&mut self) -> Result<(), EngineError> {
        match self.cpu.bus_failed() {
            Some(what) => Err(EngineError::Unsupported(what)),
            None => Ok(()),
        }
    }

    /// What `advance` answers when the program did not go on: it was asked to
    /// stop here, or it did something that is not simulated.
    #[cold]
    fn halted(&mut self, what: String) -> EngineError {
        if !std::mem::take(&mut self.cpu.paused) {
            return EngineError::Unsupported(what);
        }
        self.now = self.now.max(self.clock.time_of(self.cpu.cycles));
        EngineError::Paused
    }

    /// What `advance` answers after [`Self::show`] had something to tell. Kept
    /// out of its loop, which is where the time of a program goes.
    #[inline(never)]
    fn told(&mut self) -> Result<Stop, EngineError> {
        self.bus().map(|()| Stop::Output)
    }
}

impl<C: Chip> Engine for Avr<C> {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        let next = self.cpu.next_end().min(self.edge);
        (next != u64::MAX).then(|| self.clock.time_of(next))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        // In cycles from here on: no time arithmetic inside the loop.
        let last = self.clock.cycles_at(deadline);
        loop {
            // What nothing can come between runs at once.
            if self.cpu.has_seen(self.levels) {
                let ran = self.cpu.burst(last, self.edge);
                ran.map_err(EngineError::Unsupported)?;
            }
            let end = self.cpu.next_end();
            // A timer may move a pin before the instruction under way is over.
            // The instruction has not run yet, so the timers are only looked
            // at, and catch up after it.
            let first = self.edge.min(end);
            if first > last {
                self.now = deadline;
                return Ok(Stop::Deadline);
            }
            if self.edge < end {
                self.cpu.touched = true;
                if self.show(first, out) {
                    return self.told();
                }
                continue;
            }
            if let Err(what) = self.cpu.step(end) {
                return Err(self.halted(what));
            }
            self.cpu.see(self.levels);
            let ported = std::mem::take(&mut self.cpu.ported);
            if !self.cpu.touched && self.edge > end {
                if ported && self.show_ports(end, out) {
                    return self.told();
                }
                continue;
            }
            self.cpu.touched = false;
            self.cpu.settle();
            self.tell();
            if self.show(end, out) {
                return self.told();
            }
        }
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        match input {
            Input::Pin { pin, voltage } if pin.0 < C::pins() => {
                let cycle = self.clock.cycles_at(at);
                let (port, bit) = C::place(pin.0);
                let before = self.levels[port];
                self.pads.heard::<C>(&mut self.levels, pin, voltage);
                if self.levels[port] != before {
                    let rising = self.levels[port] > before;
                    let seen = self.cpu.edge(port, bit, rising, cycle);
                    seen.map_err(EngineError::Unsupported)?;
                    // What that makes the chip do to its pins, it does in the
                    // next cycle.
                    if self.cpu.touched {
                        self.edge = self.edge.min(cycle + 1);
                    }
                    // A wire of the bus may be what it waited for.
                    self.edge = self.edge.min(self.cpu.bus_next());
                    self.bus()?;
                }
                self.cpu.doze(cycle);
                // A pin nothing holds keeps what was on it.
                if let Some(volts) = voltage {
                    self.cpu.volt(cycle, (port, bit), volts.0);
                }
                // Otherwise the instruction has begun, and the next one sees it.
                if cycle <= self.cpu.cycles {
                    self.cpu.see(self.levels);
                }
                Ok(())
            }
            Input::Pin { pin, voltage } if let Some(input) = C::alone(pin.0) => {
                let cycle = self.clock.cycles_at(at);
                self.cpu.doze(cycle);
                if let Some(volts) = voltage {
                    self.cpu.volt_in(cycle, Some(input.into()), None, volts.0);
                }
                Ok(())
            }
            other => Err(EngineError::Unsupported(format!("{other:?}"))),
        }
    }

    fn reset(&mut self) {
        self.cpu.reset();
        self.tell();
        self.levels = C::Ports::each(|_| 0);
        self.shown = C::Ports::each(|_| Port::default());
        self.edge = u64::MAX;
        self.now = Time::ZERO;
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        State::save(self, to);
        self.cpu.snapshot(to);
        Ok(())
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        State::restore(self, from)?;
        self.cpu.rewind(from)?;
        for (serial, told) in self.serials.iter().zip(self.told.all()) {
            serial.keep(*told);
        }
        Ok(())
    }
}
