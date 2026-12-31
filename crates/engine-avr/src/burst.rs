//! The fast way through a program, for the stretches in which nothing but the
//! program does anything.
//!
//! Until an interrupt, an edge on a pin or the end of the run, there is
//! nothing to look at between two instructions. [`Cpu::burst`] knows how many
//! cycles that is and runs the instructions one after the other. It stops
//! before any that writes to the I/O, and before the last few cycles, and
//! leaves those to [`Cpu::step`], which looks at everything every time.
//!
//! Two kinds of loop it does not even go around, when it can tell where they
//! would be:
//!
//! - One that only counts down, as every delay of a known length does: the
//!   turns are taken off the counter at once.
//! - One that came back to where it was with nothing changed, as an empty loop
//!   does, or one that waits for a flag: it does the same again until what it
//!   reads is something else, and when that is can be asked.

use protobench_contracts::state;

use crate::{
    cpu::{
        ADCSRA, ADCSRB, ADMUX, Cpu, DATA, EEPROM, EEPROM_END, EICRA, EIMSK, FLASH_WORDS, GPIOR0,
        GPIOR1, GPIOR2, I, IO, PCICR, PCMSK, PCMSK_END, PORTS, PORTS_END, RAM, SERIAL, SPH, SPI,
        SPL, SREG, TIFR, TIFR_END, TIMSK, TIMSK_END, TWI, TWI_END, Unsupported, jump,
    },
    op::{Imm, Mode, One, Op},
};

/// The most cycles an instruction takes.
const LONGEST: u64 = 4;
/// Where no program is.
const NOWHERE: usize = usize::MAX;
/// Jumps back of other loops inside one before it is given up for lost.
const OTHERS: u8 = 16;
/// Registers of the I/O a loop may read and still be known to repeat itself.
const READS: usize = 4;

/// Why a burst is over.
enum Next {
    /// What comes next is for the slow way.
    Step,
    /// How far it may go has to be found again.
    Again,
}

/// A loop as it was at its top, to know it if it comes back the same.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Watch {
    top: usize,
    cycles: u64,
    registers: [u8; 32],
    sreg: u8,
    sp: u16,
    /// Nothing it wrote was another number than was there, and everything it
    /// read is something [`Cpu::holds`] can answer for.
    is_same: bool,
    reads: [(u16, u8); READS],
    count: usize,
    /// Jumps back to somewhere else since.
    others: u8,
    /// Jumps back to let go by before looking again, and how many it was the
    /// last time: a loop that never repeats is not worth the look.
    patience: u32,
    last: u32,
}
// Kept, though a run goes the same way without it: what it skips decides how
// far a timer that nobody asked has caught up.
state!(value Watch {
    top, cycles, registers, sreg, sp, is_same, reads, count, others, patience,
    last,
});

impl Watch {
    pub(crate) const NEW: Self = Self {
        top: NOWHERE,
        cycles: 0,
        registers: [0; 32],
        sreg: 0,
        sp: 0,
        is_same: false,
        reads: [(0, 0); READS],
        count: 0,
        others: 0,
        patience: 0,
        last: 1,
    };

    /// Takes note of what a register of the I/O read as.
    fn read(&mut self, at: u16, value: u8) {
        if self.reads[..self.count].contains(&(at, value)) {
            return;
        }
        if self.count == READS || !is_followed(at) {
            self.is_same = false;
            return;
        }
        self.reads[self.count] = (at, value);
        self.count += 1;
    }

    fn give_up(&mut self) {
        self.top = NOWHERE;
        self.last = (self.last * 2).min(256);
        self.patience = self.last;
    }
}

/// Whether it can be told until when a register of the I/O reads the same, and
/// reading it again changes nothing. Each bit of these either stays as it is
/// until the program, a pin or an interrupt does something, or changes once.
fn is_followed(at: u16) -> bool {
    matches!(
        at,
        PORTS..PORTS_END
            | TIFR..=TIFR_END
            | TIMSK..=TIMSK_END
            | EEPROM..=EEPROM_END
            | ADCSRA..=ADMUX
            | TWI..=TWI_END
            | PCMSK..=PCMSK_END
            | SERIAL
            | EIMSK
            | EICRA
            | PCICR
            | GPIOR0
            | GPIOR1
            | GPIOR2
            | SPL
            | SPH
            | SREG
    ) || at == SPI + 1
}

