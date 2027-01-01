//! The instruction set, decoded, as the ESP32 has it. Which encodings are
//! instructions was held to what the assembler of Espressif's toolchain
//! knows, and what they do to QEMU: see `against.rs` and `named.rs`.

/// What an instruction does. A short one is the instruction it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `rd = imm`.
    Set,
    /// `rd` is the word at the address `imm`.
    L32r,
    /// `rd = rs1 + rs2`.
    Add,
    /// `rd = 2 * rs1 + rs2`.
    Addx2,
    /// `rd = 4 * rs1 + rs2`.
    Addx4,
    /// `rd = 8 * rs1 + rs2`.
    Addx8,
    /// `rd = rs1 - rs2`.
    Sub,
    /// `rd = 2 * rs1 - rs2`.
    Subx2,
    /// `rd = 4 * rs1 - rs2`.
    Subx4,
    /// `rd = 8 * rs1 - rs2`.
    Subx8,
    /// `rd = rs1 + imm`.
    Addi,
    /// `rd = rs1 & rs2`.
    And,
    /// `rd = rs1 | rs2`.
    Or,
    /// `rd = rs1 ^ rs2`.
    Xor,
    /// `rd = -rs1`.
    Neg,
    /// `rd` is `rs1` without its sign.
    Abs,
    /// `rd = rs1 << imm`. By 32, which no assembler writes, it is `rs1`.
    Slli,
    /// `rd = rs1 >> imm`.
    Srli,
    /// `rd = rs1 >> imm`, with the sign.
    Srai,
    /// `rd = (rs1 >> rs2) & imm`, where `rs2` is a number.
    Extui,
    /// The two words `rs1` and `rs2`, right by `SAR`.
    Src,
    /// `rd = rs1 >> SAR`.
    Srl,
    /// `rd = rs1 << (32 - SAR)`.
    Sll,
    /// `rd = rs1 >> SAR`, with the sign.
    Sra,
    /// `SAR` for a shift to the right by `rs1`.
    Ssr,
    /// `SAR` for a shift to the left by `rs1`.
    Ssl,
    /// `SAR` for bytes that are not at a multiple of four.
    Ssa8l,
    /// The same, for the other order of bytes.
    Ssa8b,
    /// `SAR = imm`.
    Ssai,
    /// The product of two half words.
    Mul16u,
    /// The product of two half words with their signs.
    Mul16s,
    /// The low word of a product.
    Mull,
    /// The high word of a product of two unsigned numbers.
    Muluh,
    /// The high word of a product of two signed numbers.
    Mulsh,
    /// Unsigned division.
    Quou,
    /// Signed division.
    Quos,
    /// What is left of an unsigned division.
    Remu,
    /// What is left of a signed division.
    Rems,
    /// The low bits of `rs1` with their sign, `imm` bits from the top.
    Sext,
    /// `rs1`, held to what fits in as many bits as that.
    Clamps,
    /// The smaller, signed.
    Min,
    /// The larger, signed.
    Max,
    /// The smaller.
    Minu,
    /// The larger.
    Maxu,
    /// How far `rs1` may go left and keep its sign.
    Nsa,
    /// The zeros at the top of `rs1`.
    Nsau,
    /// `rd = rs1` when `rs2 == 0`.
    Moveqz,
    /// `rd = rs1` when `rs2 != 0`.
    Movnez,
    /// `rd = rs1` when `rs2 < 0`.
    Movltz,
    /// `rd = rs1` when `rs2 >= 0`.
    Movgez,
    /// `rd = rs1` when the boolean `rs2` is not set.
    Movf,
    /// `rd = rs1` when the boolean `rs2` is set.
    Movt,
    /// Booleans: `rd = rs1 & rs2`.
    Andb,
    /// Booleans: `rd = rs1 & !rs2`.
    Andbc,
    /// Booleans: `rd = rs1 | rs2`.
    Orb,
    /// Booleans: `rd = rs1 | !rs2`.
    Orbc,
    /// Booleans: `rd = rs1 ^ rs2`.
    Xorb,
    /// Booleans: whether any of the `imm` from `rs1` is set.
    Any,
    /// Booleans: whether all of the `imm` from `rs1` are set.
    All,
    /// Multiplies half words into the accumulator: see [`Mac`].
    Mac,
    /// Loads the word at `rs1 + 4` into the multiplier's register `rd`, and leaves `rs1` there.
    Ldinc,
    /// The same at `rs1 - 4`.
    Lddec,
    /// Loads a byte.
    L8ui,
    /// Loads a half word.
    L16ui,
    /// Loads a half word with its sign.
    L16si,
    /// Loads a word.
    L32i,
    /// Loads a word, before all that comes after.
    L32ai,
    /// Stores a byte.
    S8i,
    /// Stores a half word.
    S16i,
    /// Stores a word.
    S32i,
    /// Stores a word, after all that came before.
    S32ri,
    /// Stores `rd` where `SCOMPARE1` is, and has in `rd` what was there.
    S32c1i,
    /// Loads a word for a window that is out of the registers.
    L32e,
    /// Stores one.
    S32e,
    /// Loads a number with a point from `rs1 + imm`.
    Lsi,
    /// Loads one from `rs1`, which then goes on by `imm`.
    Lsip,
    /// Loads one from `rs1 + rs2`.
    Lsx,
    /// Loads one from `rs1`, which then goes on by `rs2`.
    Lsxp,
    /// Stores the number `rd` with a point at `rs1 + imm`.
    Ssi,
    /// Stores one at `rs1`, which then goes on by `imm`.
    Ssip,
    /// Stores one at `rs1 + rs2`.
    Ssx,
    /// Stores one at `rs1`, which then goes on by `rs2`.
    Ssxp,
    /// With a point: `rd = rs1 + rs2`.
    AddS,
    /// With a point: `rd = rs1 - rs2`.
    SubS,
    /// With a point: `rd = rs1 * rs2`.
    MulS,
    /// With a point: `rd = rd + rs1 * rs2`, rounded once.
    MaddS,
    /// With a point: `rd = rd - rs1 * rs2`, rounded once.
    MsubS,
    /// As [`Kind::MaddS`], always to the nearest: a step of a division.
    MaddnS,
    /// The whole number nearest to `rs1 * 2^imm`.
    RoundS,
    /// The whole number of `rs1 * 2^imm`, towards zero.
    TruncS,
    /// The whole number under `rs1 * 2^imm`.
    FloorS,
    /// The whole number over `rs1 * 2^imm`.
    CeilS,
    /// As [`Kind::TruncS`], with no sign.
    UtruncS,
    /// `rs1 * 2^-imm` with a point.
    FloatS,
    /// The same, of a number with no sign.
    UfloatS,
    /// With a point: `rd = rs1`.
    MovS,
    /// With a point: `rs1` without its sign.
    AbsS,
    /// With a point: `rd = -rs1`.
    NegS,
    /// With a point: 0, 1, 2 or a half, by `imm`.
    ConstS,
    /// The bits of `rs1`, a number with a point.
    Rfr,
    /// The bits of `rs1`, as a number with a point.
    Wfr,
    /// The adjustment of a division: see [`super::float`].
    MkdadjS,
    /// The adjustment of a square root.
    MksadjS,
    /// Puts that adjustment in the result.
    AddexpmS,
    /// A step of a division or a square root that is already done.
    StepS,
    /// One over `rs1`, to begin with.
    Recip0S,
    /// One over the square root of `rs1`, to begin with.
    Rsqrt0S,
    /// Boolean `rd`: `rs1` and `rs2` cannot be compared.
    UnS,
    /// Boolean `rd`: `rs1 == rs2`.
    OeqS,
    /// The same, or they cannot be compared.
    UeqS,
    /// Boolean `rd`: `rs1 < rs2`.
    OltS,
    /// The same, or they cannot be compared.
    UltS,
    /// Boolean `rd`: `rs1 <= rs2`.
    OleS,
    /// The same, or they cannot be compared.
    UleS,
    /// With a point: `rd = rs1` when the integer `rs2 == 0`.
    MoveqzS,
    /// With a point: `rd = rs1` when the integer `rs2 != 0`.
    MovnezS,
    /// With a point: `rd = rs1` when the integer `rs2 < 0`.
    MovltzS,
    /// With a point: `rd = rs1` when the integer `rs2 >= 0`.
    MovgezS,
    /// With a point: `rd = rs1` when the boolean `rs2` is not set.
    MovfS,
    /// With a point: `rd = rs1` when the boolean `rs2` is set.
    MovtS,
    /// Goes to `imm`.
    J,
    /// Goes to `rs1`.
    Jx,
    /// Goes to `imm` when `rs1 == 0`.
    Beqz,
    /// Goes to `imm` when `rs1 != 0`.
    Bnez,
    /// Goes to `imm` when `rs1 < 0`.
    Bltz,
    /// Goes to `imm` when `rs1 >= 0`.
    Bgez,
    /// Goes to `imm` when `rs1` is the constant `rs2`: see [`SIGNED`].
    Beqi,
    /// Goes to `imm` when `rs1` is not the constant `rs2`.
    Bnei,
    /// Goes to `imm` when `rs1` is less than the constant `rs2`.
    Blti,
    /// Goes to `imm` when `rs1` is not less than the constant `rs2`.
    Bgei,
    /// The same as [`Kind::Blti`] with no signs: see [`UNSIGNED`].
    Bltui,
    /// The same as [`Kind::Bgei`] with no signs.
    Bgeui,
    /// Goes to `imm` when `rs1 == rs2`.
    Beq,
    /// Goes to `imm` when `rs1 != rs2`.
    Bne,
    /// Goes to `imm` when `rs1 < rs2`, signed.
    Blt,
    /// Goes to `imm` when `rs1 >= rs2`, signed.
    Bge,
    /// Goes to `imm` when `rs1 < rs2`.
    Bltu,
    /// Goes to `imm` when `rs1 >= rs2`.
    Bgeu,
    /// Goes to `imm` when `rs1` has any bit of `rs2`.
    Bany,
    /// Goes to `imm` when `rs1` has no bit of `rs2`.
    Bnone,
    /// Goes to `imm` when `rs1` has all bits of `rs2`.
    Ball,
    /// Goes to `imm` when `rs1` lacks a bit of `rs2`.
    Bnall,
    /// Goes to `imm` when the bit `rs2` says of `rs1` is not set.
    Bbc,
    /// Goes to `imm` when the bit `rs2` says of `rs1` is set.
    Bbs,
    /// The same as [`Kind::Bbc`], where `rs2` is the bit.
    Bbci,
    /// The same as [`Kind::Bbs`], where `rs2` is the bit.
    Bbsi,
    /// Goes to `imm` when the boolean `rs1` is not set.
    Bf,
    /// Goes to `imm` when the boolean `rs1` is set.
    Bt,
    /// Runs what is up to `imm`, `rs1` times.
    Loop,
    /// The same, and not at all when `rs1 == 0`.
    Loopnez,
    /// The same, and not at all when `rs1 <= 0`.
    Loopgtz,
    /// `a0 = next; go to imm`.
    Call0,
    /// `a0 = next; go to rs1`.
    Callx0,
    /// Calls `imm`, whose registers begin at `rd`.
    Call,
    /// Calls `rs1`, whose registers begin at `rd`.
    Callx,
    /// Goes to `a0`. `rs1` is a field with no use, zero in every program.
    Ret,
    /// Goes back to who called, and to its registers.
    Retw,
    /// Begins a function: its registers, and `imm` bytes under the stack `rs1`.
    Entry,
    /// `rd = rs1`, once the registers of who called are not under it.
    Movsp,
    /// Turns the registers by `imm` windows.
    Rotw,
    /// Returns from putting a window in memory.
    Rfwo,
    /// Returns from bringing one back.
    Rfwu,
    /// Nothing, and the waits for what is never late here.
    Nop,
    /// Waits for what changes how the next instruction is run.
    Isync,
    /// `rd` is the special register `imm`.
    Rsr,
    /// The special register `imm` is `rs1`.
    Wsr,
    /// Swaps the special register `imm` with `rd`.
    Xsr,
    /// `rd` is the user's register `imm`.
    Rur,
    /// The user's register `imm` is `rs1`.
    Wur,
    /// `rd = PS`, and lets in only what is above the level `imm`.
    Rsil,
    /// Waits for an interrupt above the level `imm`.
    Waiti,
    /// Returns from an exception.
    Rfe,
    /// Returns from an exception in another.
    Rfde,
    /// Returns from an interrupt of the level `imm`.
    Rfi,
    /// Calls who is above.
    Syscall,
    /// Stops for a debugger; `imm` is what is told of it.
    Break,
    /// Asks the simulator of the makers for something.
    Simcall,
    /// `rd` is the register `rs1` of what is outside of the processor.
    Rer,
    /// Writes one: `rs2` to `rs1`.
    Wer,
    /// `rd` is where the region of `rs1` is; `imm` is 1 for data, 0 for code.
    Rtlb0,
    /// `rd` is what may be done in the region of `rs1`.
    Rtlb1,
    /// `rd` is which entry has the region of `rs1`.
    Ptlb,
    /// Writes the entry `rs1` with `rs2`.
    Wtlb,
    /// Forgets the entry `rs1`, which cannot be.
    Itlb,
    /// A step of a number of 64 bits with a point, not simulated; `imm` is it.
    Wide,
    /// An output of the processor itself, not simulated; `imm` is it.
    Port,
    /// No instruction of this processor; `imm` is what was read.
    Illegal,
}

