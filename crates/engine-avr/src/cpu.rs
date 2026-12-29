//! Registers, memory, the program counter and the ports. Knows cycles, not time.

use crate::{
    Port,
    op::{Imm, Mode, One, Op, Two, decode, is_long},
    spi::Spi,
    timer::{ICF, OCF, TOV, Timer},
    twi::Twi,
    uart::Uart,
};

/// Flash of the `ATmega328P`, in 16-bit words.
pub(crate) const FLASH_WORDS: usize = 16 * 1024;
/// Registers, I/O and 2 KB of RAM share one address space.
const DATA: usize = 0x900;
/// Where the I/O that IN and OUT reach starts in it.
const IO: u16 = 0x20;
/// Where the RAM starts in it.
const RAM: u16 = 0x100;

/// PINB, DDRB, PORTB, then the same for C and D.
const PORTS: u16 = IO + 0x03;
const PORTS_END: u16 = PORTS + 9;
/// TIFR0, TIFR1 and TIFR2.
const TIFR: u16 = 0x35;
const TIFR_END: u16 = TIFR + 2;
const PCIFR: u16 = 0x3b;
const EIFR: u16 = 0x3c;
const EIMSK: u16 = 0x3d;
const GTCCR: u16 = 0x43;
/// TCCR0A, TCCR0B, TCNT0, OCR0A and OCR0B.
const TIMER0: u16 = 0x44;
const TIMER0_END: u16 = TIMER0 + 4;
/// SPCR, SPSR and SPDR.
const SPI: u16 = 0x4c;
const SPI_END: u16 = SPI + 2;
const SMCR: u16 = 0x53;
const PCICR: u16 = 0x68;
const EICRA: u16 = 0x69;
/// PCMSK0, PCMSK1 and PCMSK2.
const PCMSK: u16 = 0x6b;
const PCMSK_END: u16 = PCMSK + 2;
/// TIMSK0, TIMSK1 and TIMSK2.
const TIMSK: u16 = 0x6e;
const TIMSK_END: u16 = TIMSK + 2;
const ADCL: u16 = 0x78;
const ADCH: u16 = 0x79;
const ADCSRA: u16 = 0x7a;
const ADCSRB: u16 = 0x7b;
const ADMUX: u16 = 0x7c;
/// Only turns input buffers off, to save power.
const DIDR0: u16 = 0x7e;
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
const SERIAL: u16 = 0xc0;
const SERIAL_END: u16 = SERIAL + 6;
const SERIAL_GAP: u16 = SERIAL + 3;
/// TWBR, TWSR, TWAR, TWDR, TWCR and TWAMR.
const TWI: u16 = 0xb8;
const TWI_END: u16 = TWI + 5;
const GPIOR0: u16 = IO + 0x1e;
const GPIOR1: u16 = IO + 0x2a;
const GPIOR2: u16 = IO + 0x2b;
const SPL: u16 = IO + 0x3d;
const SPH: u16 = IO + 0x3e;
const SREG: u16 = IO + 0x3f;

/// `PRTIM2`, `PRTIM0` and `PRTIM1`, which stop a timer.
const TIMERS_OFF: u8 = 1 << 6 | 1 << 5 | 1 << 3;
/// `PRUSART0`, which stops the serial port.
const SERIAL_OFF: u8 = 1 << 1;
/// `PRTWI`, which stops the two-wire interface.
const TWI_OFF: u8 = 1 << 7;
/// `PRSPI`, which stops the SPI.
const SPI_OFF: u8 = 1 << 2;
/// `TSM`, which holds the prescalers at zero.
const HELD: u8 = 1 << 7;
/// `SE`, without which SLEEP does nothing.
const SLEEP_ENABLED: u8 = 1 << 0;

/// Cycles it takes to get to an interrupt's vector: the program counter goes
/// on the stack on the way.
const ENTRY: u64 = 4;
/// And four more to wake up first.
const WAKING: u64 = 8;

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
}

const C: u8 = 1 << 0;
const Z: u8 = 1 << 1;
const N: u8 = 1 << 2;
const V: u8 = 1 << 3;
const S: u8 = 1 << 4;
const H: u8 = 1 << 5;
const T: u8 = 1 << 6;
const I: u8 = 1 << 7;

/// Something the program did that is not simulated.
pub(crate) type Unsupported = String;

