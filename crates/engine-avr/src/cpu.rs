//! Registers, memory, the program counter and the ports. Knows cycles, not time.

use protobench_contracts::{State, Unfit, Value, state};

use crate::{
    Port,
    adc::{ADEN, Analog, Converter, Source},
    burst::{Watch, countdowns},
    comparator::Comparator,
    diary::Diary,
    eeprom::Eeprom,
    flash::{BOOT, Burner, PAGE, RESIDENT, Struck},
    names,
    op::{Imm, Mode, One, Op, Two, decode, is_long},
    spi::Spi,
    timer::{ICF, OCF, TOV, Timer},
    twi::Twi,
    uart::Uart,
    uses::Uses,
    watchdog::Watchdog,
};

/// Flash of the `ATmega328P`, in 16-bit words.
pub(crate) const FLASH_WORDS: usize = 16 * 1024;
/// Registers, I/O and 2 KB of RAM share one address space.
pub(crate) const DATA: usize = 0x900;
/// Where the I/O that IN and OUT reach starts in it.
pub(crate) const IO: u16 = 0x20;
/// Where the RAM starts in it.
pub(crate) const RAM: u16 = 0x100;

/// PINB, DDRB, PORTB, then the same for C and D.
pub(crate) const PORTS: u16 = IO + 0x03;
pub(crate) const PORTS_END: u16 = PORTS + 9;
const PINB: u16 = PORTS;
const PINC: u16 = PORTS + 3;
const PIND: u16 = PORTS + 6;
/// TIFR0, TIFR1 and TIFR2.
pub(crate) const TIFR: u16 = 0x35;
pub(crate) const TIFR_END: u16 = TIFR + 2;
const PCIFR: u16 = 0x3b;
const EIFR: u16 = 0x3c;
pub(crate) const EIMSK: u16 = 0x3d;
/// EECR, EEDR, EEARL and EEARH.
pub(crate) const EEPROM: u16 = 0x3f;
pub(crate) const EEPROM_END: u16 = EEPROM + 3;
const GTCCR: u16 = 0x43;
/// TCCR0A, TCCR0B, TCNT0, OCR0A and OCR0B.
const TIMER0: u16 = 0x44;
const TIMER0_END: u16 = TIMER0 + 4;
/// SPCR, SPSR and SPDR.
pub(crate) const SPI: u16 = 0x4c;
const SPI_END: u16 = SPI + 2;
const ACSR: u16 = 0x50;
const SMCR: u16 = 0x53;
const MCUSR: u16 = 0x54;
const MCUCR: u16 = 0x55;
const SPMCSR: u16 = 0x57;
const WDTCSR: u16 = 0x60;
pub(crate) const PCICR: u16 = 0x68;
pub(crate) const EICRA: u16 = 0x69;
/// PCMSK0, PCMSK1 and PCMSK2.
pub(crate) const PCMSK: u16 = 0x6b;
pub(crate) const PCMSK_END: u16 = PCMSK + 2;
/// TIMSK0, TIMSK1 and TIMSK2.
pub(crate) const TIMSK: u16 = 0x6e;
pub(crate) const TIMSK_END: u16 = TIMSK + 2;
const ADCL: u16 = 0x78;
pub(crate) const ADCSRA: u16 = 0x7a;
pub(crate) const ADCSRB: u16 = 0x7b;
pub(crate) const ADMUX: u16 = 0x7c;
/// Only turn input buffers off, to save power.
const DIDR0: u16 = 0x7e;
const DIDR1: u16 = 0x7f;
/// Turns off what is not used, to save power.
const PRR: u16 = 0x64;
/// TCCR1A, TCCR1B and TCCR1C, a gap, then TCNT1, ICR1, OCR1A and OCR1B, each
/// with its low byte first.
const TIMER1: u16 = 0x80;
const TIMER1_END: u16 = TIMER1 + 11;
/// The same five as timer 0.
const TIMER2: u16 = 0xb0;
const TIMER2_END: u16 = TIMER2 + 4;
const ASSR: u16 = 0xb6;
/// UCSR0A, UCSR0B and UCSR0C, a gap, then UBRR0L, UBRR0H and UDR0.
pub(crate) const SERIAL: u16 = 0xc0;
const SERIAL_END: u16 = SERIAL + 6;
const SERIAL_GAP: u16 = SERIAL + 3;
/// TWBR, TWSR, TWAR, TWDR, TWCR and TWAMR.
pub(crate) const TWI: u16 = 0xb8;
pub(crate) const TWI_END: u16 = TWI + 5;
pub(crate) const GPIOR0: u16 = IO + 0x1e;
pub(crate) const GPIOR1: u16 = IO + 0x2a;
pub(crate) const GPIOR2: u16 = IO + 0x2b;
pub(crate) const SPL: u16 = IO + 0x3d;
pub(crate) const SPH: u16 = IO + 0x3e;
pub(crate) const SREG: u16 = IO + 0x3f;

/// `PRTIM2`, `PRTIM0` and `PRTIM1`, which stop a timer.
const TIMERS_OFF: u8 = 1 << 6 | 1 << 5 | 1 << 3;
/// `PRUSART0`, which stops the serial port.
const SERIAL_OFF: u8 = 1 << 1;
/// `PRTWI`, which stops the two-wire interface.
const TWI_OFF: u8 = 1 << 7;
/// `PRSPI`, which stops the SPI.
const SPI_OFF: u8 = 1 << 2;
/// `PRADC`, which stops the converter.
const CONVERTER_OFF: u8 = 1 << 0;
/// Cycles from a pin that changes to its flag: the way there is a latch, a
/// synchronizer and two flip-flops (figure 12-1).
const SEEN: u64 = 3;
/// `TSM`, which holds the prescalers at zero.
const HELD: u8 = 1 << 7;
/// `SE`, without which SLEEP does nothing.
const SLEEP_ENABLED: u8 = 1 << 0;
/// `PORF`, `EXTRF` and `WDRF`, in `MCUSR`: power came on, the pin RESET was
/// pulled low, the watchdog reset the chip.
const POWERED: u8 = 1 << 0;
pub(crate) const PULLED: u8 = 1 << 1;
const BITTEN: u8 = 1 << 3;
/// `PUD`, in `MCUCR`, which turns every pull-up off, and `IVSEL`, which
/// moves the vectors to the boot section. Its other bits only save power.
const NO_PULL_UPS: u8 = 1 << 4;
const VECTORS_MOVED: u8 = 1 << 1;
/// What it keeps of `MCUCR`: `BODS`, `BODSE` and `PUD`.
const MCUCR_KEPT: u8 = 0x70;
/// BREAK, which stops the chip for a debugger.
const BREAK: u16 = 0x9598;

/// Cycles it takes to get to an interrupt's vector: the program counter goes
/// on the stack on the way.
const ENTRY: u64 = 4;
/// And four more to wake up first.
const WAKING: u64 = 8;
/// A reset by the watchdog lasts one.
const RESET: u64 = 1;
/// Cycles the crystal of an Uno takes to be steady again, which the chip
/// waits for before it goes on after power-down or power-save: what its
/// fuses ask for, 16 384. In standby the crystal never stopped, and it is 6.
const STARTING: u64 = 16_384;
const STANDING_BY: u64 = 6;

/// How it sleeps: `SM` of `SMCR`.
const IDLE: u8 = 0;
const QUIET: u8 = 1;
const POWER_DOWN: u8 = 2;
const POWER_SAVE: u8 = 3;
const STANDBY: u8 = 6;
const EXTENDED_STANDBY: u8 = 7;

/// The inputs of the comparator, `AIN0` and `AIN1`, are PD6 and PD7; and the
/// pins timers 0 and 1 count the edges of, `T0` and `T1`, are PD4 and PD5.
const COUNTED: [u16; 2] = [4, 5];

/// The pins `OCnA` and `OCnB` of each timer: a port, B, C or D, and a bit.
const OUTPUTS: [[(usize, u8); 2]; 3] = [[(2, 6), (2, 5)], [(0, 1), (0, 2)], [(0, 3), (2, 3)]];

/// What asked for an interrupt, to take the request back when it is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// `INT0` or `INT1`.
    Outside(u8),
    /// A pin of port B, C or D that changed.
    Change(u8),
    /// A timer and its flag.
    Timer(usize, u8),
    /// The serial port and its flag.
    Serial(u8),
    Spi,
    Converter,
    /// The two-wire interface, which goes on asking until its flag is
    /// written down.
    Bus,
    Watchdog,
    /// The EEPROM, which goes on asking for as long as it is ready.
    Eeprom,
    Comparator,
}

const C: u8 = 1 << 0;
const Z: u8 = 1 << 1;
const N: u8 = 1 << 2;
const V: u8 = 1 << 3;
const S: u8 = 1 << 4;
const H: u8 = 1 << 5;
const T: u8 = 1 << 6;
pub(crate) const I: u8 = 1 << 7;

/// Something the program did that is not simulated.
pub(crate) type Unsupported = String;

