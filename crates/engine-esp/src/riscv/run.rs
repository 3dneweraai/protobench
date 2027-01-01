//! Running code. What was decoded is kept, in pieces that end where the code
//! may go two ways, and a piece runs at once when nothing can come between.
//!
//! An instruction does what it does at the cycle it begins, and how long it
//! takes depends on it and on the one before it, never on how a run is cut:
//! a piece that has to stop half way goes on later from there.

use super::{
    cpu::{Cpu, Fault, NOWHERE},
    op::{Kind, Op, decode},
};

/// What is around a processor: its memory, and all that answers as memory.
pub trait Bus {
    /// The four bytes of code at an even address, with zeros past the end of
    /// it; `None` where no code is.
    fn code(&self, at: u32) -> Option<u32>;

    /// Reads what nothing happens for reading, and is the same whenever it is
    /// read. This is the way of nearly every load.
    fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]>;

    /// Writes where nothing happens but that it is kept; `false` where that
    /// is not so. Nothing that was run as code is written this way.
    fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool;

    /// Reads `len` bytes of anything else, at that cycle.
    fn read(&mut self, at: u32, len: u32, cycle: u64) -> Result<u32, Refused>;

    /// Writes `len` bytes of anything else, at that cycle.
    fn write(&mut self, at: u32, len: u32, value: u32, cycle: u64) -> Result<(), Refused>;

    /// Whether, since it was last asked, something changed that the processor
    /// has to be told before its next instruction.
    fn turned(&mut self) -> bool;

    /// Whether, since it was last asked, code that was run is another.
    fn rewritten(&mut self) -> bool;

    /// Code is run from there: whoever writes it has to be noticed.
    fn runs(&mut self, from: u32, to: u32);

    /// The line of a cache that code comes through, for code that does not
    /// answer at once.
    fn line(&self, _at: u32) -> Option<u32> {
        None
    }

    /// Cycles until such a line is there, when code of it is wanted.
    fn brings(&mut self, _line: u32) -> u64 {
        0
    }
}

/// Why something around the processor did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Nothing is there, which the program is told.
    Absent,
    /// It is not simulated, which stops the run.
    Unsupported(String),
    /// Not yet: somebody else has to get as far first. Nothing of the
    /// instruction is done, the run comes back with [`Left::Turned`], and the
    /// next one begins with the same instruction at the same cycle.
    Later,
}

/// Why [`Pieces::run`] came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// The next instruction begins at the cycle it was given, or later.
    There,
    /// Something changed around it, or has to first: see [`Bus::turned`] and
    /// [`Refused::Later`].
    Turned,
    /// It waits for an interrupt.
    Waits,
    /// It came to something that is not simulated, and did not do it.
    Unsupported(String),
}

/// How many instructions a piece has at most.
const MOST: usize = 64;
/// How many decoded instructions are kept before all are forgotten.
const ROOM: usize = 1 << 20;
/// No piece.
const NONE: u32 = u32::MAX;
/// Half words of code in a page of the index.
const PAGE: usize = 2048;

/// Cycles a branch that goes takes more than one that does not.
const TAKEN: u32 = 2;

/// Cycles an instruction takes, with nothing to wait for. Espressif publishes
/// no table: the four stages of the pipeline are in the manual, and the rest
/// is held to the score it publishes for the chip. See `docs/accuracy.md`.
const fn cost(kind: Kind) -> u32 {
    match kind {
        Kind::Jal => 2,
        Kind::Jalr | Kind::Mret => 3,
        Kind::Div | Kind::Divu | Kind::Rem | Kind::Remu => 10,
        _ => 1,
    }
}

/// Where an instruction of a piece is: bytes and cycles from its beginning.
#[derive(Debug, Clone, Copy)]
struct Place {
    bytes: u16,
    cycles: u16,
}

#[derive(Debug, Clone, Copy)]
struct Piece {
    /// Its first instruction, and how many it has. There is one more place
    /// than instructions: where it ends.
    first: u32,
    len: u32,
    start: u32,
    /// The pieces that came after it last, going on and going away.
    next: [u32; 2],
    /// The registers its first instruction reads.
    reads: [u8; 2],
    /// What its last instruction loads.
    loads: u8,
}