/// The converter from voltage to number.
#[derive(Debug, Clone, Copy, Default)]
struct Converter {
    /// `ADMUX` and `ADCSRA`, without what the chip itself sets.
    mux: u8,
    control: u8,
    /// The last number, and the one before, still there while it converts.
    value: u16,
    before: u16,
    /// The cycle the last conversion ends in.
    done: u64,
    /// Whether one ended and nobody cleared the flag.
    flagged: bool,
    /// The first one after it is turned on takes longer.
    warm: bool,
}

const ADEN: u8 = 1 << 7;
const ADSC: u8 = 1 << 6;
const ADATE: u8 = 1 << 5;
const ADIF: u8 = 1 << 4;
const ADIE: u8 = 1 << 3;
/// To the left: the high byte alone is the number in 8 bits.
const ADLAR: u8 = 1 << 5;
/// The chip's own reference, in volts.
const BANDGAP: f64 = 1.1;

// Four things that are so or not, and none says anything of another.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub(crate) struct Cpu {
    flash: Vec<u16>,
    /// The same, decoded once: decoding is most of what an instruction costs.
    ops: Vec<Option<Op>>,
    data: Box<[u8; DATA]>,
    sreg: u8,
    sp: u16,
    pc: usize,
    pub(crate) cycles: u64,
    /// The cycle what it is doing ends in. It writes to the I/O there, and
    /// reads it a cycle before.
    when: u64,
    /// Ports B, C and D.
    pub(crate) ports: [Port; 3],
    /// What their input buffers read.
    pub(crate) pins: [u8; 3],
    /// The voltages on port C, for the converter, and the supply.
    pub(crate) volts: [f64; 8],
    pub(crate) supply: f64,
    converter: Converter,
    timers: [Timer; 3],
    uart: Uart,
    twi: Twi,
    spi: Spi,
    /// The high byte of a 16-bit register of timer 1, on its way in or out.
    temp: u8,
    /// `EIFR` and `PCIFR`.
    outside: u8,
    changed: u8,
    /// Pins that went up or down since the program last saw them, and the
    /// count timer 1 had when its pin did.
    rose: [u8; 3],
    fell: [u8; 3],
    caught: Option<u16>,
    /// From which cycle something enabled asks for an interrupt; `u64::MAX`
    /// when nothing will.
    wake: u64,
    /// The instruction after the one that lets interrupts in runs first.
    held: bool,
    /// After SLEEP, until an interrupt.
    asleep: bool,
    /// Something `wake` depends on was written.
    stale: bool,
    /// Something the pins depend on was written.
    pub(crate) touched: bool,
}

fn flag(on: bool, mask: u8) -> u8 {
    if on { mask } else { 0 }
}

/// N, V, Z and S of an 8-bit result.
fn sign(result: u8, overflow: bool) -> u8 {
    let negative = result & 0x80 != 0;
    flag(result == 0, Z) | flag(negative, N) | flag(overflow, V) | flag(negative != overflow, S)
}

impl Cpu {
    /// `program` fits in the flash; the rest of it stays erased.
    pub(crate) fn new(program: &[u16]) -> Self {
        let mut flash = vec![0xffff; FLASH_WORDS];
        flash[..program.len()].copy_from_slice(program);
        let after = |at: usize| flash[(at + 1) % FLASH_WORDS];
        let ops = (0..FLASH_WORDS)
            .map(|at| decode(flash[at], after(at)))
            .collect();
        let mut cpu = Self {
            flash,
            ops,
            data: Box::new([0; DATA]),
            sreg: 0,
            sp: 0,
            pc: 0,
            cycles: 0,
            ports: [Port::default(); 3],
            pins: [0; 3],
            volts: [0.0; 8],
            supply: 5.0,
            converter: Converter::default(),
            timers: [0, 1, 2].map(Timer::new),
            uart: Uart::new(),
            twi: Twi::new(),
            spi: Spi::new(),
            temp: 0,
            outside: 0,
            changed: 0,
            rose: [0; 3],
            fell: [0; 3],
            caught: None,
            wake: u64::MAX,
            held: false,
            asleep: false,
            stale: false,
            touched: false,
            when: 0,
        };
        cpu.reset();
        cpu
    }