/// An instruction, decoded where it stands: a jump has the address it goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Op {
    /// What it does.
    pub kind: Kind,
    /// The register it writes.
    pub rd: u8,
    /// The first register it reads.
    pub rs1: u8,
    /// The second.
    pub rs2: u8,
    /// Its number, with its sign, or the address it goes to.
    pub imm: u32,
}

/// The numbers a signed comparison may be with.
pub(crate) const SIGNED: [u32; 16] = [
    u32::MAX,
    1,
    2,
    3,
    4,
    5,
    6,
    7,
    8,
    10,
    12,
    16,
    32,
    64,
    128,
    256,
];
/// The numbers an unsigned one may be with.
pub(crate) const UNSIGNED: [u32; 16] = [
    0x8000, 0x1_0000, 2, 3, 4, 5, 6, 7, 8, 10, 12, 16, 32, 64, 128, 256,
];

/// What the multiplier does, in the `imm` of a [`Kind::Mac`]. `rd` is the
/// register of its own that is loaded beside, `rs1` and `rs2` what it
/// multiplies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mac(pub(crate) u32);

impl Mac {
    /// Which half of the first is multiplied: the high one.
    pub(crate) const fn first_high(self) -> bool {
        self.0 & 1 != 0
    }

    /// Which half of the second.
    pub(crate) const fn second_high(self) -> bool {
        self.0 & 2 != 0
    }