// Four things that are so or not, and none says anything of another.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub(crate) struct Cpu {
    flash: Vec<u16>,
    /// The same, decoded once: decoding is most of what an instruction costs.
    pub(crate) ops: Vec<Option<Op>>,
    /// The loops that only count down, by the instruction that ends them.
    pub(crate) countdowns: Vec<u8>,
    /// What was in it at first, once the program has written to it.
    given: Option<Vec<u16>>,
    burner: Burner,
    /// The word any reset starts at: the bootloader's, if it was told there
    /// is one.
    first: usize,
    pub(crate) data: Box<[u8; DATA]>,
    pub(crate) sreg: u8,
    pub(crate) sp: u16,
    pub(crate) pc: usize,
    pub(crate) cycles: u64,
    /// The cycle what it is doing ends in. It writes to the I/O there, and
    /// reads it a cycle before.
    pub(crate) when: u64,
    /// Ports B, C and D.
    pub(crate) ports: [Port; 3],
    /// What their input buffers read.
    pub(crate) pins: [u8; 3],
    /// The voltages the converter and the comparator see, and the supply.
    analog: Analog,
    pub(crate) converter: Converter,
    comparator: Comparator,
    eeprom: Eeprom,
    watchdog: Watchdog,
    /// `MCUSR`: why it last started.
    cause: u8,
    pub(crate) timers: [Timer; 3],
    pub(crate) uart: Uart,
    twi: Twi,
    spi: Spi,
    /// The high byte of a 16-bit register of timer 1, on its way in or out.
    temp: u8,
    /// `EIFR`, and the flags of `PCIFR`.
    outside: u8,
    changed: [Changed; 3],
    /// Pins that went up or down since the program last saw them, and the
    /// count timer 1 had when its pin did.
    rose: [u8; 3],
    fell: [u8; 3],
    caught: Option<u16>,
    /// From which cycle something enabled asks for an interrupt, or the
    /// watchdog resets the chip; `u64::MAX` when nothing will.
    pub(crate) wake: u64,
    /// From which cycle the watchdog resets it, which needs no interrupts
    /// let in.
    pub(crate) bite: u64,
    /// The instruction after the one that lets interrupts in runs first.
    pub(crate) held: bool,
    /// After SLEEP, until an interrupt; or stopped for a few cycles by the
    /// EEPROM, until `nap`.
    pub(crate) asleep: bool,
    /// How deep it sleeps, the cycle it began to wake in, and the cycle a
    /// stop by the EEPROM is over in; zero when there is none.
    depth: u8,
    roused: Option<u64>,
    nap: u64,
    /// Something `wake` depends on was written.
    pub(crate) stale: bool,
    /// Something the pins depend on was written.
    pub(crate) touched: bool,
    /// A port was written, which moves pins and changes nothing of when
    /// something else does.
    pub(crate) ported: bool,
    /// Where a debugger stops the program, in words. What `ops` holds there
    /// is taken out, so that a program with nowhere to stop pays nothing.
    stops: Vec<usize>,
    /// The cycle it last stopped in, or was told not to stop in: going on
    /// from there, it does the instruction it stopped before.
    passed: u64,
    /// What a debugger looks for in what it does, if anything.
    pub(crate) diary: Option<Box<Diary>>,
    /// Whether it is such a stop that ended the run.
    pub(crate) paused: bool,
    /// The lowest the stack pointer was when something was put on the stack.
    pub(crate) deepest: u16,
    /// The loop it may be going around in.
    pub(crate) watch: Watch,
    /// What the program did with the pins.
    pub(crate) uses: Uses,
    /// Never in bursts, for a test to compare with.
    #[cfg(test)]
    pub(crate) is_slow: bool,
}
// What the flash holds goes aside, see `snapshot`. Where a debugger stops is
// no part of what the chip is at.
state!(struct Cpu {
    burner, data, sreg, sp, pc, cycles, when, ports, pins, analog, converter,
    comparator, eeprom, watchdog, cause, timers, uart, twi, spi, temp, outside,
    changed, rose, fell, caught, wake, bite, held, asleep, depth, roused, nap,
    stale, touched, ported, deepest, watch, uses,
} leaves {
    flash, ops, countdowns, given, first, stops, passed, paused, diary,
    #[cfg(test)] is_slow,
});

fn flag(on: bool, mask: u8) -> u8 {
    u8::from(on) * mask
}

/// N, V, Z and S of an 8-bit result.
fn sign(result: u8, overflow: bool) -> u8 {
    let negative = result & 0x80 != 0;
    flag(result == 0, Z) | flag(negative, N) | flag(overflow, V) | flag(negative != overflow, S)
}

/// A flag of `PCIFR`, which goes up a few cycles after a pin changes: when it
/// first does, `u64::MAX` when it is down, and when it last does. Of pins that
/// change in the few cycles in between, only the last can bring it up again
/// after it is taken down.
#[derive(Debug, Clone, Copy)]
struct Changed {
    first: u64,
    last: u64,
}
state!(value Changed { first, last });

impl Changed {
    const NOT: Self = Self {
        first: u64::MAX,
        last: 0,
    };

    fn raise(&mut self, cycle: u64) {
        (self.first, self.last) = (self.first.min(cycle), cycle);
    }

    /// Taken down at `cycle`.
    fn lower(&mut self, cycle: u64) {
        if self.last > cycle {
            self.first = self.last;
        } else {
            *self = Self::NOT;
        }
    }
}

impl Cpu {
    /// `program` fits in the flash; the rest of it stays erased.
    pub(crate) fn new(program: &[u16]) -> Self {
        let mut flash = vec![0xffff; FLASH_WORDS];
        flash[..program.len()].copy_from_slice(program);
        let after = |at: usize| flash[(at + 1) % FLASH_WORDS];
        let ops: Vec<_> = (0..FLASH_WORDS)
            .map(|at| decode(flash[at], after(at)))
            .collect();
        let mut cpu = Self {
            flash,
            given: None,
            burner: Burner::new(16_000_000),
            first: 0,
            countdowns: countdowns(&ops),
            ops,
            data: Box::new([0; DATA]),
            sreg: 0,
            sp: 0,
            pc: 0,
            cycles: 0,
            ports: [Port::default(); 3],
            pins: [0; 3],
            analog: Analog::new(5.0),
            converter: Converter::new(),
            comparator: Comparator::new(),
            eeprom: Eeprom::new(16_000_000),
            watchdog: Watchdog::new(16_000_000),
            cause: POWERED,
            timers: [0, 1, 2].map(Timer::new),
            uart: Uart::new(),
            twi: Twi::new(),
            spi: Spi::new(),
            temp: 0,
            outside: 0,
            changed: [Changed::NOT; 3],
            rose: [0; 3],
            fell: [0; 3],
            caught: None,
            wake: u64::MAX,
            bite: u64::MAX,
            held: false,
            asleep: false,
            depth: IDLE,
            roused: None,
            nap: 0,
            stale: false,
            touched: false,
            ported: false,
            when: 0,
            stops: Vec::new(),
            diary: None,
            passed: u64::MAX,
            paused: false,
            deepest: 0x8ff,
            watch: Watch::NEW,
            uses: Uses::default(),
            #[cfg(test)]
            is_slow: false,
        };
        cpu.reset();
        cpu
    }

    /// The supply, and the cycles of its clock in a second, which what
    /// keeps time by itself goes by: the EEPROM and the watchdog.
    pub(crate) fn power(&mut self, supply: f64, hertz: u64) {
        self.analog.supply = supply;
        self.eeprom = Eeprom::new(hertz);
        self.watchdog = Watchdog::new(hertz);
        self.burner = Burner::new(hertz);
    }

    /// Every reset starts in the boot section from now on, and so does the
    /// program, which has not begun.
    pub(crate) fn boot(&mut self) {
        (self.first, self.pc) = (BOOT, BOOT);
    }

    /// Power comes on: nothing is left of what was before, the EEPROM is as it
    /// left the factory, and the flash has the program it was given.
    pub(crate) fn reset(&mut self) {
        if let Some(given) = self.given.take() {
            self.flash = given;
            self.learn();
        }
        self.data.fill(0);
        self.cycles = 0;
        self.pins = [0; 3];
        self.analog = Analog::new(self.analog.supply);
        self.eeprom.erase();
        self.uart = Uart::new();
        self.twi = Twi::new();
        self.spi = Spi::new();
        (self.rose, self.fell) = ([0; 3], [0; 3]);
        self.start(0);
        self.watchdog.restart(0, false);
        self.comparator = Comparator::new();
        self.cause = POWERED;
        self.uses = Uses::default();
        (self.stale, self.touched, self.ported) = (false, false, false);
        (self.passed, self.paused, self.deepest) = (u64::MAX, false, self.sp);
    }

    /// Its state, with the flash only when the program wrote to it: the one it
    /// was given is there anyway.
    pub(crate) fn snapshot(&self, to: &mut Vec<u8>) {
        self.given.is_some().to_state(to);
        if self.given.is_some() {
            self.flash.to_state(to);
        }
        self.save(to);
    }

    /// Goes to a state [`Self::snapshot`] gave, of a chip with the same
    /// program. The debugger goes on stopping where it did.
    pub(crate) fn rewind(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        let written = Option::<Vec<u16>>::from_state(from)?;
        self.restore(from)?;
        if self.pc >= FLASH_WORDS {
            return Err(Unfit);
        }
        match written {
            Some(flash) if flash.len() == FLASH_WORDS => {
                let before = std::mem::replace(&mut self.flash, flash);
                self.given.get_or_insert(before);
                self.learn();
            }
            Some(_) => return Err(Unfit),
            None => {
                if let Some(given) = self.given.take() {
                    self.flash = given;
                    self.learn();
                }
            }
        }
        (self.passed, self.paused) = (u64::MAX, false);
        Ok(())
    }

    /// What any reset does, at `cycle`: the program starts again, and every
    /// register of the I/O is as the datasheet says it starts.
    fn start(&mut self, cycle: u64) {
        self.data[usize::from(IO)..usize::from(RAM)].fill(0);
        self.sreg = 0;
        // The stack starts at the end of the RAM.
        self.sp = 0x8ff;
        self.pc = self.first;
        let was_closed = self.burner.is_closed();
        self.burner.restart();
        if was_closed {
            self.learn();
        }
        self.ports = [Port::default(); 3];
        self.converter = Converter::new();
        self.timers = [0, 1, 2].map(|n| Timer::starting(n, cycle));
        self.eeprom.restart();
        (self.temp, self.outside, self.changed) = (0, 0, [Changed::NOT; 3]);
        self.caught = None;
        (self.wake, self.bite, self.when) = (u64::MAX, u64::MAX, cycle);
        (self.held, self.asleep) = (false, false);
        (self.depth, self.roused, self.nap) = (IDLE, None, 0);
    }

    /// The watchdog resets the chip, or its pin does, in the cycle that ends
    /// at `end`: `cause` is the bit of `MCUSR` that says which. The registers,
    /// the RAM, the EEPROM and the flash keep what they held. After the
    /// watchdog's it stays on, at its shortest.
    #[cold]
    pub(crate) fn restart(&mut self, end: u64, cause: u8) {
        self.start(end);
        self.cycles = end;
        // The pins outside are where they were.
        self.uart.restart(end);
        self.twi.restart();
        self.spi.restart();
        (self.rose, self.fell) = ([0; 3], [0; 3]);
        self.cause |= cause;
        self.watchdog.restart(end, cause == BITTEN);
        self.comparator = Comparator::new();
        self.compare(end);
        self.touched = true;
        self.refresh();
    }

