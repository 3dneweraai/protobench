//! Registers, memory, the program counter and the ports. Knows cycles, not time.

use protobench_contracts::{State, Unfit, Value, state};

use crate::{
    Port,
    adc::{ADEN, Analog, Converter, Source},
    burst::{Watch, countdowns},
    chip::{Chip, Group, Many, Reg, Spot, Vector, kept},
    comparator::Comparator,
    diary::Diary,
    eeprom::Eeprom,
    flash::{Burner, Struck},
    names,
    op::{Imm, Mode, One, Op, Two, decode, is_long},
    spi::Spi,
    timer::{ICF, OCF, TOV, Timer},
    twi::Twi,
    uart::Uart,
    uses::Uses,
    watchdog::Watchdog,
};

/// Where the I/O that IN and OUT reach starts, among the data.
pub(crate) const IO: u16 = 0x20;

// The registers the engine goes by that only hold what was written to them.
// Every chip has them here, and a test holds each to it.
pub(crate) const EIMSK: u16 = 0x3d;
const SMCR: u16 = 0x53;
const MCUCR: u16 = 0x55;
const PRR: u16 = 0x64;
const PCICR: u16 = 0x68;
/// `EICRA`.
const EICR: u16 = 0x69;
/// `PCMSK0`, and the two after it.
const PCMSK: u16 = 0x6b;
/// `RAMPZ` and `EIND`, of a chip with more flash than Z reaches: what goes
/// before Z in ELPM and SPM, and in EIJMP and EICALL.
const RAMPZ: u16 = 0x5b;
const EIND: u16 = 0x5c;
pub(crate) const RAMPZ_KEPT: u8 = 0x03;
#[cfg(test)]
pub(crate) const CELLS: [(u16, &str); 9] = [
    (EIMSK, "EIMSK"),
    (SMCR, "SMCR"),
    (MCUCR, "MCUCR"),
    (PRR, "PRR"),
    (PCICR, "PCICR"),
    (EICR, "EICRA"),
    (PCMSK, "PCMSK0"),
    (PCMSK + 1, "PCMSK1"),
    (PCMSK + 2, "PCMSK2"),
];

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
/// Groups of pins that ask for the same interrupt when they change.
const GROUPS: usize = 3;
/// BREAK, which stops the chip for a debugger.
const BREAK: u16 = 0x9598;
/// A word of flash nothing was written to.
const ERASED: u16 = 0xffff;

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
pub(crate) struct Cpu<C: Chip> {
    flash: Vec<u16>,
    /// The same, decoded once: decoding is most of what an instruction costs.
    pub(crate) ops: Vec<Option<Op>>,
    /// The loops that only count down, by the instruction that ends them.
    pub(crate) countdowns: Vec<u8>,
    /// What was in it at first, once the program has written to it.
    given: Option<Vec<u16>>,
    burner: Burner<C>,
    /// The word any reset starts at: the bootloader's, if it was told there
    /// is one.
    first: usize,
    /// Where the boot section starts, in words, as the fuses say.
    section: usize,
    pub(crate) data: Box<C::Data>,
    pub(crate) sreg: u8,
    pub(crate) sp: u16,
    pub(crate) pc: usize,
    pub(crate) cycles: u64,
    /// The cycle what it is doing ends in. It writes to the I/O there, and
    /// reads it a cycle before.
    pub(crate) when: u64,
    pub(crate) ports: C::Ports<Port>,
    /// What their input buffers read.
    pub(crate) pins: C::Ports<u8>,
    /// The voltages the converter and the comparator see, and the supply.
    analog: Analog,
    pub(crate) converter: Converter<C>,
    comparator: Comparator,
    eeprom: Eeprom<C>,
    watchdog: Watchdog,
    /// `MCUSR`: why it last started.
    cause: u8,
    pub(crate) timers: C::Timers<Timer<C>>,
    pub(crate) uarts: C::Serials<Uart>,
    twi: Twi,
    spi: Spi,
    /// The high byte of a 16-bit register of timer 1, on its way in or out.
    temp: u8,
    /// `EIFR`, and the flags of `PCIFR`.
    outside: u8,
    changed: [Changed; GROUPS],
    /// Pins that went up or down since the program last saw them, and the
    /// count timer 1 had when its pin did.
    rose: C::Ports<u8>,
    fell: C::Ports<u8>,
    caught: C::Timers<Option<u16>>,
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
    pub(crate) diary: Option<Box<Diary<C::Address>>>,
    /// Whether it is such a stop that ended the run.
    pub(crate) paused: bool,
    /// The lowest the stack pointer was when something was put on the stack.
    pub(crate) deepest: u16,
    /// The loop it may be going around in.
    pub(crate) watch: Watch,
    /// What the program did with the pins.
    pub(crate) uses: Uses<C>,
    /// Never in bursts, for a test to compare with.
    #[cfg(test)]
    pub(crate) is_slow: bool,
}
// What the flash holds goes aside, see `snapshot`. Where a debugger stops is
// no part of what the chip is at.
kept!(struct Cpu {
    burner, sreg, sp, pc, cycles, when, analog, converter, comparator, eeprom,
    watchdog, cause, twi, spi, temp, outside, changed, wake,
    bite, held, asleep, depth, roused, nap, stale, touched, ported, deepest,
    watch, uses,
} many {
    data, ports, pins, timers, caught, uarts, rose, fell,
} leaves {
    flash, ops, countdowns, given, first, section, stops, passed, paused, diary,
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

impl<C: Chip> Cpu<C> {
    /// Cycles it takes to get to an interrupt's vector: the program counter
    /// goes on the stack on the way.
    const ENTRY: u64 = 2 + C::BACK as u64;
    /// And as many more to wake up first.
    const WAKING: u64 = 2 * Self::ENTRY;

    /// `program` fits in the flash; the rest of it stays erased.
    pub(crate) fn new(program: &[u16]) -> Self {
        let mut flash = vec![0xffff; C::FLASH];
        flash[..program.len()].copy_from_slice(program);
        let after = |at: usize| flash[(at + 1) % C::FLASH];
        let ops: Vec<_> = (0..C::FLASH)
            .map(|at| decode::<C>(flash[at], after(at)))
            .collect();
        let mut cpu = Self {
            flash,
            given: None,
            burner: Burner::new(16_000_000),
            first: 0,
            section: C::BOOT,
            countdowns: countdowns(&ops),
            ops,
            data: Box::new(C::Data::each(|_| 0)),
            sreg: 0,
            sp: 0,
            pc: 0,
            cycles: 0,
            ports: C::Ports::each(|_| Port::default()),
            pins: C::Ports::each(|_| 0),
            analog: Analog::new(5.0),
            converter: Converter::new(),
            comparator: Comparator::new(),
            eeprom: Eeprom::new(16_000_000),
            watchdog: Watchdog::new(16_000_000),
            cause: POWERED,
            timers: C::Timers::each(Timer::new),
            uarts: C::Serials::each(|_| Uart::new()),
            twi: Twi::new(),
            spi: Spi::new(),
            temp: 0,
            outside: 0,
            changed: [Changed::NOT; GROUPS],
            rose: C::Ports::each(|_| 0),
            fell: C::Ports::each(|_| 0),
            caught: C::Timers::each(|_| None),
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
            deepest: C::END - 1,
            watch: Watch::NEW,
            uses: Uses::new(),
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
    /// program, which has not begun. The section is this many bytes of the end
    /// of the flash, as the fuses say.
    pub(crate) fn boot(&mut self, bytes: usize) {
        self.keep_for_boot(bytes);
        (self.first, self.pc) = (self.section, self.section);
    }

    /// The boot section is this many bytes of the end of the flash, as the
    /// fuses say, whatever is in it.
    pub(crate) fn keep_for_boot(&mut self, bytes: usize) {
        self.section = C::FLASH - bytes / 2;
    }

    /// Power comes on: nothing is left of what was before, the EEPROM is as it
    /// left the factory, and the flash has the program it was given.
    pub(crate) fn reset(&mut self) {
        if let Some(given) = self.given.take() {
            self.flash = given;
            self.learn();
        }
        self.data.all_mut().fill(0);
        self.cycles = 0;
        self.pins = C::Ports::each(|_| 0);
        self.analog = Analog::new(self.analog.supply);
        self.eeprom.erase();
        self.uarts = C::Serials::each(|_| Uart::new());
        self.twi = Twi::new();
        self.spi = Spi::new();
        self.forget_edges();
        self.start(0);
        self.watchdog.restart(0, false);
        self.comparator = Comparator::new();
        self.cause = POWERED;
        self.uses = Uses::new();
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
        if self.pc >= C::FLASH {
            return Err(Unfit);
        }
        match written {
            Some(flash) if flash.len() == C::FLASH => {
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
        self.data.all_mut()[usize::from(IO)..usize::from(C::RAM)].fill(0);
        self.sreg = 0;
        // The stack starts at the end of the RAM.
        self.sp = C::END - 1;
        self.pc = self.first;
        let was_closed = self.burner.is_closed();
        self.burner.restart();
        if was_closed {
            self.learn();
        }
        self.ports = C::Ports::each(|_| Port::default());
        self.converter = Converter::new();
        self.timers = C::Timers::each(|n| Timer::starting(n, cycle));
        self.eeprom.restart();
        (self.temp, self.outside, self.changed) = (0, 0, [Changed::NOT; GROUPS]);
        self.caught = C::Timers::each(|_| None);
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
        for uart in self.uarts.all_mut() {
            uart.restart(end);
        }
        self.twi.restart();
        self.spi.restart();
        self.forget_edges();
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

    /// Nothing went up or down that the program has not seen.
    fn forget_edges(&mut self) {
        self.rose = C::Ports::each(|_| 0);
        self.fell = C::Ports::each(|_| 0);
    }

    /// The timer a register belongs to, if it is one whose answer depends on
    /// how far the timer has counted.
    pub(crate) fn timer_of(at: u16) -> Option<usize> {
        match C::reg(at) {
            Reg::TimerFlags(n) | Reg::Timer(n, _) => Some(usize::from(n)),
            _ => None,
        }
    }

    /// Reads for the instruction under way, in its last cycle.
    pub(crate) fn read(&mut self, at: u16) -> Result<u8, Unsupported> {
        if !(IO..C::RAM).contains(&at) {
            return match self.data.all().get(usize::from(at)) {
                Some(value) => Ok(*value),
                None => Err(format!("read past the RAM, at {at:#06x}")),
            };
        }
        let when = self.when - 1;
        match C::reg(at) {
            Reg::Pins(port) => self.look_at(port.into()),
            Reg::Comparator => self.uses.compared = true,
            // The timer catches up, so the next look at it is from close by.
            Reg::TimerFlags(n) => self.timers[usize::from(n)].run_to(when),
            Reg::Timer(n, which) => {
                let timer = &mut self.timers[usize::from(n)];
                timer.run_to(when);
                // The low byte of a 16-bit register takes the high one along,
                // so the two halves are of the same instant.
                match which {
                    4 if timer.is_wide() => self.temp = timer.count().to_le_bytes()[1],
                    6 => self.temp = timer.capture().to_le_bytes()[1],
                    _ => {}
                }
            }
            // Reading the SPI is part of how its flags go down.
            Reg::Spi(which) => self.stale |= self.spi.read(which.into(), when),
            // The converter catches up, and its low byte holds the number
            // still until the high one is read.
            Reg::Converter(which) => {
                self.converter.run_to(when, &self.analog);
                self.converter.read(which.into());
            }
            Reg::Serial(n, which) => {
                // Reading the data takes it out, and may take a request back.
                self.stale |= which == 6;
                return Ok(self.uarts[usize::from(n)].read(which.into(), when));
            }
            _ => {}
        }
        self.peek(at, when)
    }

    /// What a register holds at the cycle `when`, changing nothing.
    pub(crate) fn peek(&self, at: u16, when: u64) -> Result<u8, Unsupported> {
        if !(IO..C::RAM).contains(&at) {
            return match self.data.all().get(usize::from(at)) {
                Some(value) => Ok(*value),
                None => Err(format!("read past the RAM, at {at:#06x}")),
            };
        }
        Ok(match C::reg(at) {
            Reg::Kept(_) | Reg::Control | Reg::Savings => self.data[usize::from(at)],
            Reg::Pins(port) => self.pins[usize::from(port)],
            Reg::Direction(port) => self.ports[usize::from(port)].ddr,
            Reg::Port(port) => self.ports[usize::from(port)].port,
            Reg::StackLow => self.sp.to_le_bytes()[0],
            Reg::StackHigh => self.sp.to_le_bytes()[1],
            Reg::Flags => self.sreg,
            Reg::Converter(which) => {
                let converter = self.converter.ahead(when, &self.analog);
                converter.look(which.into())
            }
            Reg::Eeprom(which) => self.eeprom.read(which.into(), when),
            Reg::Comparator => self.comparator.read(when),
            Reg::Cause => self.cause,
            Reg::Watchdog => self.watchdog.read(when),
            Reg::Page => self.burner.read(when),
            Reg::TimerFlags(n) => self.timers[usize::from(n)].flags_at(when),
            Reg::TimerMask(n) => self.timers[usize::from(n)].mask,
            Reg::Timer(n, which) => {
                let timer = &self.timers[usize::from(n)];
                if timer.is_wide() {
                    self.peek_wide(timer, which, when)
                } else {
                    Self::peek_timer(timer, which, when)
                }
            }
            Reg::OutsideFlags => self.outside,
            Reg::ChangeFlags => {
                let up = |n: usize| u8::from(self.changed[n].first <= when) << n;
                up(0) | up(1) | up(2)
            }
            Reg::Spi(which) => self.spi.look(which.into(), when),
            // Reading the data would take it out: that is for a copy.
            Reg::Serial(n, which) => {
                let mut uart = self.uarts[usize::from(n)];
                uart.read(which.into(), when)
            }
            Reg::Bus(which) => self.twi.read(which.into()),
            // Their bits strike once and read as zero.
            // And none of the others may be up.
            Reg::Prescalers | Reg::Crystal | Reg::MoreSavings => 0,
            Reg::Nothing | Reg::Unknown => return Err(names::unknown::<C>("read of", at)),
        })
    }

    /// A register of a timer of 8 bits.
    fn peek_timer(timer: &Timer<C>, which: u8, when: u64) -> u8 {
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

    /// A register of a timer of 16.
    fn peek_wide(&self, timer: &Timer<C>, which: u8, when: u64) -> u8 {
        let [low, high] = match which {
            0 => return timer.control(0),
            1 => return timer.control(1),
            2 => return 0,
            4 => return timer.count_at(when).to_le_bytes()[0],
            6 => return timer.capture().to_le_bytes()[0],
            // The count and the capture come out in two halves of one instant.
            5 | 7 => return self.temp,
            8 | 9 => timer.compare(0),
            10 | 11 => timer.compare(1),
            _ => timer.compare(2),
        }
        .to_le_bytes();
        if which.is_multiple_of(2) { low } else { high }
    }

    /// Writes for the instruction under way, at its end.
    fn write(&mut self, at: u16, value: u8) -> Result<(), Unsupported> {
        if !(IO..C::RAM).contains(&at) {
            return match self.data.all_mut().get_mut(usize::from(at)) {
                Some(cell) => {
                    *cell = value;
                    Ok(())
                }
                None => Err(format!("write past the RAM, at {at:#06x}")),
            };
        }
        // A refusal says which register it was written to.
        let told = |what: Unsupported| names::written::<C>(&what, at);
        match C::reg(at) {
            Reg::StackLow => {
                self.sp = self.sp & 0xff00 | u16::from(value);
                return Ok(());
            }
            Reg::StackHigh => {
                self.sp = (self.sp & 0x00ff | u16::from(value) << 8) & C::STACK;
                return Ok(());
            }
            Reg::Flags => {
                self.sreg = value;
                return Ok(());
            }
            reg @ (Reg::Pins(port) | Reg::Direction(port) | Reg::Port(port)) => {
                let port = usize::from(port);
                let has = C::PORTS[port].pins;
                let written = &mut self.ports[port];
                match reg {
                    // Writing ones to PINx flips PORTx.
                    Reg::Pins(_) => written.port ^= value & has,
                    Reg::Direction(_) => written.ddr = value & has,
                    _ => written.port = value & has,
                }
                self.uses.set(port, *written);
                let ddr = self.ports[C::SPI.port].ddr;
                self.spi.held(C::SPI, ddr, self.when).map_err(told)?;
                // With the SPI off, a port moves its own pins and nothing
                // else. What starts a conversion is looked for at every write.
                if !self.spi.is_on() && self.converter.source().is_none() {
                    self.ported = true;
                    return Ok(());
                }
            }
            Reg::Spi(which) => {
                let ddr = self.ports[C::SPI.port].ddr;
                let written = self.spi.write(C::SPI, which.into(), value, self.when, ddr);
                written.map_err(told)?;
            }
            Reg::Converter(which @ 2..) => self.write_converter(which, value).map_err(told)?,
            Reg::Eeprom(0) if self.burner.is_busy(self.when) => {
                return Err(told(
                    "the EEPROM used while a page of flash is written".into(),
                ));
            }
            Reg::Eeprom(which) => {
                let written = self.eeprom.write(which.into(), value, self.when);
                let halt = written.map_err(told)?;
                // The processor stops for a few cycles after a read or a
                // write of it.
                if halt != 0 {
                    (self.asleep, self.nap) = (true, self.when + halt);
                }
            }
            Reg::Comparator => {
                self.uses.compared = true;
                self.comparator.write(value, self.when).map_err(told)?;
                self.compare(self.when);
            }
            // Its bits only go down, and only by a zero.
            Reg::Cause => self.cause &= value,
            Reg::Control if value & VECTORS_MOVED != 0 => {
                return Err(told(
                    "the interrupt vectors moved to the boot section".into(),
                ));
            }
            Reg::Control => self.data[usize::from(at)] = value & MCUCR_KEPT,
            Reg::Watchdog => {
                let bitten = self.cause & BITTEN != 0;
                let written = self.watchdog.write(value, self.when, bitten);
                written.map_err(told)?;
            }
            Reg::Page => self.burner.write(value, self.when).map_err(told)?,
            // A one written to a flag takes it down.
            Reg::TimerFlags(n) => self.timer(n.into()).flags &= !value,
            Reg::TimerMask(n) => {
                let timer = &mut self.timers[usize::from(n)];
                let has = match (timer.is_wide(), C::OUTPUTS) {
                    (false, _) => 0,
                    (true, 3) => ICF | OCF[2],
                    (true, _) => ICF,
                };
                timer.mask = value & (has | OCF[0] | OCF[1] | TOV);
            }
            Reg::OutsideFlags => self.outside &= !value,
            Reg::ChangeFlags => {
                for (n, flag) in self.changed.iter_mut().enumerate() {
                    if value >> n & 1 == 1 {
                        flag.lower(self.when);
                    }
                }
            }
            Reg::Kept(mask) => self.data[usize::from(at)] = value & mask,
            Reg::Prescalers => {
                if value & HELD != 0 {
                    return Err(told(
                        "the timers held while their prescalers start over".into(),
                    ));
                }
                // Timer 2 has a prescaler of its own, and the others share
                // one.
                let when = self.when;
                for timer in self.timers.all_mut() {
                    if value & if timer.is_apart() { 2 } else { 1 } != 0 {
                        timer.run_to(when);
                        timer.restart_prescaler();
                    }
                }
            }
            Reg::Timer(n, which) => {
                let n = usize::from(n);
                let written = if self.timers[n].is_wide() {
                    self.write_wide(n, which, value)
                } else {
                    self.write_timer(n, which, value)
                };
                written.map_err(told)?;
            }
            Reg::Crystal if value != 0 => {
                return Err(told("timer 2 on a crystal of its own".into()));
            }
            Reg::Crystal => {}
            Reg::Serial(n, which) => {
                let uart = &mut self.uarts[usize::from(n)];
                let written = uart.write(which.into(), value, self.when);
                written.map_err(told)?;
            }
            Reg::Bus(which) => {
                let off = self.data[usize::from(PRR)] & TWI_OFF != 0;
                let written = self.twi.write(which.into(), value, self.when, off);
                written.map_err(told)?;
            }
            Reg::MoreSavings => {
                let what = match value {
                    0 => return Ok(()),
                    1..8 => "a serial port",
                    _ => "a timer",
                };
                return Err(told(format!("{what} turned off to save power")));
            }
            Reg::Savings => {
                self.save_power(value).map_err(told)?;
                self.data[usize::from(at)] = value;
            }
            // The number the converter made is only read.
            Reg::Nothing | Reg::Unknown | Reg::Converter(_) => {
                return Err(names::unknown::<C>("write to", at));
            }
        }
        // Anything here may move a pin, or what the next interrupt waits for.
        (self.stale, self.touched) = (true, true);
        Ok(())
    }

    /// Stops at what `PRR` turns off while it is there to be used.
    fn save_power(&self, value: u8) -> Result<(), Unsupported> {
        let what = if value & SERIAL_OFF != 0 {
            "the serial port"
        } else if value & TIMERS_OFF != 0 {
            "a timer"
        } else if value & TWI_OFF != 0 && self.twi.is_on() {
            "the two-wire interface"
        } else if value & CONVERTER_OFF != 0 && self.converter.is_on() {
            "the converter"
        } else if value & SPI_OFF != 0 {
            "the SPI"
        } else {
            return Ok(());
        };
        Err(format!("{what} turned off to save power"))
    }

    /// Writes `ADCSRA`, `ADCSRB` or `ADMUX`, counted from `ADCL`.
    fn write_converter(&mut self, which: u8, value: u8) -> Result<(), Unsupported> {
        let off = self.data[usize::from(PRR)] & CONVERTER_OFF != 0;
        if off && which == 2 && value & ADEN != 0 {
            return Err("the converter turned off to save power".into());
        }
        self.converter.run_to(self.when, &self.analog);
        let was = self.is_triggered();
        self.converter
            .write(u16::from(which) - 2, value, self.cycles)?;
        let shown = self.converter.shown();
        if shown.on && (shown.busy || self.converter.source().is_some()) {
            self.uses.measured |= self.converter.input().map_or(0, |input| 1 << input);
        }
        // Going over to a flag that is up is an edge, and starts it.
        if which == 3 && !was && self.is_triggered() {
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
            Some(Source::Comparator) => self.comparator.is_up(self.when),
            Some(Source::Outside) => self.outside & 1 != 0,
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
            self.capture(1, cycle);
            self.timers[1].catch(count);
        }
        // Most of the time nothing listens to it.
        if !captures && self.comparator.asks() == asks && self.converter.source().is_none() {
            return false;
        }
        self.stale = true;
        true
    }

    /// A timer catches its count at `cycle`, which may start the converter.
    fn capture(&mut self, n: usize, cycle: u64) {
        if self.converter.source() == Some(Source::Timer(n, ICF))
            && !self.timers[n].is_up(ICF, cycle)
        {
            self.trip(cycle);
        }
    }

    /// The flag that starts the converter went up at `cycle`, by a pin.
    fn trip(&mut self, cycle: u64) {
        self.converter.run_to(cycle, &self.analog);
        self.converter.start(cycle);
    }

    /// The voltage on a pin changed, at `cycle`: only on one the converter or
    /// the comparator reads does it matter.
    pub(crate) fn volt(&mut self, cycle: u64, spot: Spot, volts: f64) {
        let measured = measured::<C>(spot);
        let compared = C::COMPARED.iter().position(|pin| *pin == spot);
        if measured.is_some() || compared.is_some() {
            self.volt_in(cycle, measured, compared, volts);
        }
    }

    /// The same, on an input of the converter, of the comparator, or of both.
    pub(crate) fn volt_in(
        &mut self,
        cycle: u64,
        measured: Option<usize>,
        compared: Option<usize>,
        volts: f64,
    ) {
        // What was measured up to here was the voltage before this one.
        self.converter.run_to(cycle, &self.analog);
        if let Some(input) = measured {
            self.analog.volts[input] = volts;
        }
        if let Some(input) = compared {
            self.analog.inputs[input] = volts;
        }
        if self.compare(cycle) {
            self.refresh();
        }
    }

    /// A timer, counted up to the write under way.
    fn timer(&mut self, n: usize) -> &mut Timer<C> {
        let timer = &mut self.timers[n];
        timer.run_to(self.when);
        timer
    }

    /// Writes a register of a timer of 8 bits.
    fn write_timer(&mut self, n: usize, which: u8, value: u8) -> Result<(), Unsupported> {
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

    /// Writes a register of a timer of 16. A high byte waits for its low one,
    /// and the two go in together.
    fn write_wide(&mut self, n: usize, which: u8, value: u8) -> Result<(), Unsupported> {
        let whole = u16::from_le_bytes([value, self.temp]);
        let timer = self.timer(n);
        match which {
            // The third output has the two bits below those of the others.
            0 if C::OUTPUTS == 3 => timer.set_control(0, value)?,
            0 => timer.set_control(0, value & 0xf3)?,
            1 => timer.set_control(1, value & 0xdf)?,
            2 => {
                for (x, strike) in [0x80, 0x40, 0x20].into_iter().enumerate().take(C::OUTPUTS) {
                    if value & strike != 0 {
                        timer.force(x);
                    }
                }
            }
            4 => timer.set_count(whole),
            6 => timer.set_capture(whole),
            8 => timer.set_compare(0, whole),
            10 => timer.set_compare(1, whole),
            12 => timer.set_compare(2, whole),
            _ => self.temp = value,
        }
        Ok(())
    }

    /// Which edges, or which level, an external interrupt asks at: `ISCn`.
    fn sense(&self, n: usize) -> u8 {
        self.data[usize::from(EICR) + n / 4] >> (2 * (n % 4)) & 3
    }

    /// Whether an external interrupt asks when its pin goes up, or down.
    fn hears(&self, n: usize, rising: bool) -> bool {
        match self.sense(n) {
            0 => false,
            1 => true,
            2 => !rising,
            _ => rising,
        }
    }

    /// Whether an external interrupt asks at the level of its pin, and does.
    fn is_low(&self, n: usize) -> bool {
        let (port, bit) = C::OUTSIDE[n];
        self.sense(n) == 0 && self.pins[port] >> bit & 1 == 0
    }

    /// Whether an external interrupt is let ask.
    fn is_let(&self, n: usize) -> bool {
        self.data[usize::from(EIMSK)] >> n & 1 == 1
    }

    /// Whether an external interrupt asks for itself.
    fn asks_outside(&self, n: usize) -> bool {
        self.is_let(n) && (self.outside >> n & 1 == 1 || self.is_low(n))
    }

    /// From which cycle a group of pins of which one changed asks for an
    /// interrupt; `u64::MAX` when it does not.
    fn asks_changed(&self, n: usize) -> u64 {
        if self.data[usize::from(PCICR)] >> n & 1 == 1 {
            self.changed[n].first
        } else {
            u64::MAX
        }
    }

    /// The interrupt to serve at the cycle `at`: of those asked for and
    /// enabled, the one with the lowest vector.
    fn asked(&self, at: u64) -> Option<(u8, Vector)> {
        let mut all = (0..).zip(C::VECTORS.iter().copied());
        all.find(|(_, vector)| self.is_asked(*vector, at))
    }

    fn is_asked(&self, vector: Vector, at: u64) -> bool {
        match vector {
            Vector::Reset | Vector::Page => false,
            Vector::Outside(n) => self.asks_outside(n.into()),
            Vector::Change(n) => self.asks_changed(n.into()) <= at,
            Vector::Timer(n, flag) => {
                let timer = &self.timers[usize::from(n)];
                timer.mask & flag != 0 && timer.is_up(flag, at)
            }
            Vector::Serial(n, flag) => self.uarts[usize::from(n)].is_asked(flag, at),
            Vector::Spi => self.spi.asks() <= at,
            Vector::Converter => self.converter.asks() <= at,
            Vector::Bus => self.twi.asks() <= at,
            Vector::Watchdog => self.watchdog.asks() <= at,
            Vector::Eeprom => self.eeprom.asks() <= at,
            Vector::Comparator => self.comparator.asks() <= at,
        }
    }

    /// Finds again from which cycle an interrupt is asked for, and from which
    /// the watchdog resets the chip.
    pub(crate) fn refresh(&mut self) {
        self.stale = false;
        if let Some(source) = self.converter.source() {
            self.expect(source);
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
        let now = if (0..C::OUTSIDE.len()).any(|n| self.asks_outside(n)) {
            0
        } else {
            u64::MAX
        };
        let now = (0..GROUPS).fold(now, |now, n| now.min(self.asks_changed(n)));
        let timers = self.timers.all().iter().filter_map(Timer::asks).min();
        let uarts = self.uarts.all().iter().map(Uart::asks);
        uarts
            .fold(now, u64::min)
            .min(timers.unwrap_or(u64::MAX))
            .min(self.spi.asks())
            .min(self.converter.asks())
            .min(self.twi.asks())
            .min(self.watchdog.asks())
            .min(self.eeprom.asks())
            .min(self.comparator.asks())
    }

    /// The same in a sleep deeper than idle, where only a few things are
    /// heard: an external interrupt by its level, and by an edge only where
    /// the chip finds one with no clock, a pin
    /// that changed, the watchdog; the converter and the EEPROM in the sleep
    /// that is for measuring in quiet; and timer 2 where it is left running.
    fn rouses(&self) -> u64 {
        let asks = self.watchdog.asks();
        let mut asks = (0..GROUPS).fold(asks, |asks, n| asks.min(self.asks_changed(n)));
        let edges = self.outside & C::UNCLOCKED;
        let is_heard = |n| self.is_low(n) || edges >> n & 1 == 1;
        if (0..C::OUTSIDE.len()).any(|n| self.is_let(n) && is_heard(n)) {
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
    fn expect(&mut self, source: Source) {
        self.converter.run_to(self.cycles, &self.analog);
        let rises = match source {
            Source::Timer(n, flag) => self.timers[n].rises(flag),
            Source::Comparator => {
                self.comparator.run_to(self.cycles);
                self.comparator.rises()
            }
            // By itself, or by a pin, which no one knows when moves.
            Source::Free | Source::Outside => return,
        };
        self.converter.expect(rises.unwrap_or(u64::MAX));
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
            Self::ENTRY
        }
    }

    /// Cycles from what wakes it to those of waking, in the sleep it is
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
            // The crystal is steady and the cycles of waking are over.
            // It is awake, and what woke it is served from here like any
            // other, if it still asks: a level may be gone by now, and then
            // the program goes on after SLEEP with no interrupt.
            self.thaw(end - (Self::WAKING - Self::ENTRY));
            (self.asleep, self.cycles, self.roused) = (false, end, None);
            self.refresh();
            return Ok(());
        }
        let at = if asleep {
            end - Self::WAKING
        } else {
            self.cycles
        };
        let Some((vector, asked)) = self.asked(at) else {
            self.roused = None;
            self.refresh();
            return Ok(());
        };
        // Being served is what takes the request back.
        match asked {
            Vector::Outside(n) => self.outside &= !(1 << n),
            Vector::Change(n) => self.changed[usize::from(n)].lower(end),
            Vector::Timer(n, flag) => {
                let timer = &mut self.timers[usize::from(n)];
                timer.run_to(at);
                timer.flags &= !flag;
            }
            Vector::Serial(n, flag) => self.uarts[usize::from(n)].served(flag, at),
            Vector::Spi => {
                self.spi.run_to(at);
                self.spi.served();
            }
            Vector::Converter => {
                self.converter.run_to(at, &self.analog);
                self.converter.served();
            }
            Vector::Watchdog => self.watchdog.served(at),
            Vector::Comparator => {
                self.comparator.run_to(at);
                self.comparator.served();
            }
            Vector::Bus | Vector::Eeprom | Vector::Reset | Vector::Page => {}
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
                let mut talking = false;
                for uart in self.uarts.all_mut() {
                    uart.run_to(when);
                    talking |= !uart.rests();
                }
                self.spi.run_to(when);
                let stopped = if talking {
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
                for (n, timer) in self.timers.all_mut().iter_mut().enumerate() {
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
        for timer in self.timers.all_mut() {
            timer.resume(cycle);
        }
        self.converter.resume(cycle);
        for uart in self.uarts.all_mut() {
            uart.wake(cycle);
        }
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
        let mut counted = false;
        // A pin that changed needs none, and there it does not wait for any.
        for group in C::CHANGES {
            if group.port == port && self.picks(group) >> bit & 1 == 1 {
                self.changed[group.mask].raise(if deep { cycle } else { cycle + SEEN });
                self.stale = true;
            }
        }
        if self.converter.source() == Some(Source::Outside)
            && C::OUTSIDE[0] == (port, bit)
            && !deep
            && self.outside & 1 == 0
            && self.hears(0, rising)
        {
            self.trip(cycle);
        }
        for (n, reach) in C::TIMERS.all().iter().enumerate() {
            // A timer catches its count here, unless the comparator took
            // that place, as it may of timer 1.
            if reach.capture == Some((port, bit))
                && !deep
                && !(n == 1 && self.comparator.captures())
                && let Some(count) = self.timers[n].caught(rising, cycle)
            {
                self.capture(n, cycle);
                self.caught[n] = Some(count);
            }
            // Or counts the edges, when told to.
            if reach.clock == Some((port, bit)) && self.timers[n].pin(rising, cycle) {
                self.touched = true;
                counted = true;
            }
        }
        // The serial port hears at once.
        let mut heard = false;
        for (uart, pins) in self.uarts.all_mut().iter_mut().zip(C::SERIALS.all()) {
            if (port, bit) != pins.receives {
                continue;
            }
            if deep {
                uart.miss(rising);
            } else {
                uart.hear(rising, cycle);
                heard = uart.listens();
            }
        }
        if counted || heard {
            self.refresh();
        }
        if port == C::TWI.port
            && let Some(line) = C::TWI.bits.iter().position(|wire| u16::from(*wire) == bit)
        {
            self.twi.pin(line, rising, cycle);
        }
        // Out of master mode, the SPI lets go of its pins.
        if port == C::SPI.port {
            let ddr = self.ports[port].ddr;
            if self.spi.pin(C::SPI, bit, rising, cycle, ddr)? {
                (self.stale, self.touched) = (true, true);
            }
        }
        Ok(())
    }

    /// The pins of its port that a group looks at now.
    fn picks(&self, group: &Group) -> u8 {
        self.data[usize::from(PCMSK) + group.mask] >> group.shift & group.pins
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
    pub(crate) fn see(&mut self, levels: C::Ports<u8>) {
        self.pins = levels;
        if !self.is_still() {
            self.edges();
        }
    }

    /// Whether no pin moved that the program has not seen.
    #[inline]
    fn is_still(&self) -> bool {
        let none = |all: &C::Ports<u8>| all.all().iter().all(|pins| *pins == 0);
        none(&self.rose) && none(&self.fell)
    }

    /// Whether the program has seen everything there was on the pins.
    #[inline]
    pub(crate) fn has_seen(&self, levels: C::Ports<u8>) -> bool {
        self.pins.all() == levels.all() && self.is_still()
    }

    fn edges(&mut self) {
        let before = self.outside;
        // Most edges of an external interrupt need the clock of the I/O to be
        // found, which a sleep deeper than idle stops.
        let is_awake = self.depth == IDLE;
        if is_awake || C::UNCLOCKED != 0 {
            for (n, (port, bit)) in C::OUTSIDE.iter().copied().enumerate() {
                if !is_awake && C::UNCLOCKED >> n & 1 == 0 {
                    continue;
                }
                let moved = |pins: &C::Ports<u8>| pins[port] >> bit & 1 == 1;
                let (rose, fell) = (moved(&self.rose), moved(&self.fell));
                let asks = rose && self.hears(n, true) || fell && self.hears(n, false);
                self.outside |= u8::from(asks) << n;
            }
        }
        self.forget_edges();
        let mut caught = false;
        for (timer, count) in self.timers.all_mut().iter_mut().zip(self.caught.all_mut()) {
            if let Some(count) = count.take() {
                timer.catch(count);
                caught = true;
            }
        }
        // An edge nothing listens to changes nothing. An external interrupt
        // may listen to the level.
        if self.stale
            || caught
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
            Self::WAKING
        } else {
            Self::WAKING - Self::ENTRY
        };
        (from + self.starting() + waking).min(reset)
    }

    /// The ports as the pins get them at the cycle `when`: a timer that has
    /// taken an output puts its own level where PORT's would be, and the
    /// two-wire interface, brought up to then, takes its two pins.
    pub(crate) fn pads_at(&mut self, when: u64) -> C::Ports<Port> {
        if self.twi.next() <= when {
            self.twi.run_to(when);
            self.refresh();
        }
        let mut ports = self.ports;
        self.twi.pads(C::TWI, &mut ports[C::TWI.port]);
        for (timer, reach) in self.timers.all().iter().zip(C::TIMERS.all()) {
            if !timer.drives_any() {
                continue;
            }
            let timer = timer.ahead(when);
            for (x, spot @ &(port, bit)) in reach.outputs.iter().enumerate() {
                if !timer.drives(x) || ports[port].ddr >> bit & 1 == 0 {
                    continue;
                }
                let mut high = timer.out[x];
                // Timer 1 comes after timer 0 here, whose level is there now.
                if x == 2 && C::MODULATED == Some(*spot) && self.timers[0].drives(0) {
                    let other = ports[port].port >> bit & 1 == 1;
                    let is_either = self.ports[port].port >> bit & 1 == 1;
                    high = if is_either {
                        high | other
                    } else {
                        high & other
                    };
                }
                let port = &mut ports[port];
                port.port = port.port & !(1 << bit) | u8::from(high) << bit;
            }
        }
        let shared = C::SPI.shared.is_some_and(|(n, x)| self.timers[n].drives(x));
        self.spi.take(C::SPI, when, &mut ports[C::SPI.port], shared);
        // A serial port takes TXD to send, and makes RXD an input to listen.
        for (uart, pins) in self.uarts.all().iter().zip(C::SERIALS.all()) {
            if let Some(high) = uart.drives(when) {
                let (port, bit) = pins.sends;
                let port = &mut ports[port];
                port.ddr |= 1 << bit;
                port.port = port.port & !(1 << bit) | u8::from(high) << bit;
            }
            if uart.listens() {
                let (port, bit) = pins.receives;
                ports[port].ddr &= !(1 << bit);
            }
        }
        // `PUD` leaves no input pulled up.
        if self.data[usize::from(MCUCR)] & NO_PULL_UPS != 0 {
            for port in ports.all_mut() {
                port.port &= port.ddr;
            }
        }
        ports
    }

    /// The first cycle after `after` at which a timer, a serial port or the
    /// SPI moves a pin, or the two-wire interface has something to do;
    /// `u64::MAX` when none will.
    pub(crate) fn next_edge(&self, after: u64) -> u64 {
        let moves = |timer: &Timer<C>| timer.ahead(after).moves();
        let timers = self.timers.all().iter();
        let uarts = self.uarts.all().iter().map(|uart| uart.moves(after));
        timers
            .filter_map(moves)
            .min()
            .unwrap_or(u64::MAX)
            .min(uarts.min().unwrap_or(u64::MAX))
            .min(self.spi.moves(after))
            .min(self.twi.next())
    }

    /// How each serial port is set up, as [`crate::Serial`] keeps it.
    pub(crate) fn serials(&self) -> C::Serials<u64> {
        C::Serials::each(|n| self.uarts[n].setup())
    }

    /// Brings the timers to where the program is, so what is asked of them
    /// next starts from close by.
    pub(crate) fn settle(&mut self) {
        for timer in self.timers.all_mut() {
            timer.run_to(self.cycles);
        }
        for uart in self.uarts.all_mut() {
            uart.run_to(self.cycles);
        }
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
        for byte in &(at % C::FLASH).to_le_bytes()[..usize::from(C::BACK)] {
            self.push(*byte)?;
        }
        Ok(())
    }

    fn pop_pc(&mut self) -> Result<usize, Unsupported> {
        let mut at = 0;
        for _ in 0..C::BACK {
            at = at << 8 | usize::from(self.pop()?);
        }
        Ok(at)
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
        1 + usize::from(is_long(self.flash[(self.pc + 1) % C::FLASH]))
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
            | Op::Ijmp { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Load { .. }
            | Op::Store { .. }
            | Op::Lds { .. }
            | Op::Sts { .. } => 2,
            Op::Jmp { .. } | Op::Lpm { .. } => 3,
            Op::Rcall { .. } | Op::Icall { .. } => 1 + u64::from(C::BACK),
            Op::Call { .. } | Op::Ret { .. } => 2 + u64::from(C::BACK),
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
                self.pc = next % C::FLASH;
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
        if let Reg::Pins(port) = C::reg(at) {
            self.uses.look(port.into(), bit);
        }
    }

    /// The pins the serial ports, the SPI and the two-wire interface have, a
    /// byte for each port.
    pub(crate) fn on_bus(&self) -> C::Ports<u8> {
        let mut all = C::Ports::each(|_| 0);
        if self.spi.is_on() {
            let pins = C::SPI;
            all[pins.port] |= pins.ss | pins.mosi | pins.miso | pins.sck;
        }
        if self.twi.is_on() {
            let [data, clock] = C::TWI.bits;
            all[C::TWI.port] |= 1 << data | 1 << clock;
        }
        let mut serial = |(port, bit): Spot, is_on| all[port] |= flag(is_on, 1 << bit);
        for (uart, pins) in self.uarts.all().iter().zip(C::SERIALS.all()) {
            serial(pins.receives, uart.listens());
            serial(pins.sends, uart.sends());
        }
        all
    }

    /// The pins an interrupt or a counter waits for, a byte for each port.
    pub(crate) fn awaited(&self) -> C::Ports<u8> {
        let mut all = C::Ports::each(|_| 0);
        for group in C::CHANGES {
            let is_on = self.data[usize::from(PCICR)] >> group.mask & 1 == 1;
            all[group.port] |= flag(is_on, 0xff) & self.picks(group);
        }
        for (n, (port, bit)) in C::OUTSIDE.iter().copied().enumerate() {
            all[port] |= u8::from(self.is_let(n)) << bit;
        }
        for (timer, reach) in self.timers.all().iter().zip(C::TIMERS.all()) {
            if let Some((port, bit)) = reach.capture {
                all[port] |= u8::from(timer.mask & ICF != 0) << bit;
            }
            if let Some((port, bit)) = reach.clock {
                all[port] |= u8::from(timer.control(1) & 0x07 >= 6) << bit;
            }
        }
        all
    }

    /// The instruction at a word of the flash, wherever a debugger stops.
    pub(crate) fn op_at(&self, at: usize) -> Option<Op> {
        let at = at % C::FLASH;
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
        self.flash[at % C::FLASH]
    }

    pub(crate) fn eeprom(&self) -> &C::Eeprom {
        self.eeprom.bytes()
    }

    pub(crate) fn timers(&self) -> &C::Timers<Timer<C>> {
        &self.timers
    }

    pub(crate) fn look_converter(&self) -> crate::ConverterLook {
        self.converter.ahead(self.cycles, &self.analog).shown()
    }

    /// What is at an address of the data now, for who looks from outside:
    /// both halves of a register of 16 bits as they are, and the serial port
    /// with nothing taken out of it.
    pub(crate) fn look(&self, at: u16) -> Option<u8> {
        let when = self.cycles;
        if let Reg::Timer(n, which @ (5 | 7)) = C::reg(at) {
            let timer = self.timers[usize::from(n)].ahead(when);
            let whole = if which == 5 {
                timer.count()
            } else {
                timer.capture()
            };
            return Some(whole.to_le_bytes()[1]);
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
        self.stops = stops.filter(|at| *at < C::FLASH).collect();
        for at in &self.stops {
            self.ops[*at] = None;
        }
        if self.burner.is_closed() {
            self.ops[..C::RESIDENT].fill(None);
        }
    }

    /// Decodes the flash again, after it changed or was let in again.
    #[cold]
    fn learn(&mut self) {
        self.ops = (0..C::FLASH).map(|at| self.decoded(at)).collect();
        self.countdowns = countdowns(&self.ops);
        for at in &self.stops {
            self.ops[*at] = None;
        }
        // With nothing decoded there, whatever goes there is caught at no
        // cost to a program that does not.
        if self.burner.is_closed() {
            self.ops[..C::RESIDENT].fill(None);
        }
    }

    /// Whether part of the flash is shut, because of a page that was written.
    pub(crate) fn is_closed(&self) -> bool {
        self.burner.is_closed()
    }

    /// Whether an LPM that begins at the cycle `when` may read anything but
    /// what is in the flash.
    pub(crate) fn is_apart(&self, when: u64) -> bool {
        self.burner.is_closed() || self.burner.is_aside(when)
    }

    /// Whether the word `at` cannot be run nor read, because of a page that
    /// was written.
    fn is_shut(&self, at: usize) -> bool {
        self.burner.is_closed() && at < C::RESIDENT
    }

    /// SPM: the program writes to its own flash.
    #[cold]
    fn burn(&mut self) -> Result<(), Unsupported> {
        if self.pc < self.section {
            return Err(format!(
                "SPM outside the last {} bytes of the flash, where the chip of {} ignores it",
                (C::FLASH - self.section) * 2,
                C::BOARD
            ));
        }
        // EEPE.
        if self.eeprom.read(0, self.when) & 1 << 1 != 0 {
            return Err("SPM while the EEPROM is written".into());
        }
        let (at, word) = (self.aimed(true), self.pair(0));
        let struck = self.burner.strike(at, word, self.when)?;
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
        let cells = &mut self.flash[page..page + C::PAGE];
        match struck {
            Struck::Written(_, words) => {
                for (cell, word) in cells.iter_mut().zip(words.all()) {
                    *cell &= *word;
                }
            }
            _ => cells.fill(0xffff),
        }
        self.learn();
        // The part it runs from cannot be written under it: it stops.
        if page >= C::RESIDENT {
            (self.asleep, self.nap) = (true, self.burner.done());
        }
        Ok(())
    }

    /// It does not stop where it is now, only when it comes back.
    pub(crate) fn pass(&mut self) {
        self.passed = self.cycles;
    }

    fn decoded(&self, at: usize) -> Option<Op> {
        decode::<C>(self.flash[at], self.flash[(at + 1) % C::FLASH])
    }

    /// Says which instruction did something that is not simulated.
    #[cold]
    pub(crate) fn blamed(what: &str, at: usize) -> Unsupported {
        format!("{what}, by the instruction at {:#06x}", at * 2)
    }

    /// What it does at a word that has nothing to do: the instruction it
    /// stopped before, once it is told to go on, and nothing at an erased word
    /// of the boot section. A new Nano starts 1.5 KB before its bootloader, and
    /// the chip runs over what is erased up to it.
    #[cold]
    fn passing(&self, at: usize) -> Option<Op> {
        let is_before_a_bootloader = self.first != 0 && at >= self.first;
        if is_before_a_bootloader && self.flash[at] == ERASED && !self.is_shut(at) {
            return Some(Op::Nop);
        }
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
            Op::Lpm { d, after, far } if self.burner.is_aside(self.cycles) => {
                let boot = (C::FLASH - self.section) * 2;
                let value = self.burner.aside(self.aimed(far), boot)?;
                self.set(d, value);
                if after {
                    self.set_pair(30, self.pair(30).wrapping_add(1));
                }
            }
            Op::Lpm { far, .. } if self.is_shut(self.aimed(far) / 2 % C::FLASH) => {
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
                let old = if matches!(C::reg(at), Reg::Pins(_)) {
                    0
                } else {
                    self.read(at)?
                };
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
                    return Ok(Self::jump(next, i16::from(k)));
                }
            }
            Op::Rjmp { k } => return Ok(Self::jump(next, k)),
            Op::Rcall { k } => {
                self.push_pc(next)?;
                return Ok(Self::jump(next, k));
            }
            Op::Jmp { page, k } => return Ok(Self::whole(page, k)),
            Op::Call { page, k } => {
                self.push_pc(next + 1)?;
                return Ok(Self::whole(page, k));
            }
            Op::Ijmp { far } => return Ok(self.pointed(far)),
            Op::Icall { far } => {
                self.push_pc(next)?;
                return Ok(self.pointed(far));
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
            Op::Lpm { d, after, far } => {
                let at = self.aimed(far);
                let word = self.flash[at / 2 % C::FLASH];
                self.set(d, word.to_le_bytes()[at % 2]);
                if after {
                    let old = self.pair(30);
                    self.set_pair(30, old.wrapping_add(1));
                    // ELPM goes on into the next 64 KB.
                    if C::IS_FAR && far && old == u16::MAX {
                        let page = &mut self.data[usize::from(RAMPZ)];
                        *page = page.wrapping_add(1) & RAMPZ_KEPT;
                    }
                }
            }
            _ => {}
        }
    }

    /// The word a jump of two words goes to.
    #[inline]
    pub(crate) fn whole(page: u8, k: u16) -> usize {
        if C::IS_FAR {
            usize::from(page) << 16 | usize::from(k)
        } else {
            usize::from(k)
        }
    }

    /// The word Z points at for a jump, after `EIND` when it goes `far`.
    #[inline]
    pub(crate) fn pointed(&self, far: bool) -> usize {
        self.beyond(EIND, far) | usize::from(self.pair(30))
    }

    /// The byte of the flash Z points at, after `RAMPZ` when it reads `far`.
    #[inline]
    fn aimed(&self, far: bool) -> usize {
        self.beyond(RAMPZ, far) | usize::from(self.pair(30))
    }

    /// What a register puts before the 16 bits of Z. A chip Z is enough for
    /// has none.
    #[inline]
    fn beyond(&self, at: u16, far: bool) -> usize {
        if C::IS_FAR && far {
            usize::from(self.data[usize::from(at)]) << 16
        } else {
            0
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
impl<C: Chip> Cpu<C> {
    /// Where a jump by `by` words goes, short of going around the flash.
    #[inline(always)]
    pub(crate) fn jump(from: usize, by: i16) -> usize {
        // Below zero it wraps to the end of the flash, as the counter does.
        (from + C::FLASH).wrapping_add_signed(isize::from(by))
    }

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

/// The input of the converter that a pin is, if it is one.
#[inline]
pub(crate) fn measured<C: Chip>((port, bit): Spot) -> Option<usize> {
    let mut groups = C::MEASURED.iter();
    let group = groups.find(|group| group.port == port && group.pins >> bit & 1 == 1)?;
    Some(group.first + usize::from(bit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chip::M328p;

    type Cpu = super::Cpu<M328p>;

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