/// The loops that only count down to zero: for each branch, how many
/// instructions before it take one off a counter, and are the whole loop. Zero
/// for any other instruction.
pub(crate) fn countdowns(ops: &[Option<Op>]) -> Vec<u8> {
    let is_countdown = |body: &[Option<Op>]| match body {
        [
            Some(
                Op::One { op: One::Dec, .. }
                | Op::Word {
                    k: 1, sub: true, ..
                },
            ),
        ] => true,
        [
            Some(Op::Imm {
                op: Imm::Subi,
                k: 1,
                d,
            }),
            rest @ ..,
        ] => {
            // Each byte in a register of its own.
            let mut seen = 1_u32 << d;
            rest.iter().all(|op| match op {
                Some(Op::Imm {
                    op: Imm::Sbci,
                    k: 0,
                    d,
                }) => {
                    let is_new = seen >> d & 1 == 0;
                    seen |= 1 << d;
                    is_new
                }
                _ => false,
            })
        }
        _ => false,
    };
    (0..ops.len())
        .map(|at| {
            let Some(Op::Branch {
                flag: 1,
                on: false,
                k: k @ -5..=-2,
            }) = ops[at]
            else {
                return 0;
            };
            let long = -1 - k;
            let body = at
                .checked_sub(usize::from(long.unsigned_abs()))
                .map(|top| &ops[top..at]);
            if body.is_some_and(is_countdown) {
                long.unsigned_abs()
            } else {
                0
            }
        })
        .collect()
}

impl Cpu {
    /// Runs the program for as long as nothing else can happen: up to `last`,
    /// and until the cycle before `edge`, when something moves a pin. What it
    /// leaves undone, and it may be all of it, is for [`Cpu::step`].
    pub(crate) fn burst(&mut self, last: u64, edge: u64) -> Result<(), Unsupported> {
        if self.asleep || self.touched || self.diary.is_some() {
            return Ok(());
        }
        #[cfg(test)]
        {
            self.is_up_to_date(edge);
            if self.is_slow {
                return Ok(());
            }
        }
        self.watch.top = NOWHERE;
        loop {
            let mut stop = last.min(edge.saturating_sub(1)).min(self.bite);
            if self.sreg & I != 0 {
                stop = stop.min(self.wake);
            }
            // An instruction that begins by then is over in time, whichever
            // it is.
            let Some(until) = stop.checked_sub(LONGEST) else {
                return Ok(());
            };
            if self.cycles > until {
                return Ok(());
            }
            match self.sprint(until)? {
                Next::Step => return Ok(()),
                Next::Again => {}
            }
        }
    }

