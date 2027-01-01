//! Running code, as the RISC-V one does: what was decoded is kept in pieces,
//! and a piece runs at once when nothing can come between.
//!
//! Three things of this processor are looked at before a piece, and not in
//! it, because nothing in a piece changes them: whether the windows of
//! registers it uses are free, whether the part that does numbers with a
//! point is on, and whether a loop ends inside it. Its alarms cut a run as
//! its owner does, which changes nothing.

use std::cmp::Ordering;

use super::{
    cpu::{Cpu, EXCM, Fault},
    float::{Rounding, recip, recip_root},
    op::{Kind, Mac, Op, SIGNED, UNSIGNED, decode},
};
use crate::riscv::{Bus, Left, Refused};

/// How many instructions a piece has at most.
const MOST: usize = 64;
/// How many decoded instructions are kept before all are forgotten.
const ROOM: usize = 1 << 20;
/// No piece.
const NONE: u32 = u32::MAX;
/// Bytes of code in a page of the index.
const PAGE: usize = 4096;

/// Cycles a branch that goes takes more than one that does not.
const TAKEN: u32 = 3;
/// Cycles an instruction waits for what the one before it loaded.
const LOADED: u16 = 1;
/// Cycles it takes to go to a vector, more than the instruction.
const ENTERS: u64 = 5;

/// Cycles an instruction takes, with nothing to wait for. Nobody publishes a
/// table. These follow from the seven stages of the pipeline, which the
/// datasheet gives, and are not held to a measurement yet.
const fn cost(kind: Kind) -> u32 {
    match kind {
        Kind::J | Kind::Call0 | Kind::Call => 1 + TAKEN,
        Kind::Jx | Kind::Callx0 | Kind::Callx | Kind::Ret | Kind::Retw => 1 + TAKEN,
        Kind::Rfe | Kind::Rfde | Kind::Rfi | Kind::Rfwo | Kind::Rfwu => 1 + TAKEN,
        Kind::Quou | Kind::Quos | Kind::Remu | Kind::Rems => 13,
        Kind::Isync => 1 + TAKEN,
        _ => 1,
    }
}

/// Where an instruction of a piece is, in bytes and cycles from its
/// beginning, and what it needs.
#[derive(Debug, Clone, Copy)]
struct Place {
    bytes: u16,
    cycles: u16,
    needs: Needs,
}

/// What has to be there for an instruction: how many windows above its own,
/// and the part that does numbers with a point.
#[derive(Debug, Clone, Copy, Default)]
struct Needs {
    windows: u8,
    point: bool,
}

impl Needs {
    const fn has(self, cpu: &Cpu) -> bool {
        self.windows <= cpu.free && (!self.point || cpu.enabled & 1 != 0)
    }
}

#[derive(Debug, Clone, Copy)]
struct Piece {
    /// Its first instruction, and how many it has. There is one more place
    /// than instructions: where it ends.
    first: u32,
    len: u32,
    start: u32,
    bytes: u32,
    /// The pieces that came after it last: going on, going away, and going
    /// back to the beginning of a loop.
    next: [u32; 3],
    /// The registers its first instruction reads, as bits.
    reads: u16,
    /// What its last instruction loads.
    loads: u16,
    /// What all its instructions need.
    needs: Needs,
    /// The line of a cache it is in, all of it, if it comes through one.
    line: Option<u32>,
}

/// Code that was decoded.
#[derive(Debug, Default)]
pub struct Pieces {
    ops: Vec<Op>,
    places: Vec<Place>,
    made: Vec<Piece>,
    /// The piece that begins at each byte, by pages.
    pages: Vec<Option<Box<[u32; PAGE]>>>,
}

/// The page and the place in it of an address. Code is in the first 64 MB of
/// 0x40000000, or in the 8 KB of 0x50000000.
fn index(pc: u32) -> (usize, usize) {
    let byte = (pc & 0x03ff_ffff | (pc >> 28 & 1) << 26) as usize;
    (byte / PAGE, byte % PAGE)
}

/// The registers `a0` to `a15` that an instruction reads and writes, as bits.
fn registers(op: Op) -> (u16, u16) {
    let (rd, rs1, rs2) = (
        1_u16 << (op.rd & 15),
        1_u16 << (op.rs1 & 15),
        1_u16 << (op.rs2 & 15),
    );
    match op.kind {
        Kind::Add
        | Kind::Addx2
        | Kind::Addx4
        | Kind::Addx8
        | Kind::Sub
        | Kind::Subx2
        | Kind::Subx4
        | Kind::Subx8
        | Kind::And
        | Kind::Or
        | Kind::Xor
        | Kind::Src
        | Kind::Mul16u
        | Kind::Mul16s
        | Kind::Mull
        | Kind::Muluh
        | Kind::Mulsh
        | Kind::Quou
        | Kind::Quos
        | Kind::Remu
        | Kind::Rems
        | Kind::Min
        | Kind::Max
        | Kind::Minu
        | Kind::Maxu
        | Kind::S32c1i => (rs1 | rs2, rd),
        Kind::Moveqz | Kind::Movnez | Kind::Movltz | Kind::Movgez => (rs1 | rs2 | rd, rd),
        Kind::Movf | Kind::Movt => (rs1 | rd, rd),
        Kind::Addi
        | Kind::Neg
        | Kind::Abs
        | Kind::Slli
        | Kind::Srli
        | Kind::Srai
        | Kind::Extui
        | Kind::Srl
        | Kind::Sll
        | Kind::Sra
        | Kind::Sext
        | Kind::Clamps
        | Kind::Nsa
        | Kind::Nsau
        | Kind::L8ui
        | Kind::L16ui
        | Kind::L16si
        | Kind::L32i
        | Kind::L32ai
        | Kind::L32e
        | Kind::Movsp
        | Kind::Xsr
        | Kind::Rer
        | Kind::Rtlb0
        | Kind::Rtlb1
        | Kind::Ptlb => (rs1, rd),
        Kind::Set
        | Kind::L32r
        | Kind::Rsr
        | Kind::Rur
        | Kind::Rsil
        | Kind::Rfr
        | Kind::RoundS
        | Kind::TruncS
        | Kind::FloorS
        | Kind::CeilS
        | Kind::UtruncS
        | Kind::Call
        | Kind::Call0 => (0, rd),
        Kind::Callx | Kind::Callx0 => (rs1, rd),
        Kind::S8i
        | Kind::S16i
        | Kind::S32i
        | Kind::S32ri
        | Kind::S32e
        | Kind::Lsx
        | Kind::Ssx
        | Kind::Beq
        | Kind::Bne
        | Kind::Blt
        | Kind::Bge
        | Kind::Bltu
        | Kind::Bgeu
        | Kind::Bany
        | Kind::Bnone
        | Kind::Ball
        | Kind::Bnall
        | Kind::Bbc
        | Kind::Bbs
        | Kind::Wer
        | Kind::Wtlb => (rs1 | rs2, 0),
        Kind::Lsxp | Kind::Ssxp => (rs1 | rs2, rs1),
        Kind::Lsip | Kind::Ssip | Kind::Ldinc | Kind::Lddec => (rs1, rs1),
        Kind::Ssr
        | Kind::Ssl
        | Kind::Ssa8l
        | Kind::Ssa8b
        | Kind::Lsi
        | Kind::Ssi
        | Kind::FloatS
        | Kind::UfloatS
        | Kind::Wfr
        | Kind::Jx
        | Kind::Beqz
        | Kind::Bnez
        | Kind::Bltz
        | Kind::Bgez
        | Kind::Beqi
        | Kind::Bnei
        | Kind::Blti
        | Kind::Bgei
        | Kind::Bltui
        | Kind::Bgeui
        | Kind::Bbci
        | Kind::Bbsi
        | Kind::Loop
        | Kind::Loopnez
        | Kind::Loopgtz
        | Kind::Wsr
        | Kind::Wur
        | Kind::Itlb
        | Kind::Entry => (rs1, 0),
        Kind::MoveqzS | Kind::MovnezS | Kind::MovltzS | Kind::MovgezS => (rs2, 0),
        Kind::Ret | Kind::Retw => (1 | rs1, 0),
        Kind::Mac => {
            let mac = Mac(op.imm);
            let mut reads = 0;
            if !mac.first_own() {
                reads |= rs1;
            }
            if !mac.second_own() {
                reads |= rs2;
            }
            let base = if mac.step().is_some() {
                1 << mac.base()
            } else {
                0
            };
            (reads | base, base)
        }
        _ => (0, 0),
    }
}