    pub(crate) fn reg(&self, r: u8) -> u8 {
        self.data[usize::from(r & 31)]
    }

    pub(crate) fn set(&mut self, r: u8, value: u8) {
        self.data[usize::from(r & 31)] = value;
    }

    pub(crate) fn pair(&self, low: u8) -> u16 {
        u16::from_le_bytes([self.reg(low), self.reg(low + 1)])
    }

    fn set_pair(&mut self, low: u8, value: u16) {
        let [a, b] = value.to_le_bytes();
        self.set(low, a);
        self.set(low + 1, b);
    }

    /// Replaces the flags in `mask`.
    fn flags(&mut self, mask: u8, value: u8) {
        self.sreg = self.sreg & !mask | value;
    }

    /// The timer a register belongs to, if it is one whose answer depends on
    /// how far the timer has counted.
    pub(crate) fn timer_of(at: u16) -> Option<usize> {
        Some(usize::from(match at {
            TIFR..=TIFR_END => at - TIFR,
            TIMER0..=TIMER0_END => 0,
            TIMER1..=TIMER1_END => 1,
            TIMER2..=TIMER2_END => 2,
            _ => return None,
        }))
    }

    /// Reads for the instruction under way, in its last cycle.
    pub(crate) fn read(&mut self, at: u16) -> Result<u8, Unsupported> {
        if !(IO..RAM).contains(&at) {
            return match self.data.get(usize::from(at)) {
                Some(value) => Ok(*value),
                None => Err(format!("read past the RAM, at {at:#06x}")),
            };
        }
        let when = self.when - 1;
        match at {
            PINB | PINC | PIND => self.look_at(usize::from(at - PORTS) / 3),
            ACSR => self.uses.compared = true,
            _ => {}
        }
        // The timer catches up, so the next look at it is from close by.
        if let Some(n) = Self::timer_of(at) {
            self.timers[n].run_to(when);
        }
        // Reading the SPI is part of how its flags go down.
        if (SPI..=SPI_END).contains(&at) {
            self.stale |= self.spi.read(at - SPI, when);
        }
        // The low byte of a 16-bit register takes the high one along, so the
        // two halves are of the same instant.
        match at.wrapping_sub(TIMER1) {
            4 => self.temp = self.timers[1].count().to_le_bytes()[1],
            6 => self.temp = self.timers[1].capture().to_le_bytes()[1],
            _ => {}
        }
        // The converter catches up, and its low byte holds the number still
        // until the high one is read.
        if (ADCL..=ADMUX).contains(&at) {
            self.converter.run_to(when, &self.analog);
            self.converter.read(at - ADCL);
        }
        if (SERIAL..=SERIAL_END).contains(&at) && at != SERIAL_GAP {
            // Reading the data takes it out, and may take a request back.
            self.stale |= at == SERIAL_END;
            return Ok(self.uart.read(at - SERIAL, when));
        }
        self.peek(at, when)
    }

    /// What a register holds at the cycle `when`, changing nothing.
    pub(crate) fn peek(&self, at: u16, when: u64) -> Result<u8, Unsupported> {
        let kept = || Ok(self.data[usize::from(at)]);
        match at {
            0..IO | RAM.. => match self.data.get(usize::from(at)) {
                Some(value) => Ok(*value),
                None => Err(format!("read past the RAM, at {at:#06x}")),
            },
            PORTS..PORTS_END => {
                let (port, what) = (usize::from(at - PORTS) / 3, (at - PORTS) % 3);
                Ok(match what {
                    0 => self.pins[port],
                    1 => self.ports[port].ddr,
                    _ => self.ports[port].port,
                })
            }
            SPL => Ok(self.sp.to_le_bytes()[0]),
            SPH => Ok(self.sp.to_le_bytes()[1]),
            SREG => Ok(self.sreg),
            ADCL..=ADMUX => Ok(self.converter.ahead(when, &self.analog).look(at - ADCL)),
            EEPROM..=EEPROM_END => Ok(self.eeprom.read(at - EEPROM, when)),
            ACSR => Ok(self.comparator.read(when)),
            MCUSR => Ok(self.cause),
            WDTCSR => Ok(self.watchdog.read(when)),
            SPMCSR => Ok(self.burner.read(when)),
            TIFR..=TIFR_END => Ok(self.timers[usize::from(at - TIFR)].flags_at(when)),
            TIMSK..=TIMSK_END => Ok(self.timers[usize::from(at - TIMSK)].mask),
            EIFR => Ok(self.outside),
            PCIFR => {
                let up = |n: usize| u8::from(self.changed[n].first <= when) << n;
                Ok(up(0) | up(1) | up(2))
            }
            SPI..=SPI_END => Ok(self.spi.look(at - SPI, when)),
            TIMER0..=TIMER0_END => Ok(self.peek_timer(0, at - TIMER0, when)),
            TIMER2..=TIMER2_END => Ok(self.peek_timer(2, at - TIMER2, when)),
            // The gap in timer 1.
            0x83 => Err(names::unknown("read of", at)),
            TIMER1..=TIMER1_END => Ok(self.peek_wide(at - TIMER1, when)),
            // Their bits strike once and read as zero.
            GTCCR | ASSR => Ok(0),
            TWI..=TWI_END => Ok(self.twi.read(at - TWI)),
            EIMSK
            | EICRA
            | PCICR
            | PCMSK..=PCMSK_END
            | SMCR
            | GPIOR0
            | GPIOR1
            | GPIOR2
            | DIDR0
            | DIDR1
            | MCUCR
            | PRR => kept(),
            _ => Err(names::unknown("read of", at)),
        }
    }

    /// A register of timer 0 or 2.
    fn peek_timer(&self, n: usize, which: u16, when: u64) -> u8 {
        let timer = &self.timers[n];
        let [low, _] = match which {
            0 => return timer.control(0),
            1 => return timer.control(1),
            2 => timer.count_at(when),
            3 => timer.compare(0),
            _ => timer.compare(1),
        }
        .to_le_bytes();
        low
    }

    /// A register of timer 1.
    fn peek_wide(&self, which: u16, when: u64) -> u8 {
        let timer = &self.timers[1];
        let [low, high] = match which {
            0 => return timer.control(0),
            1 => return timer.control(1),
            2 => return 0,
            4 => return timer.count_at(when).to_le_bytes()[0],
            6 => return timer.capture().to_le_bytes()[0],
            // The count and the capture come out in two halves of one instant.
            5 | 7 => return self.temp,
            8 | 9 => timer.compare(0),
            _ => timer.compare(1),
        }
        .to_le_bytes();
        if which.is_multiple_of(2) { low } else { high }
    }

    /// Writes for the instruction under way, at its end.
    fn write(&mut self, at: u16, value: u8) -> Result<(), Unsupported> {
        let keep = |cpu: &mut Self, mask: u8| cpu.data[usize::from(at)] = value & mask;
        // A refusal says which register it was written to.
        let told = |what: Unsupported| names::written(&what, at);
        match at {
            0..IO | RAM.. => {
                match self.data.get_mut(usize::from(at)) {
                    Some(cell) => *cell = value,
                    None => return Err(format!("write past the RAM, at {at:#06x}")),
                }
                return Ok(());
            }
            SPL => {
                self.sp = self.sp & 0xff00 | u16::from(value);
                return Ok(());
            }
            // The pointer has as many bits as the RAM needs.
            SPH => {
                self.sp = self.sp & 0x00ff | u16::from(value & 0x0f) << 8;
                return Ok(());
            }
            SREG => {
                self.sreg = value;
                return Ok(());
            }
            PORTS..PORTS_END => {
                let port = &mut self.ports[usize::from(at - PORTS) / 3];
                match (at - PORTS) % 3 {
                    // Writing ones to PINx flips PORTx.
                    0 => port.port ^= value,
                    1 => port.ddr = value,
                    _ => port.port = value,
                }
                // Port C has no eighth pin.
                self.ports[1].ddr &= 0x7f;
                self.ports[1].port &= 0x7f;
                self.uses.set(self.ports);
                self.spi.held(self.ports[0].ddr, self.when).map_err(told)?;
                // With the SPI off, a port moves its own pins and nothing
                // else. What starts a conversion is looked for at every write.
                if !self.spi.is_on() && self.converter.source().is_none() {
                    self.ported = true;
                    return Ok(());
                }
            }
            SPI..=SPI_END => {
                let ddr = self.ports[0].ddr;
                let written = self.spi.write(at - SPI, value, self.when, ddr);
                written.map_err(told)?;
            }
            ADCSRA..=ADMUX => self.write_converter(at, value).map_err(told)?,
            EEPROM if self.burner.is_busy(self.when) => {
                return Err(told(
                    "the EEPROM used while a page of flash is written".into(),
                ));
            }
            EEPROM..=EEPROM_END => {
                let written = self.eeprom.write(at - EEPROM, value, self.when);
                let halt = written.map_err(told)?;
                // The processor stops for a few cycles after a read or a
                // write of it.
                if halt != 0 {
                    (self.asleep, self.nap) = (true, self.when + halt);
                }
            }
            ACSR => {
                self.uses.compared = true;
                self.comparator.write(value, self.when).map_err(told)?;
                self.compare(self.when);
            }
            // Its bits only go down, and only by a zero.
            MCUSR => self.cause &= value,
            MCUCR if value & VECTORS_MOVED != 0 => {
                return Err(told(
                    "the interrupt vectors moved to the boot section".into(),
                ));
            }
            MCUCR => keep(self, MCUCR_KEPT),
            WDTCSR => {
                let bitten = self.cause & BITTEN != 0;
                let written = self.watchdog.write(value, self.when, bitten);
                written.map_err(told)?;
            }
            SPMCSR => self.burner.write(value, self.when).map_err(told)?,
            // A one written to a flag takes it down.
            TIFR..=TIFR_END => self.timer(usize::from(at - TIFR)).flags &= !value,
            TIMSK..=TIMSK_END => {
                let n = usize::from(at - TIMSK);
                self.timers[n].mask = value & if n == 1 { ICF | 0x07 } else { 0x07 };
            }
            EIFR => self.outside &= !value,
            PCIFR => {
                for (n, flag) in self.changed.iter_mut().enumerate() {
                    if value >> n & 1 == 1 {
                        flag.lower(self.when);
                    }
                }
            }
            EIMSK => keep(self, 0x03),
            EICRA | SMCR => keep(self, 0x0f),
            PCICR => keep(self, 0x07),
            PCMSK..=PCMSK_END => keep(self, if at == PCMSK + 1 { 0x7f } else { 0xff }),
            GTCCR => {
                if value & HELD != 0 {
                    return Err(told(
                        "the timers held while their prescalers start over".into(),
                    ));
                }
                // Timers 0 and 1 share a prescaler; timer 2 has its own.
                for (n, bit) in [(0, 1), (1, 1), (2, 2)] {
                    if value & bit != 0 {
                        self.timer(n).restart_prescaler();
                    }
                }
            }
            TIMER0..=TIMER0_END => self.write_timer(0, at - TIMER0, value).map_err(told)?,
            TIMER2..=TIMER2_END => self.write_timer(2, at - TIMER2, value).map_err(told)?,
            0x83 => return Err(names::unknown("write to", at)),
            TIMER1..=TIMER1_END => self.write_wide(at - TIMER1, value).map_err(told)?,
            ASSR if value != 0 => return Err(told("timer 2 on a crystal of its own".into())),
            ASSR => {}
            SERIAL..=SERIAL_END if at != SERIAL_GAP => {
                let written = self.uart.write(at - SERIAL, value, self.when);
                written.map_err(told)?;
            }
            PRR if value & SERIAL_OFF != 0 => {
                return Err(told("the serial port turned off to save power".into()));
            }
            TWI..=TWI_END => {
                let off = self.data[usize::from(PRR)] & TWI_OFF != 0;
                let written = self.twi.write(at - TWI, value, self.when, off);
                written.map_err(told)?;
            }
            PRR if value & TIMERS_OFF != 0 => {
                return Err(told("a timer turned off to save power".into()));
            }
            PRR if value & TWI_OFF != 0 && self.twi.is_on() => {
                return Err(told(
                    "the two-wire interface turned off to save power".into(),
                ));
            }
            PRR if value & CONVERTER_OFF != 0 && self.converter.is_on() => {
                return Err(told("the converter turned off to save power".into()));
            }
            PRR if value & SPI_OFF != 0 => {
                return Err(told("the SPI turned off to save power".into()));
            }
            DIDR1 => keep(self, 0x03),
            GPIOR0 | GPIOR1 | GPIOR2 | DIDR0 | PRR => keep(self, 0xff),
            _ => return Err(names::unknown("write to", at)),
        }
        // Anything here may move a pin, or what the next interrupt waits for.
        (self.stale, self.touched) = (true, true);
        Ok(())
    }

