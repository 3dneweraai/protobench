//! Every instruction, held to what Espressif's QEMU does with it.
//!
//! One program runs on both. It writes an instruction in the middle of a field
//! of zeros, which are an instruction that is none, fills all the registers,
//! goes to it with `RFI`, and waits for the exception that ends it. What the
//! 64 registers, the special ones, those with a point, a piece of memory and
//! the vector are then is mixed into a word, one for each instruction. The
//! words have to be the same.
//!
//! The 16-bit instructions are all there are. Those of 24 bits are drawn, a
//! number of them for every operation. The state each begins in is drawn too:
//! where the window is, which others are in use, what the program may do, and
//! whether a loop ends right after it. Set `PROTOBENCH_QEMU` to the folder of
//! Espressif's QEMU for Xtensa.
//!
//! What is not compared, and why, is in [`is_fair`].

use std::{
    collections::BTreeMap,
    io::{BufRead as _, BufReader, Write as _},
    path::Path,
    process::{Command, Stdio},
};

use super::{Cpu, Kind, Op, Pieces, decode};
use crate::riscv::{Bus, Left, Refused};

/// Where things are, in the memory both have. The code, from [`CODE`].
const CODE: u32 = 0x4008_0000;
const LITERALS: u32 = 0x400;
/// What the registers are loaded from, near enough for `L32R`.
const FILE: u32 = 0xc00;
const PROGRAM: u32 = 0x1000;
const FIELD: u32 = 0x4000;
const SPOT: u32 = 0x6000;
const CODE_END: u32 = 0x8000;
/// The data, from [`DATA`].
const DATA: u32 = 0x3ffb_0000;
const COUNTER: u32 = 0;
const COUNT: u32 = 4;
const DONE: u32 = 8;
const SAVED: u32 = 0x100;
const BOX: u32 = 0x800;
const MIDDLE: u32 = BOX + 0x80;
const BOX_LEN: u32 = 0x580;
const RESULTS: u32 = 0x1000;
const TABLE: u32 = 0x6000;
/// The most instructions a run has, and the words that say each.
const MOST: usize = 5_000;
const WORDS: u32 = 15;
const DATA_END: u32 = TABLE + 4 * WORDS * MOST as u32;

/// The words [`FILE`] has: the registers, those with a point, and the special
/// ones of [`SPECIAL`].
const POINTS: u32 = 64;
const SPECIALS: u32 = POINTS + 16;

/// What the program says when it is done.
const SAID: u32 = 0x600d;

/// The special registers that begin with something drawn, and how.
const SPECIAL: &[(u32, Drawn)] = &[
    (3, Drawn::Bits),  // SAR
    (4, Drawn::Bits),  // BR
    (16, Drawn::Bits), // ACCLO
    (17, Drawn::Bits), // ACCHI
    (32, Drawn::Bits), // M0 to M3
    (33, Drawn::Bits),
    (34, Drawn::Bits),
    (35, Drawn::Bits),
    (177, Drawn::Code), // EPC1 to EPC5, EPC7
    (178, Drawn::Code),
    (179, Drawn::Code),
    (180, Drawn::Code),
    (181, Drawn::Code),
    (183, Drawn::Code),
    (192, Drawn::Code),  // DEPC
    (194, Drawn::State), // EPS2 to EPS5, EPS7
    (195, Drawn::State),
    (196, Drawn::State),
    (197, Drawn::State),
    (199, Drawn::State),
    (209, Drawn::Bits), // EXCSAVE1 to EXCSAVE6
    (210, Drawn::Bits),
    (211, Drawn::Bits),
    (212, Drawn::Bits),
    (213, Drawn::Bits),
    (214, Drawn::Bits),
    (99, Drawn::Bits),   // ATOMCTL
    (232, Drawn::Cause), // EXCCAUSE
    (238, Drawn::Bits),  // EXCVADDR
    (244, Drawn::Bits),  // MISC0 to MISC2
    (245, Drawn::Bits),
    (246, Drawn::Bits),
];

/// What a special register begins with.
#[derive(Clone, Copy, PartialEq)]
enum Drawn {
    Bits,
    Code,
    State,
    Cause,
}

/// Those that begin with a number of their own: the alarms are far, and no
/// interrupt is asked for.
const SET: &[(u32, u32)] = &[
    (228, 0),  // INTENABLE
    (227, !0), // INTCLEAR
    (234, 0),  // CCOUNT
    (240, 0xf000_0000),
    (241, 0xf100_0000),
    (242, 0xf200_0000),
    (96, 0), // IBREAKENABLE
    (128, 0),
    (129, 0),
    (144, 0),
    (145, 0),
    (160, 0),
    (161, 0),
    (104, 0), // DDR
    (97, 1),  // MEMCTL
    (236, 0), // ICOUNT
];

/// The special registers that are looked at after it.
const SEEN: &[u32] = &[
    230, 72, 73, 3, 4, 0, 1, 2, 12, 16, 17, 32, 33, 34, 35, 177, 178, 179, 180, 181, 182, 183, 192,
    194, 195, 196, 197, 198, 199, 209, 210, 211, 212, 213, 214, 224, 226, 228, 231, 232, 233, 238,
    240, 241, 242, 244, 245, 246, 96, 97, 99, 104, 128, 129, 144, 145, 160, 161, 236,
];