    /// Runs the instructions that begin up to the cycle `until`.
    fn sprint(&mut self, until: u64) -> Result<Next, Unsupported> {
        let (mut pc, mut cycles) = (self.pc, self.cycles);
        let from = cycles;
        // Letting interrupts in holds them for one more instruction.
        let mut held = false;
        let next = loop {
            if cycles > until {
                break Next::Step;
            }
            let Some(op) = self.ops[pc] else {
                break Next::Step;
            };
            let mut next = pc + 1;
            match op {
                Op::Branch { flag, on, k } => {
                    cycles += 1;
                    if (self.sreg >> flag & 1 == 1) == on {
                        cycles += 1;
                        next = jump(next, i16::from(k)) % FLASH_WORDS;
                        if k < 0 {
                            let turns = self.countdowns[pc];
                            if turns != 0 {
                                cycles = self.count_down(next, pc, cycles, until);
                            }
                            cycles = self.turn(next, cycles, until);
                        }
                    }
                }
                Op::Rjmp { k } => {
                    cycles += 2;
                    next = jump(next, k) % FLASH_WORDS;
                    if k < 0 {
                        cycles = self.turn(next, cycles, until);
                    }
                }
                Op::Jmp { k } => {
                    cycles += 3;
                    next = usize::from(k) % FLASH_WORDS;
                    if next <= pc {
                        cycles = self.turn(next, cycles, until);
                    }
                }
                Op::Ijmp => {
                    cycles += 2;
                    next = usize::from(self.pair(30)) % FLASH_WORDS;
                }
                Op::SkipReg { .. } | Op::Cpse { .. } => {
                    self.pc = pc;
                    cycles += 1;
                    if self.skips(op) == Some(true) {
                        let words = self.skipped_words();
                        cycles += words as u64;
                        next = (next + words) % FLASH_WORDS;
                    }
                }
                Op::SkipBit { a, bit, set } => {
                    (self.pc, self.cycles) = (pc, cycles);
                    let at = IO + u16::from(a);
                    if let Some(n) = Self::timer_of(at) {
                        self.timers[n].run_to(cycles);
                    }
                    let Ok(value) = self.peek(at, cycles) else {
                        break Next::Step;
                    };
                    self.watch.read(at, value);
                    self.look_at_bit(at, bit);
                    cycles += 1;
                    if (value >> bit & 1 == 1) == set {
                        let words = self.skipped_words();
                        cycles += words as u64;
                        next = (next + words) % FLASH_WORDS;
                    }
                }
                Op::Rcall { .. } | Op::Icall | Op::Call { .. } => {
                    if !(RAM + 1..DATA_END).contains(&self.sp) {
                        break Next::Step;
                    }
                    let (to, back, cost) = match op {
                        Op::Rcall { k } => (jump(next, k), next, 3),
                        Op::Call { k } => (usize::from(k), next + 1, 4),
                        _ => (usize::from(self.pair(30)), next, 3),
                    };
                    // The flash is 16 K words: it fits.
                    let back = u16::try_from(back % FLASH_WORDS).unwrap_or(0);
                    for byte in back.to_le_bytes() {
                        self.stack(byte);
                    }
                    cycles += cost;
                    next = to % FLASH_WORDS;
                }
                Op::Ret { interrupt: false } => {
                    if !(RAM - 1..DATA_END - 2).contains(&self.sp) {
                        break Next::Step;
                    }
                    let at = usize::from(self.sp);
                    let back = u16::from_be_bytes([self.data[at + 1], self.data[at + 2]]);
                    self.sp += 2;
                    cycles += 4;
                    next = usize::from(back) % FLASH_WORDS;
                }
                Op::Push { r } => {
                    if !(RAM..DATA_END).contains(&self.sp) {
                        break Next::Step;
                    }
                    self.stack(self.reg(r));
                    cycles += 2;
                }
                Op::Store { r, pointer, mode } => {
                    let old = self.pair(pointer);
                    let at = match mode {
                        Mode::Offset(q) => old.wrapping_add(u16::from(q)),
                        Mode::After => old,
                        Mode::Before => old.wrapping_sub(1),
                    };
                    if !(RAM..DATA_END).contains(&at) {
                        break Next::Step;
                    }
                    let value = self.reg(r);
                    self.point(pointer, mode);
                    self.keep(at, value);
                    cycles += 2;
                }
                Op::Sts { r, k } => {
                    if !(RAM..DATA_END).contains(&k) {
                        break Next::Step;
                    }
                    self.keep(k, self.reg(r));
                    cycles += 2;
                    next = (next + 1) % FLASH_WORDS;
                }
                Op::Load { .. } | Op::Lds { .. } | Op::In { .. } | Op::Pop { .. } => {
                    let (d, at, cost) = match op {
                        Op::Load { d, pointer, mode } => (d, self.point(pointer, mode), 2),
                        Op::Lds { d, k } => {
                            next += 1;
                            (d, k, 2)
                        }
                        Op::In { d, a } => (d, IO + u16::from(a), 1),
                        Op::Pop { d } => {
                            self.sp = self.sp.wrapping_add(1);
                            (d, self.sp, 2)
                        }
                        _ => break Next::Step,
                    };
                    next %= FLASH_WORDS;
                    if (RAM..DATA_END).contains(&at) {
                        let value = self.data[usize::from(at)];
                        self.set(d, value);
                        cycles += cost;
                    } else {
                        (self.pc, self.cycles) = (pc, cycles);
                        self.when = cycles + cost;
                        let value = self.read(at).map_err(|what| Self::blamed(&what, pc))?;
                        if at >= IO {
                            self.watch.read(at, value);
                        }
                        self.set(d, value);
                        cycles += cost;
                        if self.stale {
                            (pc, held) = (next, false);
                            break Next::Again;
                        }
                    }
                }
                Op::Out { a: 0x3f, .. } | Op::Flag { flag: 7, .. } => {
                    let was = self.sreg;
                    self.sreg = match op {
                        Op::Out { r, .. } => self.reg(r),
                        Op::Flag { on: true, .. } => was | I,
                        _ => was & !I,
                    };
                    cycles += 1;
                    if !was & self.sreg & I != 0 {
                        (pc, held) = (next % FLASH_WORDS, true);
                        break Next::Again;
                    }
                }
                Op::Out { .. }
                | Op::Bit { .. }
                | Op::Wdr
                | Op::Sleep
                | Op::Spm
                | Op::Ret { interrupt: true } => break Next::Step,
                Op::Lpm { .. } if self.is_closed() => break Next::Step,
                Op::Word { .. } | Op::Mul { .. } => {
                    self.registers(op);
                    cycles += 2;
                }
                Op::Lpm { .. } => {
                    self.registers(op);
                    cycles += 3;
                }
                _ => {
                    self.registers(op);
                    cycles += 1;
                }
            }
            pc = next % FLASH_WORDS;
        };
        (self.pc, self.cycles) = (pc, cycles);
        // With nothing done, it is as it was.
        if cycles != from {
            self.held = held;
        }
        if self.stale {
            self.refresh();
        }
        Ok(next)
    }

    /// What was not looked for again, because nothing it comes from had
    /// changed, is what would be found.
    #[cfg(test)]
    fn is_up_to_date(&mut self, edge: u64) {
        assert!(!self.stale, "at {}", self.cycles);
        let (wake, bite, now) = (self.wake, self.bite, self.cycles);
        self.refresh();
        // Once it asks, since when does not matter.
        assert!(
            wake == self.wake || wake.max(self.wake) <= now,
            "at {now}: {wake}, and not {}",
            self.wake
        );
        assert_eq!(bite, self.bite);
        (self.wake, self.bite) = (wake, bite);
        if edge > now {
            assert_eq!(edge, self.next_edge(now), "at {now}");
        }
    }