    /// Writes `ADCSRA`, `ADCSRB` or `ADMUX`.
    fn write_converter(&mut self, at: u16, value: u8) -> Result<(), Unsupported> {
        let off = self.data[usize::from(PRR)] & CONVERTER_OFF != 0;
        if off && at == ADCSRA && value & ADEN != 0 {
            return Err("the converter turned off to save power".into());
        }
        self.converter.run_to(self.when, &self.analog);
        let was = self.is_triggered();
        self.converter.write(at - ADCSRA, value, self.cycles)?;
        let shown = self.converter.shown();
        if shown.on && (shown.busy || self.converter.source().is_some()) {
            self.uses.measured |= 1 << shown.input;
        }
        // Going over to a flag that is up is an edge, and starts it.
        if at == ADCSRB && !was && self.is_triggered() {
            self.converter.start(self.when);
        }
        // The comparator may have been lent an input, or have lost it.
        self.compare(self.when);
        Ok(())
    }

    /// Whether what starts the converter by itself is up now.
    fn is_triggered(&self) -> bool {
        match self.converter.source() {
            Some(Source::Timer(n, flag)) => self.timers[n].is_up(flag, self.when),
            Some(Source::Free) => self.converter.is_flagged(),
            None => false,
        }
    }

    /// The comparator looks again at what it compares, at `cycle`. Answers
    /// whether that may change when an interrupt is next asked for.
    fn compare(&mut self, cycle: u64) -> bool {
        // With the clock of the I/O stopped, nothing takes what it finds.
        if self.depth != IDLE {
            return false;
        }
        let (lent, asks) = (self.converter.lends(), self.comparator.asks());
        let Some(rising) = self.comparator.feel(cycle, &self.analog, lent) else {
            return false;
        };
        // Its output may be what catches the count of timer 1.
        let captures = self.comparator.captures();
        if captures && let Some(count) = self.timers[1].caught(rising, cycle) {
            self.timers[1].catch(count);
        }
        // Most of the time nothing listens to it.
        if !captures && self.comparator.asks() == asks && self.converter.source().is_none() {
            return false;
        }
        self.stale = true;
        true
    }

    /// The voltage on a pin the converter or the comparator reads changed,
    /// at `cycle`: one of port C, counted from PC0, or `AIN0` or `AIN1`,
    /// which come after those.
    pub(crate) fn volt(&mut self, cycle: u64, input: usize, volts: f64) {
        // What was measured up to here was the voltage before this one.
        self.converter.run_to(cycle, &self.analog);
        match input.checked_sub(self.analog.volts.len()) {
            None => self.analog.volts[input] = volts,
            Some(n) => self.analog.inputs[n % 2] = volts,
        }
        if self.compare(cycle) {
            self.refresh();
        }
    }

    /// A timer, counted up to the write under way.
    fn timer(&mut self, n: usize) -> &mut Timer {
        let timer = &mut self.timers[n];
        timer.run_to(self.when);
        timer
    }

    /// Writes a register of timer 0 or 2.
    fn write_timer(&mut self, n: usize, which: u16, value: u8) -> Result<(), Unsupported> {
        let timer = self.timer(n);
        match which {
            0 => timer.set_control(0, value & 0xf3)?,
            1 => {
                timer.set_control(1, value & 0x0f)?;
                for (x, strike) in [(0, 0x80), (1, 0x40)] {
                    if value & strike != 0 {
                        timer.force(x);
                    }
                }
            }
            2 => timer.set_count(value.into()),
            3 => timer.set_compare(0, value.into()),
            _ => timer.set_compare(1, value.into()),
        }
        Ok(())
    }

    /// Writes a register of timer 1. A high byte waits for its low one, and
    /// the two go in together.
    fn write_wide(&mut self, which: u16, value: u8) -> Result<(), Unsupported> {
        let whole = u16::from_le_bytes([value, self.temp]);
        let timer = self.timer(1);
        match which {
            0 => timer.set_control(0, value & 0xf3)?,
            1 => timer.set_control(1, value & 0xdf)?,
            2 => {
                for (x, strike) in [(0, 0x80), (1, 0x40)] {
                    if value & strike != 0 {
                        timer.force(x);
                    }
                }
            }
            4 => timer.set_count(whole),
            6 => timer.set_capture(whole),
            8 => timer.set_compare(0, whole),
            10 => timer.set_compare(1, whole),
            _ => self.temp = value,
        }
        Ok(())
    }

    /// `INT0` or `INT1`, if one asks for an interrupt.
    fn asked_outside(&self) -> Option<(u8, Asked)> {
        let (enabled, sense) = (self.data[usize::from(EIMSK)], self.data[usize::from(EICRA)]);
        for n in 0..2 {
            // Sensing the level, it asks for as long as the pin is low.
            let low = sense & 3 << (2 * n) == 0 && self.pins[2] >> (2 + n) & 1 == 0;
            if enabled >> n & 1 == 1 && (self.outside >> n & 1 == 1 || low) {
                return Some((1 + n, Asked::Outside(n)));
            }
        }
        None
    }

    /// From which cycle the pins of each port that changed ask for an
    /// interrupt; `u64::MAX` for a port whose pins do not.
    fn asks_changed(&self) -> [u64; 3] {
        let enabled = self.data[usize::from(PCICR)];
        [0, 1, 2].map(|n: usize| {
            if enabled >> n & 1 == 1 {
                self.changed[n].first
            } else {
                u64::MAX
            }
        })
    }

    /// The interrupt to serve at the cycle `at`: of those asked for and
    /// enabled, the one with the lowest vector.
    fn asked(&self, at: u64) -> Option<(u8, Asked)> {
        if let Some(found) = self.asked_outside() {
            return Some(found);
        }
        for (n, asks) in (0..).zip(self.asks_changed()) {
            if asks <= at {
                return Some((3 + n, Asked::Change(n)));
            }
        }
        if self.watchdog.asks() <= at {
            return Some((6, Asked::Watchdog));
        }
        // Timers 2, 1 and 0, and where the vector of a capture is, or would be.
        for (n, first) in [(2, 6), (1, 10), (0, 13)] {
            if self.timers[n].mask == 0 {
                continue;
            }
            let timer = self.timers[n].ahead(at);
            let asked = timer.flags & timer.mask;
            for (flag, vector) in [ICF, OCF[0], OCF[1], TOV].into_iter().zip(first..) {
                if asked & flag != 0 {
                    return Some((vector, Asked::Timer(n, flag)));
                }
            }
        }
        if self.spi.asks() <= at {
            return Some((17, Asked::Spi));
        }
        if let Some((vector, flag)) = self.uart.asked(at) {
            return Some((vector, Asked::Serial(flag)));
        }
        if self.converter.asks() <= at {
            return Some((21, Asked::Converter));
        }
        if self.eeprom.asks() <= at {
            return Some((22, Asked::Eeprom));
        }
        if self.comparator.asks() <= at {
            return Some((23, Asked::Comparator));
        }
        (self.twi.asks() <= at).then_some((24, Asked::Bus))
    }

    /// Finds again from which cycle an interrupt is asked for, and from which
    /// the watchdog resets the chip.
    pub(crate) fn refresh(&mut self) {
        self.stale = false;
        if let Some(Source::Timer(n, flag)) = self.converter.source() {
            self.expect(n, flag);
        }
        self.bite = self.watchdog.bites();
        let asks = if self.depth == IDLE {
            self.asks()
        } else {
            self.rouses()
        };
        self.wake = asks.min(self.bite);
    }

