//! The state of the processor: its windows of registers, its special
//! registers, its exceptions and its interrupts, as the ESP32 has them.

use protobench_contracts::{State, state};

/// `PS`: the lowest level of interrupt that is let in is above this.
const LEVEL: u32 = 0xf;
/// `PS`: an exception is being handled.
pub(crate) const EXCM: u32 = 1 << 4;
/// `PS`: it is the user's program that runs.
const USER: u32 = 1 << 5;
/// `PS`: the window that was, before the exception that moves windows.
const OWB: u32 = 0xf << 8;
/// `PS`: how many windows the last call goes.
const CALLINC: u32 = 3 << 16;
/// `PS`: a window that is in use is put in memory before it is used again.
const WOE: u32 = 1 << 18;
/// The level an exception holds interrupts back to.
const EXCM_LEVEL: u32 = 3;
/// The level of what stops for a debugger.
const DEBUG_LEVEL: u32 = 6;

/// The lines of the interrupts of each level, from 0.
const LINES: [u32; 8] = [
    0,
    0x0006_37ff,
    0x0038_0000,
    0x28c0_8800,
    0x5300_0000,
    0x8401_0000,
    0,
    NMI,
];
/// The lines that ask for as long as they are up.
const HELD: u32 = 0x8fbe_333f;
/// Those that ask once, when they go up.
const EDGES: u32 = 0x5040_0400;
/// Those a program puts up.
const BY_PROGRAM: u32 = 0x2000_0080;
/// The one that is let in whatever the program says.
const NMI: u32 = 1 << 14;
/// The lines of the three alarms of the counter of cycles.
const ALARMS: [u32; 3] = [1 << 6, 1 << 15, 1 << 16];

/// Why an instruction could not be done, by its number in `EXCCAUSE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// It is no instruction, or not one for now.
    Illegal = 0,
    /// It calls who is above.
    Syscall = 1,
    /// `ATOMCTL` does not let a word be read and written at once.
    Atomic = 3,
    /// An interrupt of the first level, which comes in as a fault does.
    Interrupt = 4,
    /// The registers of who called are under the stack that moves.
    Alloca = 5,
    /// A whole number was divided by zero.
    DivideByZero = 6,
    /// There is no code there.
    Fetch = 14,
    /// There is nothing to read or write there.
    Memory = 15,
    /// The region is closed to code.
    FetchProhibited = 20,
    /// The region is closed to who reads.
    LoadProhibited = 28,
    /// The region is closed to who writes.
    StoreProhibited = 29,
    /// The part that does numbers with a point is off.
    NoPoint = 32,
}