    /// Writes to the RAM.
    fn keep(&mut self, at: u16, value: u8) {
        let cell = &mut self.data[usize::from(at)];
        self.watch.is_same &= *cell == value;
        *cell = value;
    }

    /// Puts a byte on the stack, which is in the RAM.
    fn stack(&mut self, value: u8) {
        self.keep(self.sp, value);
        self.sp -= 1;
        self.deepest = self.deepest.min(self.sp);
    }

    /// Takes turns of a loop that only counts down off its counter, at once:
    /// all but the last, or as many as fit until `until`. It is at `top`, at
    /// `cycles`, with a turn just over, and `branch` ends it. Answers the
    /// cycle it is at then.
    #[inline(never)]
    fn count_down(&mut self, top: usize, branch: usize, cycles: u64, until: u64) -> u64 {
        if self.ops[top..branch].contains(&None) {
            // Something was taken out of the loop since.
            return cycles;
        }
        let place = |op: Option<Op>| match op {
            Some(Op::One { d, .. } | Op::Imm { d, .. }) => (d, 1),
            Some(Op::Word { d, .. }) => (d, 2),
            _ => (0, 0),
        };
        let (mut left, mut wide, mut cost) = (0_u64, 0, 2);
        for at in top..branch {
            // SBIW takes two cycles for its two registers.
            let (d, bytes) = place(self.ops[at]);
            for n in 0..bytes {
                left |= u64::from(self.reg(d + n)) << wide;
                wide += 8;
                cost += 1;
            }
        }
        let turns = left
            .saturating_sub(1)
            .min(until.saturating_sub(cycles) / cost);
        if turns == 0 {
            return cycles;
        }
        // The last of them is taken for real, and leaves the flags it leaves.
        let mut before = left - (turns - 1);
        for at in top..branch {
            let (d, bytes) = place(self.ops[at]);
            for n in 0..bytes {
                self.set(d + n, before.to_le_bytes()[0]);
                before >>= 8;
            }
        }
        for at in top..branch {
            if let Some(op) = self.ops[at] {
                self.registers(op);
            }
        }
        cycles + turns * cost
    }

    /// The program jumped back to `top`, and is there at `cycles`. If it was
    /// there before and nothing is different, it goes around as often as fits
    /// until `until` with nothing done. Answers the cycle it is at then.
    #[inline]
    fn turn(&mut self, top: usize, cycles: u64, until: u64) -> u64 {
        if self.watch.patience > 0 {
            self.watch.patience -= 1;
            return cycles;
        }
        self.examine(top, cycles, until)
    }

    #[inline(never)]
    fn examine(&mut self, top: usize, cycles: u64, until: u64) -> u64 {
        let mut registers = [0; 32];
        registers.copy_from_slice(&self.data[..32]);
        let watch = &mut self.watch;
        let mut now = cycles;
        if watch.top == top {
            let is_back = watch.is_same
                && watch.registers == registers
                && (watch.sreg, watch.sp) == (self.sreg, self.sp);
            if !is_back {
                watch.give_up();
                return cycles;
            }
            now = self.repeat(cycles, until);
            if now == cycles {
                self.watch.give_up();
                return cycles;
            }
            self.watch.last = 1;
        } else if watch.top != NOWHERE {
            // A loop inside the one watched, or the one watched is over.
            watch.others += 1;
            if watch.others < OTHERS {
                return cycles;
            }
            watch.give_up();
            return cycles;
        }
        self.watch = Watch {
            top,
            cycles: now,
            registers,
            sreg: self.sreg,
            sp: self.sp,
            is_same: true,
            count: 0,
            others: 0,
            ..self.watch
        };
        now
    }

    /// The cycle a loop that repeats itself is at after all the turns that fit
    /// until `until` with everything it reads as it was. If it lets interrupts
    /// in on the way around, `until` was found after that, and is before one.
    fn repeat(&self, cycles: u64, until: u64) -> u64 {
        let watch = &self.watch;
        let turn = cycles - watch.cycles;
        let reads = &watch.reads[..watch.count];
        let holds = |turns: u64| {
            let when = cycles + turns * turn;
            reads.iter().all(|&(at, value)| self.holds(at, value, when))
        };
        // The most turns it holds for, if it does for none.
        let (mut good, mut bad) = (0, until.saturating_sub(cycles) / turn + 1);
        if bad > 1 && holds(bad - 1) {
            good = bad - 1;
        }
        while bad - good > 1 {
            let middle = good.midpoint(bad);
            if holds(middle) {
                good = middle;
            } else {
                bad = middle;
            }
        }
        cycles + good * turn
    }