    /// From which cycle something enabled asks for an interrupt.
    fn asks(&self) -> u64 {
        let now = if self.asked_outside().is_some() {
            0
        } else {
            u64::MAX
        };
        let now = self.asks_changed().into_iter().fold(now, u64::min);
        let timers = self.timers.iter().filter_map(Timer::asks).min();
        now.min(timers.unwrap_or(u64::MAX))
            .min(self.spi.asks())
            .min(self.uart.asks())
            .min(self.converter.asks())
            .min(self.twi.asks())
            .min(self.watchdog.asks())
            .min(self.eeprom.asks())
            .min(self.comparator.asks())
    }

    /// The same in a sleep deeper than idle, where only a few things are
    /// heard: `INT0` and `INT1` by their level and not by an edge, a pin that
    /// changed, the watchdog; the converter and the EEPROM in the sleep that
    /// is for measuring in quiet; and timer 2 where it is left running.
    fn rouses(&self) -> u64 {
        let (enabled, sense) = (self.data[usize::from(EIMSK)], self.data[usize::from(EICRA)]);
        let is_low = |n: u8| {
            let level = sense & 3 << (2 * n) == 0;
            enabled >> n & 1 == 1 && level && self.pins[2] >> (2 + n) & 1 == 0
        };
        let changed = self.asks_changed().into_iter();
        let mut asks = changed.fold(self.watchdog.asks(), u64::min);
        if is_low(0) || is_low(1) {
            asks = 0;
        }
        if self.depth == QUIET {
            asks = asks.min(self.converter.asks()).min(self.eeprom.asks());
        }
        if matches!(self.depth, POWER_SAVE | EXTENDED_STANDBY) {
            asks = asks.min(self.timers[2].asks().unwrap_or(u64::MAX));
        }
        asks
    }

    /// Tells the converter when the flag that starts it next goes up.
    #[cold]
    fn expect(&mut self, n: usize, flag: u8) {
        self.converter.run_to(self.cycles, &self.analog);
        let rises = self.timers[n].rises(flag).unwrap_or(u64::MAX);
        self.converter.expect(rises);
    }

    /// Whether the next thing it does is to go into an interrupt.
    fn interrupted(&self) -> bool {
        self.wake <= self.cycles && (self.sreg & I != 0 && !self.held || self.bite <= self.cycles)
    }

    /// Cycles the way into an interrupt takes, or the reset that comes in
    /// its place.
    fn entry(&self) -> u64 {
        if self.bite <= self.cycles {
            RESET
        } else {
            ENTRY
        }
    }

    /// Cycles from what wakes it to the four of waking, in the sleep it is
    /// in.
    fn starting(&self) -> u64 {
        match self.depth {
            POWER_DOWN | POWER_SAVE => STARTING,
            STANDBY | EXTENDED_STANDBY => STANDING_BY,
            _ => 0,
        }
    }

    /// Goes to the vector of what asked, in the cycles up to `end`; or does
    /// what else ends there: a stop by the EEPROM, a reset by the watchdog.
    fn enter(&mut self, end: u64) -> Result<(), Unsupported> {
        let asleep = self.asleep;
        if asleep && self.nap != 0 {
            (self.asleep, self.nap, self.cycles) = (false, 0, end);
            return Ok(());
        }
        let now = if asleep { end - RESET } else { self.cycles };
        if self.bite <= now {
            self.restart(end, BITTEN);
            return Ok(());
        }
        if asleep && self.depth != IDLE {
            // The crystal is steady and the four cycles of waking are over.
            // It is awake, and what woke it is served from here like any
            // other, if it still asks: a level may be gone by now, and then
            // the program goes on after SLEEP with no interrupt.
            self.thaw(end - (WAKING - ENTRY));
            (self.asleep, self.cycles, self.roused) = (false, end, None);
            self.refresh();
            return Ok(());
        }
        let at = if asleep { end - WAKING } else { self.cycles };
        let Some((vector, asked)) = self.asked(at) else {
            self.roused = None;
            self.refresh();
            return Ok(());
        };
        // Being served is what takes the request back.
        match asked {
            Asked::Outside(n) => self.outside &= !(1 << n),
            Asked::Change(n) => self.changed[usize::from(n)].lower(end),
            Asked::Timer(n, flag) => {
                self.timers[n].run_to(at);
                self.timers[n].flags &= !flag;
            }
            Asked::Serial(flag) => self.uart.served(flag, at),
            Asked::Spi => {
                self.spi.run_to(at);
                self.spi.served();
            }
            Asked::Converter => {
                self.converter.run_to(at, &self.analog);
                self.converter.served();
            }
            Asked::Watchdog => self.watchdog.served(at),
            Asked::Comparator => {
                self.comparator.run_to(at);
                self.comparator.served();
            }
            Asked::Bus | Asked::Eeprom => {}
        }
        self.when = end;
        self.push_pc(self.pc)
            .map_err(|what| format!("{what}, on the way into an interrupt"))?;
        self.sreg &= !I;
        self.pc = usize::from(vector) * 2;
        self.cycles = end;
        (self.asleep, self.held, self.roused) = (false, false, None);
        self.refresh();
        Ok(())
    }

    /// Goes to sleep, as deep as `SM` of `SMCR` says, at the end of the
    /// instruction under way.
    fn sink(&mut self, depth: u8) -> Result<(), Unsupported> {
        let when = self.when;
        match depth {
            IDLE => {}
            QUIET | POWER_DOWN | POWER_SAVE | STANDBY | EXTENDED_STANDBY => {
                // The clock of the I/O stops, and what was in the middle of
                // something would be left there.
                self.uart.run_to(when);
                self.spi.run_to(when);
                let stopped = if !self.uart.rests() {
                    Some("serial port in the middle of a frame")
                } else if !self.spi.rests() {
                    Some("SPI in the middle of a byte")
                } else if !self.twi.rests() {
                    Some("two-wire interface in the middle of a transfer")
                } else {
                    None
                };
                if let Some(what) = stopped {
                    return Err(format!("a sleep that stops the {what}"));
                }
                // Timer 2 is the one that power-save leaves running.
                let keeps = matches!(depth, POWER_SAVE | EXTENDED_STANDBY);
                for (n, timer) in self.timers.iter_mut().enumerate() {
                    if n != 2 || !keeps {
                        timer.stop(when);
                    }
                }
                self.converter.run_to(when, &self.analog);
                if depth == QUIET {
                    self.converter.quiet(when);
                } else {
                    self.converter.stop(when);
                }
            }
            _ => return Err("a sleep the chip has not (SM 4 or 5)".into()),
        }
        (self.asleep, self.depth, self.roused) = (true, depth, None);
        (self.stale, self.touched) = (true, true);
        Ok(())
    }

    /// The clock of the I/O runs again, at `cycle`.
    #[cold]
    fn thaw(&mut self, cycle: u64) {
        self.depth = IDLE;
        for timer in &mut self.timers {
            timer.resume(cycle);
        }
        self.converter.resume(cycle);
        self.uart.wake(cycle);
        self.compare(cycle);
        self.touched = true;
    }

    /// A pin went up or down, at `cycle`. The program only finds out when it
    /// next looks: [`Cpu::see`]. The SPI finds out at once, and the error says
    /// what it would then do that is not simulated.
    pub(crate) fn edge(
        &mut self,
        port: usize,
        bit: u16,
        rising: bool,
        cycle: u64,
    ) -> Result<(), Unsupported> {
        let seen = if rising {
            &mut self.rose
        } else {
            &mut self.fell
        };
        seen[port] |= 1 << bit;
        // In a sleep deeper than idle the clock of the I/O is stopped, and
        // what needs it to find an edge finds none.
        let deep = self.depth != IDLE;
        // A pin that changed needs none, and there it does not wait for any.
        if self.data[usize::from(PCMSK) + port] >> bit & 1 == 1 {
            self.changed[port].raise(if deep { cycle } else { cycle + SEEN });
            self.stale = true;
        }
        // PB0 is where timer 1 catches its count, unless the comparator
        // took that place.
        if (port, bit) == (0, 0)
            && !deep
            && !self.comparator.captures()
            && let Some(count) = self.timers[1].caught(rising, cycle)
        {
            self.caught = Some(count);
        }
        // PD0 is where the serial port listens, and it hears at once.
        if (port, bit) == (2, 0) {
            if deep {
                self.uart.miss(rising);
            } else {
                self.uart.hear(rising, cycle);
                if self.uart.listens() {
                    self.refresh();
                }
            }
        }
        // PD4 and PD5 are what timers 0 and 1 count the edges of, when told
        // to.
        if port == 2
            && let Some(n) = COUNTED.iter().position(|pin| *pin == bit)
            && self.timers[n].pin(rising, cycle)
        {
            self.touched = true;
            self.refresh();
        }
        // PC4 and PC5 are the two wires of the bus.
        if let (1, 4..=5) = (port, bit) {
            self.twi.pin(usize::from(bit - 4), rising, cycle);
        }
        // Out of master mode, the SPI lets go of its pins.
        if port == 0 && self.spi.pin(bit, rising, cycle, self.ports[0].ddr)? {
            (self.stale, self.touched) = (true, true);
        }
        Ok(())
    }

    /// The cycle the two-wire interface next does something by itself, and
    /// what on the bus stopped it, if something did.
    pub(crate) fn bus_next(&self) -> u64 {
        self.twi.next()
    }

    pub(crate) fn bus_stopped(&self) -> bool {
        self.twi.is_stopped()
    }

    pub(crate) fn bus_failed(&mut self) -> Option<Unsupported> {
        self.twi.failed()
    }

    /// The levels its input buffers read from now on, and what the edges on
    /// the way there ask for.
    #[inline]
    pub(crate) fn see(&mut self, levels: [u8; 3]) {
        self.pins = levels;
        if self.rose != [0; 3] || self.fell != [0; 3] {
            self.edges();
        }
    }

    /// Whether the program has seen everything there was on the pins.
    pub(crate) fn has_seen(&self, levels: [u8; 3]) -> bool {
        self.pins == levels && self.rose == [0; 3] && self.fell == [0; 3]
    }