/// Where each of what is looked at is, in words from [`SAVED`].
const OF_USER: u32 = POINTS + 16;
/// The registers of the accelerator of 64-bit numbers are not there: QEMU does
/// nothing for them, and a change of task has to find what it left in them.
const USER: [u32; 3] = [231, 232, 233];
const OF_SPECIAL: u32 = OF_USER + 3;
const OF_REGIONS: u32 = OF_SPECIAL + SEEN.len() as u32;
const OF_VECTOR: u32 = OF_REGIONS + 16;
const SAVED_WORDS: u32 = OF_VECTOR + 1;

/// What may be done in each eighth of the memory: what is used is open, and
/// the rest is as closed as it can be told.
const REGIONS: [(u32, u32); 8] = [
    (15, 15),
    (2, 2),
    (2, 1),
    (3, 3),
    (15, 15),
    (0, 0),
    (6, 6),
    (2, 2),
];

/// The offset of each vector, and the special register that tells it.
const VECTORS: [u32; 15] = [
    0x000, 0x040, 0x080, 0x0c0, 0x100, 0x140, 0x180, 0x1c0, 0x200, 0x240, 0x280, 0x2c0, 0x300,
    0x340, 0x3c0,
];

/// Writes the program, instruction by instruction.
struct Writer {
    bytes: Vec<u8>,
    /// The numbers its instructions load.
    literals: Vec<u32>,
}

impl Writer {
    fn at(&self) -> u32 {
        u32::try_from(self.bytes.len()).unwrap()
    }

    fn put(&mut self, word: u32) {
        self.bytes.extend(&word.to_le_bytes()[..3]);
    }

    fn rrr(&mut self, op2: u32, op1: u32, r: u32, s: u32, t: u32) {
        self.put(op2 << 20 | op1 << 16 | r << 12 | s << 8 | t << 4);
    }

    fn rri(&mut self, imm: u32, r: u32, s: u32, t: u32) {
        self.put((imm & 0xff) << 16 | r << 12 | s << 8 | t << 4 | 2);
    }

    /// Loads the word at a place of the code.
    fn l32r(&mut self, t: u32, from: u32) {
        let words = from.wrapping_sub(self.at().next_multiple_of(4)) >> 2 & 0xffff;
        self.put(words << 8 | t << 4 | 1);
    }

    fn li(&mut self, t: u32, value: u32) {
        let known = self.literals.iter().position(|one| *one == value);
        let place = known.unwrap_or_else(|| {
            self.literals.push(value);
            self.literals.len() - 1
        });
        self.l32r(t, LITERALS + 4 * place as u32);
    }

    fn l32i(&mut self, t: u32, s: u32, far: u32) {
        assert!(far < 1024);
        self.rri(far / 4, 2, s, t);
    }

    fn s32i(&mut self, t: u32, s: u32, far: u32) {
        assert!(far < 1024);
        self.rri(far / 4, 6, s, t);
    }

    fn addi(&mut self, t: u32, s: u32, more: u32) {
        self.rri(more, 12, s, t);
    }

    fn slli(&mut self, r: u32, s: u32, by: u32) {
        let sa = 32 - by;
        self.rrr(sa >> 4, 1, r, s, sa & 15);
    }

    /// Up to 15.
    fn srli(&mut self, r: u32, t: u32, by: u32) {
        self.rrr(4, 1, r, by, t);
    }

    fn xor(&mut self, r: u32, s: u32, t: u32) {
        self.rrr(3, 0, r, s, t);
    }

    fn and(&mut self, r: u32, s: u32, t: u32) {
        self.rrr(1, 0, r, s, t);
    }

    fn or(&mut self, r: u32, s: u32, t: u32) {
        self.rrr(2, 0, r, s, t);
    }

    fn wsr(&mut self, number: u32, t: u32) {
        self.put(0x13 << 16 | number << 8 | t << 4);
    }

    fn rsr(&mut self, number: u32, t: u32) {
        self.put(0x03 << 16 | number << 8 | t << 4);
    }

    /// Up to 127.
    fn movi(&mut self, t: u32, value: u32) {
        assert!(value < 128);
        self.rri(value, 10, 0, t);
    }

    fn add(&mut self, r: u32, s: u32, t: u32) {
        self.rrr(8, 0, r, s, t);
    }

    fn isync(&mut self) {
        self.rrr(0, 0, 2, 0, 0);
    }

    fn rsync(&mut self) {
        self.rrr(0, 0, 2, 0, 1);
    }

    /// Goes four windows further: ROTW.
    fn turn(&mut self) {
        self.rrr(4, 0, 8, 0, 4);
        self.rsync();
    }

    /// A branch when `s` is not zero, to what may be written later.
    fn bnez(&mut self, s: u32, to: u32) {
        let far = to.wrapping_sub(self.at() + 4) & 0xfff;
        self.put(far << 12 | s << 8 | 0x56);
    }

    fn bne(&mut self, s: u32, t: u32, to: u32) {
        let far = to.wrapping_sub(self.at() + 4);
        self.put((far & 0xff) << 16 | 9 << 12 | s << 8 | t << 4 | 7);
    }

    fn jump(&mut self, to: u32) {
        let far = to.wrapping_sub(self.at() + 4) & 0x3_ffff;
        self.put(far << 6 | 6);
    }
}