    /// Whether a register still reads as `value` at the cycle `when`, if the
    /// program does nothing to it.
    fn holds(&self, at: u16, value: u8, when: u64) -> bool {
        // Started by something else, a conversion comes and goes.
        if (ADCSRA..=ADCSRB).contains(&at) && self.converter.source().is_some() {
            return false;
        }
        if at == SERIAL {
            return self.uart.status(when) == value;
        }
        self.peek(at, when).is_ok_and(|now| now == value)
    }
}

/// Where the RAM ends.
#[allow(clippy::cast_possible_truncation)]
const DATA_END: u16 = DATA as u16;

#[cfg(test)]
mod tests {
    use protobench_contracts::{
        Drive, Engine, EngineError, Hertz, Input, Output, PinId, Stop, Time, Volt,
    };

    use crate::Atmega328p;

    /// One cycle at 16 MHz, in picoseconds.
    const CYCLE: u64 = 62_500;

    /// A small xorshift, so a failure repeats from its seed.
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: u16) -> u16 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            u16::try_from((self.0 >> 20) % u64::from(n)).unwrap()
        }

        fn of(&mut self, among: &[u16]) -> u16 {
            among[usize::from(self.below(u16::try_from(among.len()).unwrap()))]
        }
    }

    fn ldi(d: u16, k: u16) -> u16 {
        0xe000 | (k & 0xf0) << 4 | (d - 16) << 4 | k & 0x0f
    }

    fn imm(op: u16, d: u16, k: u16) -> u16 {
        op | (k & 0xf0) << 4 | (d - 16) << 4 | k & 0x0f
    }

    fn sts(k: u16, r: u16) -> [u16; 2] {
        [0x9200 | r << 4, k]
    }

    fn lds(d: u16, k: u16) -> [u16; 2] {
        [0x9000 | d << 4, k]
    }

    fn brne(back: u16) -> u16 {
        0xf401 | ((0x80 - back) & 0x7f) << 3
    }

    fn rjmp(back: usize) -> u16 {
        0xc000 | u16::try_from((0x1000 - back) & 0x0fff).unwrap()
    }

    /// Writes a number to a register of the I/O.
    fn set(program: &mut Vec<u16>, at: u16, value: u16) {
        program.push(ldi(16, value));
        program.extend(sts(at, 16));
    }

    /// A program with interrupts that count in the RAM, and a loop of pieces
    /// taken at random: sums, delays, waits for a flag, writes to the I/O.
    fn program(random: &mut Random) -> Vec<u16> {
        let mut program = Vec::new();
        // A vector is two words; each goes to a handler past them all.
        for vector in 0..26_u16 {
            program.extend([0x940c, if vector == 0 { 80 } else { 52 }]);
        }
        // push r16; in r16, SREG; push r16; inc of a byte of the RAM; maybe
        // a pin flips; then all of it back.
        program.extend([0x930f, 0xb70f, 0x930f]);
        program.extend(lds(16, 0x0180));
        program.push(0x9503);
        program.extend(sts(0x0180, 16));
        // sbi PINB, 5
        program.push(random.of(&[0x9a1d, 0]));
        program.extend([0x910f, 0xbf0f, 0x910f, 0x9518]);
        program.resize(80, 0);
        // Pins, timers 0 and 1, the serial port and the converter, some of
        // them asking for interrupts.
        set(&mut program, 0x24, random.of(&[0xff, 0xeb]));
        set(&mut program, 0x4c, random.of(&[0, 0, 0x50, 0xd0, 0xd3]));
        set(&mut program, 0x45, random.of(&[0, 1, 2, 3, 5, 6]));
        set(&mut program, 0x47, random.below(256));
        set(&mut program, 0x44, random.of(&[0, 0x02, 0x83]));
        set(&mut program, 0x6e, random.of(&[0, 1, 2, 7]));
        set(&mut program, 0x81, random.of(&[0, 1, 2, 9]));
        set(&mut program, 0x88, random.below(256));
        set(&mut program, 0x6f, random.of(&[0, 1, 2]));
        set(&mut program, 0xc4, random.below(8));
        set(&mut program, 0xc1, random.of(&[0x08, 0x18, 0x58, 0x98]));
        set(&mut program, 0x7c, 0x40);
        set(&mut program, 0x7b, random.of(&[0, 3, 4]));
        set(
            &mut program,
            0x7a,
            random.of(&[0x80, 0x84, 0x8c, 0xe2, 0xe4]),
        );
        set(&mut program, 0x2a, random.of(&[0, 0xe0]));
        set(&mut program, 0x50, random.of(&[0, 0, 0x08, 0x0b, 0x04]));
        set(&mut program, 0x3d, random.of(&[0, 0, 1, 2]));
        set(&mut program, 0x69, random.below(16));
        set(&mut program, 0x68, random.below(8));
        set(&mut program, 0x6d, random.below(256));
        set(&mut program, 0x53, 1);
        program.push(random.of(&[0x9478, 0x9478, 0]));
        let top = program.len();
        for _ in 0..5 + random.below(20) {
            piece(random, &mut program);
        }
        if random.below(3) == 0 {
            // rjmp .
            program.push(0xcfff);
        }
        program.push(rjmp(program.len() + 1 - top));
        program
    }

    fn piece(random: &mut Random, program: &mut Vec<u16>) {
        let (d, r) = (17 + random.below(9), random.below(32));
        match random.below(21) {
            // Anything between two registers, down to CPSE and MUL.
            0..=2 => program.push((random.below(0x2400) + 0x0400) & !0x01f0 | d << 4),
            3 => program.push(imm(random.of(&[0x3000, 0x5000, 0x7000]), d, r * 7)),
            4 => program.extend(sts(0x0100 + random.below(0x100), r)),
            5 => program.extend(lds(d, 0x0100 + random.below(0x100))),
            // dec, brne
            6 => program.extend([0x940a | d << 4, brne(2)]),
            // sbiw r24, 1; brne
            7 => {
                program.push(ldi(25, random.below(24)));
                program.extend([0x9701, brne(2)]);
            }
            // subi and three sbci, as a delay of a known length is made.
            8 => {
                let long = 2 + random.below(3);
                program.push(ldi(17 + long, 0));
                program.push(ldi(16 + long, random.below(3)));
                program.push(imm(0x5000, 18, 1));
                for n in 1..long {
                    program.push(imm(0x4000, 18 + n, 0));
                }
                program.push(brne(long + 1));
            }
            // A wait for a flag that will come, or a look at one: UDRE0,
            // TOV0, ADSC started before.
            9 => {
                program.extend(sts(0xc6, r));
                program.extend(lds(d, 0xc0));
                program.extend([0xfe05 | d << 4, rjmp(4)]);
            }
            10 => {
                set(program, 0x7a, 0xc4);
                program.extend(lds(d, 0x7a));
                program.extend([0xfc06 | d << 4, rjmp(4)]);
            }
            // out TIFR0 with ones; in; a wait of 256 looks at most.
            11 => program.extend([
                ldi(16, 0xff),
                0xbb05,
                ldi(17, 0),
                0x951a,
                0xf011,
                0x9ba8,
                rjmp(4),
            ]),
            12 => program.extend([random.of(&[0x94f8, 0x9478]), 0, 0x9478]),
            // sbi and cbi of PORTB; sleep.
            13 => program.push(random.of(&[0x9a28, 0x982b, 0x9a2c, 0x9588])),
            // in of a pin, of the count of a timer, of SREG.
            14 => program.push(random.of(&[0xb109, 0xb103, 0xb506, 0xb70f, 0xb105])),
            // Waits for an interrupt to count, which it lets in for a moment
            // on each turn: lds; sei; nop; cli; lds; cp; breq; sei.
            15 if random.below(3) == 0 => {
                program.extend(lds(20, 0x0180));
                program.extend([0x9478, 0, 0x94f8]);
                program.extend(lds(21, 0x0180));
                program.extend([0x1754, brne(7) & !0x0400, 0x9478]);
            }
            // Counts in the RAM, with every register the same at the top:
            // lds; inc; breq out; sts; ldi; cp; rjmp.
            16 => {
                program.extend(lds(20, 0x0190));
                program.extend([0x9543, 0xf029]);
                program.extend(sts(0x0190, 20));
                program.extend([ldi(20, 0), 0x1744, rjmp(9)]);
                program.extend(sts(0x0190, 20));
            }
            // Waits for a count of timer 0: in; cpi; brne.
            17 => program.extend([0xb546, imm(0x3000, 20, random.below(256)), brne(3)]),
            // Waits while a conversion goes on, whatever started it: a few
            // looks at most.
            18 => {
                program.push(ldi(17, 0));
                let top = program.len();
                program.push(0x951a);
                program.push(0xf021);
                program.extend(lds(20, 0x7a));
                program.push(0xfd46);
                program.push(rjmp(program.len() + 1 - top));
            }
            // Waits for a pin a timer moves, PD6: sbis PIND, 6; and the same
            // few looks.
            19 => program.extend([
                ldi(17, 0),
                0x951a,
                0xf011,
                random.of(&[0x9b4e, 0x994e]),
                rjmp(4),
            ]),
            // A byte to the SPI, and a wait of a few looks for it to be gone.
            // SS may have taken it out of master mode before.
            20 => {
                set(program, 0x4c, random.of(&[0x50, 0xd0]));
                program.push(ldi(17, 0));
                program.extend([0xbd0e, 0x951a, 0xf019, 0xb54d, 0xff47, rjmp(5)]);
            }
            // rcall over a jump to a ret; push and pop.
            _ => program.extend([0xd001, 0xc001, 0x9508, 0x920f | r << 4, 0x900f | d << 4]),
        }
    }

    /// What a chip has done and is, looked at from everywhere.
    #[derive(Debug, PartialEq)]
    struct Seen {
        out: Vec<(Time, Output)>,
        error: Option<String>,
        at: (usize, u64, u8, u16),
        /// How deep the stack went, and where a debugger stopped it.
        deepest: u16,
        stops: Vec<(usize, u64)>,
        data: Vec<Option<u8>>,
    }

    /// The same with no burst: every instruction the slow way.
    fn step(program: &[u16], cycles: u64, seed: u64) -> Seen {
        let mut chip = chip(program);
        chip.cpu_mut().is_slow = true;
        go(chip, cycles, seed, || cycles)
    }

    fn run(program: &[u16], cycles: u64, seed: u64, long: impl FnMut() -> u64) -> Seen {
        go(chip(program), cycles, seed, long)
    }

    fn chip(program: &[u16]) -> Atmega328p {
        let clock = Hertz::new(16_000_000).unwrap();
        Atmega328p::new(program, clock, Volt(5.0)).unwrap()
    }

    /// Runs a chip for `cycles`, each time for as long as `long` says, with a
    /// pin that moves every now and then.
    fn go(mut chip: Atmega328p, cycles: u64, seed: u64, mut long: impl FnMut() -> u64) -> Seen {
        let mut random = Random(seed);
        let (mut out, mut stops, mut error) = (Vec::new(), Vec::new(), None);
        let mut moves = 500 * CYCLE;
        // SS begins high, or the SPI is never the master.
        let (pin, voltage) = (PinId(2), Some(Volt(5.0)));
        chip.apply(Time::ZERO, Input::Pin { pin, voltage }).unwrap();
        let mut puts = Vec::new();
        while chip.now().as_ps() < cycles * CYCLE && error.is_none() {
            let to = (chip.now().as_ps() + long() * CYCLE)
                .min(moves)
                .min(cycles * CYCLE);
            puts.clear();
            match chip.advance(Time::from_ps(to), &mut puts) {
                // What it puts on a pin it reads there, as on a bench.
                Ok(Stop::Output) => {
                    let at = chip.now();
                    for put in puts.drain(..) {
                        if let Output::Drive {
                            pin,
                            drive: Drive::Source { voltage, .. },
                        } = put
                        {
                            let voltage = Some(voltage);
                            let heard = chip.apply(at, Input::Pin { pin, voltage });
                            error = error.or(heard.err().map(|what| what.to_string()));
                        }
                        out.push((at, put));
                    }
                }
                Ok(_) => {}
                Err(EngineError::Paused) => {
                    let cpu = chip.cpu_mut();
                    stops.push((cpu.pc, cpu.cycles));
                }
                Err(what) => error = Some(what.to_string()),
            }
            if chip.now().as_ps() == moves && error.is_none() {
                // One of port D, or SS, between two cycles too.
                let pin = PinId(15 + random.below(9));
                let pin = if pin.0 == 23 { PinId(2) } else { pin };
                let voltage = Some(Volt(f64::from(random.below(2)) * 5.0));
                let at = chip.now();
                let heard = chip.apply(at, Input::Pin { pin, voltage });
                error = heard.err().map(|what| what.to_string());
                moves += u64::from(random.below(3_000)) * CYCLE + u64::from(random.below(9));
            }
        }
        let cpu = chip.cpu_mut();
        let when = cpu.cycles;
        Seen {
            out,
            error,
            at: (cpu.pc, when, cpu.sreg, cpu.sp),
            deepest: cpu.deepest,
            stops,
            data: (0..0x900).map(|at| cpu.peek(at, when).ok()).collect(),
        }
    }

    #[test]
    fn a_program_run_in_bursts_does_what_it_does_step_by_step() {
        let mut errors = 0;
        for seed in 1..=300 {
            let program = program(&mut Random(seed * 0x9e37_79b9));
            let slow = step(&program, 40_000, seed);
            let fast = run(&program, 40_000, seed, || 40_000);
            assert!(slow == fast, "{seed}: {:?} {:?}", slow.at, fast.at);
            // And cut anywhere, it stops and goes on in the middle of things.
            let mut random = Random(seed);
            let cut = run(&program, 40_000, seed, || 1 + u64::from(random.below(200)));
            assert!(slow == cut, "{seed}, cut: {:?} {:?}", slow.at, cut.at);
            errors += usize::from(slow.error.is_some());
        }
        // Most run to the end: a pin may stop the SPI where the chip would
        // be a slave.
        assert!(errors < 150, "{errors}");
    }

    #[test]
    fn a_debugger_stops_it_in_the_same_places_either_way_and_changes_nothing() {
        let mut times = 0;
        for seed in 1..=100 {
            let program = program(&mut Random(seed * 0x9e37_79b9));
            let long = u16::try_from(program.len()).unwrap();
            let mut random = Random(seed);
            let stops = [(); 3].map(|()| 2 * (80 + random.below(long - 80)));
            let stopped = |is_slow: bool| {
                let mut chip = chip(&program);
                chip.cpu_mut().is_slow = is_slow;
                chip.stop_at(&stops);
                go(chip, 40_000, seed, || 40_000)
            };
            let (slow, mut fast) = (stopped(true), stopped(false));
            assert!(slow == fast, "{seed}: {:?} {:?}", slow.at, fast.at);
            times += fast.stops.len();
            // And with nowhere to stop, it is all the same.
            fast.stops.clear();
            let free = step(&program, 40_000, seed);
            assert!(free == fast, "{seed}: {:?} {:?}", free.at, fast.at);
        }
        assert!(times > 1_000, "{times}");
    }

    #[test]
    fn words_that_mean_nothing_stop_it_in_the_same_place_either_way() {
        for seed in 1..=2_000 {
            let mut random = Random(seed * 0x9e37_79b9);
            let program: Vec<_> = (0..64)
                .map(|_| random.below(0xf800) + random.below(0x0800))
                .collect();
            let slow = step(&program, 2_000, seed);
            let fast = run(&program, 2_000, seed, || 2_000);
            assert!(slow == fast, "{seed}: {slow:?} {fast:?}");
        }
    }

    #[test]
    fn a_wait_for_what_comes_and_goes_does_not_miss_it() {
        // Timer 0 over 64 goes around every ten counts, and is at each for
        // sixteen turns of the loop.
        for count in 0..10 {
            let mut program = Vec::new();
            set(&mut program, 0x24, 0xff);
            set(&mut program, 0x44, 2);
            set(&mut program, 0x47, 9);
            set(&mut program, 0x45, 3);
            // in r20, TCNT0; cpi; brne; sbi PINB, 5; and again.
            program.extend([0xb546, imm(0x3000, 20, count), brne(3), 0x9a1d, rjmp(5)]);
            compare(&program);
        }
        // Its overflow starts a conversion, which is under way for a while,
        // and has been over before: ADSC is waited for to go up, and down.
        for clock in 0xe1..=0xe5 {
            let mut program = Vec::new();
            set(&mut program, 0x24, 0xff);
            set(&mut program, 0x7b, 4);
            set(&mut program, 0x7a, clock);
            set(&mut program, 0x45, 2);
            // ldi r17, 1; and TOV0 is taken down by it on each turn.
            program.push(ldi(17, 1));
            let top = program.len();
            for skip in [0xff46, 0xfd46] {
                program.extend(lds(20, 0x7a));
                program.extend([skip, rjmp(4), 0x9a1d]);
            }
            program.push(0xbb15);
            program.push(rjmp(program.len() + 1 - top));
            compare(&program);
        }
    }

    fn compare(program: &[u16]) {
        let slow = step(program, 40_000, 7);
        assert!(slow.out.len() > 20, "{:?}", slow.out);
        assert_eq!(slow, run(program, 40_000, 7, || 40_000));
    }

    #[test]
    fn a_loop_with_an_instruction_taken_out_is_not_counted_down() {
        // ldi r18, 200; dec; brne; and a jump to itself.
        let program = [ldi(18, 200), 0x952a, brne(2), rjmp(1)];
        let mut chip = chip(&program);
        chip.advance(Time::from_ps(20 * CYCLE), &mut Vec::new())
            .unwrap();
        chip.cpu_mut().ops[1] = None;
        let end = Time::from_ps(1_000 * CYCLE);
        chip.advance(end, &mut Vec::new()).unwrap_err();
        let cpu = chip.cpu_mut();
        assert_eq!(cpu.pc, 1);
        assert!(cpu.cycles <= 22, "{}", cpu.cycles);
    }

    #[test]
    fn a_loop_that_waits_ends_in_the_cycle_what_it_waits_for_comes() {
        // Timer 0 over 1024 goes around; sbis TIFR0, TOV0; rjmp back; then
        // PB0 goes up.
        let mut program = Vec::new();
        set(&mut program, 0x24, 1);
        set(&mut program, 0x45, 5);
        program.extend([0x9ba8, rjmp(2), 0x9a28, rjmp(1)]);
        let slow = step(&program, 600_000, 1);
        let fast = run(&program, 600_000, 1, || 600_000);
        assert_eq!(slow, fast);
        // The output, then its level.
        let [_, (up, _)] = slow.out[..] else {
            panic!("{:?}", slow.out);
        };
        let turn = 256 * 1024 * CYCLE;
        assert!((turn..turn + 10 * CYCLE).contains(&up.as_ps()), "{up:?}");
    }
}