/// Code that was decoded.
#[derive(Debug, Default)]
pub struct Pieces {
    ops: Vec<Op>,
    places: Vec<Place>,
    made: Vec<Piece>,
    /// The piece that begins at each half word, by pages.
    pages: Vec<Option<Box<[u32; PAGE]>>>,
}

/// The page and the place in it of an address. Code is in the first 32 MB of
/// 0x40000000 and of 0x42000000, or in the 64 KB of 0x50000000.
fn index(pc: u32) -> (usize, usize) {
    let half = (pc & 0x03ff_ffff | (pc >> 28 & 1) << 26) >> 1;
    (half as usize / PAGE, half as usize % PAGE)
}

/// What an instruction loads, for the next to wait for.
fn loads(op: Op) -> u8 {
    match op.kind {
        Kind::Lb | Kind::Lh | Kind::Lw | Kind::Lbu | Kind::Lhu if op.rd != NOWHERE => op.rd,
        _ => 0,
    }
}

/// Whether it ends a piece: the code goes elsewhere, or may.
fn is_last(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Jal
            | Kind::Jalr
            | Kind::Beq
            | Kind::Bne
            | Kind::Blt
            | Kind::Bge
            | Kind::Bltu
            | Kind::Bgeu
            | Kind::FenceI
            | Kind::Ecall
            | Kind::Ebreak
            | Kind::Mret
            | Kind::Wfi
            | Kind::Csrrw
            | Kind::Csrrs
            | Kind::Csrrc
            | Kind::Csrrwi
            | Kind::Csrrsi
            | Kind::Csrrci
            | Kind::Illegal
    )
}

impl Pieces {
    /// None yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets all: the code is another.
    pub fn forget(&mut self) {
        self.ops.clear();
        self.places.clear();
        self.made.clear();
        self.pages.clear();
    }

    fn find(&mut self, pc: u32, bus: &mut impl Bus) -> Option<u32> {
        let (page, place) = index(pc);
        if let Some(Some(page)) = self.pages.get(page)
            && page[place] != NONE
            && self.made[page[place] as usize].start == pc
        {
            return Some(page[place]);
        }
        self.make(pc, bus)
    }

    #[cold]
    #[inline(never)]
    fn make(&mut self, pc: u32, bus: &mut impl Bus) -> Option<u32> {
        if self.ops.len() > ROOM {
            self.forget();
        }
        let first = self.ops.len();
        let (mut bytes, mut cycles, mut waited) = (0_u16, 0_u16, 0);
        let mut reads = [0; 2];
        while self.ops.len() - first < MOST {
            let at = pc.wrapping_add(u32::from(bytes));
            let Some(word) = bus.code(at) else {
                break;
            };
            let (mut op, len) = decode(word, at);
            if op.rd == 0 {
                op.rd = NOWHERE;
            }
            if self.ops.len() == first {
                reads = [op.rs1, op.rs2];
            } else if waited != 0 && (op.rs1 == waited || op.rs2 == waited) {
                cycles += 1;
            }
            waited = loads(op);
            self.places.push(Place { bytes, cycles });
            self.ops.push(op);
            bytes += if len == 2 { 2 } else { 4 };
            cycles += u16::try_from(cost(op.kind)).unwrap_or(u16::MAX);
            if is_last(op.kind) {
                break;
            }
        }
        let len = self.ops.len() - first;
        if len == 0 {
            return None;
        }
        // One more instruction than there are places would be out of step.
        self.places.push(Place { bytes, cycles });
        self.ops.push(Op {
            kind: Kind::Illegal,
            rd: NOWHERE,
            rs1: 0,
            rs2: 0,
            imm: 0,
        });
        bus.runs(pc, pc.wrapping_add(u32::from(bytes)));
        let number = u32::try_from(self.made.len()).ok()?;
        self.made.push(Piece {
            first: u32::try_from(first).ok()?,
            len: u32::try_from(len).ok()?,
            start: pc,
            next: [NONE; 2],
            reads,
            loads: waited,
        });
        let (page, place) = index(pc);
        if self.pages.len() <= page {
            self.pages.resize_with(page + 1, || None);
        }
        self.pages[page].get_or_insert_with(|| Box::new([NONE; PAGE]))[place] = number;
        Some(number)
    }