    pub(crate) fn reset(&mut self) {
        self.data.fill(0);
        self.sreg = 0;
        // The stack starts at the end of the RAM.
        self.sp = 0x8ff;
        self.pc = 0;
        self.cycles = 0;
        self.ports = [Port::default(); 3];
        self.pins = [0; 3];
        self.volts = [0.0; 8];
        self.converter = Converter::default();
        self.timers = [0, 1, 2].map(Timer::new);
        self.uart = Uart::new();
        self.twi = Twi::new();
        self.spi = Spi::new();
        (self.temp, self.outside, self.changed) = (0, 0, 0);
        (self.rose, self.fell, self.caught) = ([0; 3], [0; 3], None);
        (self.wake, self.when) = (u64::MAX, 0);
        (self.held, self.asleep, self.stale, self.touched) = (false, false, false, false);
    }

    fn read_converter(&self, at: u16) -> u8 {
        let adc = &self.converter;
        let busy = self.cycles < adc.done;
        let number = if busy { adc.before } else { adc.value };
        let number = if adc.mux & ADLAR == 0 {
            number
        } else {
            number << 6
        };
        match at {
            ADCL => number.to_le_bytes()[0],
            ADCH => number.to_le_bytes()[1],
            ADMUX => adc.mux,
            ADCSRA => {
                adc.control | flag(busy, ADSC) | flag(!busy && adc.flagged && adc.done > 0, ADIF)
            }
            _ => 0,
        }
    }

    fn write_converter(&mut self, at: u16, value: u8) -> Result<(), Unsupported> {
        let adc = &mut self.converter;
        if at == ADMUX {
            adc.mux = value;
            return Ok(());
        }
        if at == ADCSRB {
            // What starts it by itself, which is not simulated.
            return Ok(());
        }
        if value & ADATE != 0 {
            return Err("the converter starting by itself".into());
        }
        if value & ADIF != 0 {
            adc.flagged = false;
        }
        let busy = self.cycles < adc.done;
        adc.control = value & (ADEN | ADIE | 0x07);
        if value & ADEN == 0 {
            (adc.warm, adc.done) = (false, 0);
            return Ok(());
        }
        if value & ADSC == 0 || busy {
            return Ok(());
        }
        let reference = match adc.mux >> 6 {
            1 => self.supply,
            3 => BANDGAP,
            _ => return Err("a converter reference other than AVcc or 1.1 V".into()),
        };
        let volts = match adc.mux & 0x0f {
            n @ 0..=7 => self.volts[usize::from(n)],
            14 => BANDGAP,
            15 => 0.0,
            _ => return Err("the converter reading the temperature of the chip".into()),
        };
        adc.before = adc.value;
        // Ten bits, and clamped to them.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let number = (volts / reference * 1_024.0).clamp(0.0, 1_023.0) as u16;
        adc.value = number;
        let divided = 1_u64 << (value & 0x07).max(1);
        let ticks = if adc.warm { 13 } else { 25 };
        adc.done = self.cycles + ticks * divided;
        (adc.warm, adc.flagged) = (true, true);
        Ok(())
    }

    fn reg(&self, r: u8) -> u8 {
        self.data[usize::from(r & 31)]
    }

    fn set(&mut self, r: u8, value: u8) {
        self.data[usize::from(r & 31)] = value;
    }

    fn pair(&self, low: u8) -> u16 {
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
    fn timer_of(at: u16) -> Option<usize> {
        Some(usize::from(match at {
            TIFR..=TIFR_END => at - TIFR,
            TIMER0..=TIMER0_END => 0,
            TIMER1..=TIMER1_END => 1,
            TIMER2..=TIMER2_END => 2,
            _ => return None,
        }))
    }

    /// Reads for the instruction under way, in its last cycle.
    fn read(&mut self, at: u16) -> Result<u8, Unsupported> {
        if !(IO..RAM).contains(&at) {
            return match self.data.get(usize::from(at)) {
                Some(value) => Ok(*value),
                None => Err(format!("read past the RAM, at {at:#06x}")),
            };
        }
        let when = self.when - 1;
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
        if (SERIAL..=SERIAL_END).contains(&at) && at != SERIAL_GAP {
            // Reading the data takes it out, and may take a request back.
            self.stale |= at == SERIAL_END;
            return Ok(self.uart.read(at - SERIAL, when));
        }
        self.peek(at, when)
    }

    /// What a register holds at the cycle `when`, changing nothing.
    fn peek(&self, at: u16, when: u64) -> Result<u8, Unsupported> {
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
            ADCL..=ADMUX => Ok(self.read_converter(at)),
            TIFR..=TIFR_END => Ok(self.timers[usize::from(at - TIFR)].ahead(when).flags),
            TIMSK..=TIMSK_END => Ok(self.timers[usize::from(at - TIMSK)].mask),
            EIFR => Ok(self.outside),
            PCIFR => Ok(self.changed),
            SPI..=SPI_END => Ok(self.spi.look(at - SPI, when)),
            TIMER0..=TIMER0_END => Ok(self.peek_timer(0, at - TIMER0, when)),
            TIMER2..=TIMER2_END => Ok(self.peek_timer(2, at - TIMER2, when)),
            // The gap in timer 1.
            0x83 => Err(format!("read of the I/O register at {at:#04x}")),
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
            | PRR => kept(),
            _ => Err(format!("read of the I/O register at {at:#04x}")),
        }
    }

