//! What a debugger looks for in a run that is done again: the last
//! instruction, the last write to some bytes, the last time the program came
//! by somewhere. While it looks, the chip goes instruction by instruction and
//! not in bursts, which changes nothing of what it does.

use protobench_contracts::Time;

use crate::{
    Atmega328p,
    cpu::{Cpu, DATA, IO, PORTS, PORTS_END, RAM, Unsupported},
    op::{Mode, Op},
};

/// What of a run is looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trail {
    /// Any instruction, or the way into an interrupt.
    Step,
    /// Whatever writes to `count` bytes of the data from the address `from`
    /// on: a variable, a register of the I/O or one of the 32 of the
    /// processor. Of these 32, only what changes them.
    Write {
        /// The first address.
        from: u16,
        /// How many bytes.
        count: u16,
    },
    /// The same, but only what left them with another value: a program that
    /// goes round a loop writes the same thing over and over.
    Change {
        /// The first address.
        from: u16,
        /// How many bytes.
        count: u16,
    },
    /// The instructions at these addresses, in bytes, of the flash.
    At(Vec<u16>),
}

/// An instruction that was looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The instant it began at, with nothing of it done.
    pub at: Time,
    /// Its address in bytes. For the way into an interrupt, that of the one
    /// it came before.
    pub address: u16,
    /// The bytes looked for, as it found them and as it left them. None when
    /// no bytes were.
    pub before: Vec<u8>,
    /// See `before`.
    pub after: Vec<u8>,
}

/// The last of what was looked for, and what is needed to know the next.
#[derive(Debug)]
pub(crate) struct Diary {
    trail: Trail,
    /// The cycle it began in, the word it is at, and the bytes.
    last: Option<(u64, usize, Vec<u8>, Vec<u8>)>,
    /// The bytes looked for, as they were when last looked at.
    held: Vec<u8>,
}

impl Diary {
    fn range(&self) -> std::ops::Range<usize> {
        let (Trail::Write { from, count } | Trail::Change { from, count }) = self.trail else {
            return 0..0;
        };
        let from = usize::from(from).min(DATA);
        from..(from + usize::from(count)).min(DATA)
    }

    /// The bytes looked for, as they are now. Those of the registers of the
    /// I/O are not with the others: each device has its own.
    fn bytes(&self, cpu: &Cpu) -> impl Iterator<Item = u8> {
        self.range().map(|at| {
            let of_io = usize::from(IO)..usize::from(RAM);
            let kept = cpu.data[at];
            if of_io.contains(&at) {
                let at = u16::try_from(at).ok();
                at.and_then(|at| cpu.look(at)).unwrap_or(0)
            } else {
                kept
            }
        })
    }

    fn hold(&mut self, cpu: &Cpu) {
        self.held = self.bytes(cpu).collect();
    }

    fn is_other(&self, cpu: &Cpu) -> bool {
        let range = self.range();
        if range.start >= usize::from(RAM) || range.end <= usize::from(IO) {
            // This is asked after each instruction.
            return cpu.data[range] != self.held[..];
        }
        !self.bytes(cpu).eq(self.held.iter().copied())
    }
}

impl Cpu {
    /// Begins to look for something, or stops looking.
    pub(crate) fn look_for(&mut self, trail: Option<Trail>) {
        self.diary = trail.map(|trail| {
            let mut diary = Diary {
                trail,
                last: None,
                held: Vec::new(),
            };
            diary.hold(self);
            Box::new(diary)
        });
    }

    /// Does what comes next, as [`Cpu::do_next`] does, and takes note of it.
    #[cold]
    pub(crate) fn go_noted(&mut self, end: u64) -> Result<(), Unsupported> {
        let Some(mut diary) = self.diary.take() else {
            return self.do_next(end);
        };
        let (began, at) = (self.cycles, self.pc);
        // Asleep, it does no instruction: it wakes.
        let op = (!self.enters()).then(|| self.op_at(at)).flatten();
        let range = diary.range();
        let written = match (&diary.trail, op) {
            (Trail::Write { .. }, Some(op)) => self.written(op),
            _ => None,
        };
        let writes = written.is_some_and(|(low, high)| low < range.end && high >= range.start);
        // One in a pin's register turns the port over. What else changes in
        // the I/O does so by itself.
        let ports = usize::from(PORTS)..usize::from(PORTS_END);
        let by_pin = written.is_some_and(|(low, _)| ports.contains(&low));
        let of_io = range.start < usize::from(RAM) && range.end > usize::from(IO);
        let done = self.do_next(end);
        // What takes no time is on the way to something that does.
        if done.is_ok() && self.cycles > began {
            let is_it = match &diary.trail {
                Trail::Step => true,
                Trail::At(all) => op.is_some() && all.iter().any(|to| usize::from(to / 2) == at),
                Trail::Change { .. } => diary.is_other(self),
                Trail::Write { .. } => writes || (!of_io || by_pin) && diary.is_other(self),
            };
            if is_it {
                let before = diary.held.clone();
                diary.hold(self);
                diary.last = Some((began, at, before, diary.held.clone()));
            }
        }
        self.diary = Some(diary);
        done
    }

    /// The first and the last address of the data that an instruction writes
    /// to, other than the registers of the processor.
    fn written(&self, op: Op) -> Option<(usize, usize)> {
        let one = |at: u16| Some((usize::from(at), usize::from(at)));
        match op {
            Op::Out { a, .. } | Op::Bit { a, .. } => one(IO + u16::from(a)),
            Op::Sts { k, .. } => one(k),
            Op::Store { pointer, mode, .. } => {
                let old = self.pair(pointer);
                one(match mode {
                    Mode::Offset(q) => old.wrapping_add(u16::from(q)),
                    Mode::Before => old.wrapping_sub(1),
                    Mode::After => old,
                })
            }
            Op::Push { .. } => one(self.sp),
            Op::Rcall { .. } | Op::Icall | Op::Call { .. } if self.sp >= RAM => {
                Some((usize::from(self.sp) - 1, usize::from(self.sp)))
            }
            _ => None,
        }
    }
}

impl Atmega328p {
    /// Looks for something in what the chip does from now on, or, with
    /// `None`, for nothing any more. What it does is the same, only slower to
    /// simulate.
    pub fn look_for(&mut self, trail: Option<Trail>) {
        self.cpu.look_for(trail);
    }

    /// The last of what it looks for that there was, since it began to look.
    pub fn last_mark(&self) -> Option<Mark> {
        let (began, at, before, after) = self.cpu.diary.as_ref()?.last.clone()?;
        Some(Mark {
            at: self.clock.time_of(began),
            // The flash is 16 K words: it fits.
            address: u16::try_from(at * 2).unwrap_or(0),
            before,
            after,
        })
    }
}
