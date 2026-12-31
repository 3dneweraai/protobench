//! The state of the processor, its control registers and its traps, as the
//! technical reference manual of the ESP32-C3 has them (chapter 1).

use protobench_contracts::{State, state};

/// A register nobody reads: what is written to `x0` goes there.
pub(crate) const NOWHERE: u8 = 32;

/// `mstatus`: interrupts are let in.
const MIE: u32 = 1 << 3;
/// `mstatus`: they were, before the trap.
const MPIE: u32 = 1 << 7;
/// `mstatus`: the mode before the trap, always the machine's.
const MPP: u32 = 3 << 11;

/// Why an instruction could not be done, by its number in `mcause`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// There is no code there.
    Fetch = 1,
    /// It is no instruction.
    Illegal = 2,
    /// It stops for a debugger.
    Breakpoint = 3,
    /// Nothing is read there.
    Load = 5,
    /// Nothing is written there.
    Store = 7,
    /// It calls who is above.
    Call = 11,
}

/// A processor, with nothing around it.
#[derive(Debug, Clone)]
pub struct Cpu {
    /// The registers, and one more to throw away what goes to `x0`. 64 of
    /// them, so that a number of six bits is always one.
    pub(crate) x: [u32; 64],
    /// The instruction that is next.
    pub pc: u32,
    /// Cycles of its clock since it was first started.
    pub cycles: u64,
    /// Those of them it spent waiting, which its own counter does not count.
    pub(crate) idle: u64,
    /// What is taken off what the counter of cycles reads.
    counter: u32,
    counting: u32,
    counted: u32,
    /// The interrupt that asks to be let in, chosen by who has them all.
    pub line: Option<u8>,
    /// It waits for an interrupt.
    pub waits: bool,
    /// The register the last instruction loaded, which the next one waits
    /// for if it reads it. 0 for none.
    pub(crate) loaded: u8,
    status: u32,
    vector: u32,
    scratch: u32,
    pub(crate) back: u32,
    pub(crate) cause: u32,
    pub(crate) value: u32,
    guard: [u32; 4],
    guarded: [u32; 16],
    debug: [u32; 4],
}

state!(struct Cpu {
    x, pc, cycles, idle, counter, counting, counted, line, waits, loaded, status, vector,
    scratch, back, cause, value, guard, guarded, debug,
} leaves {});

impl Default for Cpu {
    fn default() -> Self {
        Self::new(0x4000_0000)
    }
}

impl Cpu {
    /// One that starts at `pc`, as after a reset.
    pub fn new(pc: u32) -> Self {
        Self {
            x: [0; 64],
            pc,
            cycles: 0,
            idle: 0,
            counter: 0,
            counting: 0,
            counted: 3,
            line: None,
            waits: false,
            loaded: 0,
            status: MPP,
            vector: 0,
            scratch: 0,
            back: 0,
            cause: 0,
            value: 0,
            guard: [0; 4],
            guarded: [0; 16],
            debug: [0; 4],
        }
    }

    /// Starts again at `pc`; the time goes on.
    pub fn restart(&mut self, pc: u32) {
        *self = Self {
            cycles: self.cycles,
            idle: self.idle,
            ..Self::new(pc)
        };
    }

    /// The register `x0` to `x31`.
    pub fn register(&self, number: u8) -> u32 {
        self.x[usize::from(number & 31)]
    }

    /// Puts a value in a register.
    pub fn set_register(&mut self, number: u8, value: u32) {
        if number & 31 != 0 {
            self.x[usize::from(number & 31)] = value;
        }
    }

    /// Waits up to a cycle, which its own counter does not count.
    pub(crate) const fn wait(&mut self, until: u64) {
        self.idle += until - self.cycles;
        self.cycles = until;
    }

    /// Whether the interrupt that asks is let in now.
    pub(crate) fn is_called(&self) -> bool {
        self.line.is_some() && self.status & MIE != 0
    }