fn needs(op: Op) -> Needs {
    let (reads, writes) = registers(op);
    // One for another register than those of the stack is none.
    if op.kind == Kind::Entry && op.rs1 > 3 {
        return Needs::default();
    }
    let last = 15 - ((reads | writes | 1).leading_zeros() as u8);
    Needs {
        windows: last / 4,
        point: match op.kind {
            Kind::Rur | Kind::Wur => matches!(op.imm, 232 | 233),
            kind => is_point(kind),
        },
    }
}

const fn is_point(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Lsi
            | Kind::Lsip
            | Kind::Lsx
            | Kind::Lsxp
            | Kind::Ssi
            | Kind::Ssip
            | Kind::Ssx
            | Kind::Ssxp
            | Kind::AddS
            | Kind::SubS
            | Kind::MulS
            | Kind::MaddS
            | Kind::MsubS
            | Kind::MaddnS
            | Kind::RoundS
            | Kind::TruncS
            | Kind::FloorS
            | Kind::CeilS
            | Kind::UtruncS
            | Kind::FloatS
            | Kind::UfloatS
            | Kind::MovS
            | Kind::AbsS
            | Kind::NegS
            | Kind::ConstS
            | Kind::Rfr
            | Kind::Wfr
            | Kind::MkdadjS
            | Kind::MksadjS
            | Kind::AddexpmS
            | Kind::StepS
            | Kind::Recip0S
            | Kind::Rsqrt0S
            | Kind::UnS
            | Kind::OeqS
            | Kind::UeqS
            | Kind::OltS
            | Kind::UltS
            | Kind::OleS
            | Kind::UleS
            | Kind::MoveqzS
            | Kind::MovnezS
            | Kind::MovltzS
            | Kind::MovgezS
            | Kind::MovfS
            | Kind::MovtS
    )
}

/// What an instruction loads, for the next to wait for.
fn loads(op: Op) -> u16 {
    match op.kind {
        Kind::L32r
        | Kind::L8ui
        | Kind::L16ui
        | Kind::L16si
        | Kind::L32i
        | Kind::L32ai
        | Kind::L32e
        | Kind::S32c1i => 1 << (op.rd & 15),
        _ => 0,
    }
}

