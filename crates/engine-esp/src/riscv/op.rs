//! The instruction set, decoded. Encodings from the RISC-V Instruction Set
//! Manual, volume I: RV32I, M, C, Zicsr and Zifencei.

/// What an instruction does. A compressed one is the instruction it is short
/// for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `rd = imm`: LUI, and AUIPC with its address already added.
    Set,
    /// `rd = next; go to imm`.
    Jal,
    /// `rd = next; go to rs1 + imm`.
    Jalr,
    /// Go to `imm` when `rs1 == rs2`.
    Beq,
    /// Go to `imm` when `rs1 != rs2`.
    Bne,
    /// Go to `imm` when `rs1 < rs2`, signed.
    Blt,
    /// Go to `imm` when `rs1 >= rs2`, signed.
    Bge,
    /// Go to `imm` when `rs1 < rs2`.
    Bltu,
    /// Go to `imm` when `rs1 >= rs2`.
    Bgeu,
    /// Loads a byte with its sign.
    Lb,
    /// Loads a half word with its sign.
    Lh,
    /// Loads a word.
    Lw,
    /// Loads a byte.
    Lbu,
    /// Loads a half word.
    Lhu,
    /// Stores a byte.
    Sb,
    /// Stores a half word.
    Sh,
    /// Stores a word.
    Sw,
    /// `rd = rs1 + imm`.
    Addi,
    /// `rd = rs1 < imm`, signed.
    Slti,
    /// `rd = rs1 < imm`.
    Sltiu,
    /// `rd = rs1 ^ imm`.
    Xori,
    /// `rd = rs1 | imm`.
    Ori,
    /// `rd = rs1 & imm`.
    Andi,
    /// `rd = rs1 << imm`.
    Slli,
    /// `rd = rs1 >> imm`.
    Srli,
    /// `rd = rs1 >> imm`, with the sign.
    Srai,
    /// `rd = rs1 + rs2`.
    Add,
    /// `rd = rs1 - rs2`.
    Sub,
    /// `rd = rs1 << rs2`.
    Sll,
    /// `rd = rs1 < rs2`, signed.
    Slt,
    /// `rd = rs1 < rs2`.
    Sltu,
    /// `rd = rs1 ^ rs2`.
    Xor,
    /// `rd = rs1 >> rs2`.
    Srl,
    /// `rd = rs1 >> rs2`, with the sign.
    Sra,
    /// `rd = rs1 | rs2`.
    Or,
    /// `rd = rs1 & rs2`.
    And,
    /// The low word of a product.
    Mul,
    /// The high word of a product of two signed numbers.
    Mulh,
    /// The high word of a signed number times an unsigned one.
    Mulhsu,
    /// The high word of a product of two unsigned numbers.
    Mulhu,
    /// Signed division.
    Div,
    /// Unsigned division.
    Divu,
    /// What is left of a signed division.
    Rem,
    /// What is left of an unsigned division.
    Remu,
    /// Waits for what was stored to be seen. Nothing is stored late here.
    Fence,
    /// Waits for code that was stored to be what is run.
    FenceI,
    /// Calls who is above.
    Ecall,
    /// Stops for a debugger.
    Ebreak,
    /// Returns from a trap.
    Mret,
    /// Waits for an interrupt.
    Wfi,
    /// Swaps the register `imm` with `rs1`.
    Csrrw,
    /// Sets in the register `imm` the bits of `rs1`.
    Csrrs,
    /// Clears in the register `imm` the bits of `rs1`.
    Csrrc,
    /// As [`Kind::Csrrw`], with the number `rs1`.
    Csrrwi,
    /// As [`Kind::Csrrs`], with the number `rs1`.
    Csrrsi,
    /// As [`Kind::Csrrc`], with the number `rs1`.
    Csrrci,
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

/// Bits `at..at + len` of a word.
const fn bits(word: u32, at: u32, len: u32) -> u32 {
    word >> at & ((1 << len) - 1)
}