    /// Lets in the interrupt that asks.
    pub(crate) fn interrupt(&mut self, line: u8) {
        self.trap(1 << 31 | u32::from(line), 0);
        self.pc = (self.vector & !0xff).wrapping_add(4 * u32::from(line));
    }

    /// Goes to who handles a fault of the instruction at [`Cpu::pc`].
    pub(crate) fn fail(&mut self, fault: Fault, value: u32) {
        self.trap(fault as u32, value);
        self.pc = self.vector & !0xff;
    }

    fn trap(&mut self, cause: u32, value: u32) {
        self.waits = false;
        self.loaded = 0;
        self.back = self.pc;
        self.cause = cause;
        self.value = value;
        let was = if self.status & MIE != 0 { MPIE } else { 0 };
        self.status = self.status & !(MIE | MPIE) | was | MPP;
    }

    /// MRET. The flag of before is left down, which is this chip's way and
    /// not the standard's.
    pub(crate) fn come_back(&mut self) {
        let was = if self.status & MPIE != 0 { MIE } else { 0 };
        self.status = self.status & !(MIE | MPIE) | was;
        self.pc = self.back;
    }

    /// The counter of cycles at `cycle`, which does not count a wait.
    #[allow(clippy::cast_possible_truncation)]
    fn count(&self, cycle: u64) -> u32 {
        (cycle.wrapping_sub(self.idle) as u32).wrapping_sub(self.counter)
    }

    /// A control register, read by an instruction that begins at `cycle`;
    /// `None` for one this processor does not have.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn read_control(&self, number: u32, cycle: u64) -> Option<u32> {
        let place = (number & 15) as usize;
        Some(match number {
            // The user's interrupts, which are never let through here.
            0x000 => 0,
            0x300 => self.status,
            // RV32, with I, M and C, and a mode for a user.
            0x301 => 1 << 30 | 1 << 2 | 1 << 8 | 1 << 12 | 1 << 20,
            0x305 => self.vector | 1,
            0x340 => self.scratch,
            0x341 => self.back,
            0x342 => self.cause,
            0x343 => self.value,
            0x3a0..=0x3a3 => self.guard[place],
            0x3b0..=0x3bf => self.guarded[place],
            0x7a0..=0x7a2 => self.debug[place],
            0x7a5 => self.debug[3],
            0x7e0 | 0x800 => self.counting,
            0x7e1 | 0x801 => self.counted,
            0x7e2 | 0x802 => self.count(cycle),
            0xf11 => 0x612,
            0xf12 => 0x8000_0001,
            0xf13 => 1,
            0xf14 => 0,
            _ => return None,
        })
    }

    /// Writes one; `false` for one that is not there or is only read.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn write_control(&mut self, number: u32, value: u32, cycle: u64) -> bool {
        let place = (number & 15) as usize;
        match number {
            0x300 => self.status = value & (MIE | MPIE | 1 << 21) | MPP,
            // The ROM clears the first.
            0x000 | 0x301 => {}
            0x305 => self.vector = value & !0xff,
            0x340 => self.scratch = value,
            0x341 => self.back = value & !1,
            0x342 => self.cause = value & (1 << 31 | 0x1f),
            0x343 => self.value = value,
            0x3a0..=0x3a3 => self.guard[place] = value,
            0x3b0..=0x3bf => self.guarded[place] = value,
            0x7a0..=0x7a2 => self.debug[place] = value,
            0x7a5 => self.debug[3] = value,
            0x7e0 | 0x800 => self.counting = value & 0x7ff,
            0x7e1 | 0x801 => self.counted = value & 3,
            0x7e2 | 0x802 => {
                self.counter = 0;
                self.counter = self.count(cycle).wrapping_sub(value);
            }
            _ => return false,
        }
        true
    }

    /// The bytes of its state, to be told from another.
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.save(&mut bytes);
        bytes
    }
}