    /// Runs every instruction that begins before the cycle `until`.
    pub fn run(&mut self, cpu: &mut Cpu, bus: &mut impl Bus, until: u64) -> Left {
        let mut known = NONE;
        loop {
            if cpu.cycles >= until {
                return Left::There;
            }
            if let Some(line) = cpu.line.filter(|_| cpu.is_called()) {
                cpu.interrupt(line);
                // The pipeline is emptied: four cycles, says the manual.
                cpu.cycles += 4;
                known = NONE;
                continue;
            }
            if cpu.waits {
                if cpu.line.is_none() {
                    return Left::Waits;
                }
                cpu.waits = false;
            }
            if known == NONE {
                let Some(found) = self.find(cpu.pc, bus) else {
                    cpu.fail(Fault::Fetch, cpu.pc);
                    cpu.cycles += 4;
                    continue;
                };
                known = found;
            }
            let piece = self.made[known as usize];
            // The first instruction waits for what the last one loaded.
            if cpu.loaded != 0 {
                if piece.reads.contains(&cpu.loaded) {
                    cpu.cycles += 1;
                }
                cpu.loaded = 0;
                if cpu.cycles >= until {
                    return Left::There;
                }
            }
            let places = &self.places[piece.first as usize..][..=piece.len as usize];
            let mut len = piece.len as usize;
            let left = until - cpu.cycles;
            if u64::from(places[len - 1].cycles) >= left {
                len = places[..len].partition_point(|place| u64::from(place.cycles) < left);
            }
            let ops = &self.ops[piece.first as usize..][..len];
            let ended = execute(cpu, bus, ops, places, &piece);
            match ended {
                Ended::Whole { away } => {
                    let link = &mut self.made[known as usize].next[usize::from(away)];
                    let next = *link;
                    if next != NONE && self.made[next as usize].start == cpu.pc {
                        known = next;
                    } else if let Some(found) = self.find(cpu.pc, bus) {
                        // Finding it may have forgotten all the others.
                        if let Some(piece) = self.made.get_mut(known as usize) {
                            piece.next[usize::from(away)] = found;
                        }
                        known = found;
                    } else {
                        known = NONE;
                    }
                }
                Ended::Early => known = NONE,
                Ended::Turned => {
                    if bus.rewritten() {
                        self.forget();
                    }
                    return Left::Turned;
                }
                Ended::Unsupported(what) => return Left::Unsupported(what),
            }
        }
    }
}

/// How a piece ended.
enum Ended {
    /// At its last instruction, which went on or away.
    Whole {
        away: bool,
    },
    /// Before it, or at one that changed how the processor goes on.
    Early,
    /// At one that changed something around the processor.
    Turned,
    Unsupported(String),
}