/// One instruction, and the state it begins in.
#[derive(Clone, Copy)]
struct Test {
    word: u32,
    fill: Fill,
    /// Where it is.
    pc: u32,
    ps: u32,
    /// `WINDOWBASE` and `WINDOWSTART`.
    base: u32,
    starts: u32,
    /// `CPENABLE`.
    enabled: u32,
    lend: u32,
    lcount: u32,
    seed: u32,
    /// What the numbers with a point keep of what is drawn, and have.
    points: Fill,
    /// What one word of the memory has more than the one before.
    step: u32,
    /// `SCOMPARE1`.
    compared: u32,
    /// `FSR`.
    told: u32,
}

impl Test {
    /// The words the program reads it from.
    fn words(&self) -> [u32; WORDS as usize] {
        let spot = u64::from(self.word) << (8 * (self.pc & 3));
        [
            spot as u32,
            (spot >> 32) as u32,
            self.pc,
            self.ps,
            self.base,
            self.starts,
            self.enabled,
            self.lend,
            self.lcount,
            self.seed,
            self.points.mask,
            self.points.base,
            self.step,
            self.compared,
            self.told,
        ]
    }
}

/// What the registers are filled with: what is kept of what is drawn, and
/// what is there beside.
#[derive(Clone, Copy, PartialEq)]
struct Fill {
    mask: u32,
    base: u32,
}

const NUMBERS: Fill = Fill { mask: !0, base: 0 };
const POINTERS: Fill = Fill {
    mask: 0xff,
    base: DATA + MIDDLE,
};
/// Two of these together are one of the others.
const HALVES: Fill = Fill {
    mask: 0x7f,
    base: DATA / 2 + MIDDLE / 2,
};
/// The two bits at the top say how many windows a return goes back.
const CODES: Fill = Fill {
    mask: 0xc000_01ff,
    base: CODE + SPOT + 0x100,
};
const JUMPS: Fill = Fill {
    mask: 0x1ff,
    base: CODE + SPOT + 0x100,
};
/// Where the vectors are. QEMU keeps the bits under those of the 1024 bytes
/// they take, and goes there.
const BASES: Fill = Fill {
    mask: 0,
    base: CODE,
};
/// A cause, which has six bits. QEMU keeps all it is given.
const CAUSES: Fill = Fill {
    mask: 0x3f,
    base: 0,
};
/// What may be done in a region: nothing that stops the program itself.
const OPEN: Fill = Fill {
    mask: !0xe,
    base: 4,
};

/// What the first word of [`BOX`] is.
const FIRST: u32 = 0x83c1_a5e7;

/// Where a word of a [`Test`] is, for the program.
const fn word(which: u32) -> u32 {
    4 * which
}

/// The program, and what it works on: what is in the memory for code, and in
/// the one for data.
fn image(tests: &[Test], fill: Fill) -> (Vec<u8>, Vec<u8>) {
    let mut w = Writer {
        bytes: vec![0; PROGRAM as usize],
        literals: Vec::new(),
    };
    w.li(0, 0x1f);
    w.wsr(230, 0);
    w.li(0, CODE);
    w.wsr(231, 0);
    w.rsync();
    let top = w.at();
    begin(&mut w, fill);
    let common = w.at();
    end(&mut w);
    w.jump(top);
    assert!(w.at() <= FIELD);
    assert!(LITERALS + 4 * w.literals.len() as u32 <= FILE);
    assert!(FILE + 4 * (SPECIALS + SPECIAL.len() as u32) <= PROGRAM);
    let mut code = w.bytes;
    code.resize(CODE_END as usize, 0);
    for (n, value) in w.literals.iter().enumerate() {
        code[LITERALS as usize + 4 * n..][..4].copy_from_slice(&value.to_le_bytes());
    }
    // The vectors. Each says which it is.
    for (n, at) in VECTORS.into_iter().enumerate() {
        let mut w = Writer {
            bytes: vec![0; at as usize],
            literals: Vec::new(),
        };
        w.wsr(215, 0);
        w.movi(0, n as u32);
        w.jump(common);
        code[at as usize..][..9].copy_from_slice(&w.bytes[at as usize..]);
    }
    let mut data = vec![0; DATA_END as usize];
    data[COUNT as usize..][..4].copy_from_slice(&(tests.len() as u32).to_le_bytes());
    let words = tests.iter().flat_map(Test::words);
    for (place, word) in data[TABLE as usize..]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(words)
    {
        *place = word.to_le_bytes();
    }
    (code, data)
}