    /// 0 multiplies with no signs, 1 with them, 2 adds that to what there
    /// was, 3 takes it away.
    pub(crate) const fn way(self) -> u32 {
        self.0 >> 2 & 3
    }

    /// The first is a register of the multiplier's own, and not `a`.
    pub(crate) const fn first_own(self) -> bool {
        self.0 & 0x10 != 0
    }

    /// The second is.
    pub(crate) const fn second_own(self) -> bool {
        self.0 & 0x20 != 0
    }

    /// How far the register of the address goes, when it loads beside.
    pub(crate) const fn step(self) -> Option<u32> {
        match self.0 >> 6 & 3 {
            1 => Some(4),
            2 => Some(4_u32.wrapping_neg()),
            _ => None,
        }
    }

    /// The register of the address.
    pub(crate) const fn base(self) -> u8 {
        (self.0 >> 8 & 15) as u8
    }
}

/// Bits `at..at + len` of a word.
const fn bits(word: u32, at: u32, len: u32) -> u32 {
    word >> at & ((1 << len) - 1)
}

/// The low `len` bits of a word, with their sign.
const fn signed(word: u32, len: u32) -> u32 {
    ((word << (32 - len)).cast_signed() >> (32 - len)).cast_unsigned()
}

const fn op(kind: Kind, rd: u32, rs1: u32, rs2: u32, imm: u32) -> Op {
    Op {
        kind,
        rd: rd as u8,
        rs1: rs1 as u8,
        rs2: rs2 as u8,
        imm,
    }
}