#[inline]
fn execute(
    cpu: &mut Cpu,
    bus: &mut impl Bus,
    ops: &[Op],
    places: &[Place],
    piece: &Piece,
) -> Ended {
    let begun = cpu.cycles;
    // The address and the cycle of an instruction of the piece.
    let pc = |n: usize| piece.start.wrapping_add(places[n].bytes.into());
    let cycle = |n: usize| begun + u64::from(places[n].cycles);
    let mut goes = None;
    for (n, op) in ops.iter().enumerate() {
        let x = &mut cpu.x;
        let rd = usize::from(op.rd & 63);
        let (a, b) = (x[usize::from(op.rs1 & 63)], x[usize::from(op.rs2 & 63)]);
        let imm = op.imm;
        let at = a.wrapping_add(imm);
        macro_rules! load {
            ($len:literal, $whole:expr) => {{
                let whole = $whole;
                match bus.near::<$len>(at) {
                    Some(bytes) => x[rd] = whole(bytes),
                    None => match bus.read(at, $len, cycle(n)) {
                        Ok(value) => {
                            let bytes = value.to_le_bytes();
                            x[rd] = whole(*bytes.first_chunk::<$len>().unwrap_or(&[0; $len]));
                            if bus.turned() {
                                cpu.loaded = loads(*op);
                                cpu.pc = pc(n + 1);
                                // What it waits for is in the next one's place.
                                cpu.cycles = cycle(n) + 1;
                                return Ended::Turned;
                            }
                        }
                        Err(why) => return refused(cpu, why, Fault::Load, at, pc(n), cycle(n)),
                    },
                }
            }};
        }
        macro_rules! store {
            ($len:literal) => {{
                let bytes = b.to_le_bytes();
                let bytes = *bytes.first_chunk::<$len>().unwrap_or(&[0; $len]);
                if !bus.keep::<$len>(at, bytes) {
                    if let Err(why) = bus.write(at, $len, b, cycle(n)) {
                        return refused(cpu, why, Fault::Store, at, pc(n), cycle(n));
                    }
                    if bus.turned() {
                        cpu.pc = pc(n + 1);
                        cpu.cycles = cycle(n) + 1;
                        return Ended::Turned;
                    }
                }
            }};
        }
        match op.kind {
            Kind::Set => x[rd] = imm,
            Kind::Addi => x[rd] = at,
            Kind::Slti => x[rd] = (a.cast_signed() < imm.cast_signed()).into(),
            Kind::Sltiu => x[rd] = (a < imm).into(),
            Kind::Xori => x[rd] = a ^ imm,
            Kind::Ori => x[rd] = a | imm,
            Kind::Andi => x[rd] = a & imm,
            Kind::Slli => x[rd] = a << (imm & 31),
            Kind::Srli => x[rd] = a >> (imm & 31),
            Kind::Srai => x[rd] = (a.cast_signed() >> (imm & 31)).cast_unsigned(),
            Kind::Add => x[rd] = a.wrapping_add(b),
            Kind::Sub => x[rd] = a.wrapping_sub(b),
            Kind::Sll => x[rd] = a << (b & 31),
            Kind::Slt => x[rd] = (a.cast_signed() < b.cast_signed()).into(),
            Kind::Sltu => x[rd] = (a < b).into(),
            Kind::Xor => x[rd] = a ^ b,
            Kind::Srl => x[rd] = a >> (b & 31),
            Kind::Sra => x[rd] = (a.cast_signed() >> (b & 31)).cast_unsigned(),
            Kind::Or => x[rd] = a | b,
            Kind::And => x[rd] = a & b,
            Kind::Mul => x[rd] = a.wrapping_mul(b),
            Kind::Mulh => x[rd] = high(i64::from(a.cast_signed()) * i64::from(b.cast_signed())),
            Kind::Mulhsu => x[rd] = high(i64::from(a.cast_signed()) * i64::from(b)),
            Kind::Mulhu => x[rd] = high((u64::from(a) * u64::from(b)).cast_signed()),
            Kind::Div => x[rd] = divide(a.cast_signed(), b.cast_signed()).0,
            Kind::Rem => x[rd] = divide(a.cast_signed(), b.cast_signed()).1,
            Kind::Divu => x[rd] = a.checked_div(b).unwrap_or(u32::MAX),
            Kind::Remu => x[rd] = a.checked_rem(b).unwrap_or(a),
            Kind::Lw => load!(4, u32::from_le_bytes),
            Kind::Lhu => load!(2, |half| u16::from_le_bytes(half).into()),
            Kind::Lh => load!(2, |half| i32::from(i16::from_le_bytes(half))
                .cast_unsigned()),
            Kind::Lbu => load!(1, |[byte]: [u8; 1]| byte.into()),
            Kind::Lb => load!(1, |byte| i32::from(i8::from_le_bytes(byte)).cast_unsigned()),
            Kind::Sw => store!(4),
            Kind::Sh => store!(2),
            Kind::Sb => store!(1),
            Kind::Beq => goes = (a == b).then_some(imm),
            Kind::Bne => goes = (a != b).then_some(imm),
            Kind::Blt => goes = (a.cast_signed() < b.cast_signed()).then_some(imm),
            Kind::Bge => goes = (a.cast_signed() >= b.cast_signed()).then_some(imm),
            Kind::Bltu => goes = (a < b).then_some(imm),
            Kind::Bgeu => goes = (a >= b).then_some(imm),
            Kind::Jal => {
                x[rd] = pc(n + 1);
                cpu.pc = imm;
                cpu.cycles = cycle(n + 1);
                return Ended::Whole { away: true };
            }
            Kind::Jalr => {
                x[rd] = pc(n + 1);
                cpu.pc = at & !1;
                cpu.cycles = cycle(n + 1);
                return Ended::Whole { away: true };
            }
            Kind::Fence => {}
            _ => {
                let (now, after) = (cycle(n), cycle(n + 1));
                return rare(cpu, *op, pc(n), pc(n + 1), now, after);
            }
        }
    }
    let len = ops.len();
    cpu.cycles = cycle(len);
    if len < places.len() - 1 {
        // Cut short. What the next one waits for is counted when it comes.
        let last = ops[len - 1];
        cpu.loaded = loads(last);
        cpu.cycles = cycle(len - 1) + u64::from(cost(last.kind));
        cpu.pc = pc(len);
        return Ended::Early;
    }
    if let Some(to) = goes {
        cpu.pc = to;
        cpu.cycles += u64::from(TAKEN);
        return Ended::Whole { away: true };
    }
    cpu.loaded = piece.loads;
    cpu.pc = pc(len);
    Ended::Whole { away: false }
}