/// Makes the state an instruction begins in, and goes to it.
fn begin(w: &mut Writer, fill: Fill) {
    w.movi(0, 1);
    w.wsr(224, 0);
    w.movi(0, 0);
    w.wsr(72, 0);
    w.rsync();
    for (n, (data, code)) in REGIONS.into_iter().enumerate() {
        w.li(1, (n as u32) << 29);
        w.movi(2, code);
        w.rrr(5, 0, 6, 1, 2);
        w.movi(2, data);
        w.rrr(5, 0, 14, 1, 2);
    }
    w.isync();
    w.li(0, DATA);
    w.l32i(1, 0, COUNTER);
    w.l32i(2, 0, COUNT);
    // Ends in a loop, once it has said so.
    let here = w.at();
    w.bne(1, 2, here + 12);
    w.li(3, SAID);
    w.s32i(3, 0, DONE);
    let here = w.at();
    w.jump(here);
    // `a2` is where the words are that say this one.
    w.li(3, 4 * WORDS);
    w.rrr(8, 2, 3, 1, 3);
    w.li(2, DATA + TABLE);
    w.add(2, 2, 3);
    w.li(3, CODE + SPOT);
    for half in 0..2 {
        w.l32i(4, 2, word(half));
        w.s32i(4, 3, 4 * half);
    }
    draw_file(w);
    for (from, count, is_point) in [(0, POINTS, false), (POINTS, 16, true)] {
        w.li(3, CODE + FILE + 4 * from);
        w.movi(5, count);
        if is_point {
            w.l32i(6, 2, word(10));
            w.l32i(7, 2, word(11));
        } else {
            w.li(6, fill.mask);
            w.li(7, fill.base);
        }
        let next = w.at();
        w.l32i(8, 3, 0);
        w.and(8, 8, 6);
        w.add(8, 8, 7);
        w.s32i(8, 3, 0);
        w.addi(3, 3, 4);
        w.addi(5, 5, !0);
        w.bnez(5, next);
    }
    // The memory.
    w.li(3, DATA + BOX);
    w.li(5, BOX_LEN / 4);
    w.li(6, FIRST);
    w.l32i(7, 2, word(12));
    let next = w.at();
    w.s32i(6, 3, 0);
    w.add(6, 6, 7);
    w.addi(3, 3, 4);
    w.addi(5, 5, !0);
    w.bnez(5, next);
    begin_special(w);
    // The registers, once nothing else is to be done with them.
    w.l32i(3, 2, word(6));
    w.wsr(224, 3);
    w.l32i(3, 2, word(4));
    w.wsr(72, 3);
    w.rsync();
    for register in 0..64 {
        w.l32r(register & 15, FILE + 4 * register);
        if register & 15 == 15 {
            w.turn();
        }
    }
    // RFI 6.
    w.rrr(0, 0, 3, 6, 1);
}

/// Fills [`FILE`] with what comes out of the seed.
fn draw_file(w: &mut Writer) {
    w.l32i(4, 2, word(9));
    w.li(3, CODE + FILE);
    w.li(5, SPECIALS + SPECIAL.len() as u32);
    let next = w.at();
    w.slli(6, 4, 13);
    w.xor(4, 4, 6);
    w.srli(6, 4, 15);
    w.srli(6, 6, 2);
    w.xor(4, 4, 6);
    w.slli(6, 4, 5);
    w.xor(4, 4, 6);
    // One in eight is none or all of the bits, and one in eight the highest.
    w.srli(7, 4, 8);
    w.rrr(2, 4, 7, 0, 7);
    w.or(6, 4, 4);
    let here = w.at();
    w.bnez(7, here + 6);
    w.rrr(3, 1, 6, 15, 6);
    w.addi(7, 7, !0);
    let here = w.at();
    w.bnez(7, here + 6);
    w.slli(6, 6, 31);
    w.s32i(6, 3, 0);
    w.addi(3, 3, 4);
    w.addi(5, 5, !0);
    w.bnez(5, next);
}

fn begin_special(w: &mut Writer) {
    for (number, value) in SET {
        w.li(3, *value);
        w.wsr(*number, 3);
    }
    for (n, (number, drawn)) in SPECIAL.iter().enumerate() {
        w.l32r(3, FILE + 4 * (SPECIALS + n as u32));
        let kept = match drawn {
            Drawn::Bits => NUMBERS,
            Drawn::Code => JUMPS,
            Drawn::Cause => CAUSES,
            // Not the bits this processor has nothing for.
            Drawn::State => Fill {
                mask: 0x7_0f3f,
                base: 0,
            },
        };
        if kept != NUMBERS {
            w.li(4, kept.mask);
            w.li(5, kept.base);
            w.and(3, 3, 4);
            w.add(3, 3, 5);
        }
        w.wsr(*number, 3);
    }
    for user in USER {
        w.l32r(3, FILE + 4 * (user - 231));
        w.rrr(15, 3, user >> 4, user & 15, 3);
    }
    w.l32i(3, 2, word(14));
    w.rrr(15, 3, 14, 9, 3);
    w.li(3, CODE + FILE + 4 * POINTS);
    for point in 0..16 {
        // LSI.
        w.put(point << 16 | 3 << 8 | point << 4 | 3);
    }
    w.li(3, CODE + SPOT + 0x40);
    w.wsr(0, 3);
    for (which, number) in [(2, 182), (3, 198), (5, 73), (7, 1), (8, 2), (13, 12)] {
        w.l32i(3, 2, word(which));
        w.wsr(number, 3);
    }
}