    /// A register of timer 0 or 2.
    fn peek_timer(&self, n: usize, which: u16, when: u64) -> u8 {
        let timer = &self.timers[n];
        let [low, _] = match which {
            0 => return timer.control(0),
            1 => return timer.control(1),
            2 => timer.ahead(when).count(),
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
            4 => return timer.ahead(when).count().to_le_bytes()[0],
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
                self.spi.held(self.ports[0].ddr, self.when)?;
            }
            SPI..=SPI_END => {
                let ddr = self.ports[0].ddr;
                self.spi.write(at - SPI, value, self.when, ddr)?;
            }
            ADCSRA..=ADMUX => self.write_converter(at, value)?,
            // A one written to a flag takes it down.
            TIFR..=TIFR_END => self.timer(usize::from(at - TIFR)).flags &= !value,
            TIMSK..=TIMSK_END => {
                let n = usize::from(at - TIMSK);
                self.timers[n].mask = value & if n == 1 { ICF | 0x07 } else { 0x07 };
            }
            EIFR => self.outside &= !value,
            PCIFR => self.changed &= !value,
            EIMSK => keep(self, 0x03),
            EICRA | SMCR => keep(self, 0x0f),
            PCICR => keep(self, 0x07),
            PCMSK..=PCMSK_END => keep(self, if at == PCMSK + 1 { 0x7f } else { 0xff }),
            GTCCR => {
                if value & HELD != 0 {
                    return Err("the timers held while their prescalers start over".into());
                }
                // Timers 0 and 1 share a prescaler; timer 2 has its own.
                for (n, bit) in [(0, 1), (1, 1), (2, 2)] {
                    if value & bit != 0 {
                        self.timer(n).restart_prescaler();
                    }
                }
            }
            TIMER0..=TIMER0_END => self.write_timer(0, at - TIMER0, value)?,
            TIMER2..=TIMER2_END => self.write_timer(2, at - TIMER2, value)?,
            0x83 => return Err(format!("write to the I/O register at {at:#04x}")),
            TIMER1..=TIMER1_END => self.write_wide(at - TIMER1, value)?,
            ASSR if value != 0 => return Err("timer 2 on a crystal of its own".into()),
            ASSR => {}
            SERIAL..=SERIAL_END if at != SERIAL_GAP => {
                self.uart.write(at - SERIAL, value, self.when)?;
            }
            PRR if value & SERIAL_OFF != 0 => {
                return Err("the serial port turned off to save power".into());
            }
            TWI..=TWI_END => {
                let off = self.data[usize::from(PRR)] & TWI_OFF != 0;
                self.twi.write(at - TWI, value, self.when, off)?;
            }
            PRR if value & TIMERS_OFF != 0 => {
                return Err("a timer turned off to save power".into());
            }
            PRR if value & TWI_OFF != 0 && self.twi.is_on() => {
                return Err("the two-wire interface turned off to save power".into());
            }
            PRR if value & SPI_OFF != 0 => {
                return Err("the SPI turned off to save power".into());
            }
            GPIOR0 | GPIOR1 | GPIOR2 | DIDR0 | PRR => keep(self, 0xff),
            _ => return Err(format!("write to the I/O register at {at:#04x}")),
        }
        // Anything here may move a pin, or what the next interrupt waits for.
        (self.stale, self.touched) = (true, true);
        Ok(())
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