/// A processor, with nothing around it.
#[derive(Debug, Clone)]
pub struct Cpu {
    /// All the registers. The sixteen that are seen begin at four times
    /// [`Cpu::base`], and go round.
    pub(crate) a: [u32; 64],
    /// The numbers with a point, as bits.
    pub(crate) f: [u32; 16],
    /// The instruction that is next.
    pub pc: u32,
    /// Cycles of its clock since it was first started.
    pub cycles: u64,
    /// It waits for an interrupt.
    pub waits: bool,
    /// The register the last instruction loaded, which the next one waits for
    /// if it reads it, as a bit.
    pub(crate) loaded: u16,
    /// `WINDOWBASE`.
    pub(crate) base: u32,
    /// `WINDOWSTART`.
    starts: u32,
    /// How many windows above this one may be used, up to three.
    pub(crate) free: u8,
    pub(crate) ps: u32,
    pub(crate) sar: u32,
    /// The booleans, as bits.
    pub(crate) br: u32,
    pub(crate) lbeg: u32,
    pub(crate) lend: u32,
    pub(crate) lcount: u32,
    /// `ACCLO` and `ACCHI`, whose eight bits are kept with their sign.
    pub(crate) acc: [u32; 2],
    pub(crate) m: [u32; 4],
    pub(crate) compared: u32,
    pub(crate) atomctl: u32,
    memctl: u32,
    pub(crate) fcr: u32,
    pub(crate) fsr: u32,
    thread: u32,
    /// `F64R_LO`, `F64R_HI` and `F64S`, which a change of task keeps.
    wide: [u32; 3],
    vectors: u32,
    epc: [u32; 8],
    eps: [u32; 8],
    excsave: [u32; 8],
    misc: [u32; 4],
    depc: u32,
    cause: u32,
    address: u32,
    stopped: u32,
    pub(crate) enabled: u32,
    /// `IBREAKENABLE`, `IBREAKA`, `DBREAKA`, `DBREAKC`, `DDR`, `ICOUNT` and
    /// `ICOUNTLEVEL`. They are kept, and stop nothing: there is no debugger.
    debug: [u32; 10],
    /// What may be done in each eighth of the memory, by code and by data.
    regions: [[u8; 8]; 2],
    /// The eighths closed to each, as bits.
    pub(crate) closed: [u8; 2],
    id: u32,
    /// The lines from outside that are up.
    lines: u32,
    /// The interrupts that asked and were not answered.
    asked: u32,
    allowed: u32,
    /// The cycle at which `CCOUNT` was zero.
    counted_from: u64,
    alarms: [u32; 3],
    /// The cycles they next go off at, and the first of those.
    due: [u64; 3],
    pub(crate) next_due: u64,
    /// The line of a cache the last code that came through one was in.
    pub(crate) line: u32,
}

state!(struct Cpu {
    a, f, pc, cycles, waits, loaded, base, starts, free, ps, sar, br, lbeg, lend, lcount, acc, m,
    compared, atomctl, memctl, fcr, fsr, thread, wide, vectors, epc, eps, excsave, misc, depc,
    cause, address, stopped, enabled, debug, regions, closed, id, lines, asked, allowed,
    counted_from, alarms, due, next_due, line,
} leaves {});

/// Whether an attribute of a region lets code be run there, or data be read
/// and written.
const fn is_open(attribute: u8, is_data: bool) -> bool {
    if is_data {
        matches!(attribute, 0 | 1 | 2 | 4 | 5 | 14)
    } else {
        matches!(attribute, 1..=5)
    }
}

impl Cpu {
    /// One that was just reset. `id` is what it says it is in `PRID`: 0xCDCD
    /// for the first of the ESP32, 0xABAB for the second.
    pub fn new(id: u32) -> Self {
        let mut cpu = Self {
            a: [0; 64],
            f: [0; 16],
            pc: 0x4000_0400,
            cycles: 0,
            waits: false,
            loaded: 0,
            base: 0,
            starts: 1,
            free: 3,
            ps: EXCM | LEVEL,
            sar: 0,
            br: 0,
            lbeg: 0,
            lend: 0,
            lcount: 0,
            acc: [0; 2],
            m: [0; 4],
            compared: 0,
            atomctl: 0x28,
            memctl: 1,
            fcr: 0,
            fsr: 0,
            thread: 0,
            wide: [0; 3],
            vectors: 0x4000_0000,
            epc: [0; 8],
            eps: [0; 8],
            excsave: [0; 8],
            misc: [0; 4],
            depc: 0,
            cause: 0,
            address: 0,
            stopped: 0,
            enabled: 0xff,
            debug: [0; 10],
            regions: [[2; 8]; 2],
            closed: [0; 2],
            id,
            lines: 0,
            asked: 0,
            allowed: 0,
            counted_from: 0,
            alarms: [0; 3],
            due: [0; 3],
            next_due: 0,
            line: u32::MAX,
        };
        cpu.set_alarms();
        cpu
    }

    /// Starts again as after a reset; the time goes on, and the lines from
    /// outside are as they were.
    pub fn restart(&mut self) {
        let mut new = Self::new(self.id);
        new.cycles = self.cycles;
        new.counted_from = self.cycles;
        new.lines = self.lines;
        new.set_alarms();
        *self = new;
    }