/// Keeps what an instruction left, and mixes it.
fn end(w: &mut Writer) {
    w.wsr(247, 0);
    w.li(0, DATA + SAVED);
    for window in 0..4 {
        for register in 1..16 {
            w.s32i(register, 0, 64 * window + 4 * register);
        }
        if window == 0 {
            for (n, number) in SEEN.iter().enumerate() {
                w.rsr(*number, 1);
                w.s32i(1, 0, 4 * (OF_SPECIAL + n as u32));
            }
            w.rsr(247, 1);
            w.s32i(1, 0, 4 * OF_VECTOR);
            w.movi(1, 1);
            w.wsr(224, 1);
            w.rsync();
            for (n, user) in (0..).zip(USER) {
                w.rrr(14, 3, 1, user >> 4, user & 15);
                w.s32i(1, 0, 4 * (OF_USER + n));
            }
            for point in 0..16 {
                // SSI.
                w.put((POINTS + point) << 16 | 4 << 12 | point << 4 | 3);
            }
            for region in 0..8 {
                w.li(2, region << 29);
                for (r, of) in [(7, 0), (15, 8)] {
                    w.rrr(5, 0, r, 2, 1);
                    w.s32i(1, 0, 4 * (OF_REGIONS + of + region));
                }
            }
        }
        w.rsr(215, 1);
        w.s32i(1, 0, 64 * window);
        w.turn();
        if window < 3 {
            w.wsr(215, 0);
            w.li(0, DATA + SAVED);
        }
    }
    w.li(4, 0x811c_9dc5);
    w.li(5, 0x0100_0193);
    for (from, len) in [(SAVED, 4 * SAVED_WORDS), (BOX, BOX_LEN)] {
        w.li(1, DATA + from);
        w.li(2, DATA + from + len);
        let next = w.at();
        w.l32i(3, 1, 0);
        w.xor(4, 4, 3);
        w.rrr(8, 2, 4, 4, 5);
        w.srli(3, 4, 15);
        w.xor(4, 4, 3);
        w.addi(1, 1, 4);
        w.bne(1, 2, next);
    }
    w.li(0, DATA);
    w.l32i(1, 0, COUNTER);
    w.li(2, DATA + RESULTS);
    w.rrr(10, 0, 2, 1, 2);
    w.s32i(4, 2, 0);
    w.addi(1, 1, 1);
    w.s32i(1, 0, COUNTER);
}

/// The memory of the program.
struct Desk {
    code: Vec<u8>,
    data: Vec<u8>,
    is_run: Vec<bool>,
    rewritten: bool,
}

impl Bus for Desk {
    fn code(&self, at: u32) -> Option<u32> {
        let from = self.code.get(at.checked_sub(CODE)? as usize..)?;
        let mut word = [0; 4];
        let len = from.len().min(4);
        word[..len].copy_from_slice(&from[..len]);
        (len > 0).then(|| u32::from_le_bytes(word))
    }

    fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        let (memory, from) = if at >= CODE {
            (&self.code, CODE)
        } else {
            (&self.data, DATA)
        };
        let at = at.checked_sub(from)? as usize;
        memory.get(at..)?.first_chunk().copied()
    }

    fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool {
        let (memory, at, is_code) = if at >= CODE {
            (&mut self.code, (at - CODE) as usize, true)
        } else {
            (&mut self.data, at.wrapping_sub(DATA) as usize, false)
        };
        if at + N > memory.len() || is_code && (at..at + N).any(|at| self.is_run[at / 64]) {
            return false;
        }
        memory[at..at + N].copy_from_slice(&bytes);
        true
    }

    fn read(&mut self, _: u32, _: u32, _: u64) -> Result<u32, Refused> {
        Err(Refused::Absent)
    }

    fn write(&mut self, at: u32, len: u32, value: u32, _: u64) -> Result<(), Refused> {
        let (at, len) = (at.wrapping_sub(CODE) as usize, len as usize);
        let place = self.code.get_mut(at..).and_then(|from| from.get_mut(..len));
        place
            .ok_or(Refused::Absent)?
            .copy_from_slice(&value.to_le_bytes()[..len]);
        self.rewritten = true;
        Ok(())
    }

    fn turned(&mut self) -> bool {
        self.rewritten
    }

    fn rewritten(&mut self) -> bool {
        self.is_run.fill(false);
        std::mem::take(&mut self.rewritten)
    }

    fn runs(&mut self, from: u32, to: u32) {
        for at in (from..to).step_by(2).chain([to - 1]) {
            let at = (at - CODE) as usize;
            if at < self.code.len() {
                self.is_run[at / 64] = true;
            }
        }
    }
}

fn words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks::<4>().0;
    words.iter().map(|w| u32::from_le_bytes(*w)).collect()
}

/// What a run left: the word of each instruction, and what was looked at
/// after the last.
struct Outcome {
    results: Vec<u32>,
    saved: Vec<u32>,
}

impl Outcome {
    fn of(data: &[u8], count: usize) -> Self {
        Self {
            results: words(&data[RESULTS as usize..][..4 * count]),
            saved: words(&data[SAVED as usize..(BOX + BOX_LEN) as usize]),
        }
    }
}

fn here(code: &[u8], data: &[u8], count: usize) -> Outcome {
    let mut desk = Desk {
        code: code.to_vec(),
        data: data.to_vec(),
        is_run: vec![false; code.len() / 64 + 1],
        rewritten: false,
    };
    let (mut cpu, mut pieces) = (Cpu::new(0xcdcd), Pieces::new());
    cpu.pc = CODE + PROGRAM;
    while desk.near(DATA + DONE) != Some(SAID.to_le_bytes()) {
        let until = cpu.cycles + 1_000_000;
        assert!(until < 2_000_000_000, "it never ends, at {:08x}", cpu.pc);
        loop {
            match pieces.run(&mut cpu, &mut desk, until) {
                Left::Turned => {}
                Left::There => break,
                left => panic!("{left:?} at {:08x}", cpu.pc),
            }
        }
    }
    Outcome::of(&desk.data, count)
}