#[allow(clippy::cast_possible_truncation)]
const fn high(product: i64) -> u32 {
    (product >> 32).cast_unsigned() as u32
}

/// A signed division, and what is left of it, with the answers the manual
/// gives where there is none.
const fn divide(a: i32, b: i32) -> (u32, u32) {
    if b == 0 {
        return (u32::MAX, a.cast_unsigned());
    }
    (
        a.wrapping_div(b).cast_unsigned(),
        a.wrapping_rem(b).cast_unsigned(),
    )
}

#[cold]
fn refused(cpu: &mut Cpu, why: Refused, fault: Fault, at: u32, pc: u32, cycle: u64) -> Ended {
    cpu.pc = pc;
    cpu.cycles = cycle;
    match why {
        Refused::Absent => {
            cpu.fail(fault, at);
            cpu.cycles += 4;
            Ended::Early
        }
        Refused::Unsupported(what) => Ended::Unsupported(what),
        Refused::Later => Ended::Turned,
    }
}

/// What few instructions do: the control registers, and going to and coming
/// from who is above.
#[inline(never)]
fn rare(cpu: &mut Cpu, op: Op, pc: u32, next: u32, now: u64, after: u64) -> Ended {
    cpu.pc = pc;
    cpu.cycles = after;
    let fault = match op.kind {
        Kind::FenceI => {
            cpu.pc = next;
            return Ended::Early;
        }
        Kind::Mret => {
            cpu.come_back();
            return Ended::Early;
        }
        Kind::Wfi => {
            cpu.pc = next;
            cpu.waits = true;
            return Ended::Early;
        }
        Kind::Ecall => (Fault::Call, 0),
        Kind::Ebreak => (Fault::Breakpoint, pc),
        Kind::Illegal => (Fault::Illegal, op.imm),
        _ if matches!(op.imm, 0x803..=0x805) => {
            let what = "the pins the processor drives by itself (dedicated GPIO)";
            return Ended::Unsupported(what.into());
        }
        _ => {
            if control(cpu, op, now) {
                cpu.pc = next;
                return Ended::Early;
            }
            (Fault::Illegal, 0)
        }
    };
    cpu.fail(fault.0, fault.1);
    cpu.cycles = after + 3;
    Ended::Early
}

/// Reads and writes a control register; `false` when it cannot.
fn control(cpu: &mut Cpu, op: Op, now: u64) -> bool {
    let is_number = matches!(op.kind, Kind::Csrrwi | Kind::Csrrsi | Kind::Csrrci);
    let source = if is_number {
        u32::from(op.rs1)
    } else {
        cpu.x[usize::from(op.rs1 & 63)]
    };
    let Some(was) = cpu.read_control(op.imm, now) else {
        return false;
    };
    let value = match op.kind {
        Kind::Csrrw | Kind::Csrrwi => source,
        // With no bit to change, nothing is written.
        _ if op.rs1 == 0 => {
            cpu.x[usize::from(op.rd & 63)] = was;
            return true;
        }
        Kind::Csrrs | Kind::Csrrsi => was | source,
        _ => was & !source,
    };
    if !cpu.write_control(op.imm, value, now) {
        return false;
    }
    cpu.x[usize::from(op.rd & 63)] = was;
    true
}