    fn edges(&mut self) {
        let before = self.outside;
        let sense = self.data[usize::from(EICRA)];
        // An edge of INT0 or INT1 needs the clock of the I/O to be found,
        // which a sleep deeper than idle stops.
        let found = if self.depth == IDLE { 0..2 } else { 0..0 };
        for n in found {
            let pin = 1 << (2 + n);
            let (rose, fell) = (self.rose[2] & pin != 0, self.fell[2] & pin != 0);
            let asks = match sense >> (2 * n) & 3 {
                0 => false,
                1 => rose || fell,
                2 => fell,
                _ => rose,
            };
            self.outside |= u8::from(asks) << n;
        }
        (self.rose, self.fell) = ([0; 3], [0; 3]);
        let caught = self.caught.take();
        if let Some(count) = caught {
            self.timers[1].catch(count);
        }
        // An edge nothing listens to changes nothing. INT0 and INT1 may
        // listen to the level.
        if self.stale
            || caught.is_some()
            || self.outside != before
            || self.data[usize::from(EIMSK)] != 0
            || self.converter.source().is_some()
        {
            self.refresh();
        }
    }

    /// Asleep, time passes with nothing done: up to `cycle`, or to when it
    /// wakes.
    pub(crate) fn doze(&mut self, cycle: u64) {
        if !self.asleep || self.nap != 0 {
            return;
        }
        // Once what wakes it has come, it wakes, whatever comes after.
        let heard = self.sreg & I != 0 && self.wake <= cycle && self.wake < self.bite;
        if self.roused.is_none() && heard {
            self.roused = Some(self.wake.max(self.cycles));
        }
        // While the crystal starts it is still asleep, and time passes.
        let limit = self.roused.map_or(self.bite, |at| at + self.starting());
        self.cycles = self.cycles.max(cycle.min(limit));
    }

    /// The cycle a sleep, or a stop by the EEPROM, is over in: what it does
    /// next ends there. `u64::MAX` when nothing wakes it.
    #[cold]
    fn wakes(&self) -> u64 {
        if self.nap != 0 {
            return self.nap;
        }
        let reset = match self.bite {
            u64::MAX => u64::MAX,
            bite => bite.max(self.cycles) + RESET,
        };
        let from = match self.roused {
            Some(at) => at,
            None if self.sreg & I != 0 && self.wake != u64::MAX => self.wake.max(self.cycles),
            None => return reset,
        };
        // From a deep sleep it only wakes there: the way to the vector
        // comes after, if something still asks.
        let waking = if self.depth == IDLE {
            WAKING
        } else {
            WAKING - ENTRY
        };
        (from + self.starting() + waking).min(reset)
    }

    /// The ports as the pins get them at the cycle `when`: a timer that has
    /// taken an output puts its own level where PORT's would be, and the
    /// two-wire interface, brought up to then, takes its two pins.
    pub(crate) fn pads_at(&mut self, when: u64) -> [Port; 3] {
        if self.twi.next() <= when {
            self.twi.run_to(when);
            self.refresh();
        }
        let mut ports = self.ports;
        self.twi.pads(&mut ports[1]);
        for (timer, pins) in self.timers.iter().zip(OUTPUTS) {
            if !(timer.drives(0) || timer.drives(1)) {
                continue;
            }
            let timer = timer.ahead(when);
            for (x, (port, bit)) in pins.into_iter().enumerate() {
                let port = &mut ports[port];
                if timer.drives(x) && port.ddr >> bit & 1 == 1 {
                    port.port = port.port & !(1 << bit) | u8::from(timer.out[x]) << bit;
                }
            }
        }
        let [port, ..] = &mut ports;
        self.spi.take(when, port, self.timers[2].drives(0));
        // The serial port takes PD1 to send, and makes PD0 an input to listen.
        if let Some(high) = self.uart.drives(when) {
            ports[2].ddr |= 1 << 1;
            ports[2].port = ports[2].port & !(1 << 1) | u8::from(high) << 1;
        }
        if self.uart.listens() {
            ports[2].ddr &= !1;
        }
        // `PUD` leaves no input pulled up.
        if self.data[usize::from(MCUCR)] & NO_PULL_UPS != 0 {
            for port in &mut ports {
                port.port &= port.ddr;
            }
        }
        ports
    }

    /// The first cycle after `after` at which a timer, the serial port or the
    /// SPI moves a pin, or the two-wire interface has something to do;
    /// `u64::MAX` when none will.
    pub(crate) fn next_edge(&self, after: u64) -> u64 {
        let moves = |timer: &Timer| timer.ahead(after).moves();
        self.timers
            .iter()
            .filter_map(moves)
            .min()
            .unwrap_or(u64::MAX)
            .min(self.uart.moves(after))
            .min(self.spi.moves(after))
            .min(self.twi.next())
    }

    /// How the serial port is set up, as [`crate::Serial`] keeps it.
    pub(crate) fn serial(&self) -> u64 {
        self.uart.setup()
    }

    /// Brings the timers to where the program is, so what is asked of them
    /// next starts from close by.
    pub(crate) fn settle(&mut self) {
        for timer in &mut self.timers {
            timer.run_to(self.cycles);
        }
        self.uart.run_to(self.cycles);
        self.spi.run_to(self.cycles);
    }

    fn push(&mut self, value: u8) -> Result<(), Unsupported> {
        self.write(self.sp, value)?;
        self.sp = self.sp.wrapping_sub(1);
        self.deepest = self.deepest.min(self.sp);
        Ok(())
    }

    fn pop(&mut self) -> Result<u8, Unsupported> {
        self.sp = self.sp.wrapping_add(1);
        self.read(self.sp)
    }

    fn push_pc(&mut self, at: usize) -> Result<(), Unsupported> {
        // The flash is 16 K words: it fits.
        let [low, high] = u16::try_from(at % FLASH_WORDS).unwrap_or(0).to_le_bytes();
        self.push(low)?;
        self.push(high)
    }

    fn pop_pc(&mut self) -> Result<usize, Unsupported> {
        let high = self.pop()?;
        Ok(usize::from(u16::from_be_bytes([high, self.pop()?])))
    }

    /// Whether a skip would skip.
    pub(crate) fn skips(&self, op: Op) -> Option<bool> {
        Some(match op {
            Op::Cpse { d, r } => self.reg(d) == self.reg(r),
            Op::SkipReg { r, bit, set } => (self.reg(r) >> bit & 1 == 1) == set,
            // It decides in its first cycle.
            Op::SkipBit { a, bit, set } => {
                let value = self.peek(IO + u16::from(a), self.cycles).unwrap_or(0);
                (value >> bit & 1 == 1) == set
            }
            _ => return None,
        })
    }

    /// Words of the instruction after this one.
    pub(crate) fn skipped_words(&self) -> usize {
        1 + usize::from(is_long(self.flash[(self.pc + 1) % FLASH_WORDS]))
    }

    /// The cycle in which what it does next is over: an instruction, or the
    /// way into an interrupt. `u64::MAX` when it sleeps and nothing wakes it.
    #[inline]
    pub(crate) fn next_end(&self) -> u64 {
        if self.asleep {
            return self.wakes();
        }
        self.cycles
            + if self.interrupted() {
                self.entry()
            } else {
                self.next_cost()
            }
    }

    /// Cycles the next instruction takes, from the registers as they are.
    #[inline]
    fn next_cost(&self) -> u64 {
        let Some(op) = self.ops[self.pc].or_else(|| self.passing(self.pc)) else {
            return 1;
        };
        match op {
            Op::Branch { flag, on, .. } => 1 + u64::from((self.sreg >> flag & 1 == 1) == on),
            Op::Cpse { .. } | Op::SkipReg { .. } | Op::SkipBit { .. } => {
                if self.skips(op) == Some(true) {
                    1 + self.skipped_words() as u64
                } else {
                    1
                }
            }
            Op::Word { .. }
            | Op::Mul { .. }
            | Op::Bit { .. }
            | Op::Rjmp { .. }
            | Op::Ijmp
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Load { .. }
            | Op::Store { .. }
            | Op::Lds { .. }
            | Op::Sts { .. } => 2,
            Op::Jmp { .. } | Op::Rcall { .. } | Op::Icall | Op::Lpm { .. } => 3,
            Op::Call { .. } | Op::Ret { .. } => 4,
            _ => 1,
        }
    }

    /// Does what comes next, which is over at `end`, its [`Cpu::next_end`]. The
    /// error says what is not simulated.
    #[inline]
    pub(crate) fn step(&mut self, end: u64) -> Result<(), Unsupported> {
        if self.diary.is_some() {
            return self.go_noted(end);
        }
        self.do_next(end)
    }

    /// Whether what comes next is no instruction, but the way into an
    /// interrupt or out of a sleep.
    pub(crate) fn enters(&self) -> bool {
        self.asleep || self.interrupted()
    }

    /// [`Cpu::step`], with nobody looking.
    #[inline]
    pub(crate) fn do_next(&mut self, end: u64) -> Result<(), Unsupported> {
        if self.enters() {
            return self.enter(end);
        }
        let at = self.pc;
        let Some(op) = self.ops[at].or_else(|| self.passing(at)) else {
            return Err(self.absent(at));
        };
        self.when = end;
        let before = self.sreg;
        match self.run(op) {
            Ok(next) => {
                // The program counter wraps around the flash.
                self.pc = next % FLASH_WORDS;
                self.cycles = end;
                // Interrupts let in now wait for one more instruction, and
                // coming back from one always does.
                self.held = !before & self.sreg & I != 0 || op == Op::Ret { interrupt: true };
                if self.stale {
                    self.refresh();
                }
                Ok(())
            }
            Err(what) => Err(Self::blamed(&what, at)),
        }
    }

    /// Takes note that the program looks at one bit of a register, which may
    /// be a pin.
    #[inline]
    pub(crate) fn look_at_bit(&mut self, at: u16, bit: u8) {
        if matches!(at, PINB | PINC | PIND) {
            self.uses.look(usize::from(at - PORTS) / 3, bit);
        }
    }

    /// The pins the serial port, the SPI and the two-wire interface have, a
    /// byte for each port.
    pub(crate) fn on_bus(&self) -> [u8; 3] {
        [
            flag(self.spi.is_on(), 0x3c),
            flag(self.twi.is_on(), 0x30),
            flag(self.uart.listens(), 0x01) | flag(self.uart.sends(), 0x02),
        ]
    }