    /// The register `a0` to `a15`, as they are seen now.
    pub fn register(&self, number: u8) -> u32 {
        self.a[self.place(number)]
    }

    /// Puts a value in a register.
    pub fn set_register(&mut self, number: u8, value: u32) {
        self.a[self.place(number)] = value;
    }

    const fn place(&self, number: u8) -> usize {
        (4 * self.base as usize + number as usize) & 63
    }

    /// The lines of the 32 interrupts that are up. Those that are not from
    /// outside are not looked at.
    pub fn set_lines(&mut self, lines: u32) {
        self.asked |= lines & !self.lines & (EDGES | NMI);
        self.lines = lines & (HELD | EDGES | NMI);
    }

    /// The cycle at which one of its alarms next asks for an interrupt. Who
    /// lets time go by while it waits stops there.
    pub const fn next_alarm(&self) -> u64 {
        self.next_due
    }

    /// Lets time go by while it waits. Its counter goes on.
    pub fn wait(&mut self, until: u64) {
        self.cycles = self.cycles.max(until);
        self.ring();
    }

    /// Asks for the interrupts of the alarms that went off.
    pub(crate) fn ring(&mut self) {
        while self.cycles >= self.next_due {
            for (due, line) in self.due.iter_mut().zip(ALARMS) {
                if self.cycles >= *due {
                    self.asked |= line;
                    // And again when the counter comes round.
                    *due += 1 << 32;
                }
            }
            self.next_due = self.first_due();
        }
    }

    fn first_due(&self) -> u64 {
        self.due.iter().copied().min().unwrap_or(u64::MAX)
    }

    const fn count(&self, cycle: u64) -> u32 {
        cycle.wrapping_sub(self.counted_from) as u32
    }

    /// When an alarm goes off that is set at `cycle`.
    const fn due_after(&self, alarm: u32, cycle: u64) -> u64 {
        // At the count itself it is late already, by a whole turn.
        cycle + 1 + alarm.wrapping_sub(self.count(cycle)).wrapping_sub(1) as u64
    }

    fn set_alarms(&mut self) {
        self.due = self.alarms.map(|alarm| self.due_after(alarm, self.cycles));
        self.next_due = self.first_due();
    }

    /// `INTERRUPT`: all that ask.
    const fn asking(&self) -> u32 {
        self.lines & HELD | self.asked
    }

    /// The level that is let in now, if any asks.
    #[inline]
    pub(crate) fn called(&self) -> Option<u32> {
        let asking = self.asking() & (self.allowed | NMI);
        if asking == 0 {
            return None;
        }
        self.highest(asking)
    }

    #[cold]
    fn highest(&self, asking: u32) -> Option<u32> {
        let floor = self.level();
        (floor + 1..8)
            .rev()
            .find(|level| asking & LINES[*level as usize] != 0)
    }

    /// `CINTLEVEL`: interrupts are let in above it.
    const fn level(&self) -> u32 {
        let level = self.ps & LEVEL;
        if self.ps & EXCM != 0 && level < EXCM_LEVEL {
            EXCM_LEVEL
        } else {
            level
        }
    }

    /// Lets in the interrupts of a level.
    pub(crate) fn interrupt(&mut self, level: u32) {
        if level == 1 {
            self.fail(Fault::Interrupt);
            return;
        }
        if level == 7 {
            self.asked &= !NMI;
        }
        self.enter(level);
    }

    /// Goes to the vector of a level above the first.
    fn enter(&mut self, level: u32) {
        self.leave();
        self.epc[level as usize] = self.pc;
        self.eps[level as usize] = self.ps;
        self.set_ps(self.ps & !LEVEL | EXCM | level);
        self.pc = self.vectors.wrapping_add(0x100 + 0x40 * level);
    }