/// The fields of an instruction of three bytes, by the names the makers give
/// them.
#[derive(Clone, Copy)]
struct Fields {
    word: u32,
    t: u32,
    s: u32,
    r: u32,
    op1: u32,
    op2: u32,
}

impl Fields {
    const fn of(word: u32) -> Self {
        Self {
            word,
            t: bits(word, 4, 4),
            s: bits(word, 8, 4),
            r: bits(word, 12, 4),
            op1: bits(word, 16, 4),
            op2: bits(word, 20, 4),
        }
    }

    /// `r`, from `s` and `t`: the way of most.
    /// The number of a special register.
    const fn special(self) -> u32 {
        self.r << 4 | self.s
    }

    const fn rst(self, kind: Kind) -> Op {
        op(kind, self.r, self.s, self.t, 0)
    }
}

/// Reads the instruction at `pc`, of which `word` has the first bytes, and how
/// many bytes it has: two or three.
pub fn decode(word: u32, pc: u32) -> (Op, u32) {
    let (word, len) = if word & 15 >= 8 {
        (word & 0xffff, 2)
    } else {
        (word & 0x00ff_ffff, 3)
    };
    let f = Fields::of(word);
    let read = match word & 15 {
        0 => match f.op1 {
            0 => plain(f),
            1 => shift(f),
            2 => multiply(f),
            3 => third(f),
            4 | 5 => Some(op(
                Kind::Extui,
                f.r,
                f.t,
                f.s | (f.op1 & 1) << 4,
                (2 << f.op2) - 1,
            )),
            8 | 9 => indexed(f),
            10 => point(f),
            11 => compare(f),
            14 | 15 => Some(wide(f)),
            _ => None,
        },
        // From the last multiple of four, back.
        1 => Some(op(
            Kind::L32r,
            f.t,
            0,
            0,
            (pc.wrapping_add(3) & !3).wrapping_add(0xfffc_0000 | bits(word, 8, 16) << 2),
        )),
        2 => memory(f),
        3 => {
            let far = bits(word, 16, 8) << 2;
            match f.r {
                0 => Some(op(Kind::Lsi, f.t, f.s, 0, far)),
                4 => Some(op(Kind::Ssi, f.t, f.s, 0, far)),
                8 => Some(op(Kind::Lsip, f.t, f.s, 0, far)),
                12 => Some(op(Kind::Ssip, f.t, f.s, 0, far)),
                _ => None,
            }
        }
        4 => accumulate(f),
        5 => {
            let to = (pc & !3)
                .wrapping_add(4)
                .wrapping_add(signed(bits(word, 6, 18), 18) << 2);
            Some(match bits(word, 4, 2) {
                0 => op(Kind::Call0, 0, 0, 0, to),
                windows => op(Kind::Call, 4 * windows, 0, 0, to),
            })
        }
        6 => branch(f, pc),
        7 => Some(branch_of_two(f, pc)),
        _ => short(f, pc),
    };
    (read.unwrap_or(op(Kind::Illegal, 0, 0, 0, word)), len)
}