    /// `INT0`, `INT1` or a pin that changed, if one asks for an interrupt.
    fn asked_outside(&self) -> Option<(u8, Asked)> {
        let (enabled, sense) = (self.data[usize::from(EIMSK)], self.data[usize::from(EICRA)]);
        for n in 0..2 {
            // Sensing the level, it asks for as long as the pin is low.
            let low = sense & 3 << (2 * n) == 0 && self.pins[2] >> (2 + n) & 1 == 0;
            if enabled >> n & 1 == 1 && (self.outside >> n & 1 == 1 || low) {
                return Some((1 + n, Asked::Outside(n)));
            }
        }
        let changed = self.changed & self.data[usize::from(PCICR)];
        [0, 1, 2]
            .into_iter()
            .find(|n| changed >> n & 1 == 1)
            .map(|n| (3 + n, Asked::Change(n)))
    }

    /// The interrupt to serve at the cycle `at`: of those asked for and
    /// enabled, the one with the lowest vector.
    fn asked(&self, at: u64) -> Option<(u8, Asked)> {
        if let Some(found) = self.asked_outside() {
            return Some(found);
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
        if self.converter_asks() <= at {
            return Some((21, Asked::Converter));
        }
        (self.twi.asks() <= at).then_some((24, Asked::Bus))
    }

    /// The cycle the converter asks for an interrupt from; `u64::MAX` if it
    /// does not.
    fn converter_asks(&self) -> u64 {
        let adc = &self.converter;
        if adc.control & ADIE != 0 && adc.flagged && adc.done > 0 {
            adc.done
        } else {
            u64::MAX
        }
    }

    /// Finds again from which cycle an interrupt is asked for.
    fn refresh(&mut self) {
        self.stale = false;
        let now = if self.asked_outside().is_some() {
            0
        } else {
            u64::MAX
        };
        let timers = self.timers.iter().filter_map(Timer::asks).min();
        self.wake = now
            .min(timers.unwrap_or(u64::MAX))
            .min(self.spi.asks())
            .min(self.uart.asks())
            .min(self.converter_asks())
            .min(self.twi.asks());
    }

    /// Whether the next thing it does is to go into an interrupt.
    fn interrupted(&self) -> bool {
        self.sreg & I != 0 && !self.held && self.wake <= self.cycles
    }

    /// Goes to the vector of what asked, in the cycles up to `end`.
    fn enter(&mut self, end: u64) -> Result<(), Unsupported> {
        let at = if self.asleep {
            end - WAKING
        } else {
            self.cycles
        };
        let Some((vector, asked)) = self.asked(at) else {
            self.refresh();
            return Ok(());
        };
        // Being served is what takes the request back.
        match asked {
            Asked::Outside(n) => self.outside &= !(1 << n),
            Asked::Change(n) => self.changed &= !(1 << n),
            Asked::Timer(n, flag) => {
                self.timers[n].run_to(at);
                self.timers[n].flags &= !flag;
            }
            Asked::Serial(flag) => self.uart.served(flag, at),
            Asked::Spi => {
                self.spi.run_to(at);
                self.spi.served();
            }
            Asked::Converter => self.converter.flagged = false,
            Asked::Bus => {}
        }
        self.when = end;
        self.push_pc(self.pc)
            .map_err(|what| format!("{what}, on the way into an interrupt"))?;
        self.sreg &= !I;
        self.pc = usize::from(vector) * 2;
        self.cycles = end;
        (self.asleep, self.held) = (false, false);
        self.refresh();
        Ok(())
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
        // PB0 is where timer 1 catches its count.
        if (port, bit) == (0, 0)
            && let Some(count) = self.timers[1].caught(rising, cycle)
        {
            self.caught = Some(count);
        }
        // PD0 is where the serial port listens, and it hears at once.
        if (port, bit) == (2, 0) {
            self.uart.hear(rising, cycle);
            if self.uart.listens() {
                self.refresh();
            }
        }
        // PC4 and PC5 are the two wires of the bus.
        if let (1, 4..=5) = (port, bit) {
            self.twi.pin(usize::from(bit - 4), rising, cycle);
        }
        // Out of master mode, the SPI lets go of its pins.
        if port == 0 && self.spi.pin(bit, rising, cycle, self.ports[0].ddr)? {
            self.touched = true;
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
    pub(crate) fn see(&mut self, levels: [u8; 3], volts: [f64; 8]) {
        self.pins = levels;
        self.volts = volts;
        if self.rose != [0; 3] || self.fell != [0; 3] {
            self.edges();
        }
    }

    fn edges(&mut self) {
        let sense = self.data[usize::from(EICRA)];
        for n in 0..2 {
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
        for (port, mask) in (PCMSK..=PCMSK_END).enumerate() {
            let moved = self.rose[port] | self.fell[port];
            self.changed |= u8::from(moved & self.data[usize::from(mask)] != 0) << port;
        }
        if let Some(count) = self.caught.take() {
            self.timers[1].catch(count);
        }
        (self.rose, self.fell) = ([0; 3], [0; 3]);
        self.refresh();
    }

    /// Asleep, time passes with nothing done: up to `cycle`, or to when it
    /// wakes.
    pub(crate) fn doze(&mut self, cycle: u64) {
        if self.asleep {
            self.cycles = self.cycles.max(cycle.min(self.wake));
        }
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
    fn skips(&self, op: Op) -> Option<bool> {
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
    fn skipped_words(&self) -> usize {
        1 + usize::from(is_long(self.flash[(self.pc + 1) % FLASH_WORDS]))
    }

    /// The cycle in which what it does next is over: an instruction, or the
    /// way into an interrupt. `u64::MAX` when it sleeps and nothing wakes it.
    #[inline]
    pub(crate) fn next_end(&self) -> u64 {
        if self.asleep {
            return if self.sreg & I != 0 && self.wake != u64::MAX {
                self.wake.max(self.cycles) + WAKING
            } else {
                u64::MAX
            };
        }
        self.cycles
            + if self.interrupted() {
                ENTRY
            } else {
                self.next_cost()
            }
    }

    /// Cycles the next instruction takes, from the registers as they are.
    #[inline]
    fn next_cost(&self) -> u64 {
        let Some(op) = self.ops[self.pc] else {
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
        if self.asleep || self.interrupted() {
            return self.enter(end);
        }
        let at = self.pc;
        let Some(op) = self.ops[at] else {
            let word = self.flash[at];
            return Err(format!("instruction {word:#06x} at {:#06x}", at * 2));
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
            Err(what) => Err(format!("{what}, by the instruction at {:#06x}", at * 2)),
        }
    }

    /// Does what `op` does and answers where the program goes on.
    fn run(&mut self, op: Op) -> Result<usize, Unsupported> {
        let next = self.pc + 1;
        match op {
            Op::Nop | Op::Wdr => {}
            Op::Sleep => {
                let mode = self.data[usize::from(SMCR)];
                if mode & SLEEP_ENABLED != 0 {
                    // Idle: the processor stops and everything else goes on.
                    if mode >> 1 != 0 {
                        return Err("a sleep deeper than idle".into());
                    }
                    self.asleep = true;
                }
            }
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
            Op::SkipBit { a, .. } => {
                let at = IO + u16::from(a);
                if let Some(n) = Self::timer_of(at) {
                    self.timers[n].run_to(self.cycles);
                }
                self.peek(at, self.cycles)?;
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
            Op::Lpm { d, after } => {
                let at = self.pair(30);
                let word = self.flash[usize::from(at >> 1) % FLASH_WORDS];
                self.set(d, word.to_le_bytes()[usize::from(at & 1)]);
                if after {
                    self.set_pair(30, at.wrapping_add(1));
                }
            }
        }
        Ok(next)
    }

    /// Moves a pointer and answers the address of the access.
    fn point(&mut self, pointer: u8, mode: Mode) -> u16 {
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

    fn carry(&self) -> u8 {
        self.sreg & C
    }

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

    fn logic(&mut self, d: u8, result: u8) {
        self.set(d, result);
        self.flags(Z | N | V | S, sign(result, false));
    }

    fn add(&mut self, d: u8, a: u8, b: u8, carry: u8) {
        let wide = u16::from(a) + u16::from(b) + u16::from(carry);
        let result = a.wrapping_add(b).wrapping_add(carry);
        self.set(d, result);
        let overflow = (a ^ result) & (b ^ result) & 0x80 != 0;
        let half = (a & 0x0f) + (b & 0x0f) + carry > 0x0f;
        let value = sign(result, overflow) | flag(half, H) | flag(wide > 0xff, C);
        self.flags(H | S | V | N | Z | C, value);
    }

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

fn jump(from: usize, by: i16) -> usize {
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
        // out EECR, r16
        let error = Cpu::new(&[0xbb0f]).go().unwrap_err();
        assert_eq!(
            error,
            "write to the I/O register at 0x3f, by the instruction at 0x0000"
        );
    }
}