    /// Stops for a debugger that is not there: it goes to its vector, unless
    /// that is where it is.
    pub(crate) fn stop(&mut self, why: u32) -> bool {
        if self.level() >= DEBUG_LEVEL {
            return false;
        }
        self.stopped = why;
        self.enter(DEBUG_LEVEL);
        true
    }

    /// Goes to who handles a fault of the instruction at [`Cpu::pc`].
    pub(crate) fn fail(&mut self, fault: Fault) {
        self.cause = fault as u32;
        self.go_up();
    }

    /// The same, for one that has an address to tell.
    pub(crate) fn fail_at(&mut self, fault: Fault, address: u32) {
        self.address = address;
        self.fail(fault);
    }

    fn go_up(&mut self) {
        self.leave();
        let vector = if self.ps & EXCM != 0 {
            self.depc = self.pc;
            0x3c0
        } else {
            self.epc[1] = self.pc;
            if self.ps & USER != 0 { 0x340 } else { 0x300 }
        };
        self.set_ps(self.ps | EXCM);
        self.pc = self.vectors.wrapping_add(vector);
    }

    const fn leave(&mut self) {
        self.waits = false;
        self.loaded = 0;
    }

    fn set_ps(&mut self, ps: u32) {
        self.ps = ps & (LEVEL | EXCM | USER | OWB | CALLINC | WOE);
        self.see();
    }

    /// Sees which windows above are free. While they do not matter all are.
    fn see(&mut self) {
        self.free = if self.ps & (WOE | EXCM) == WOE {
            (self.above(1).trailing_zeros() as u8).min(3)
        } else {
            3
        };
    }

    /// The windows that begin `by` above this one and on, as bits.
    const fn above(&self, by: u32) -> u32 {
        (self.starts | self.starts << 16) >> ((self.base + by) & 15) & 0xffff
    }

    /// The first window above that is in use goes to memory, which the vector
    /// of its size does.
    pub(crate) fn overflow(&mut self) {
        let by = u32::from(self.free) + 1;
        let vector = match self.above(by + 1) & 3 {
            0 => 0x100,
            2 => 0x80,
            _ => 0,
        };
        self.turn(by, vector);
    }

    /// Goes to a vector that works on the window `by` above this one.
    fn turn(&mut self, by: u32, vector: u32) {
        self.leave();
        self.epc[1] = self.pc;
        let was = self.base;
        self.base = (self.base + by) & 15;
        self.set_ps(self.ps & !OWB | was << 8 | EXCM);
        self.pc = self.vectors.wrapping_add(vector);
    }

    /// CALL4, CALL8 and CALL12: how many windows ENTRY goes on.
    pub(crate) fn call(&mut self, windows: u32) {
        self.ps = self.ps & !CALLINC | windows << 16;
    }

    /// How many windows ENTRY goes on; `None` when it is not to be here.
    pub(crate) const fn entering(&self) -> Option<u32> {
        if self.ps & (WOE | EXCM) == WOE {
            Some(self.ps >> 16 & 3)
        } else {
            None
        }
    }

    /// ENTRY, once the windows are free.
    pub(crate) fn enter_window(&mut self, by: u32) {
        self.base = (self.base + by) & 15;
        self.starts |= 1 << self.base;
        self.see();
    }

    /// Whether RETW may be here: windows are in use, and the nearest under
    /// this one is where `a0` says, or in memory.
    pub(crate) fn may_leave(&self) -> bool {
        let by = self.register(0) >> 30;
        let nearest = match self.above(16 - 3) & 7 {
            0 => by,
            4.. => 1,
            2 | 3 => 2,
            _ => 3,
        };
        by != 0 && nearest == by && self.ps & (WOE | EXCM) == WOE
    }

    /// RETW: goes back as many windows as `a0` says, or to who brings that
    /// one back from memory. `false` when it is not to be here.
    pub(crate) fn leave_window(&mut self) -> bool {
        if !self.may_leave() {
            return false;
        }
        let to = self.register(0);
        let by = to >> 30;
        if self.has_caller() {
            self.starts &= !(1 << self.base);
            self.base = (self.base + 16 - by) & 15;
            self.see();
            self.pc = to & 0x3fff_ffff | self.pc & 0xc000_0000;
        } else {
            let vector = [0, 0x40, 0xc0, 0x140][by as usize];
            self.turn(16 - by, vector);
        }
        true
    }