fn plain(f: Fields) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    Some(match f.op2 {
        0 => return control(f),
        1 => f.rst(Kind::And),
        2 => f.rst(Kind::Or),
        3 => f.rst(Kind::Xor),
        4 => match (r, t) {
            (0, 0) => op(Kind::Ssr, 0, s, 0, 0),
            (1, 0) => op(Kind::Ssl, 0, s, 0, 0),
            (2, 0) => op(Kind::Ssa8l, 0, s, 0, 0),
            (3, 0) => op(Kind::Ssa8b, 0, s, 0, 0),
            (4, 0 | 1) => op(Kind::Ssai, 0, 0, 0, s | t << 4),
            (6, _) => op(Kind::Rer, t, s, 0, 0),
            (7, _) => op(Kind::Wer, 0, s, t, 0),
            (8, _) if s == 0 => op(Kind::Rotw, 0, 0, 0, signed(t, 4)),
            (14, _) => op(Kind::Nsa, t, s, 0, 0),
            (15, _) => op(Kind::Nsau, t, s, 0, 0),
            _ => return None,
        },
        5 => {
            // The high ones are the same for data.
            let of = r >> 3;
            match (r & 7, t) {
                (3, _) => op(Kind::Rtlb0, t, s, 0, of),
                (4, 0) => op(Kind::Itlb, 0, s, 0, of),
                (5, _) => op(Kind::Ptlb, t, s, 0, of),
                (6, _) => op(Kind::Wtlb, 0, s, t, of),
                (7, _) => op(Kind::Rtlb1, t, s, 0, of),
                _ => return None,
            }
        }
        6 => match s {
            0 => op(Kind::Neg, r, t, 0, 0),
            1 => op(Kind::Abs, r, t, 0, 0),
            _ => return None,
        },
        8 => f.rst(Kind::Add),
        9 => f.rst(Kind::Addx2),
        10 => f.rst(Kind::Addx4),
        11 => f.rst(Kind::Addx8),
        12 => f.rst(Kind::Sub),
        13 => f.rst(Kind::Subx2),
        14 => f.rst(Kind::Subx4),
        15 => f.rst(Kind::Subx8),
        _ => return None,
    })
}

fn control(f: Fields) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    let alone = |kind| op(kind, 0, 0, 0, 0);
    Some(match (r, s, t) {
        // The field has no use, and yet its register has to be free.
        (0, _, 8) => op(Kind::Ret, 0, s, 0, 0),
        (0, _, 9) => op(Kind::Retw, 0, s, 0, 0),
        (0, _, 10) => op(Kind::Jx, 0, s, 0, 0),
        (0, _, 12) => op(Kind::Callx0, 0, s, 0, 0),
        (0, _, 13..) => op(Kind::Callx, 4 * (t & 3), s, 0, 0),
        (1, _, _) => op(Kind::Movsp, t, s, 0, 0),
        (2, 0, 0) => alone(Kind::Isync),
        (2, 0, 1..=3 | 8 | 12 | 13 | 15) => alone(Kind::Nop),
        (3, 0, 0) => alone(Kind::Rfe),
        (3, 2, 0) => alone(Kind::Rfde),
        (3, 4, 0) => alone(Kind::Rfwo),
        (3, 5, 0) => alone(Kind::Rfwu),
        (3, _, 1) => op(Kind::Rfi, 0, 0, 0, s),
        (4, _, _) => op(Kind::Break, 0, 0, 0, 1 << 3),
        (5, 0, 0) => alone(Kind::Syscall),
        (5, 1, 0) => alone(Kind::Simcall),
        (6, _, _) => op(Kind::Rsil, t, 0, 0, s),
        (7, _, 0) => op(Kind::Waiti, 0, 0, 0, s),
        (8, _, _) => op(Kind::Any, t, s & 0b1100, 0, 4),
        (9, _, _) => op(Kind::All, t, s & 0b1100, 0, 4),
        (10, _, _) => op(Kind::Any, t, s & 0b1000, 0, 8),
        (11, _, _) => op(Kind::All, t, s & 0b1000, 0, 8),
        _ => return None,
    })
}

