//! The instruction set, decoded. Encodings from the AVR instruction set manual,
//! for the chips with a multiplier and MOVW, whose program counter has 16 bits
//! or 22.

use crate::chip::Chip;

/// Where an indirect access points, and what happens to the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// `X`, `Y+q`, `Z+q`.
    Offset(u8),
    /// `X+`, `Y+`, `Z+`.
    After,
    /// `-X`, `-Y`, `-Z`.
    Before,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Two {
    Add,
    Adc,
    Sub,
    Sbc,
    Cp,
    Cpc,
    And,
    Or,
    Eor,
    Mov,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Imm {
    Ldi,
    Cpi,
    Subi,
    Sbci,
    Andi,
    Ori,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum One {
    Com,
    Neg,
    Swap,
    Inc,
    Asr,
    Lsr,
    Ror,
    Dec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Nop,
    Wdr,
    Sleep,
    Two {
        op: Two,
        d: u8,
        r: u8,
    },
    Imm {
        op: Imm,
        d: u8,
        k: u8,
    },
    One {
        op: One,
        d: u8,
    },
    Movw {
        d: u8,
        r: u8,
    },
    /// ADIW and SBIW.
    Word {
        d: u8,
        k: u8,
        sub: bool,
    },
    /// MUL and its signed and fractional kin.
    Mul {
        d: u8,
        r: u8,
        signed: (bool, bool),
        fraction: bool,
    },
    In {
        d: u8,
        a: u8,
    },
    Out {
        a: u8,
        r: u8,
    },
    /// SBI and CBI.
    Bit {
        a: u8,
        bit: u8,
        set: bool,
    },
    /// SBIS and SBIC.
    SkipBit {
        a: u8,
        bit: u8,
        set: bool,
    },
    /// SBRS and SBRC.
    SkipReg {
        r: u8,
        bit: u8,
        set: bool,
    },
    Cpse {
        d: u8,
        r: u8,
    },
    /// BRBS and BRBC, and so BRNE, BREQ and the rest.
    Branch {
        flag: u8,
        on: bool,
        k: i8,
    },
    /// BSET and BCLR, and so SEI, CLI, SEC and the rest.
    Flag {
        flag: u8,
        on: bool,
    },
    Bst {
        d: u8,
        bit: u8,
    },
    Bld {
        d: u8,
        bit: u8,
    },
    Rjmp {
        k: i16,
    },
    Rcall {
        k: i16,
    },
    /// To a word of the flash: `page` is what of its number is past 16 bits.
    Jmp {
        page: u8,
        k: u16,
    },
    Call {
        page: u8,
        k: u16,
    },
    /// IJMP, and EIJMP, which goes further than Z reaches.
    Ijmp {
        far: bool,
    },
    Icall {
        far: bool,
    },
    Ret {
        interrupt: bool,
    },
    Push {
        r: u8,
    },
    Pop {
        d: u8,
    },
    /// `pointer` is its low register: 26 X, 28 Y, 30 Z.
    Load {
        d: u8,
        pointer: u8,
        mode: Mode,
    },
    Store {
        r: u8,
        pointer: u8,
        mode: Mode,
    },
    Lds {
        d: u8,
        k: u16,
    },
    Sts {
        r: u8,
        k: u16,
    },
    /// LPM, and ELPM, which reads further than Z reaches.
    Lpm {
        d: u8,
        after: bool,
        far: bool,
    },
    Spm,
}

/// Whether the instruction takes a second word: LDS, STS, JMP and CALL.
pub(crate) fn is_long(word: u16) -> bool {
    word & 0xfc0f == 0x9000 || word & 0xfe0c == 0x940c
}

/// Decodes `word`; `next` is the word after it, for the long ones. What only
/// larger chips have is nothing on a smaller one.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn decode<C: Chip>(word: u16, next: u16) -> Option<Op> {
    let d = (word >> 4 & 0x1f) as u8;
    let r = (word >> 5 & 0x10 | word & 0x0f) as u8;
    let high = 16 + (d & 0x0f);
    let k = (word >> 4 & 0xf0 | word & 0x0f) as u8;
    let bit = (word & 7) as u8;
    let two = |op| Some(Op::Two { op, d, r });
    let imm = |op| Some(Op::Imm { op, d: high, k });
    let mul = |signed, fraction, low| Op::Mul {
        d: 16 + (d & low),
        r: 16 + (r & low),
        signed,
        fraction,
    };
    match word >> 10 {
        0x00 => match word >> 8 {
            0x00 => (word == 0).then_some(Op::Nop),
            0x01 => Some(Op::Movw {
                d: (word >> 3 & 0x1e) as u8,
                r: (word << 1 & 0x1e) as u8,
            }),
            0x02 => Some(mul((true, true), false, 0x0f)),
            _ => Some(match word & 0x88 {
                0x00 => mul((true, false), false, 0x07),
                0x08 => mul((false, false), true, 0x07),
                0x80 => mul((true, true), true, 0x07),
                _ => mul((true, false), true, 0x07),
            }),
        },
        0x01 => two(Two::Cpc),
        0x02 => two(Two::Sbc),
        0x03 => two(Two::Add),
        0x04 => Some(Op::Cpse { d, r }),
        0x05 => two(Two::Cp),
        0x06 => two(Two::Sub),
        0x07 => two(Two::Adc),
        0x08 => two(Two::And),
        0x09 => two(Two::Eor),
        0x0a => two(Two::Or),
        0x0b => two(Two::Mov),
        0x0c..=0x0f => imm(Imm::Cpi),
        0x10..=0x13 => imm(Imm::Sbci),
        0x14..=0x17 => imm(Imm::Subi),
        0x18..=0x1b => imm(Imm::Ori),
        0x1c..=0x1f => imm(Imm::Andi),
        // LDD and STD, with q scattered over the word.
        0x20..=0x23 | 0x28..=0x2b => {
            let q = (word >> 8 & 0x20 | word >> 7 & 0x18 | word & 7) as u8;
            let pointer = if word & 8 == 0 { 30 } else { 28 };
            Some(indirect(word, d, pointer, Mode::Offset(q)))
        }
        0x24 => match word & 0x0f {
            0x0 if word & 0x0200 == 0 => Some(Op::Lds { d, k: next }),
            0x0 => Some(Op::Sts { r: d, k: next }),
            0x1 => Some(indirect(word, d, 30, Mode::After)),
            0x2 => Some(indirect(word, d, 30, Mode::Before)),
            0x4 | 0x5 if word & 0x0200 == 0 => Some(Op::Lpm {
                d,
                after: word & 1 == 1,
                far: false,
            }),
            0x6 | 0x7 if word & 0x0200 == 0 && C::IS_FAR => Some(Op::Lpm {
                d,
                after: word & 1 == 1,
                far: true,
            }),
            0x9 => Some(indirect(word, d, 28, Mode::After)),
            0xa => Some(indirect(word, d, 28, Mode::Before)),
            0xc => Some(indirect(word, d, 26, Mode::Offset(0))),
            0xd => Some(indirect(word, d, 26, Mode::After)),
            0xe => Some(indirect(word, d, 26, Mode::Before)),
            0xf if word & 0x0200 == 0 => Some(Op::Pop { d }),
            0xf => Some(Op::Push { r: d }),
            _ => None,
        },
        0x25 => misc::<C>(word, next, d),
        0x26 => {
            let (a, set) = ((word >> 3 & 0x1f) as u8, word & 0x0200 != 0);
            Some(if word & 0x0100 == 0 {
                Op::Bit { a, bit, set }
            } else {
                Op::SkipBit { a, bit, set }
            })
        }
        0x27 => Some(Op::Mul {
            d,
            r,
            signed: (false, false),
            fraction: false,
        }),
        0x2c..=0x2f => {
            let a = (word >> 5 & 0x30 | word & 0x0f) as u8;
            Some(if word & 0x0800 == 0 {
                Op::In { d, a }
            } else {
                Op::Out { a, r: d }
            })
        }
        0x30..=0x33 => Some(Op::Rjmp {
            k: (word << 4).cast_signed() >> 4,
        }),
        0x34..=0x37 => Some(Op::Rcall {
            k: (word << 4).cast_signed() >> 4,
        }),
        0x38..=0x3b => imm(Imm::Ldi),
        0x3c | 0x3d => Some(Op::Branch {
            flag: bit,
            on: word & 0x0400 == 0,
            k: ((word << 6).cast_signed() >> 9) as i8,
        }),
        0x3e if word & 8 == 0 => Some(if word & 0x0200 == 0 {
            Op::Bld { d, bit }
        } else {
            Op::Bst { d, bit }
        }),
        0x3f if word & 8 == 0 => Some(Op::SkipReg {
            r: d,
            bit,
            set: word & 0x0200 != 0,
        }),
        _ => None,
    }
}

fn indirect(word: u16, d: u8, pointer: u8, mode: Mode) -> Op {
    if word & 0x0200 == 0 {
        Op::Load { d, pointer, mode }
    } else {
        Op::Store {
            r: d,
            pointer,
            mode,
        }
    }
}

/// The 0x94 to 0x97 rows: one register, flags, jumps, ADIW and SBIW.
#[allow(clippy::cast_possible_truncation)]
fn misc<C: Chip>(word: u16, next: u16, d: u8) -> Option<Op> {
    if word & 0x0200 != 0 {
        return Some(Op::Word {
            d: 24 + (word >> 3 & 6) as u8,
            k: (word >> 2 & 0x30 | word & 0x0f) as u8,
            sub: word & 0x0100 != 0,
        });
    }
    let one = |op| Some(Op::One { op, d });
    match word & 0x0f {
        0x0 => one(One::Com),
        0x1 => one(One::Neg),
        0x2 => one(One::Swap),
        0x3 => one(One::Inc),
        0x5 => one(One::Asr),
        0x6 => one(One::Lsr),
        0x7 => one(One::Ror),
        0xa => one(One::Dec),
        // Six bits of the first word go before the second. Those past the
        // flash of the chip are zero.
        0xc..=0xf => {
            let page = (word >> 3 & 0x3e | word & 1) as u8;
            (usize::from(page) << 16 < C::FLASH).then_some(if word & 2 == 0 {
                Op::Jmp { page, k: next }
            } else {
                Op::Call { page, k: next }
            })
        }
        _ => match word {
            0x9409 => Some(Op::Ijmp { far: false }),
            0x9509 => Some(Op::Icall { far: false }),
            0x9419 if C::IS_FAR => Some(Op::Ijmp { far: true }),
            0x9519 if C::IS_FAR => Some(Op::Icall { far: true }),
            0x9508 => Some(Op::Ret { interrupt: false }),
            0x9518 => Some(Op::Ret { interrupt: true }),
            0x9588 => Some(Op::Sleep),
            0x95a8 => Some(Op::Wdr),
            0x95c8 => Some(Op::Lpm {
                d: 0,
                after: false,
                far: false,
            }),
            0x95d8 if C::IS_FAR => Some(Op::Lpm {
                d: 0,
                after: false,
                far: true,
            }),
            0x95e8 => Some(Op::Spm),
            _ if word & 0xff0f == 0x9408 => Some(Op::Flag {
                flag: (word >> 4 & 7) as u8,
                on: word & 0x80 == 0,
            }),
            // BREAK and what does not exist.
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chip::{M328p, M2560};

    fn decode(word: u16, next: u16) -> Option<Op> {
        super::decode::<M328p>(word, next)
    }

    #[test]
    fn what_reaches_past_64_kb_is_only_of_a_chip_that_has_them() {
        let elpm = |d, after| {
            Some(Op::Lpm {
                d,
                after,
                far: true,
            })
        };
        for (word, op) in [
            (0x940d, Some(Op::Jmp { page: 1, k: 0x1234 })),
            (0x940f, Some(Op::Call { page: 1, k: 0x1234 })),
            (0x9419, Some(Op::Ijmp { far: true })),
            (0x9519, Some(Op::Icall { far: true })),
            (0x95d8, elpm(0, false)),
            (0x9186, elpm(24, false)),
            (0x9187, elpm(24, true)),
        ] {
            assert_eq!(super::decode::<M2560>(word, 0x1234), op, "{word:#06x}");
            assert_eq!(decode(word, 0x1234), None, "{word:#06x}");
        }
        // The flash ends at 128 K words, and a jump has room for 4 M.
        assert_eq!(super::decode::<M2560>(0x941c, 0), None);
        assert_eq!(super::decode::<M2560>(0x95ff, 0), None);
    }

    #[test]
    fn an_instruction_decoded_takes_no_more_room_than_it_did() {
        assert_eq!(size_of::<Option<Op>>(), 6);
    }

    #[test]
    fn decodes_what_avr_gcc_writes() {
        // Bytes from avr-objdump, with its own names for them.
        let cases = [
            (
                0x9a25,
                Op::Bit {
                    a: 4,
                    bit: 5,
                    set: true,
                },
            ), // sbi 0x04, 5
            (
                0x982d,
                Op::Bit {
                    a: 5,
                    bit: 5,
                    set: false,
                },
            ), // cbi 0x05, 5
            (
                0x9b1c,
                Op::SkipBit {
                    a: 3,
                    bit: 4,
                    set: true,
                },
            ), // sbis 0x03, 4
            (
                0x991c,
                Op::SkipBit {
                    a: 3,
                    bit: 4,
                    set: false,
                },
            ), // sbic 0x03, 4
            (
                0xef0f,
                Op::Imm {
                    op: Imm::Ldi,
                    d: 16,
                    k: 0xff,
                },
            ), // ldi r16, 0xFF
            (
                0xf7f1,
                Op::Branch {
                    flag: 1,
                    on: false,
                    k: -2,
                },
            ), // brne .-4
            (0xcfff, Op::Rjmp { k: -1 }),         // rjmp .-2
            (0xb115, Op::In { d: 17, a: 5 }),     // in r17, 0x05
            (0xbfcd, Op::Out { a: 0x3d, r: 28 }), // out 0x3d, r28
            (
                0x2411,
                Op::Two {
                    op: Two::Eor,
                    d: 1,
                    r: 1,
                },
            ), // eor r1, r1
            (
                0x951a,
                Op::One {
                    op: One::Dec,
                    d: 17,
                },
            ), // dec r17
            (
                0x9731,
                Op::Word {
                    d: 30,
                    k: 1,
                    sub: true,
                },
            ), // sbiw r30, 0x01
            (
                0x9601,
                Op::Word {
                    d: 24,
                    k: 1,
                    sub: false,
                },
            ), // adiw r24, 0x01
            (
                0x920d,
                Op::Store {
                    r: 0,
                    pointer: 26,
                    mode: Mode::After,
                },
            ), // st X+, r0
            (
                0x8189,
                Op::Load {
                    d: 24,
                    pointer: 28,
                    mode: Mode::Offset(1),
                },
            ), // ldd r24, Y+1
            (0x01c1, Op::Movw { d: 24, r: 2 }),   // movw r24, r2
            (0x9508, Op::Ret { interrupt: false }), // ret
            (0x94f8, Op::Flag { flag: 7, on: false }), // cli
            (
                0xfd87,
                Op::SkipReg {
                    r: 24,
                    bit: 7,
                    set: false,
                },
            ), // sbrc r24, 7
            (
                0x9f86,
                Op::Mul {
                    d: 24,
                    r: 22,
                    signed: (false, false),
                    fraction: false,
                },
            ), // mul r24, r22
        ];
        for (word, op) in cases {
            assert_eq!(decode(word, 0), Some(op), "{word:#06x}");
        }
        assert_eq!(decode(0x940e, 0x0040), Some(Op::Call { page: 0, k: 0x40 }));
        assert_eq!(decode(0xffff, 0), None);
        assert_eq!(decode(0x9588, 0), Some(Op::Sleep));
        assert_eq!(decode(0x95e8, 0), Some(Op::Spm));
        assert_eq!(decode(0x95f8, 0), None); // spm Z+, of larger chips
        assert_eq!(decode(0x9598, 0), None); // break
    }
}