/// A number of `len` bits with its sign.
const fn signed(value: u32, len: u32) -> u32 {
    let up = 32 - len;
    ((value << up).cast_signed() >> up).cast_unsigned()
}

/// One of the 32 registers, by a field of five bits or fewer.
#[allow(clippy::cast_possible_truncation)]
const fn reg(word: u32, at: u32) -> u8 {
    bits(word, at, 5) as u8
}

/// One of the eight registers a compressed instruction has three bits for.
#[allow(clippy::cast_possible_truncation)]
const fn short(word: u32, at: u32) -> u8 {
    8 + bits(word, at, 3) as u8
}

const fn op(kind: Kind, rd: u8, rs1: u8, rs2: u8, imm: u32) -> Op {
    Op {
        kind,
        rd,
        rs1,
        rs2,
        imm,
    }
}

const fn illegal(word: u32) -> Op {
    op(Kind::Illegal, 0, 0, 0, word)
}

/// Decodes the instruction that begins at `pc`, and says how many bytes it
/// has. `word` is the four bytes there; of a compressed one the last two are
/// not looked at.
pub const fn decode(word: u32, pc: u32) -> (Op, u32) {
    if bits(word, 0, 2) == 3 {
        (whole(word, pc), 4)
    } else {
        (compressed(word & 0xffff, pc), 2)
    }
}

const fn whole(word: u32, pc: u32) -> Op {
    let (rd, rs1, rs2) = (reg(word, 7), reg(word, 15), reg(word, 20));
    let (three, seven) = (bits(word, 12, 3), bits(word, 25, 7));
    let imm = signed(bits(word, 20, 12), 12);
    match bits(word, 2, 5) {
        // LUI, AUIPC
        0b01101 => op(Kind::Set, rd, 0, 0, word & 0xffff_f000),
        0b00101 => op(Kind::Set, rd, 0, 0, pc.wrapping_add(word & 0xffff_f000)),
        // JAL, JALR
        0b11011 => {
            let far = bits(word, 31, 1) << 20
                | bits(word, 12, 8) << 12
                | bits(word, 20, 1) << 11
                | bits(word, 21, 10) << 1;
            op(Kind::Jal, rd, 0, 0, pc.wrapping_add(signed(far, 21)))
        }
        0b11001 if three == 0 => op(Kind::Jalr, rd, rs1, 0, imm),
        // Branches
        0b11000 => {
            let far = bits(word, 31, 1) << 12
                | bits(word, 7, 1) << 11
                | bits(word, 25, 6) << 5
                | bits(word, 8, 4) << 1;
            let kind = match three {
                0 => Kind::Beq,
                1 => Kind::Bne,
                4 => Kind::Blt,
                5 => Kind::Bge,
                6 => Kind::Bltu,
                7 => Kind::Bgeu,
                _ => return illegal(word),
            };
            op(kind, 0, rs1, rs2, pc.wrapping_add(signed(far, 13)))
        }
        // Loads, stores
        0b00000 => {
            let kind = match three {
                0 => Kind::Lb,
                1 => Kind::Lh,
                2 => Kind::Lw,
                4 => Kind::Lbu,
                5 => Kind::Lhu,
                _ => return illegal(word),
            };
            op(kind, rd, rs1, 0, imm)
        }
        0b01000 => {
            let kind = match three {
                0 => Kind::Sb,
                1 => Kind::Sh,
                2 => Kind::Sw,
                _ => return illegal(word),
            };
            let far = seven << 5 | bits(word, 7, 5);
            op(kind, 0, rs1, rs2, signed(far, 12))
        }
        // With a number
        0b00100 => {
            let shift = bits(word, 20, 5);
            let (kind, imm) = match (three, seven) {
                (0, _) => (Kind::Addi, imm),
                (2, _) => (Kind::Slti, imm),
                (3, _) => (Kind::Sltiu, imm),
                (4, _) => (Kind::Xori, imm),
                (6, _) => (Kind::Ori, imm),
                (7, _) => (Kind::Andi, imm),
                (1, 0) => (Kind::Slli, shift),
                (5, 0) => (Kind::Srli, shift),
                (5, 0x20) => (Kind::Srai, shift),
                _ => return illegal(word),
            };
            op(kind, rd, rs1, 0, imm)
        }
        // With two registers
        0b01100 => {
            let kind = match (seven, three) {
                (0, 0) => Kind::Add,
                (0x20, 0) => Kind::Sub,
                (0, 1) => Kind::Sll,
                (0, 2) => Kind::Slt,
                (0, 3) => Kind::Sltu,
                (0, 4) => Kind::Xor,
                (0, 5) => Kind::Srl,
                (0x20, 5) => Kind::Sra,
                (0, 6) => Kind::Or,
                (0, 7) => Kind::And,
                (1, 0) => Kind::Mul,
                (1, 1) => Kind::Mulh,
                (1, 2) => Kind::Mulhsu,
                (1, 3) => Kind::Mulhu,
                (1, 4) => Kind::Div,
                (1, 5) => Kind::Divu,
                (1, 6) => Kind::Rem,
                (1, 7) => Kind::Remu,
                _ => return illegal(word),
            };
            op(kind, rd, rs1, rs2, 0)
        }
        // FENCE, FENCE.I
        0b00011 => match three {
            0 => op(Kind::Fence, 0, 0, 0, 0),
            1 => op(Kind::FenceI, 0, 0, 0, 0),
            _ => illegal(word),
        },
        0b11100 => system(word, three, rd, rs1),
        _ => illegal(word),
    }
}