fn shift(f: Fields) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    Some(match (f.op2, s, t) {
        (0 | 1, _, _) => op(Kind::Slli, r, s, 0, 32 - (t | (f.op2 & 1) << 4)),
        (2 | 3, _, _) => op(Kind::Srai, r, t, 0, s | (f.op2 & 1) << 4),
        (4, _, _) => op(Kind::Srli, r, t, 0, s),
        (6, _, _) if is_special(f.special(), Way::Swap) => op(Kind::Xsr, t, t, 0, f.special()),
        (8, _, _) => f.rst(Kind::Src),
        (9, 0, _) => op(Kind::Srl, r, t, 0, 0),
        (10, _, 0) => op(Kind::Sll, r, s, 0, 0),
        (11, 0, _) => op(Kind::Sra, r, t, 0, 0),
        (12, _, _) => f.rst(Kind::Mul16u),
        (13, _, _) => f.rst(Kind::Mul16s),
        _ => return None,
    })
}

const fn multiply(f: Fields) -> Option<Op> {
    Some(f.rst(match f.op2 {
        0 => Kind::Andb,
        1 => Kind::Andbc,
        2 => Kind::Orb,
        3 => Kind::Orbc,
        4 => Kind::Xorb,
        8 => Kind::Mull,
        10 => Kind::Muluh,
        11 => Kind::Mulsh,
        12 => Kind::Quou,
        13 => Kind::Quos,
        14 => Kind::Remu,
        15 => Kind::Rems,
        _ => return None,
    }))
}

/// What is done with a special register.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Way {
    Read,
    Write,
    Swap,
}

/// Whether there is such a special register, and that is done with it. An
/// instruction for another is none.
pub(super) fn is_special(number: u32, way: Way) -> bool {
    match number {
        0..=4
        | 12
        | 16
        | 17
        | 32..=35
        | 72
        | 73
        | 96
        | 97
        | 99
        | 104
        | 128
        | 129
        | 144
        | 145
        | 160
        | 161
        | 177..=183
        | 192
        | 194..=199
        | 209..=215
        | 224
        | 228
        | 230..=232
        | 234
        | 236..=238
        | 240..=242
        | 244..=247 => true,
        176 | 208 | 233 | 235 => way == Way::Read,
        226 => way != Way::Swap,
        227 => way == Way::Write,
        _ => false,
    }
}

/// The same for a register of the user's.
const fn is_user(number: u32) -> bool {
    matches!(number, 230..=236)
}

fn third(f: Fields) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    Some(match f.op2 {
        0 if is_special(f.special(), Way::Read) => op(Kind::Rsr, t, 0, 0, f.special()),
        1 if is_special(f.special(), Way::Write) => op(Kind::Wsr, 0, t, 0, f.special()),
        2 => op(Kind::Sext, r, s, 0, 24 - t),
        3 => op(Kind::Clamps, r, s, 0, 24 - t),
        4 => f.rst(Kind::Min),
        5 => f.rst(Kind::Max),
        6 => f.rst(Kind::Minu),
        7 => f.rst(Kind::Maxu),
        8 => f.rst(Kind::Moveqz),
        9 => f.rst(Kind::Movnez),
        10 => f.rst(Kind::Movltz),
        11 => f.rst(Kind::Movgez),
        12 => f.rst(Kind::Movf),
        13 => f.rst(Kind::Movt),
        14 if is_user(s << 4 | t) => op(Kind::Rur, r, 0, 0, s << 4 | t),
        15 if is_user(f.special()) => op(Kind::Wur, 0, t, 0, f.special()),
        _ => return None,
    })
}

const fn indexed(f: Fields) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    let under = 0xffff_ffc0 | r << 2;
    Some(match (f.op1, f.op2) {
        (8, 0) => f.rst(Kind::Lsx),
        (8, 1) => f.rst(Kind::Lsxp),
        (8, 4) => f.rst(Kind::Ssx),
        (8, 5) => f.rst(Kind::Ssxp),
        (9, 0) => op(Kind::L32e, t, s, 0, under),
        (9, 4) => op(Kind::S32e, 0, s, t, under),
        // A store that goes past the others, which are never late here.
        (9, 5) => op(Kind::S32i, 0, s, t, r << 2),
        _ => return None,
    })
}