    /// Whether the window of who called is in the registers, for MOVSP.
    pub(crate) const fn has_caller(&self) -> bool {
        self.above(16 - 3) & 7 != 0
    }

    /// ROTW.
    pub(crate) fn rotate(&mut self, by: u32) {
        self.base = self.base.wrapping_add(by) & 15;
        self.see();
    }

    /// RFWO and RFWU: the window went to memory, or came from it.
    pub(crate) fn window_done(&mut self, is_back: bool) {
        let bit = 1 << self.base;
        self.starts = self.starts & !bit | if is_back { bit } else { 0 };
        self.base = self.ps >> 8 & 15;
        self.come_back();
    }

    /// RFE.
    pub(crate) fn come_back(&mut self) {
        self.set_ps(self.ps & !EXCM);
        self.pc = self.epc[1];
    }

    /// RFDE.
    pub(crate) fn come_back_twice(&mut self) {
        self.pc = self.depc;
    }

    /// RFI; `false` for a level that has nothing to return from.
    pub(crate) fn come_back_from(&mut self, level: u32) -> bool {
        if !(2..8).contains(&level) {
            return false;
        }
        self.pc = self.epc[level as usize];
        self.set_ps(self.eps[level as usize]);
        true
    }

    /// RSIL and WAITI: gives the state that was, and holds back all up to a
    /// level.
    pub(crate) fn hold_back(&mut self, level: u32) -> u32 {
        let was = self.ps;
        self.ps = self.ps & !LEVEL | level;
        was
    }

    /// Where it goes after an instruction that `next` comes after: there, or
    /// to the beginning of the loop that ends there.
    #[inline]
    pub(crate) const fn after(&mut self, next: u32) -> u32 {
        if self.ends_loop(next) {
            self.round(next)
        } else {
            next
        }
    }

    /// Whether a loop ends at `next`, if there is one.
    #[inline]
    pub(crate) const fn ends_loop(&self, next: u32) -> bool {
        next == self.lend && self.ps & EXCM == 0
    }

    /// Goes round a loop, or on to `next` when it was the last time.
    #[inline]
    pub(crate) const fn round(&mut self, next: u32) -> u32 {
        if self.lcount == 0 {
            return next;
        }
        self.lcount -= 1;
        self.lbeg
    }

    /// A special register, read by an instruction that begins at `cycle`.
    pub(crate) fn read_special(&self, number: u32, cycle: u64) -> u32 {
        let place = (number & 7) as usize;
        match number {
            0 => self.lbeg,
            1 => self.lend,
            2 => self.lcount,
            3 => self.sar,
            4 => self.br,
            12 => self.compared,
            16 | 17 => self.acc[place],
            32..=35 => self.m[place],
            72 => self.base,
            73 => self.starts,
            96 => self.debug[0],
            97 => self.memctl,
            99 => self.atomctl,
            104 => self.debug[7],
            128 | 129 => self.debug[1 + place],
            144 | 145 => self.debug[3 + place],
            160 | 161 => self.debug[5 + place],
            // What this configuration is called.
            176 => 0xc2bc_fffe,
            208 => 0x1cc5_fe96,
            177..=183 => self.epc[place],
            192 => self.depc,
            194..=199 => self.eps[place],
            209..=215 => self.excsave[place],
            224 => self.enabled,
            226 => self.asking(),
            228 => self.allowed,
            230 => self.ps,
            231 => self.vectors,
            232 => self.cause,
            233 => self.stopped,
            234 => self.count(cycle),
            235 => self.id,
            236 => self.debug[8],
            237 => self.debug[9],
            238 => self.address,
            240..=242 => self.alarms[place],
            244..=247 => self.misc[place - 4],
            // No other is decoded.
            _ => 0,
        }
    }