/// Whether it ends a piece: the code goes elsewhere, or may, or what a piece
/// goes by is another after it.
const fn is_last(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::J
            | Kind::Jx
            | Kind::Beqz
            | Kind::Bnez
            | Kind::Bltz
            | Kind::Bgez
            | Kind::Beqi
            | Kind::Bnei
            | Kind::Blti
            | Kind::Bgei
            | Kind::Bltui
            | Kind::Bgeui
            | Kind::Beq
            | Kind::Bne
            | Kind::Blt
            | Kind::Bge
            | Kind::Bltu
            | Kind::Bgeu
            | Kind::Bany
            | Kind::Bnone
            | Kind::Ball
            | Kind::Bnall
            | Kind::Bbc
            | Kind::Bbs
            | Kind::Bbci
            | Kind::Bbsi
            | Kind::Bf
            | Kind::Bt
            | Kind::Loop
            | Kind::Loopnez
            | Kind::Loopgtz
            | Kind::Call0
            | Kind::Callx0
            | Kind::Call
            | Kind::Callx
            | Kind::Ret
            | Kind::Retw
            | Kind::Entry
            | Kind::Rotw
            | Kind::Rfwo
            | Kind::Rfwu
            | Kind::Isync
            | Kind::Wsr
            | Kind::Xsr
            | Kind::Rsil
            | Kind::Waiti
            | Kind::Rfe
            | Kind::Rfde
            | Kind::Rfi
            | Kind::Syscall
            | Kind::Break
            | Kind::Simcall
            | Kind::Wtlb
            | Kind::Wide
            | Kind::Port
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
        if self.ops.len() > ROOM {
            self.forget();
        }
        let piece = self.make(pc, None, bus)?;
        let number = u32::try_from(self.made.len()).ok()?;
        self.made.push(piece);
        if self.pages.len() <= page {
            self.pages.resize_with(page + 1, || None);
        }
        self.pages[page].get_or_insert_with(|| Box::new([NONE; PAGE]))[place] = number;
        Some(number)
    }

    /// The piece that begins at `pc`, and ends at `end` if it comes there.
    #[cold]
    #[inline(never)]
    fn make(&mut self, pc: u32, end: Option<u32>, bus: &mut impl Bus) -> Option<Piece> {
        let first = self.ops.len();
        let (mut bytes, mut cycles, mut waited) = (0_u16, 0_u16, 0);
        let (mut reads, mut all) = (0, Needs::default());
        let line = bus.line(pc);
        while self.ops.len() - first < MOST {
            let at = pc.wrapping_add(u32::from(bytes));
            if end == Some(at) || (line.is_some() && bus.line(at) != line) {
                break;
            }
            let Some(word) = bus.code(at) else {
                break;
            };
            let (op, len) = decode(word, at);
            let read = registers(op).0;
            if self.ops.len() == first {
                reads = read;
            } else if read & waited != 0 {
                cycles += LOADED;
            }
            waited = loads(op);
            let needs = needs(op);
            all.windows = all.windows.max(needs.windows);
            all.point |= needs.point;
            self.places.push(Place {
                bytes,
                cycles,
                needs,
            });
            self.ops.push(op);
            bytes += if len == 2 { 2 } else { 3 };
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
        self.places.push(Place {
            bytes,
            cycles,
            needs: Needs::default(),
        });
        self.ops.push(Op {
            kind: Kind::Illegal,
            rd: 0,
            rs1: 0,
            rs2: 0,
            imm: 0,
        });
        bus.runs(pc, pc.wrapping_add(u32::from(bytes)));
        Some(Piece {
            first: u32::try_from(first).ok()?,
            len: u32::try_from(len).ok()?,
            start: pc,
            bytes: bytes.into(),
            next: [NONE; 3],
            reads,
            loads: waited,
            needs: all,
            line,
        })
    }

    /// Makes a piece again, to end where a loop does: nobody else has to look
    /// for that end in it.
    #[cold]
    fn cut(&mut self, known: u32, ahead: u32, bus: &mut impl Bus) {
        let piece = self.made[known as usize];
        let places = &self.places[piece.first as usize..][..piece.len as usize];
        // A loop that ends in the middle of an instruction does not end.
        if places
            .binary_search_by_key(&ahead, |place| place.bytes.into())
            .is_err()
        {
            return;
        }
        let end = piece.start.wrapping_add(ahead);
        if let Some(piece) = self.make(piece.start, Some(end), bus) {
            self.made[known as usize] = piece;
        }
    }

    /// Runs every instruction that begins before the cycle `until`.
    pub fn run(&mut self, cpu: &mut Cpu, bus: &mut impl Bus, until: u64) -> Left {
        let mut known = NONE;
        loop {
            if cpu.cycles >= cpu.next_due {
                cpu.ring();
            }
            if cpu.cycles >= until {
                return Left::There;
            }
            if let Some(level) = cpu.called() {
                cpu.interrupt(level);
                cpu.cycles += ENTERS;
                known = NONE;
                continue;
            }
            if cpu.waits {
                return Left::Waits;
            }
            if cpu.closed[0] >> (cpu.pc >> 29) & 1 != 0 {
                cpu.fail_at(Fault::FetchProhibited, cpu.pc);
                cpu.cycles += ENTERS;
                known = NONE;
                continue;
            }
            if known == NONE {
                let Some(found) = self.find(cpu.pc, bus) else {
                    cpu.fail_at(Fault::Fetch, cpu.pc);
                    cpu.cycles += ENTERS;
                    continue;
                };
                known = found;
            }
            // Its code may have to come first.
            if let Some(line) = self.made[known as usize].line
                && line != cpu.line
            {
                cpu.line = line;
                let waits = bus.brings(line);
                if waits != 0 {
                    cpu.cycles += waits;
                    continue;
                }
            }
            // The first instruction waits for what the last one loaded.
            if cpu.loaded != 0 {
                let is_read = self.made[known as usize].reads & cpu.loaded != 0;
                cpu.loaded = 0;
                if is_read {
                    cpu.cycles += u64::from(LOADED);
                    if cpu.cycles >= until.min(cpu.next_due) {
                        continue;
                    }
                }
            }
            if cpu.lcount != 0 && cpu.ps & EXCM == 0 {
                let piece = &self.made[known as usize];
                let ahead = cpu.lend.wrapping_sub(piece.start);
                if ahead != 0 && ahead < piece.bytes {
                    self.cut(known, ahead, bus);
                }
            }
            let piece = self.made[known as usize];
            let places = &self.places[piece.first as usize..][..=piece.len as usize];
            let mut len = piece.len as usize;
            let left = until.min(cpu.next_due) - cpu.cycles;
            if u64::from(places[len - 1].cycles) >= left {
                len = places[..len].partition_point(|place| u64::from(place.cycles) < left);
            }
            if !piece.needs.has(cpu)
                && let Some(lacks) = places[..len].iter().position(|place| !place.needs.has(cpu))
            {
                if lacks == 0 {
                    let kind = self.ops[piece.first as usize].kind;
                    if kind == Kind::Retw && !cpu.may_leave() {
                        cpu.fail(Fault::Illegal);
                    } else if places[0].needs.windows > cpu.free {
                        cpu.overflow();
                    } else {
                        cpu.fail(Fault::NoPoint);
                    }
                    cpu.cycles += ENTERS;
                    known = NONE;
                    continue;
                }
                len = lacks;
            }
            let ops = &self.ops[piece.first as usize..][..len];
            match execute(cpu, bus, ops, places, &piece) {
                Ended::Whole(way) => {
                    let link = &mut self.made[known as usize].next[way as usize];
                    let next = *link;
                    if next != NONE && self.made[next as usize].start == cpu.pc {
                        known = next;
                    } else if let Some(found) = self.find(cpu.pc, bus) {
                        // Finding it may have forgotten all the others.
                        if let Some(piece) = self.made.get_mut(known as usize) {
                            piece.next[way as usize] = found;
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

/// Where a piece went at its end.
#[derive(Clone, Copy)]
enum Way {
    On = 0,
    Away = 1,
    Back = 2,
}

/// How a piece ended.
enum Ended {
    /// At its last instruction.
    Whole(Way),
    /// Before it, or at one that changed how the processor goes on.
    Early,
    /// At one that changed something around the processor.
    Turned,
    Unsupported(String),
}

#[inline]
#[allow(clippy::float_cmp)]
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
    // Where the registers that are seen begin. Nothing in a piece moves it
    // but its last instruction.
    let base = 4 * cpu.base as usize;
    let place = |number: u8| (base + usize::from(number)) & 63;
    let mut goes = None;
    for (n, op) in ops.iter().enumerate() {
        let (a, b) = (cpu.a[place(op.rs1)], cpu.a[place(op.rs2)]);
        let imm = op.imm;
        macro_rules! set {
            ($value:expr) => {{
                let value = $value;
                cpu.a[place(op.rd)] = value;
            }};
        }
        macro_rules! fail {
            ($fault:expr, $address:expr) => {{
                cpu.pc = pc(n);
                cpu.cycles = cycle(n) + 1 + ENTERS;
                match $address {
                    Some(address) => cpu.fail_at($fault, address),
                    None => cpu.fail($fault),
                }
                return Ended::Early;
            }};
        }
        // What is around the processor changed: the owner looks at it.
        macro_rules! turned {
            () => {
                if bus.turned() {
                    cpu.loaded = loads(*op);
                    cpu.pc = cpu.after(pc(n + 1));
                    // What it waits for is in the next one's place.
                    cpu.cycles = cycle(n) + 1;
                    return Ended::Turned;
                }
            };
        }
        // Loads, puts it with `$put`, and only then lets the owner look.
        macro_rules! load {
            ($at:expr, $len:literal, $whole:expr, $put:expr) => {{
                let (at, whole) = ($at, $whole);
                if cpu.closed[1] >> (at >> 29) & 1 != 0 {
                    fail!(Fault::LoadProhibited, Some(at));
                }
                match bus.near::<$len>(at) {
                    Some(bytes) => $put(&mut *cpu, whole(bytes)),
                    None => match bus.read(at, $len, cycle(n)) {
                        Ok(value) => {
                            let bytes = value.to_le_bytes();
                            let bytes = *bytes.first_chunk::<$len>().unwrap_or(&[0; $len]);
                            $put(&mut *cpu, whole(bytes));
                            turned!();
                        }
                        Err(why) => return refused(cpu, why, at, pc(n), cycle(n)),
                    },
                }
            }};
        }
        macro_rules! store {
            ($at:expr, $len:literal, $value:expr, $put:expr) => {{
                let (at, value): (u32, u32) = ($at, $value);
                if cpu.closed[1] >> (at >> 29) & 1 != 0 {
                    fail!(Fault::StoreProhibited, Some(at));
                }
                let bytes = value.to_le_bytes();
                let bytes = *bytes.first_chunk::<$len>().unwrap_or(&[0; $len]);
                if bus.keep::<$len>(at, bytes) {
                    $put(&mut *cpu);
                } else {
                    match bus.write(at, $len, value, cycle(n)) {
                        Ok(()) => {
                            $put(&mut *cpu);
                            turned!();
                        }
                        Err(why) => return refused(cpu, why, at, pc(n), cycle(n)),
                    }
                }
            }};
        }
        let to = place(op.rd);
        let into = move |cpu: &mut Cpu, value: u32| cpu.a[to] = value;
        let point = usize::from(op.rd & 15);
        let into_point = move |cpu: &mut Cpu, value: u32| cpu.f[point] = value;
        let from = place(op.rs1);
        match op.kind {
            Kind::Set => set!(imm),
            Kind::L32r => load!(imm, 4, u32::from_le_bytes, into),
            Kind::Add => set!(a.wrapping_add(b)),
            Kind::Addx2 => set!((a << 1).wrapping_add(b)),
            Kind::Addx4 => set!((a << 2).wrapping_add(b)),
            Kind::Addx8 => set!((a << 3).wrapping_add(b)),
            Kind::Sub => set!(a.wrapping_sub(b)),
            Kind::Subx2 => set!((a << 1).wrapping_sub(b)),
            Kind::Subx4 => set!((a << 2).wrapping_sub(b)),
            Kind::Subx8 => set!((a << 3).wrapping_sub(b)),
            Kind::Addi => set!(a.wrapping_add(imm)),
            Kind::And => set!(a & b),
            Kind::Or => set!(a | b),
            Kind::Xor => set!(a ^ b),
            Kind::Neg => set!(a.wrapping_neg()),
            Kind::Abs => set!(a.cast_signed().unsigned_abs()),
            Kind::Slli => set!(a << (imm & 31)),
            Kind::Srli => set!(a >> (imm & 31)),
            Kind::Srai => set!((a.cast_signed() >> (imm & 31)).cast_unsigned()),
            Kind::Extui => set!(a >> (op.rs2 & 31) & imm),
            Kind::Src => set!(funnel(a, b, cpu.sar)),
            Kind::Srl => set!(funnel(0, a, cpu.sar)),
            Kind::Sll => {
                let by = 32_u32.wrapping_sub(cpu.sar);
                set!(a.checked_shl(by).unwrap_or(0));
            }
            Kind::Sra => {
                let wide = i64::from(a.cast_signed()) >> (cpu.sar & 63);
                set!(wide.cast_unsigned() as u32);
            }
            Kind::Ssr => cpu.sar = a & 31,
            Kind::Ssl => cpu.sar = 32 - (a & 31),
            Kind::Ssa8l => cpu.sar = 8 * (a & 3),
            Kind::Ssa8b => cpu.sar = 32 - 8 * (a & 3),
            Kind::Ssai => cpu.sar = imm,
            Kind::Mul16u => set!((a & 0xffff) * (b & 0xffff)),
            Kind::Mul16s => set!((half(a, false) * half(b, false)).cast_unsigned()),
            Kind::Mull => set!(a.wrapping_mul(b)),
            Kind::Muluh => set!(((u64::from(a) * u64::from(b)) >> 32) as u32),
            Kind::Mulsh => {
                let product = i64::from(a.cast_signed()) * i64::from(b.cast_signed());
                set!((product >> 32).cast_unsigned() as u32);
            }
            Kind::Quou | Kind::Quos | Kind::Remu | Kind::Rems if b == 0 => {
                fail!(Fault::DivideByZero, None::<u32>)
            }
            Kind::Quou => set!(a / b),
            Kind::Remu => set!(a % b),
            Kind::Quos => set!(
                a.cast_signed()
                    .wrapping_div(b.cast_signed())
                    .cast_unsigned()
            ),
            Kind::Rems => set!(
                a.cast_signed()
                    .wrapping_rem(b.cast_signed())
                    .cast_unsigned()
            ),
            Kind::Sext => set!((a << imm).cast_signed().wrapping_shr(imm).cast_unsigned()),
            Kind::Clamps => {
                let most = i32::MAX >> imm;
                set!(a.cast_signed().clamp(!most, most).cast_unsigned());
            }
            Kind::Min => set!(a.cast_signed().min(b.cast_signed()).cast_unsigned()),
            Kind::Max => set!(a.cast_signed().max(b.cast_signed()).cast_unsigned()),
            Kind::Minu => set!(a.min(b)),
            Kind::Maxu => set!(a.max(b)),
            Kind::Nsa => {
                let sign = (a.cast_signed() >> 31).cast_unsigned();
                set!((a ^ sign).leading_zeros() - 1);
            }
            Kind::Nsau => set!(a.leading_zeros()),
            Kind::Moveqz if b == 0 => set!(a),
            Kind::Movnez if b != 0 => set!(a),
            Kind::Movltz if b.cast_signed() < 0 => set!(a),
            Kind::Movgez if b.cast_signed() >= 0 => set!(a),
            Kind::Movf if !boolean(cpu, op.rs2) => set!(a),
            Kind::Movt if boolean(cpu, op.rs2) => set!(a),
            Kind::Moveqz
            | Kind::Movnez
            | Kind::Movltz
            | Kind::Movgez
            | Kind::Movf
            | Kind::Movt
            | Kind::Nop
            | Kind::StepS
            | Kind::Itlb
            | Kind::Wer => {}
            Kind::Mac => {
                let mac = Mac(imm);
                let first = if mac.first_own() {
                    cpu.m[usize::from(op.rs1 & 3)]
                } else {
                    a
                };
                let second = if mac.second_own() {
                    cpu.m[usize::from(op.rs2 & 3)]
                } else {
                    b
                };
                if let Some(step) = mac.step() {
                    let (own, base) = (usize::from(op.rd & 3), place(mac.base()));
                    let at = cpu.a[base].wrapping_add(step);
                    let put = |cpu: &mut Cpu, value| {
                        accumulate(cpu, mac, first, second);
                        cpu.m[own] = value;
                        cpu.a[base] = at;
                    };
                    load!(at, 4, u32::from_le_bytes, put);
                } else {
                    accumulate(cpu, mac, first, second);
                }
            }
            Kind::Ldinc | Kind::Lddec => {
                let step = if op.kind == Kind::Ldinc { 4 } else { !3 };
                let at = a.wrapping_add(step);
                let put = |cpu: &mut Cpu, value| {
                    cpu.m[usize::from(op.rd & 3)] = value;
                    cpu.a[from] = at;
                };
                load!(at, 4, u32::from_le_bytes, put);
            }
            Kind::L8ui => load!(a.wrapping_add(imm), 1, |[byte]: [u8; 1]| byte.into(), into),
            Kind::L16ui => load!(
                a.wrapping_add(imm),
                2,
                |half| u16::from_le_bytes(half).into(),
                into
            ),
            Kind::L16si => load!(
                a.wrapping_add(imm),
                2,
                |half| i32::from(i16::from_le_bytes(half)).cast_unsigned(),
                into
            ),
            Kind::L32ai => {
                load!(a.wrapping_add(imm) & !3, 4, u32::from_le_bytes, into);
            }
            Kind::L32i | Kind::L32e => {
                load!(a.wrapping_add(imm), 4, u32::from_le_bytes, into);
            }
            Kind::S8i => store!(a.wrapping_add(imm), 1, b, |_: &mut Cpu| ()),
            Kind::S16i => store!(a.wrapping_add(imm), 2, b, |_: &mut Cpu| ()),
            Kind::S32i | Kind::S32e => {
                store!(a.wrapping_add(imm), 4, b, |_: &mut Cpu| ());
            }
            // The two bits at the bottom of the address of these three are not
            // looked at.
            Kind::S32ri => {
                store!(a.wrapping_add(imm) & !3, 4, b, |_: &mut Cpu| ());
            }
            Kind::S32c1i => {
                let at = a.wrapping_add(imm) & !3;
                if cpu.closed[1] >> (at >> 29) & 1 != 0 {
                    fail!(Fault::StoreProhibited, Some(at));
                }
                // The field for memory that no cache keeps: no region says
                // otherwise here.
                if cpu.atomctl.is_multiple_of(4) {
                    fail!(Fault::Atomic, Some(at));
                }
                // Nothing comes between the two halves: nobody else runs. Who
                // puts off the second is asked for the first again.
                let was = match bus.near::<4>(at) {
                    Some(bytes) => u32::from_le_bytes(bytes),
                    None => match bus.read(at, 4, cycle(n)) {
                        Ok(value) => value,
                        Err(why) => return refused(cpu, why, at, pc(n), cycle(n)),
                    },
                };
                if was == cpu.compared {
                    store!(at, 4, b, |cpu: &mut Cpu| into(cpu, was));
                } else {
                    set!(was);
                    turned!();
                }
            }
            Kind::Lsi => load!(a.wrapping_add(imm), 4, u32::from_le_bytes, into_point),
            Kind::Lsx => load!(a.wrapping_add(b), 4, u32::from_le_bytes, into_point),
            Kind::Lsip | Kind::Lsxp => {
                let by = if op.kind == Kind::Lsip { imm } else { b };
                let put = |cpu: &mut Cpu, value| {
                    into_point(cpu, value);
                    cpu.a[from] = a.wrapping_add(by);
                };
                load!(a, 4, u32::from_le_bytes, put);
            }
            Kind::Ssi => {
                let value = cpu.f[point];
                store!(a.wrapping_add(imm), 4, value, |_: &mut Cpu| ());
            }
            Kind::Ssx => {
                let value = cpu.f[point];
                store!(a.wrapping_add(b), 4, value, |_: &mut Cpu| ());
            }
            Kind::Ssip | Kind::Ssxp => {
                let by = if op.kind == Kind::Ssip { imm } else { b };
                let value = cpu.f[point];
                store!(a, 4, value, |cpu: &mut Cpu| cpu.a[from] =
                    a.wrapping_add(by));
            }
            Kind::Beqz => goes = (a == 0).then_some(imm),
            Kind::Bnez => goes = (a != 0).then_some(imm),
            Kind::Bltz => goes = (a.cast_signed() < 0).then_some(imm),
            Kind::Bgez => goes = (a.cast_signed() >= 0).then_some(imm),
            Kind::Beqi => goes = (a == constant(&SIGNED, *op)).then_some(imm),
            Kind::Bnei => goes = (a != constant(&SIGNED, *op)).then_some(imm),
            Kind::Blti => {
                let is_less = a.cast_signed() < constant(&SIGNED, *op).cast_signed();
                goes = is_less.then_some(imm);
            }
            Kind::Bgei => {
                let is_less = a.cast_signed() < constant(&SIGNED, *op).cast_signed();
                goes = (!is_less).then_some(imm);
            }
            Kind::Bltui => goes = (a < constant(&UNSIGNED, *op)).then_some(imm),
            Kind::Bgeui => goes = (a >= constant(&UNSIGNED, *op)).then_some(imm),
            Kind::Beq => goes = (a == b).then_some(imm),
            Kind::Bne => goes = (a != b).then_some(imm),
            Kind::Blt => goes = (a.cast_signed() < b.cast_signed()).then_some(imm),
            Kind::Bge => goes = (a.cast_signed() >= b.cast_signed()).then_some(imm),
            Kind::Bltu => goes = (a < b).then_some(imm),
            Kind::Bgeu => goes = (a >= b).then_some(imm),
            Kind::Bany => goes = (a & b != 0).then_some(imm),
            Kind::Bnone => goes = (a & b == 0).then_some(imm),
            Kind::Ball => goes = (!a & b == 0).then_some(imm),
            Kind::Bnall => goes = (!a & b != 0).then_some(imm),
            Kind::Bbc => goes = (a >> (b & 31) & 1 == 0).then_some(imm),
            Kind::Bbs => goes = (a >> (b & 31) & 1 != 0).then_some(imm),
            Kind::Bbci => goes = (a >> (op.rs2 & 31) & 1 == 0).then_some(imm),
            Kind::Bbsi => goes = (a >> (op.rs2 & 31) & 1 != 0).then_some(imm),
            Kind::Bf => goes = (!boolean(cpu, op.rs1)).then_some(imm),
            Kind::Bt => goes = boolean(cpu, op.rs1).then_some(imm),
            Kind::Loop | Kind::Loopnez | Kind::Loopgtz => {
                cpu.lbeg = pc(n + 1);
                cpu.lend = imm;
                cpu.lcount = a.wrapping_sub(1);
                let is_over = match op.kind {
                    Kind::Loopnez => a == 0,
                    Kind::Loopgtz => a.cast_signed() <= 0,
                    _ => false,
                };
                goes = is_over.then_some(imm);
            }
            Kind::J => goes = Some(imm),
            Kind::Jx => goes = Some(a),
            Kind::Ret => goes = Some(cpu.a[base & 63]),
            Kind::Call0 | Kind::Callx0 => {
                set!(pc(n + 1));
                goes = Some(if op.kind == Kind::Call0 { imm } else { a });
            }
            Kind::Call | Kind::Callx => {
                let windows = u32::from(op.rd / 4);
                set!(windows << 30 | pc(n + 1) & 0x3fff_ffff);
                cpu.call(windows);
                goes = Some(if op.kind == Kind::Call { imm } else { a });
            }
            Kind::Entry => {
                let Some(by) = cpu.entering().filter(|_| op.rs1 < 4) else {
                    fail!(Fault::Illegal, None::<u32>)
                };
                if by > u32::from(cpu.free) {
                    cpu.pc = pc(n);
                    cpu.overflow();
                    cpu.cycles = cycle(n) + 1 + ENTERS;
                    return Ended::Early;
                }
                cpu.a[place(4 * by as u8 + op.rs1)] = a.wrapping_sub(imm);
                cpu.enter_window(by);
            }
            Kind::Retw => {
                cpu.pc = pc(n);
                cpu.cycles = cycle(n + 1);
                if cpu.leave_window() {
                    return Ended::Whole(Way::Away);
                }
                fail!(Fault::Illegal, None::<u32>);
            }
            Kind::Movsp => {
                if !cpu.has_caller() {
                    fail!(Fault::Alloca, None::<u32>);
                }
                set!(a);
            }
            Kind::Rsr | Kind::Rur => {
                if op.kind == Kind::Rsr {
                    set!(cpu.read_special(imm, cycle(n)));
                } else if imm == EXPSTATE {
                    return unsupported(cpu, port(), pc(n), cycle(n));
                } else {
                    set!(cpu.read_user(imm));
                }
            }
            Kind::Wur => {
                if imm == EXPSTATE {
                    return unsupported(cpu, port(), pc(n), cycle(n));
                }
                cpu.write_user(imm, a);
            }
            // What is outside of the processor is its debug unit, where
            // nobody is connected.
            Kind::Rer => set!(0),
            Kind::Rtlb0 => set!(a & 0xe000_0000),
            Kind::Rtlb1 => set!(cpu.region(a, imm != 0)),
            Kind::Ptlb => set!(a & 0xe000_0000 | 1),
            Kind::Andb
            | Kind::Andbc
            | Kind::Orb
            | Kind::Orbc
            | Kind::Xorb
            | Kind::Any
            | Kind::All
            | Kind::AddS
            | Kind::SubS
            | Kind::MulS
            | Kind::MaddS
            | Kind::MsubS
            | Kind::MaddnS
            | Kind::MkdadjS
            | Kind::MksadjS
            | Kind::Recip0S
            | Kind::Rsqrt0S
            | Kind::RoundS
            | Kind::TruncS
            | Kind::FloorS
            | Kind::CeilS
            | Kind::UtruncS
            | Kind::FloatS
            | Kind::UfloatS
            | Kind::MovS
            | Kind::AddexpmS
            | Kind::AbsS
            | Kind::NegS
            | Kind::ConstS
            | Kind::Rfr
            | Kind::Wfr
            | Kind::UnS
            | Kind::OeqS
            | Kind::UeqS
            | Kind::OltS
            | Kind::UltS
            | Kind::OleS
            | Kind::UleS
            | Kind::MoveqzS
            | Kind::MovnezS
            | Kind::MovltzS
            | Kind::MovgezS
            | Kind::MovfS
            | Kind::MovtS => apart(cpu, *op, base),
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
        if cost(ops[len - 1].kind) == 1 {
            cpu.cycles += u64::from(TAKEN);
        }
        return Ended::Whole(Way::Away);
    }
    cpu.loaded = piece.loads;
    let next = pc(len);
    cpu.pc = if is_loop(ops[len - 1].kind) {
        next
    } else {
        cpu.after(next)
    };
    Ended::Whole(if cpu.pc == next { Way::On } else { Way::Back })
}

/// What is done with points and with booleans, which most programs seldom do.
/// It is not with the rest for what they do often to have all of the registers
/// of the computer.
#[inline(never)]
#[allow(clippy::float_cmp)]
fn apart(cpu: &mut Cpu, op: Op, base: usize) {
    let place = |number: u8| (base + usize::from(number)) & 63;
    let (a, b) = (cpu.a[place(op.rs1)], cpu.a[place(op.rs2)]);
    let (imm, point) = (op.imm, usize::from(op.rd & 15));
    let into_point = |cpu: &mut Cpu, value: u32| cpu.f[point] = value;
    macro_rules! set {
        ($value:expr) => {{
            let value = $value;
            cpu.a[place(op.rd)] = value;
        }};
    }
    let (x, y) = (
        cpu.f[usize::from(op.rs1 & 15)],
        cpu.f[usize::from(op.rs2 & 15)],
    );
    // Does something with a point, rounded the way it is to be.
    macro_rules! round {
        ($with:ident => $what:expr) => {{
            let mut $with = Rounding {
                way: cpu.fcr & 3,
                told: &mut cpu.fsr,
            };
            $what
        }};
    }
    macro_rules! compare {
        ($is_order:literal, $is:expr) => {{
            let order = round!(with => with.compare(x, y, $is_order));
            let is: bool = $is(order);
            put_boolean(cpu, op.rd, is);
        }};
    }
    match op.kind {
        Kind::MoveqzS if b == 0 => into_point(cpu, x),
        Kind::MovnezS if b != 0 => into_point(cpu, x),
        Kind::MovltzS if b.cast_signed() < 0 => into_point(cpu, x),
        Kind::MovgezS if b.cast_signed() >= 0 => into_point(cpu, x),
        Kind::MovfS if !boolean(cpu, op.rs2) => into_point(cpu, x),
        Kind::MovtS if boolean(cpu, op.rs2) => into_point(cpu, x),
        Kind::Andb => {
            let is = boolean(cpu, op.rs1) && boolean(cpu, op.rs2);
            put_boolean(cpu, op.rd, is);
        }
        Kind::Andbc => {
            let is = boolean(cpu, op.rs1) && !boolean(cpu, op.rs2);
            put_boolean(cpu, op.rd, is);
        }
        Kind::Orb => {
            let is = boolean(cpu, op.rs1) || boolean(cpu, op.rs2);
            put_boolean(cpu, op.rd, is);
        }
        Kind::Orbc => {
            let is = boolean(cpu, op.rs1) || !boolean(cpu, op.rs2);
            put_boolean(cpu, op.rd, is);
        }
        Kind::Xorb => {
            let is = boolean(cpu, op.rs1) != boolean(cpu, op.rs2);
            put_boolean(cpu, op.rd, is);
        }
        Kind::Any => {
            let is = cpu.br >> op.rs1 & ((1 << imm) - 1) != 0;
            put_boolean(cpu, op.rd, is);
        }
        Kind::All => {
            let is = !cpu.br >> op.rs1 & ((1 << imm) - 1) == 0;
            put_boolean(cpu, op.rd, is);
        }
        Kind::AddS => cpu.f[point] = round!(with => with.add(x, y)),
        Kind::SubS => cpu.f[point] = round!(with => with.sub(x, y)),
        Kind::MulS => cpu.f[point] = round!(with => with.mul(x, y)),
        Kind::MaddS | Kind::MsubS => {
            let was = cpu.f[point];
            let is_less = op.kind == Kind::MsubS;
            cpu.f[point] = round!(with => with.madd(was, x, y, is_less));
        }
        Kind::MaddnS => {
            // A step half way tells of nothing.
            let mut with = Rounding {
                way: 0,
                told: &mut 0,
            };
            cpu.f[point] = with.madd(cpu.f[point], x, y, false);
        }
        Kind::MkdadjS => {
            let by = cpu.f[point];
            cpu.f[point] = round!(with => with.divide(x, by));
        }
        Kind::MksadjS => cpu.f[point] = round!(with => with.root(x)),
        Kind::Recip0S => cpu.f[point] = recip(x),
        Kind::Rsqrt0S => cpu.f[point] = recip_root(x),
        Kind::RoundS => set!(round!(with => with.whole(x, imm, f64::round_ties_even))),
        Kind::TruncS => set!(round!(with => with.whole(x, imm, f64::trunc))),
        Kind::FloorS => set!(round!(with => with.whole(x, imm, f64::floor))),
        Kind::CeilS => set!(round!(with => with.whole(x, imm, f64::ceil))),
        Kind::UtruncS => set!(round!(with => with.whole_unsigned(x, imm))),
        Kind::FloatS => {
            cpu.f[point] = round!(with => with.point(a.cast_signed().into(), imm));
        }
        Kind::UfloatS => cpu.f[point] = round!(with => with.point(a.into(), imm)),
        Kind::MovS | Kind::AddexpmS => cpu.f[point] = x,
        Kind::AbsS => cpu.f[point] = x & 0x7fff_ffff,
        Kind::NegS => cpu.f[point] = x ^ 0x8000_0000,
        Kind::ConstS => {
            cpu.f[point] = [0.0_f32, 1.0, 2.0, 0.5][(imm & 3) as usize].to_bits();
        }
        Kind::Rfr => set!(x),
        Kind::Wfr => cpu.f[point] = a,
        Kind::UnS => compare!(false, |order: Option<Ordering>| order.is_none()),
        Kind::OeqS => compare!(false, |order| order == Some(Ordering::Equal)),
        Kind::UeqS => compare!(false, |order| matches!(order, None | Some(Ordering::Equal))),
        Kind::OltS => compare!(true, |order| order == Some(Ordering::Less)),
        Kind::UltS => compare!(false, |order| matches!(order, None | Some(Ordering::Less))),
        Kind::OleS => compare!(true, |order| matches!(
            order,
            Some(Ordering::Less | Ordering::Equal)
        )),
        Kind::UleS => compare!(false, |order| order != Some(Ordering::Greater)),
        // One that moves, and is told not to.
        _ => {}
    }
}

/// The register of the user's that is an output.
const EXPSTATE: u32 = 230;

/// A loop that begins does not end there too.
const fn is_loop(kind: Kind) -> bool {
    matches!(kind, Kind::Loop | Kind::Loopnez | Kind::Loopgtz)
}

/// The low word of two, moved right by up to 63.
fn funnel(high: u32, low: u32, by: u32) -> u32 {
    ((u64::from(high) << 32 | u64::from(low)) >> (by & 63)) as u32
}

const fn boolean(cpu: &Cpu, number: u8) -> bool {
    cpu.br >> (number & 15) & 1 != 0
}

fn put_boolean(cpu: &mut Cpu, number: u8, is: bool) {
    let at = number & 15;
    cpu.br = cpu.br & !(1 << at) | u32::from(is) << at;
}

const fn constant(from: &[u32; 16], op: Op) -> u32 {
    from[(op.rs2 & 15) as usize]
}

/// A half of a word, with its sign.
const fn half(word: u32, is_high: bool) -> i32 {
    let word = word.cast_signed();
    if is_high {
        word >> 16
    } else {
        word << 16 >> 16
    }
}

/// The multiplier's way with its accumulator of 40 bits.
fn accumulate(cpu: &mut Cpu, mac: Mac, first: u32, second: u32) {
    let [low, high] = cpu.acc;
    let was = i64::from(high.cast_signed()) << 32 | i64::from(low);
    let product = if mac.way() == 0 {
        let half = |word: u32, is_high| if is_high { word >> 16 } else { word & 0xffff };
        i64::from(half(first, mac.first_high()) * half(second, mac.second_high()))
    } else {
        i64::from(half(first, mac.first_high()) * half(second, mac.second_high()))
    };
    let now = match mac.way() {
        2 => was + product,
        3 => was - product,
        _ => product,
    };
    cpu.acc = [
        now.cast_unsigned() as u32,
        i32::from((now >> 32) as i8).cast_unsigned(),
    ];
}

fn port() -> String {
    "the outputs of the processor itself (EXPSTATE)".into()
}

/// What is around the processor did not do what an instruction asked of it.
/// Of the instruction, nothing was kept.
#[cold]
fn refused(cpu: &mut Cpu, why: Refused, at: u32, pc: u32, cycle: u64) -> Ended {
    cpu.pc = pc;
    cpu.cycles = cycle;
    match why {
        Refused::Absent => {
            cpu.fail_at(Fault::Memory, at);
            cpu.cycles += 1 + ENTERS;
            Ended::Early
        }
        Refused::Unsupported(what) => Ended::Unsupported(what),
        Refused::Later => Ended::Turned,
    }
}

/// Stops before an instruction that is not simulated.
#[cold]
fn unsupported(cpu: &mut Cpu, what: String, pc: u32, cycle: u64) -> Ended {
    cpu.pc = pc;
    cpu.cycles = cycle;
    Ended::Unsupported(what)
}

/// What few instructions do: the special registers, and going to and coming
/// from who is above.
#[inline(never)]
fn rare(cpu: &mut Cpu, op: Op, pc: u32, next: u32, now: u64, after: u64) -> Ended {
    cpu.pc = pc;
    cpu.cycles = after;
    let (rd, rs1) = (op.rd, cpu.register(op.rs1));
    let fault = match op.kind {
        Kind::Wsr => {
            // Whether a loop ends here goes by what was before it.
            let ends = cpu.ends_loop(next);
            cpu.write_special(op.imm, rs1, now);
            cpu.pc = if ends { cpu.round(next) } else { next };
            return Ended::Early;
        }
        Kind::Xsr => {
            let was = cpu.read_special(op.imm, now);
            let ends = cpu.ends_loop(next);
            // In this order: the windows may turn.
            cpu.set_register(rd, was);
            cpu.write_special(op.imm, rs1, now);
            cpu.pc = if ends { cpu.round(next) } else { next };
            return Ended::Early;
        }
        Kind::Rsil => {
            let was = cpu.hold_back(op.imm);
            cpu.set_register(rd, was);
            cpu.pc = cpu.after(next);
            return Ended::Early;
        }
        Kind::Waiti => {
            cpu.hold_back(op.imm);
            cpu.waits = true;
            cpu.pc = cpu.after(next);
            return Ended::Early;
        }
        Kind::Rotw => {
            cpu.rotate(op.imm);
            cpu.pc = cpu.after(next);
            return Ended::Early;
        }
        Kind::Isync => {
            cpu.pc = cpu.after(next);
            return Ended::Early;
        }
        Kind::Wtlb => {
            let value = cpu.register(op.rs2);
            cpu.set_region(rs1, value, op.imm != 0);
            cpu.pc = cpu.after(next);
            return Ended::Early;
        }
        Kind::Rfe => {
            cpu.come_back();
            return Ended::Early;
        }
        Kind::Rfde => {
            cpu.come_back_twice();
            return Ended::Early;
        }
        Kind::Rfwo | Kind::Rfwu => {
            cpu.window_done(op.kind == Kind::Rfwu);
            return Ended::Early;
        }
        Kind::Rfi => {
            if cpu.come_back_from(op.imm) {
                return Ended::Early;
            }
            Fault::Illegal
        }
        Kind::Break => {
            if cpu.stop(op.imm) {
                cpu.cycles = after + ENTERS;
            } else {
                cpu.pc = cpu.after(next);
            }
            return Ended::Early;
        }
        Kind::Simcall => {
            return unsupported(cpu, "SIMCALL".into(), pc, now);
        }
        Kind::Port => return unsupported(cpu, port(), pc, now),
        Kind::Wide => {
            let what = format!("the accelerator of 64-bit numbers ({:06x})", op.imm);
            return unsupported(cpu, what, pc, now);
        }
        Kind::Syscall => Fault::Syscall,
        _ => Fault::Illegal,
    };
    cpu.fail(fault);
    cpu.cycles = after + ENTERS;
    Ended::Early
}