fn point(f: Fields) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    let of_one = |kind| op(kind, r, s, 0, 0);
    Some(match (f.op2, t) {
        (0, _) => f.rst(Kind::AddS),
        (1, _) => f.rst(Kind::SubS),
        (2, _) => f.rst(Kind::MulS),
        (4, _) => f.rst(Kind::MaddS),
        (5, _) => f.rst(Kind::MsubS),
        (6, _) => f.rst(Kind::MaddnS),
        (7, _) => f.rst(Kind::StepS),
        (8, _) => op(Kind::RoundS, r, s, 0, t),
        (9, _) => op(Kind::TruncS, r, s, 0, t),
        (10, _) => op(Kind::FloorS, r, s, 0, t),
        (11, _) => op(Kind::CeilS, r, s, 0, t),
        (12, _) => op(Kind::FloatS, r, s, 0, t),
        (13, _) => op(Kind::UfloatS, r, s, 0, t),
        (14, _) => op(Kind::UtruncS, r, s, 0, t),
        (15, 0) => of_one(Kind::MovS),
        (15, 1) => of_one(Kind::AbsS),
        (15, 3) => op(Kind::ConstS, r, 0, 0, s),
        (15, 4) => of_one(Kind::Rfr),
        (15, 5) => of_one(Kind::Wfr),
        (15, 6) => of_one(Kind::NegS),
        (15, 7 | 9 | 11 | 14) => of_one(Kind::StepS),
        (15, 8) => of_one(Kind::Recip0S),
        (15, 10) => of_one(Kind::Rsqrt0S),
        (15, 12) => of_one(Kind::MksadjS),
        (15, 13) => of_one(Kind::MkdadjS),
        (15, 15) => of_one(Kind::AddexpmS),
        _ => return None,
    })
}

const fn compare(f: Fields) -> Option<Op> {
    Some(f.rst(match (f.op2, f.r) {
        (1, _) => Kind::UnS,
        (2, _) => Kind::OeqS,
        (3, _) => Kind::UeqS,
        (4, _) => Kind::OltS,
        (5, _) => Kind::UltS,
        (6, _) => Kind::OleS,
        (7, _) => Kind::UleS,
        (8, _) => Kind::MoveqzS,
        (9, _) => Kind::MovnezS,
        (10, _) => Kind::MovltzS,
        (11, _) => Kind::MovgezS,
        (12, _) => Kind::MovfS,
        (13, _) => Kind::MovtS,
        // The register of 64 bits, in and out, and what works on it.
        (0, 12) if f.s >= 14 => return Some(op(Kind::Wide, 0, 0, 0, f.word)),
        (0, 14 | 15) | (14 | 15, _) => return Some(op(Kind::Wide, 0, 0, 0, f.word)),
        _ => return None,
    }))
}

const fn wide(f: Fields) -> Op {
    let kind = match (f.op1, f.op2, f.r) {
        (14, 0, 0) if f.s == 0 => Kind::Port,
        (14, 0, 1) if f.s <= 3 => Kind::Port,
        (14, 0, 2) => Kind::Port,
        (14, 0, 13) | (14, 1.., _) | (15, _, _) => Kind::Wide,
        _ => Kind::Illegal,
    };
    op(kind, 0, 0, 0, f.word)
}

const fn memory(f: Fields) -> Option<Op> {
    let Fields { t, s, .. } = f;
    let far = bits(f.word, 16, 8);
    Some(match f.r {
        0 => op(Kind::L8ui, t, s, 0, far),
        1 => op(Kind::L16ui, t, s, 0, far << 1),
        2 => op(Kind::L32i, t, s, 0, far << 2),
        4 => op(Kind::S8i, 0, s, t, far),
        5 => op(Kind::S16i, 0, s, t, far << 1),
        6 => op(Kind::S32i, 0, s, t, far << 2),
        9 => op(Kind::L16si, t, s, 0, far << 1),
        10 => op(Kind::Set, t, 0, 0, signed(s << 8 | far, 12)),
        11 => op(Kind::L32ai, t, s, 0, far << 2),
        12 => op(Kind::Addi, t, s, 0, signed(far, 8)),
        13 => op(Kind::Addi, t, s, 0, signed(far, 8) << 8),
        14 => op(Kind::S32c1i, t, s, t, far << 2),
        15 => op(Kind::S32ri, 0, s, t, far << 2),
        _ => return None,
    })
}

/// The multiplier with an accumulator. Its registers of its own are `m0` and
/// `m1` for the first, `m2` and `m3` for the second.
const fn accumulate(f: Fields) -> Option<Op> {
    let Fields {
        t, s, r, op1, op2, ..
    } = f;
    let own = (r >> 2 & 1, 2 | t >> 2 & 1);
    // Which of the two are its own, and which way it loads beside.
    let (first_own, second_own, step) = match op2 {
        0 => (true, true, 1),
        1 => (true, true, 2),
        2 => (true, true, 0),
        3 => (false, true, 0),
        4 => (true, false, 1),
        5 => (true, false, 2),
        6 => (true, false, 0),
        7 => (false, false, 0),
        8 | 9 if op1 == 0 && t == 0 && r < 4 => {
            let kind = if op2 == 8 { Kind::Ldinc } else { Kind::Lddec };
            return Some(op(kind, r, s, 0, 0));
        }
        _ => return None,
    };
    let way = op1 >> 2;
    // The fields that say nothing are zeros.
    let is_there = match op2 {
        0 | 1 => way == 2 && t & 0b1011 == 0 && r < 8,
        2 => way != 0 && s == 0 && r & 0b1011 == 0 && t & 0b1011 == 0,
        3 => way != 0 && r == 0 && t & 0b1011 == 0,
        4 | 5 => way == 2 && r < 8,
        6 => way != 0 && s == 0 && r & 0b1011 == 0,
        _ => r == 0,
    };
    if !is_there {
        return None;
    }
    let what = op1 | (first_own as u32) << 4 | (second_own as u32) << 5 | step << 6 | s << 8;
    let first = if first_own { own.0 } else { s };
    let second = if second_own { own.1 } else { t };
    Some(op(Kind::Mac, r & 3, first, second, what))
}