const fn system(word: u32, three: u32, rd: u8, rs1: u8) -> Op {
    let kind = match three {
        0 => match word {
            0x0000_0073 => Kind::Ecall,
            0x0010_0073 => Kind::Ebreak,
            0x3020_0073 => Kind::Mret,
            0x1050_0073 => Kind::Wfi,
            _ => return illegal(word),
        },
        1 => Kind::Csrrw,
        2 => Kind::Csrrs,
        3 => Kind::Csrrc,
        5 => Kind::Csrrwi,
        6 => Kind::Csrrsi,
        7 => Kind::Csrrci,
        _ => return illegal(word),
    };
    if three == 0 {
        return op(kind, 0, 0, 0, 0);
    }
    op(kind, rd, rs1, 0, bits(word, 20, 12))
}

const fn compressed(word: u32, pc: u32) -> Op {
    let (rd, rs2) = (reg(word, 7), reg(word, 2));
    let (low, high) = (short(word, 2), short(word, 7));
    let six = signed(bits(word, 12, 1) << 5 | bits(word, 2, 5), 6);
    match (bits(word, 0, 2), bits(word, 13, 3)) {
        // C.ADDI4SPN
        (0, 0) => {
            let far = bits(word, 11, 2) << 4
                | bits(word, 7, 4) << 6
                | bits(word, 6, 1) << 2
                | bits(word, 5, 1) << 3;
            if far == 0 {
                return illegal(word);
            }
            op(Kind::Addi, low, 2, 0, far)
        }
        // C.LW, C.SW
        (0, 2) => op(Kind::Lw, low, high, 0, near(word)),
        (0, 6) => op(Kind::Sw, 0, high, low, near(word)),
        // C.ADDI, C.JAL, C.LI
        (1, 0) => op(Kind::Addi, rd, rd, 0, six),
        (1, 1) => op(Kind::Jal, 1, 0, 0, pc.wrapping_add(jump(word))),
        (1, 2) => op(Kind::Addi, rd, 0, 0, six),
        // C.ADDI16SP
        (1, 3) if rd == 2 => {
            let far = bits(word, 12, 1) << 9
                | bits(word, 6, 1) << 4
                | bits(word, 5, 1) << 6
                | bits(word, 3, 2) << 7
                | bits(word, 2, 1) << 5;
            if far == 0 {
                return illegal(word);
            }
            op(Kind::Addi, 2, 2, 0, signed(far, 10))
        }
        // C.LUI
        (1, 3) => {
            if six == 0 {
                return illegal(word);
            }
            op(Kind::Set, rd, 0, 0, six << 12)
        }
        (1, 4) => arithmetic(word, high, low, six),
        // C.J
        (1, 5) => op(Kind::Jal, 0, 0, 0, pc.wrapping_add(jump(word))),
        // C.BEQZ, C.BNEZ
        (1, 6) => op(Kind::Beq, 0, high, 0, pc.wrapping_add(branch(word))),
        (1, 7) => op(Kind::Bne, 0, high, 0, pc.wrapping_add(branch(word))),
        // C.SLLI: a shift of 32 or more is for other processors.
        (2, 0) if bits(word, 12, 1) == 0 => op(Kind::Slli, rd, rd, 0, six),
        // C.LWSP
        (2, 2) if rd != 0 => {
            let far = bits(word, 12, 1) << 5 | bits(word, 4, 3) << 2 | bits(word, 2, 2) << 6;
            op(Kind::Lw, rd, 2, 0, far)
        }
        (2, 4) => match (bits(word, 12, 1), rd, rs2) {
            (0, 0, 0) => illegal(word),
            // C.JR, C.MV
            (0, _, 0) => op(Kind::Jalr, 0, rd, 0, 0),
            (0, _, _) => op(Kind::Add, rd, 0, rs2, 0),
            // C.EBREAK, C.JALR, C.ADD
            (_, 0, 0) => op(Kind::Ebreak, 0, 0, 0, 0),
            (_, _, 0) => op(Kind::Jalr, 1, rd, 0, 0),
            _ => op(Kind::Add, rd, rd, rs2, 0),
        },
        // C.SWSP
        (2, 6) => {
            let far = bits(word, 9, 4) << 2 | bits(word, 7, 2) << 6;
            op(Kind::Sw, 0, 2, rs2, far)
        }
        _ => illegal(word),
    }
}