    /// The pins an interrupt or a counter waits for, a byte for each port.
    pub(crate) fn awaited(&self) -> [u8; 3] {
        let kept = |at: u16| self.data[usize::from(at)];
        let mut all = [0, 1, 2].map(|port: u8| {
            let mask = kept(PCMSK + u16::from(port));
            flag(kept(PCICR) >> port & 1 == 1, 0xff) & mask
        });
        // INT0 and INT1 are on PD2 and PD3.
        all[2] |= (kept(EIMSK) & 0x03) << 2;
        // The count of timer 1 is caught by PB0.
        all[0] |= flag(self.timers[1].mask & ICF != 0, 0x01);
        for (n, pin) in COUNTED.into_iter().enumerate() {
            all[2] |= flag(self.timers[n].control(1) & 0x07 >= 6, 1 << pin);
        }
        all
    }

    /// The instruction at a word of the flash, wherever a debugger stops.
    pub(crate) fn op_at(&self, at: usize) -> Option<Op> {
        let at = at % FLASH_WORDS;
        self.ops[at].or_else(|| self.decoded(at))
    }

    /// The word it does next.
    pub(crate) fn program_counter(&self) -> usize {
        self.pc
    }

    pub(crate) fn stack_pointer(&self) -> u16 {
        self.sp
    }

    pub(crate) fn is_asleep(&self) -> bool {
        self.asleep
    }

    pub(crate) fn word(&self, at: usize) -> u16 {
        self.flash[at % FLASH_WORDS]
    }

    pub(crate) fn eeprom(&self) -> &[u8; crate::eeprom::SIZE] {
        self.eeprom.bytes()
    }

    pub(crate) fn timers(&self) -> &[Timer; 3] {
        &self.timers
    }

    pub(crate) fn look_converter(&self) -> crate::ConverterLook {
        self.converter.ahead(self.cycles, &self.analog).shown()
    }

    /// What is at an address of the data now, for who looks from outside:
    /// both halves of a register of 16 bits as they are, and the serial port
    /// with nothing taken out of it.
    pub(crate) fn look(&self, at: u16) -> Option<u8> {
        let timer = &self.timers[1];
        let when = self.cycles;
        match at.wrapping_sub(TIMER1) {
            5 => return Some(timer.ahead(when).count().to_le_bytes()[1]),
            7 => return Some(timer.capture().to_le_bytes()[1]),
            _ => {}
        }
        if (SERIAL..=SERIAL_END).contains(&at) && at != SERIAL_GAP {
            let mut uart = self.uart;
            return Some(uart.read(at - SERIAL, when));
        }
        self.peek(at, when).ok()
    }

    /// Where the program stops, in words.
    pub(crate) fn stops(&self) -> impl Iterator<Item = usize> {
        self.stops.iter().copied()
    }

    /// The program stops before the instructions at `stops`, in words, and
    /// no longer where it did.
    pub(crate) fn stop_at(&mut self, stops: impl Iterator<Item = usize>) {
        for at in std::mem::take(&mut self.stops) {
            self.ops[at] = self.decoded(at);
        }
        self.stops = stops.filter(|at| *at < FLASH_WORDS).collect();
        for at in &self.stops {
            self.ops[*at] = None;
        }
        if self.burner.is_closed() {
            self.ops[..RESIDENT].fill(None);
        }
    }

    /// Decodes the flash again, after it changed or was let in again.
    #[cold]
    fn learn(&mut self) {
        self.ops = (0..FLASH_WORDS).map(|at| self.decoded(at)).collect();
        self.countdowns = countdowns(&self.ops);
        for at in &self.stops {
            self.ops[*at] = None;
        }
        // With nothing decoded there, whatever goes there is caught at no
        // cost to a program that does not.
        if self.burner.is_closed() {
            self.ops[..RESIDENT].fill(None);
        }
    }

    /// Whether part of the flash is shut, because of a page that was written.
    pub(crate) fn is_closed(&self) -> bool {
        self.burner.is_closed()
    }

    /// Whether the word `at` cannot be run nor read, because of a page that
    /// was written.
    fn is_shut(&self, at: usize) -> bool {
        self.burner.is_closed() && at < RESIDENT
    }

    /// SPM: the program writes to its own flash.
    #[cold]
    fn burn(&mut self) -> Result<(), Unsupported> {
        if self.pc < BOOT {
            return Err(
                "SPM outside the last 512 bytes of the flash, where the chip of an Uno \
                 ignores it"
                    .into(),
            );
        }
        // EEPE.
        if self.eeprom.read(0, self.when) & 1 << 1 != 0 {
            return Err("SPM while the EEPROM is written".into());
        }
        let (z, word) = (self.pair(30), self.pair(0));
        let struck = self.burner.strike(z, word, self.when)?;
        let page = match struck {
            Struck::Nothing => return Ok(()),
            Struck::Opened => {
                self.learn();
                return Ok(());
            }
            Struck::Erased(page) | Struck::Written(page, _) => page,
        };
        if self.given.is_none() {
            self.given = Some(self.flash.clone());
        }
        let cells = &mut self.flash[page..page + PAGE];
        match struck {
            Struck::Written(_, words) => {
                for (cell, word) in cells.iter_mut().zip(words) {
                    *cell &= word;
                }
            }
            _ => cells.fill(0xffff),
        }
        self.learn();
        // The part it runs from cannot be written under it: it stops.
        if page >= RESIDENT {
            (self.asleep, self.nap) = (true, self.burner.done());
        }
        Ok(())
    }

    /// It does not stop where it is now, only when it comes back.
    pub(crate) fn pass(&mut self) {
        self.passed = self.cycles;
    }

    fn decoded(&self, at: usize) -> Option<Op> {
        decode(self.flash[at], self.flash[(at + 1) % FLASH_WORDS])
    }

    /// Says which instruction did something that is not simulated.
    #[cold]
    pub(crate) fn blamed(what: &str, at: usize) -> Unsupported {
        format!("{what}, by the instruction at {:#06x}", at * 2)
    }

    /// The instruction it stopped before, once it is told to go on.
    #[cold]
    fn passing(&self, at: usize) -> Option<Op> {
        let goes = self.passed == self.cycles && self.stops.contains(&at) && !self.is_shut(at);
        goes.then(|| self.decoded(at)).flatten()
    }

    /// There is nothing to do at `at`: a debugger wants the program to stop
    /// before it, or it is no instruction.
    #[cold]
    fn absent(&mut self, at: usize) -> Unsupported {
        if self.is_shut(at) {
            return format!(
                "the program going to {:#06x}, in the flash it wrote to and did not open again \
                 (RWWSRE)",
                at * 2
            );
        }
        if self.stops.contains(&at) && self.decoded(at).is_some() {
            (self.paused, self.passed) = (true, self.cycles);
            return String::new();
        }
        self.unknown(at)
    }

    /// What to say of the word at `at`, which is no instruction it runs.
    fn unknown(&self, at: usize) -> Unsupported {
        let (word, at) = (self.flash[at], at * 2);
        if word == BREAK {
            return format!(
                "the BREAK instruction at {at:#06x}, where the program stops itself for a \
                 debugger: none is connected, and a chip on its own would go on"
            );
        }
        format!("instruction {word:#06x} at {at:#06x}")
    }

    /// Does what `op` does and answers where the program goes on.
    fn run(&mut self, op: Op) -> Result<usize, Unsupported> {
        let next = self.pc + 1;
        match op {
            Op::Wdr => {
                self.watchdog.feed(self.when);
                self.stale = true;
            }
            Op::Sleep => {
                let mode = self.data[usize::from(SMCR)];
                if mode & SLEEP_ENABLED != 0 {
                    self.sink(mode >> 1)?;
                }
            }
            Op::Spm => self.burn()?,
            Op::Lpm { .. } if self.is_shut(usize::from(self.pair(30) >> 1) % FLASH_WORDS) => {
                return Err(
                    "a read of the flash it wrote to and did not open again (RWWSRE)".into(),
                );
            }
            Op::In { d, a } => {
                let value = self.read(IO + u16::from(a))?;
                self.set(d, value);
            }
            Op::Out { a, r } => self.write(IO + u16::from(a), self.reg(r))?,
            Op::Bit { a, bit, set } => {
                let at = IO + u16::from(a);
                // On PINx, SBI flips only its own bit and CBI does nothing.
                let is_pins = (PORTS..PORTS_END).contains(&at) && (at - PORTS).is_multiple_of(3);
                let old = if is_pins { 0 } else { self.read(at)? };
                let mask = 1 << bit;
                self.write(at, if set { old | mask } else { old & !mask })?;
            }
            Op::SkipBit { a, bit, .. } => {
                let at = IO + u16::from(a);
                if let Some(n) = Self::timer_of(at) {
                    self.timers[n].run_to(self.cycles);
                }
                self.peek(at, self.cycles)?;
                self.look_at_bit(at, bit);
                if self.skips(op) == Some(true) {
                    return Ok(next + self.skipped_words());
                }
            }
            Op::SkipReg { .. } | Op::Cpse { .. } => {
                if self.skips(op) == Some(true) {
                    return Ok(next + self.skipped_words());
                }
            }
            Op::Branch { flag, on, k } => {
                if (self.sreg >> flag & 1 == 1) == on {
                    return Ok(jump(next, i16::from(k)));
                }
            }
            Op::Rjmp { k } => return Ok(jump(next, k)),
            Op::Rcall { k } => {
                self.push_pc(next)?;
                return Ok(jump(next, k));
            }
            Op::Jmp { k } => return Ok(usize::from(k)),
            Op::Call { k } => {
                self.push_pc(next + 1)?;
                return Ok(usize::from(k));
            }
            Op::Ijmp => return Ok(usize::from(self.pair(30))),
            Op::Icall => {
                self.push_pc(next)?;
                return Ok(usize::from(self.pair(30)));
            }
            Op::Ret { interrupt } => {
                if interrupt {
                    self.sreg |= I;
                }
                return self.pop_pc();
            }
            Op::Push { r } => self.push(self.reg(r))?,
            Op::Pop { d } => {
                let value = self.pop()?;
                self.set(d, value);
            }
            Op::Load { d, pointer, mode } => {
                let at = self.point(pointer, mode);
                let value = self.read(at)?;
                self.set(d, value);
            }
            Op::Store { r, pointer, mode } => {
                let value = self.reg(r);
                let at = self.point(pointer, mode);
                self.write(at, value)?;
            }
            Op::Lds { d, k } => {
                let value = self.read(k)?;
                self.set(d, value);
                return Ok(next + 1);
            }
            Op::Sts { r, k } => {
                self.write(k, self.reg(r))?;
                return Ok(next + 1);
            }
            _ => self.registers(op),
        }
        Ok(next)
    }