const fn branch(f: Fields, pc: u32) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    let next = pc.wrapping_add(4);
    let near = next.wrapping_add(signed(bits(f.word, 16, 8), 8));
    let far = next.wrapping_add(signed(bits(f.word, 12, 12), 12));
    Some(match (t & 3, t >> 2) {
        (0, _) => {
            let to = next.wrapping_add(signed(bits(f.word, 6, 18), 18));
            op(Kind::J, 0, 0, 0, to)
        }
        (1, 0) => op(Kind::Beqz, 0, s, 0, far),
        (1, 1) => op(Kind::Bnez, 0, s, 0, far),
        (1, 2) => op(Kind::Bltz, 0, s, 0, far),
        (1, _) => op(Kind::Bgez, 0, s, 0, far),
        (2, 0) => op(Kind::Beqi, 0, s, r, near),
        (2, 1) => op(Kind::Bnei, 0, s, r, near),
        (2, 2) => op(Kind::Blti, 0, s, r, near),
        (2, _) => op(Kind::Bgei, 0, s, r, near),
        (_, 0) => op(Kind::Entry, 0, s, 0, bits(f.word, 12, 12) << 3),
        (_, 1) => {
            let on = next.wrapping_add(bits(f.word, 16, 8));
            match r {
                0 => op(Kind::Bf, 0, s, 0, near),
                1 => op(Kind::Bt, 0, s, 0, near),
                8 => op(Kind::Loop, 0, s, 0, on),
                9 => op(Kind::Loopnez, 0, s, 0, on),
                10 => op(Kind::Loopgtz, 0, s, 0, on),
                _ => return None,
            }
        }
        (_, 2) => op(Kind::Bltui, 0, s, r, near),
        _ => op(Kind::Bgeui, 0, s, r, near),
    })
}

const fn branch_of_two(f: Fields, pc: u32) -> Op {
    let Fields { t, s, r, .. } = f;
    let to = pc
        .wrapping_add(4)
        .wrapping_add(signed(bits(f.word, 16, 8), 8));
    let (kind, second) = match r {
        0 => (Kind::Bnone, t),
        1 => (Kind::Beq, t),
        2 => (Kind::Blt, t),
        3 => (Kind::Bltu, t),
        4 => (Kind::Ball, t),
        5 => (Kind::Bbc, t),
        6 | 7 => (Kind::Bbci, t | (r & 1) << 4),
        8 => (Kind::Bany, t),
        9 => (Kind::Bne, t),
        10 => (Kind::Bge, t),
        11 => (Kind::Bgeu, t),
        12 => (Kind::Bnall, t),
        13 => (Kind::Bbs, t),
        _ => (Kind::Bbsi, t | (r & 1) << 4),
    };
    op(kind, 0, s, second, to)
}

/// The instructions of two bytes.
fn short(f: Fields, pc: u32) -> Option<Op> {
    let Fields { t, s, r, .. } = f;
    Some(match f.word & 15 {
        8 => op(Kind::L32i, t, s, 0, r << 2),
        9 => op(Kind::S32i, 0, s, t, r << 2),
        10 => f.rst(Kind::Add),
        11 => op(Kind::Addi, r, s, 0, if t == 0 { u32::MAX } else { t }),
        12 => {
            let far = (t & 3) << 4 | r;
            let to = pc.wrapping_add(4).wrapping_add(far);
            match t >> 2 {
                2 => op(Kind::Beqz, 0, s, 0, to),
                3 => op(Kind::Bnez, 0, s, 0, to),
                _ => {
                    // From -32 to 95.
                    let number = (t & 7) << 4 | r;
                    let less = if number >= 96 { 128 } else { 0 };
                    op(Kind::Set, s, 0, 0, number.wrapping_sub(less))
                }
            }
        }
        13 => match (r, t, s) {
            (0, _, _) => op(Kind::Addi, t, s, 0, 0),
            (15, 0, _) => op(Kind::Ret, 0, s, 0, 0),
            (15, 1, _) => op(Kind::Retw, 0, s, 0, 0),
            (15, 2, _) => op(Kind::Break, 0, 0, 0, 1 << 4),
            (15, 3, 0) => op(Kind::Nop, 0, 0, 0, 0),
            _ => return None,
        },
        _ => return None,
    })
}