/// The same program in QEMU, whose memory is written to a file at the end.
fn there(qemu: &Path, code: &[u8], data: &[u8], count: usize) -> Outcome {
    let folder = std::env::temp_dir().join(format!(
        "protobench-xtensa-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&folder).unwrap();
    let flash = folder.join("flash");
    let memory = folder.join("memory");
    std::fs::write(folder.join("code"), code).unwrap();
    std::fs::write(folder.join("data"), data).unwrap();
    std::fs::write(&flash, vec![0xff; 4 << 20]).unwrap();
    let mut command = Command::new(qemu.join("bin/qemu-system-xtensa"));
    command
        .arg("-L")
        .arg(qemu.join("share/qemu"))
        // What is loaded cannot be more than the memory it is told to have.
        .args(["-machine", "esp32", "-m", "4M"])
        .args(["-display", "none", "-serial", "none"])
        .args([
            "-global",
            "driver=timer.esp32.timg,property=wdt_disable,value=true",
        ])
        .args(["-monitor", "none", "-qmp", "stdio"])
        .arg("-drive")
        .arg(format!("file={},if=mtd,format=raw", flash.display()));
    for (name, at) in [("code", CODE), ("data", DATA)] {
        let file = folder.join(name);
        command.arg("-device").arg(format!(
            "loader,file={},addr={at:#x},force-raw=on",
            file.display()
        ));
    }
    let mut child = command
        .arg("-device")
        .arg(format!("loader,addr={:#x},cpu-num=0", CODE + PROGRAM))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (mut to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let mut from = BufReader::new(from).lines();
    let mut ask = |what: &str| {
        writeln!(to, "{what}").unwrap();
        // The answer, past what it tells by itself.
        from.by_ref()
            .map(Result::unwrap)
            .find(|line| line.contains("\"return\"") || line.contains("\"error\""))
            .expect("QEMU ended by itself")
    };
    ask(r#"{"execute":"qmp_capabilities"}"#);
    let mut save = |from: u32, len: u32| {
        let answer = ask(&format!(
            r#"{{"execute":"pmemsave","arguments":{{"val":{from},"size":{len},"filename":"{}"}}}}"#,
            memory.display()
        ));
        assert!(answer.contains("return"), "{answer}");
        std::fs::read(&memory).unwrap()
    };
    let begun = std::time::Instant::now();
    while save(DATA + DONE, 4) != SAID.to_le_bytes() {
        if begun.elapsed().as_secs() > 60 {
            let at = words(&save(DATA + COUNTER, 4))[0];
            child.kill().unwrap();
            panic!("it never ends in QEMU, at number {at}");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let bytes = save(DATA, TABLE);
    // Asked to end, it may do so before it answers.
    child.kill().unwrap();
    child.wait().unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    Outcome::of(&bytes, count)
}

/// What a word of [`Outcome::saved`] is.
fn name(word: usize) -> String {
    let word = word as u32;
    match word {
        0..POINTS => format!("register {word}"),
        POINTS..OF_USER => format!("f{}", word - POINTS),
        OF_USER..OF_SPECIAL => format!("user's {}", USER[(word - OF_USER) as usize]),
        OF_SPECIAL..OF_REGIONS => format!("special {}", SEEN[(word - OF_SPECIAL) as usize]),
        OF_REGIONS..OF_VECTOR => format!("region {}", word - OF_REGIONS),
        OF_VECTOR => "vector".into(),
        _ => format!("memory {:#x}", SAVED + 4 * word),
    }
}

/// Runs lists of instructions on both, a list on a processor of its own, and
/// says what differs of the first of each kind that does.
fn hold(tests: Vec<Test>) {
    let qemu = std::env::var("PROTOBENCH_QEMU").expect("the folder of QEMU");
    let qemu = Path::new(&qemu);
    let mut by_fill: Vec<(Fill, Vec<Test>)> = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for test in tests {
        *counts.entry(format!("{:?}", test.op().kind)).or_default() += 1;
        match by_fill.iter_mut().find(|list| list.0 == test.fill) {
            Some(list) => list.1.push(test),
            None => by_fill.push((test.fill, vec![test])),
        }
    }
    let lists: Vec<&[Test]> = by_fill
        .iter()
        .flat_map(|list| list.1.chunks(MOST))
        .collect();
    let both = |some: &[Test]| {
        let (code, data) = image(some, some[0].fill);
        (
            here(&code, &data, some.len()),
            there(qemu, &code, &data, some.len()),
        )
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(some) =
                    lists.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let (here, there) = both(some);
                    let differ = (0..some.len()).filter(|n| here.results[*n] != there.results[*n]);
                    wrong.lock().unwrap().extend(differ.map(|n| some[n]));
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    println!("{} compared: {counts:?}", counts.values().sum::<usize>());
    let mut told: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for test in &wrong {
        let known = told.entry(format!("{:?}", test.op().kind)).or_default();
        known.0 += 1;
        if known.1 == 3 {
            continue;
        }
        known.1 += 1;
        let (here, there) = both(&[*test]);
        println!(
            "{:06x} at {:08x}, {:?}, PS {:05x}, window {} of {:04x}, CPENABLE {:02x}, LCOUNT {}",
            test.word,
            test.pc,
            test.op(),
            test.ps,
            test.base,
            test.starts,
            test.enabled,
            test.lcount
        );
        for (n, (here, there)) in here.saved.iter().zip(&there.saved).enumerate() {
            if here != there {
                println!("  {}: {here:08x}, in QEMU {there:08x}", name(n));
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ: {told:?}", wrong.len());
}

/// Numbers that come one after the other, always the same.
struct Draw(u32);

impl Draw {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// One in so many times.
    fn once_in(&mut self, times: u32) -> bool {
        (self.next() >> 8).is_multiple_of(times)
    }

    /// An instruction, in a state that is drawn.
    fn test(&mut self, word: u32) -> Option<Test> {
        let pc = CODE + SPOT + (self.next() >> 9 & 3);
        let (op, len) = decode(word, pc);
        if !is_fair(op, pc) {
            return None;
        }
        // The other bits of PS are drawn too, but not what holds back an
        // exception for a debugger, most of the time.
        let mut ps = self.next() >> 7 & 0x3_0f20;
        if !self.once_in(8) {
            ps |= 1 << 18;
        }
        if self.once_in(8) {
            ps |= 1 << 4;
        }
        if self.once_in(4) {
            ps |= self.next() >> 11 & 15;
        }
        let base = self.next() >> 10 & 15;
        let mut starts = self.next() >> 9 & self.next() >> 5 & 0xffff;
        if !self.once_in(16) {
            starts |= 1 << base;
        }
        let enabled = if self.once_in(16) {
            self.next() >> 8 & 0xff
        } else {
            0xff
        };
        let is_swap = op.kind == Kind::S32c1i;
        // QEMU stops what it translates after one of these, and does not see
        // that a loop ends there. What a loop ends with does not matter to it:
        // after every other instruction it goes round.
        let is_seen = !(matches!(op.kind, Kind::Rsr | Kind::Wsr | Kind::Xsr)
            && matches!(op.imm, 226 | 234 | 240..=242));
        Some(Test {
            word,
            fill: fill_of(op),
            pc,
            ps,
            base,
            starts,
            enabled,
            lend: pc
                + if self.once_in(2) && is_seen {
                    len
                } else {
                    0x90
                },
            lcount: self.next() >> 8 & 3,
            seed: self.next(),
            points: match self.next() >> 8 & 7 {
                // Near one, near the smallest, near the largest, anything.
                0..=3 => Fill {
                    mask: 0x83ff_ffff,
                    base: 0x3c00_0000,
                },
                4 => Fill {
                    mask: 0x8180_000f,
                    base: 0,
                },
                5 => Fill {
                    mask: 0x80ff_ffff,
                    base: 0x7f00_0000,
                },
                _ => NUMBERS,
            },
            step: if is_swap { 0 } else { 0x0123_4567 },
            // In QEMU `UTRUNC.S` of a number under zero forgets what was told
            // before it. No other does, so it begins with nothing told.
            told: if op.kind == Kind::UtruncS {
                0
            } else {
                self.next()
            },
            compared: if is_swap && self.once_in(2) {
                FIRST
            } else {
                self.next()
            },
        })
    }

    /// Instructions with these bits, and the others drawn.
    fn some(&mut self, to: &mut Vec<Test>, count: usize, bits: u32, free: u32) {
        for _ in 0..count {
            let word = bits | self.next() >> 4 & free;
            to.extend(self.test(word));
        }
    }
}

impl Test {
    fn op(&self) -> Op {
        decode(self.word, self.pc).0
    }
}

/// What the registers have to be for an instruction to do something.
fn fill_of(op: Op) -> Fill {
    match op.kind {
        Kind::Ret | Kind::Retw => CODES,
        Kind::Jx | Kind::Callx0 | Kind::Callx => JUMPS,
        Kind::Wsr | Kind::Xsr if op.imm == 231 => BASES,
        Kind::Wsr | Kind::Xsr if op.imm == 232 => CAUSES,
        Kind::Wtlb => OPEN,
        Kind::Lsx | Kind::Ssx => HALVES,
        Kind::L8ui
        | Kind::L16ui
        | Kind::L16si
        | Kind::L32i
        | Kind::L32ai
        | Kind::L32e
        | Kind::S8i
        | Kind::S16i
        | Kind::S32i
        | Kind::S32ri
        | Kind::S32c1i
        | Kind::S32e
        | Kind::Ldinc
        | Kind::Lddec
        | Kind::Lsi
        | Kind::Lsip
        | Kind::Lsxp
        | Kind::Ssi
        | Kind::Ssip
        | Kind::Ssxp => POINTERS,
        Kind::Mac if super::op::Mac(op.imm).step().is_some() => POINTERS,
        _ => NUMBERS,
    }
}

/// Whether both can be asked.
fn is_fair(op: Op, pc: u32) -> bool {
    match op.kind {
        // It waits for ever: no interrupt comes here.
        Kind::Waiti => false,
        // `RFI 6` is what went to it, and would for ever. A level that has
        // nothing to return from ends QEMU itself.
        Kind::Rfi => matches!(op.imm, 2..=5 | 7),
        // One that goes into itself may never end.
        Kind::J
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
        | Kind::Call0
        | Kind::Call => op.imm.abs_diff(pc) > 2,
        // A step of a division, a real one here. It does nothing in QEMU,
        // whose division is done in `MKDADJ.S`: see `float.rs`.
        Kind::MaddnS => false,
        // The guesses are no instructions in QEMU. The chip has them: they
        // are in its `core-isa.h`, and the assembler writes them.
        Kind::Recip0S | Kind::Rsqrt0S => false,
        // Not simulated here, and refused.
        Kind::Simcall | Kind::Wide | Kind::Port => false,
        // The second three are not there in QEMU: see [`USER`].
        Kind::Rur | Kind::Wur if matches!(op.imm, 230 | 234..=236) => false,
        // The time, which is not the same in both.
        Kind::Rsr | Kind::Xsr if op.imm == 234 => false,
        // It stops for a debugger after so many instructions, which is only
        // kept here.
        Kind::Wsr | Kind::Xsr if op.imm == 237 => false,
        _ => true,
    }
}

/// What all is drawn from: `PROTOBENCH_SEED`, if there is one, draws others.
fn seed() -> u32 {
    let seed = std::env::var("PROTOBENCH_SEED").map(|seed| seed.parse().unwrap());
    seed.unwrap_or(0x2545_f491)
}

#[test]
#[ignore = "needs Espressif's QEMU, in PROTOBENCH_QEMU"]
fn short_instructions_do_what_they_do_in_qemu() {
    let mut draw = Draw(seed());
    let all = (0..0x1_0000).filter(|word| word & 15 >= 8);
    hold(all.filter_map(|word| draw.test(word)).collect());
}

/// The fields of three registers.
const RST: u32 = 0xfff0;

#[test]
#[ignore = "needs Espressif's QEMU, in PROTOBENCH_QEMU"]
fn long_instructions_do_what_they_do_in_qemu() {
    let (mut draw, mut all) = (Draw(seed()), Vec::new());
    for group in 0..0x100_u32 {
        let count = match group & 15 {
            // Those with a point.
            10 => 400,
            0..=5 | 8 | 9 | 11 => 100,
            // None are there.
            _ => 10,
        };
        draw.some(&mut all, count, group << 16, RST);
    }
    // Those that have fields for more of what they are.
    for word in 0..0x1000 {
        for group in [0x00, 0x40, 0x50] {
            all.extend(draw.test(group << 16 | word << 4));
        }
    }
    for t in 0..16 {
        draw.some(&mut all, 150, 0x00fa_0000 | t << 4, 0xff00);
    }
    for special in 0..256 {
        for way in [0x03, 0x13, 0x61] {
            draw.some(&mut all, 12, way << 16 | special << 8, 0xf0);
        }
        draw.some(&mut all, 2, 0xe3 << 16 | (special << 4), 0xf000);
        draw.some(&mut all, 2, 0xf3 << 16 | special << 8, 0xf0);
    }
    for user in USER {
        draw.some(&mut all, 50, 0xe3 << 16 | (user << 4), 0xf000);
        draw.some(&mut all, 50, 0xf3 << 16 | user << 8, 0xf0);
    }
    // Those with few that are alike: the bits they always have, and the others.
    for (bits, free) in [
        (0x0000_0080, 0x0f00), // RET, RETW, JX, CALLX0 to CALLX12
        (0x0000_0090, 0x0f00),
        (0x0000_00a0, 0x0f00),
        (0x0000_00c0, 0x0f30),
        (0x0000_3000, 0), // RFE, RFDE, RFWO, RFWU, RFI
        (0x0000_3200, 0),
        (0x0000_3400, 0),
        (0x0000_3500, 0),
        (0x0000_3010, 0x0f00),
        (0x0000_5000, 0),      // SYSCALL
        (0x0040_0000, 0x3ff0), // SSR, SSL, SSA8L, SSA8B
        (0x0040_4000, 0x0f10), // SSAI
        (0x0040_8000, 0x00f0), // ROTW
        (0x0060_0000, 0xf1f0), // NEG, ABS
        (0x0091_0000, 0xf0f0), // SRL
        (0x00a1_0000, 0xff00), // SLL
        (0x00b1_0000, 0xf0f0), // SRA
        (0x0080_0004, 0x3f00), // LDINC, LDDEC
        (0x0090_0004, 0x3f00),
        (0x0000_0076, 0x00ff_1f00), // BF, BT
        (0x0000_8076, 0x00ff_0f00), // LOOP, LOOPNEZ, LOOPGTZ
        (0x0000_9076, 0x00ff_0f00),
        (0x0000_a076, 0x00ff_0f00),
        (0x0000_0036, 0x003f_f300), // ENTRY
    ] {
        draw.some(&mut all, 200, bits, free);
    }
    // L32R, of the program itself.
    for _ in 0..500 {
        let words = 0x900 + draw.next() % 0xe00;
        draw.some(&mut all, 1, (words.wrapping_neg() & 0xffff) << 8 | 1, 0xf0);
    }
    for r in 0..16 {
        draw.some(&mut all, 300, r << 12 | 2, 0x00ff_0ff0);
        draw.some(&mut all, 120, r << 12 | 3, 0x00ff_0ff0);
        draw.some(&mut all, 300, r << 12 | 7, 0x00ff_0ff0);
    }
    for group in 0..0x100 {
        // Most of these have fields that have to be zeros.
        draw.some(&mut all, 40, group << 16 | 4, 0x7f40);
        draw.some(&mut all, 4, group << 16 | 4, RST);
    }
    for _ in 0..1_000 {
        let far = (draw.next() % 0x1f0).wrapping_sub(0xf8) & 0x3_ffff;
        draw.some(&mut all, 1, far << 6 | 5, 0x30);
        let far = (draw.next() % 0x3000).wrapping_sub(0x1800) & 0x3_ffff;
        draw.some(&mut all, 1, far << 6 | 6, 0);
    }
    for t in (0..16).filter(|t| t & 3 != 0) {
        draw.some(&mut all, 300, t << 4 | 6, 0x00ff_ff00);
        draw.some(&mut all, 80, 0x76 | t << 12, 0x00ff_0f00);
    }
    hold(all);
}