    /// Does what `op` does, if it is one that only has to do with the registers
    /// and the flash: no other goes on anywhere but at the one after it.
    #[allow(clippy::inline_always)]
    #[inline(always)]
    pub(crate) fn registers(&mut self, op: Op) {
        match op {
            Op::Two { op, d, r } => self.two(op, d, r),
            Op::Imm { op, d, k } => self.imm(op, d, k),
            Op::One { op, d } => self.one(op, d),
            Op::Movw { d, r } => self.set_pair(d, self.pair(r)),
            Op::Word { d, k, sub } => {
                let old = self.pair(d);
                let k = u16::from(k);
                let new = if sub {
                    old.wrapping_sub(k)
                } else {
                    old.wrapping_add(k)
                };
                self.set_pair(d, new);
                let (was, is) = (old >> 15 == 1, new >> 15 == 1);
                let (overflow, carry) = if sub {
                    (was && !is, is && !was)
                } else {
                    (!was && is, !is && was)
                };
                let value = flag(new == 0, Z)
                    | flag(is, N)
                    | flag(overflow, V)
                    | flag(is != overflow, S)
                    | flag(carry, C);
                self.flags(C | Z | N | V | S, value);
            }
            Op::Mul {
                d,
                r,
                signed,
                fraction,
            } => {
                let widen = |value: u8, signed: bool| {
                    if signed {
                        i32::from(value.cast_signed())
                    } else {
                        i32::from(value)
                    }
                };
                let product = widen(self.reg(d), signed.0) * widen(self.reg(r), signed.1);
                let [a, b, ..] = product.to_le_bytes();
                let product = u16::from_le_bytes([a, b]);
                let result = if fraction { product << 1 } else { product };
                self.set_pair(0, result);
                self.flags(C | Z, flag(product >> 15 == 1, C) | flag(result == 0, Z));
            }
            Op::Flag { flag, on } => {
                self.flags(1 << flag, u8::from(on) << flag);
            }
            Op::Bst { d, bit } => {
                let on = self.reg(d) >> bit & 1 == 1;
                self.flags(T, flag(on, T));
            }
            Op::Bld { d, bit } => {
                let on = u8::from(self.sreg & T != 0);
                self.set(d, self.reg(d) & !(1 << bit) | on << bit);
            }
            Op::Lpm { d, after } => {
                let at = self.pair(30);
                let word = self.flash[usize::from(at >> 1) % FLASH_WORDS];
                self.set(d, word.to_le_bytes()[usize::from(at & 1)]);
                if after {
                    self.set_pair(30, at.wrapping_add(1));
                }
            }
            _ => {}
        }
    }

    /// Moves a pointer and answers the address of the access.
    pub(crate) fn point(&mut self, pointer: u8, mode: Mode) -> u16 {
        let old = self.pair(pointer);
        match mode {
            Mode::Offset(q) => old.wrapping_add(u16::from(q)),
            Mode::After => {
                self.set_pair(pointer, old.wrapping_add(1));
                old
            }
            Mode::Before => {
                let new = old.wrapping_sub(1);
                self.set_pair(pointer, new);
                new
            }
        }
    }
}

// What most instructions come down to: a call would cost more than each does.
#[allow(clippy::inline_always)]
impl Cpu {
    #[inline(always)]
    fn carry(&self) -> u8 {
        self.sreg & C
    }

    #[inline(always)]
    fn two(&mut self, op: Two, d: u8, r: u8) {
        let (a, b) = (self.reg(d), self.reg(r));
        match op {
            Two::Mov => self.set(d, b),
            Two::And => self.logic(d, a & b),
            Two::Or => self.logic(d, a | b),
            Two::Eor => self.logic(d, a ^ b),
            Two::Add => self.add(d, a, b, 0),
            Two::Adc => self.add(d, a, b, self.carry()),
            Two::Sub => {
                let result = self.sub(a, b, 0, false);
                self.set(d, result);
            }
            Two::Sbc => {
                let result = self.sub(a, b, self.carry(), true);
                self.set(d, result);
            }
            Two::Cp => {
                self.sub(a, b, 0, false);
            }
            Two::Cpc => {
                self.sub(a, b, self.carry(), true);
            }
        }
    }

    #[inline(always)]
    fn imm(&mut self, op: Imm, d: u8, k: u8) {
        let a = self.reg(d);
        match op {
            Imm::Ldi => self.set(d, k),
            Imm::Andi => self.logic(d, a & k),
            Imm::Ori => self.logic(d, a | k),
            Imm::Cpi => {
                self.sub(a, k, 0, false);
            }
            Imm::Subi => {
                let result = self.sub(a, k, 0, false);
                self.set(d, result);
            }
            Imm::Sbci => {
                let result = self.sub(a, k, self.carry(), true);
                self.set(d, result);
            }
        }
    }

    #[inline(always)]
    fn logic(&mut self, d: u8, result: u8) {
        self.set(d, result);
        self.flags(Z | N | V | S, sign(result, false));
    }

    #[inline(always)]
    fn add(&mut self, d: u8, a: u8, b: u8, carry: u8) {
        let wide = u16::from(a) + u16::from(b) + u16::from(carry);
        let result = a.wrapping_add(b).wrapping_add(carry);
        self.set(d, result);
        let overflow = (a ^ result) & (b ^ result) & 0x80 != 0;
        let half = (a & 0x0f) + (b & 0x0f) + carry > 0x0f;
        let value = sign(result, overflow) | flag(half, H) | flag(wide > 0xff, C);
        self.flags(H | S | V | N | Z | C, value);
    }

    #[inline(always)]
    /// Sets the flags of `a - b - carry`. When it is `chained`, a zero keeps Z
    /// as it was, so a wide comparison ends with the Z of the whole.
    fn sub(&mut self, a: u8, b: u8, carry: u8, chained: bool) -> u8 {
        let result = a.wrapping_sub(b).wrapping_sub(carry);
        let overflow = (a ^ b) & (a ^ result) & 0x80 != 0;
        let borrow = u16::from(b) + u16::from(carry) > u16::from(a);
        let half = (b & 0x0f) + carry > a & 0x0f;
        let mut value = sign(result, overflow) | flag(half, H) | flag(borrow, C);
        if chained {
            value &= !Z | self.sreg & Z;
        }
        self.flags(H | S | V | N | Z | C, value);
        result
    }

    #[inline(always)]
    fn one(&mut self, op: One, d: u8) {
        let a = self.reg(d);
        // LSR, ROR and ASR: V is N xor C.
        let shift = |cpu: &mut Self, result: u8| {
            let carry = a & 1 == 1;
            let negative = result & 0x80 != 0;
            cpu.set(d, result);
            let value = sign(result, negative != carry) | flag(carry, C);
            cpu.flags(S | V | N | Z | C, value);
        };
        match op {
            One::Com => {
                self.logic(d, !a);
                self.flags(C, C);
            }
            One::Neg => {
                let result = self.sub(0, a, 0, false);
                self.set(d, result);
            }
            One::Swap => self.set(d, a.rotate_left(4)),
            One::Inc => {
                let result = a.wrapping_add(1);
                self.set(d, result);
                self.flags(S | V | N | Z, sign(result, result == 0x80));
            }
            One::Dec => {
                let result = a.wrapping_sub(1);
                self.set(d, result);
                self.flags(S | V | N | Z, sign(result, result == 0x7f));
            }
            One::Asr => shift(self, a & 0x80 | a >> 1),
            One::Lsr => shift(self, a >> 1),
            One::Ror => shift(self, self.carry() << 7 | a >> 1),
        }
    }
}

pub(crate) fn jump(from: usize, by: i16) -> usize {
    // Below zero it wraps to the end of the flash, as the counter does.
    (from + FLASH_WORDS).wrapping_add_signed(isize::from(by))
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Cpu {
        fn go(&mut self) -> Result<(), Unsupported> {
            self.step(self.next_end())
        }
    }

    #[test]
    fn sbi_on_pinb_flips_only_its_own_bit() {
        // sbi PORTB,0; sbi, cbi, sbi PINB,5
        let mut cpu = Cpu::new(&[0x9a28, 0x9a1d, 0x981d, 0x9a1d]);
        cpu.pins[0] = 0xff;
        for port in [0x01, 0x21, 0x21, 0x01] {
            cpu.go().unwrap();
            assert_eq!(cpu.ports[0].port, port);
        }
    }

    #[test]
    fn a_call_comes_back() {
        // rcall .+4; nop; nop; ret
        let mut cpu = Cpu::new(&[0xd002, 0, 0, 0x9508]);
        cpu.go().unwrap();
        assert_eq!((cpu.pc, cpu.sp, cpu.cycles), (3, 0x8fd, 3));
        cpu.go().unwrap();
        assert_eq!((cpu.pc, cpu.sp, cpu.cycles), (1, 0x8ff, 7));
    }

    #[test]
    fn stops_at_what_it_does_not_know() {
        let error = Cpu::new(&[]).go().unwrap_err();
        assert_eq!(error, "instruction 0xffff at 0x0000");
        // sts CLKPR, r16
        let error = Cpu::new(&[0x9300, 0x0061]).go().unwrap_err();
        assert_eq!(
            error,
            "write to CLKPR, of the clock divided for the whole chip, at 0x61, by the \
             instruction at 0x0000"
        );
        // in r16, 0x18
        let error = Cpu::new(&[0xb308]).go().unwrap_err();
        assert_eq!(
            error,
            "read of the I/O address 0x38, where the chip has no register, by the \
             instruction at 0x0000"
        );
    }
}