    /// Writes one; `false` for one that is not there or is only read.
    pub(crate) fn write_special(&mut self, number: u32, value: u32, cycle: u64) {
        let place = (number & 7) as usize;
        match number {
            0 => self.lbeg = value,
            1 => self.lend = value,
            2 => self.lcount = value,
            3 => self.sar = value & 0x3f,
            4 => self.br = value & 0xffff,
            12 => self.compared = value,
            16 => self.acc[0] = value,
            17 => self.acc[1] = i32::from(value as i8).cast_unsigned(),
            32..=35 => self.m[place] = value,
            72 => {
                self.base = value & 15;
                self.see();
            }
            73 => {
                self.starts = value & 0xffff;
                self.see();
            }
            96 => self.debug[0] = value & 3,
            97 => self.memctl = value & 7,
            99 => self.atomctl = value & 0x3f,
            104 => self.debug[7] = value,
            128 | 129 => self.debug[1 + place] = value,
            144 | 145 => self.debug[3 + place] = value,
            160 | 161 => self.debug[5 + place] = value,
            177..=183 => self.epc[place] = value,
            192 => self.depc = value,
            194..=199 => self.eps[place] = value,
            209..=215 => self.excsave[place] = value,
            224 => self.enabled = value & 0xff,
            226 => self.asked |= value & BY_PROGRAM,
            227 => self.asked &= !(value & (BY_PROGRAM | EDGES)),
            228 => self.allowed = value,
            230 => self.set_ps(value),
            231 => self.vectors = value & !0x3ff,
            232 => self.cause = value & 0x3f,
            234 => {
                self.counted_from = cycle.wrapping_sub(value.into());
                for (due, alarm) in self.due.iter_mut().zip(self.alarms) {
                    let count = cycle.wrapping_sub(self.counted_from) as u32;
                    *due = cycle + 1 + u64::from(alarm.wrapping_sub(count).wrapping_sub(1));
                }
                self.next_due = self.first_due();
            }
            236 => self.debug[8] = value,
            237 => self.debug[9] = value & 15,
            238 => self.address = value,
            240..=242 => {
                self.alarms[place] = value;
                self.asked &= !ALARMS[place];
                self.due[place] = self.due_after(value, cycle);
                self.next_due = self.first_due();
            }
            244..=247 => self.misc[place - 4] = value,
            _ => {}
        }
    }

    /// A register of the user's.
    pub(crate) const fn read_user(&self, number: u32) -> u32 {
        match number {
            231 => self.thread,
            232 => self.fcr,
            233 => self.fsr,
            234..=236 => self.wide[number as usize - 234],
            _ => 0,
        }
    }

    /// Writes one.
    pub(crate) const fn write_user(&mut self, number: u32, value: u32) {
        match number {
            231 => self.thread = value,
            232 => self.fcr = value & 0x7f,
            233 => self.fsr = value & 0xf80,
            234..=236 => self.wide[number as usize - 234] = value,
            _ => {}
        }
    }

    /// RITLB1 and RDTLB1: what may be done in the region of an address.
    pub(crate) fn region(&self, address: u32, is_data: bool) -> u32 {
        address & 0xe000_0000
            | u32::from(self.regions[usize::from(is_data)][(address >> 29) as usize])
    }

    /// WITLB and WDTLB. A region is always where its address says.
    pub(crate) fn set_region(&mut self, address: u32, value: u32, is_data: bool) {
        let (which, region) = (usize::from(is_data), address >> 29);
        let attribute = (value & 15) as u8;
        self.regions[which][region as usize] = attribute;
        self.closed[which] &= !(1 << region);
        if !is_open(attribute, is_data) {
            self.closed[which] |= 1 << region;
        }
    }

    /// The bytes of its state, to be told from another.
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.save(&mut bytes);
        bytes
    }
}