/// C.SRLI, C.SRAI, C.ANDI, C.SUB, C.XOR, C.OR, C.AND.
const fn arithmetic(word: u32, rd: u8, rs2: u8, six: u32) -> Op {
    let is_far = bits(word, 12, 1) == 1;
    let kind = match bits(word, 10, 2) {
        0 | 1 if is_far => return illegal(word),
        0 => return op(Kind::Srli, rd, rd, 0, six),
        1 => return op(Kind::Srai, rd, rd, 0, six),
        2 => return op(Kind::Andi, rd, rd, 0, six),
        _ if is_far => return illegal(word),
        _ => match bits(word, 5, 2) {
            0 => Kind::Sub,
            1 => Kind::Xor,
            2 => Kind::Or,
            _ => Kind::And,
        },
    };
    op(kind, rd, rd, rs2, 0)
}

/// How far from its register C.LW and C.SW reach.
const fn near(word: u32) -> u32 {
    bits(word, 10, 3) << 3 | bits(word, 6, 1) << 2 | bits(word, 5, 1) << 6
}

/// How far C.J and C.JAL go.
const fn jump(word: u32) -> u32 {
    let far = bits(word, 12, 1) << 11
        | bits(word, 11, 1) << 4
        | bits(word, 9, 2) << 8
        | bits(word, 8, 1) << 10
        | bits(word, 7, 1) << 6
        | bits(word, 6, 1) << 7
        | bits(word, 3, 3) << 1
        | bits(word, 2, 1) << 5;
    signed(far, 12)
}

/// How far C.BEQZ and C.BNEZ go.
const fn branch(word: u32) -> u32 {
    let far = bits(word, 12, 1) << 8
        | bits(word, 10, 2) << 3
        | bits(word, 5, 2) << 6
        | bits(word, 3, 2) << 1
        | bits(word, 2, 1) << 5;
    signed(far, 9)
}
