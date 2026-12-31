//! Every instruction, held to what Espressif's QEMU does with it.
//!
//! One program runs on both. It writes an instruction in the middle of a field
//! of breakpoints, fills the registers, jumps on it, and waits for the trap
//! that ends it. What all the registers, a piece of memory and the trap are
//! then is mixed into a word, one for each instruction. The words have to be
//! the same.
//!
//! The 16-bit instructions are all there are. Those of 32 bits are drawn, a
//! number of them for every operation. Set `PROTOBENCH_QEMU` to the folder of
//! Espressif's QEMU for RISC-V.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    path::Path,
    process::{Command, Stdio},
};

use super::{Bus, Cpu, Kind, Left, Pieces, Refused};

/// Where things are, in the memory both have.
const CODE: u32 = 0x4038_0000;
const DATA: u32 = 0x3fc8_0000;
const HANDLER: u32 = 0x400;
const FIELD: u32 = 0x1000;
const SPOT: u32 = 0x3000;
const VARIABLES: u32 = 0x5000;
const FILE: u32 = 0x5100;
const SAVED: u32 = 0x5200;
const BOX: u32 = 0x6000;
const MIDDLE: u32 = BOX + 0x800;
const BOX_LEN: u32 = 0x1200;
const TABLE: u32 = 0x8000;
const RESULTS: u32 = 0x3_0000;
const END: u32 = 0x5_8000;
/// The most instructions a run has.
const MOST: usize = 40_000;

const ZERO: u32 = 0;
const SP: u32 = 2;
const S0: u32 = 8;
const S1: u32 = 9;
const T: [u32; 7] = [5, 6, 7, 28, 29, 30, 31];

/// Writes a program, word by word.
#[derive(Default)]
struct Writer(Vec<u32>);

impl Writer {
    fn at(&self) -> u32 {
        4 * u32::try_from(self.0.len()).unwrap()
    }

    fn i(&mut self, opcode: u32, function: u32, rd: u32, rs: u32, imm: u32) {
        self.0
            .push((imm & 0xfff) << 20 | rs << 15 | function << 12 | rd << 7 | opcode);
    }

    fn r(&mut self, function: u32, more: u32, rd: u32, a: u32, b: u32) {
        self.0
            .push(more << 25 | b << 20 | a << 15 | function << 12 | rd << 7 | 0x33);
    }

    fn addi(&mut self, rd: u32, rs: u32, imm: u32) {
        self.i(0x13, 0, rd, rs, imm);
    }

    fn lw(&mut self, rd: u32, rs: u32, imm: u32) {
        self.i(0x03, 2, rd, rs, imm);
    }

    fn sw(&mut self, from: u32, rs: u32, imm: u32) {
        self.0.push(
            (imm >> 5 & 0x7f) << 25 | from << 20 | rs << 15 | 2 << 12 | (imm & 31) << 7 | 0x23,
        );
    }

    fn li(&mut self, rd: u32, value: u32) {
        let high = value.wrapping_add(0x800) & 0xffff_f000;
        self.0.push(high | rd << 7 | 0x37);
        self.addi(rd, rd, value.wrapping_sub(high));
    }

    /// A branch to `to`, which may be written later.
    fn branch(&mut self, function: u32, a: u32, b: u32, to: u32) {
        let o = to.wrapping_sub(self.at());
        self.0.push(
            (o >> 12 & 1) << 31
                | (o >> 5 & 0x3f) << 25
                | b << 20
                | a << 15
                | function << 12
                | (o >> 1 & 15) << 8
                | (o >> 11 & 1) << 7
                | 0x63,
        );
    }

    fn jump(&mut self, to: u32) {
        let o = to.wrapping_sub(self.at());
        self.0.push(
            (o >> 20 & 1) << 31
                | (o >> 1 & 0x3ff) << 21
                | (o >> 11 & 1) << 20
                | (o >> 12 & 0xff) << 12
                | 0x6f,
        );
    }
}

/// What the registers are filled with.
#[derive(Clone, Copy)]
struct Fill {
    mask: u32,
    base: u32,
}

const NUMBERS: Fill = Fill { mask: !0, base: 0 };
const POINTERS: Fill = Fill {
    mask: 0xff,
    base: DATA + MIDDLE,
};
const CODES: Fill = Fill {
    mask: 0x1ff,
    base: CODE + SPOT + 0x100,
};

const BNE: u32 = 1;
const BEQ: u32 = 0;
const CSRRW: u32 = 1;
const CSRRS: u32 = 2;
const SCRATCH: u32 = 0x340;

/// The program, and what it works on.
fn image(encodings: &[u32], fill: Fill) -> Vec<u8> {
    let [t0, t1, t2, t3, t4, t5, t6] = T;
    let mut w = Writer::default();
    w.li(t0, CODE + HANDLER);
    w.i(0x73, CSRRW, ZERO, t0, 0x305);
    w.li(t0, DATA + SAVED);
    w.i(0x73, CSRRW, ZERO, t0, SCRATCH);
    let again = w.at();
    w.li(S0, DATA + VARIABLES);
    w.lw(S1, S0, 0);
    w.lw(t0, S0, 4);
    // Ends in a loop, once it has said so.
    let here = w.at();
    w.branch(BNE, S1, t0, here + 20);
    w.li(t1, 0x600d);
    w.sw(t1, S0, 28);
    w.jump(here + 16);
    // The instruction.
    w.li(t0, DATA + TABLE);
    w.i(0x13, 1, t1, S1, 2);
    w.r(0, 0, t0, t0, t1);
    w.lw(t0, t0, 0);
    w.li(t1, DATA + SPOT);
    w.sw(t0, t1, 0);
    // The registers.
    w.lw(t0, S0, 8);
    w.lw(t1, S0, 12);
    w.lw(t2, S0, 16);
    w.li(t3, DATA + FILE);
    w.addi(t4, t3, 124);
    let next = w.at();
    for (function, more, by) in [(1, 0, 13), (5, 0, 17), (1, 0, 5)] {
        w.i(0x13, function, t5, t0, more << 5 | by);
        w.r(4, 0, t0, t0, t5);
    }
    // One in eight is none or all of the bits, and one in eight the highest.
    w.i(0x13, 5, t6, t0, 8);
    w.i(0x13, 7, t6, t6, 7);
    w.addi(t5, t0, 0);
    let here = w.at();
    w.branch(BNE, t6, ZERO, here + 8);
    w.i(0x13, 5, t5, t5, 0x400 | 31);
    w.addi(t6, t6, !0);
    let here = w.at();
    w.branch(BNE, t6, ZERO, here + 8);
    w.i(0x13, 1, t5, t5, 31);
    w.r(7, 0, t5, t5, t1);
    w.r(0, 0, t5, t5, t2);
    w.sw(t5, t3, 0);
    w.addi(t3, t3, 4);
    w.branch(BNE, t3, t4, next);
    w.sw(t0, S0, 8);
    w.0.push(0x0000_100f); // fence.i
    w.li(t6, DATA + FILE);
    for register in 1..32 {
        w.lw(register, t6, 4 * (register - 1));
    }
    w.jump(SPOT);
    assert!(w.at() <= HANDLER);
    w.0.resize(HANDLER as usize / 4, 0x9002_9002);
    // The trap.
    w.i(0x73, CSRRW, SP, SP, SCRATCH);
    for register in (1..32).filter(|register| *register != SP) {
        w.sw(register, SP, 4 * register);
    }
    w.i(0x73, CSRRW, t0, SP, SCRATCH);
    w.sw(t0, SP, 4 * SP);
    w.i(0x73, CSRRS, t0, ZERO, 0x342);
    w.i(0x73, CSRRS, t1, ZERO, 0x341);
    w.sw(t0, SP, 0);
    w.sw(t1, SP, 128);
    // The two mix what the trap says beside with other things for the rest.
    w.i(0x73, CSRRS, t1, ZERO, 0x343);
    w.addi(t2, ZERO, 5);
    let here = w.at();
    w.branch(BEQ, t0, t2, here + 16);
    w.addi(t2, ZERO, 7);
    w.branch(BEQ, t0, t2, here + 16);
    w.addi(t1, ZERO, 0);
    w.sw(t1, SP, 132);
    w.li(t0, 0x811c_9dc5);
    w.li(t3, 0x0100_0193);
    for (from, len) in [(SAVED, 136), (BOX, BOX_LEN)] {
        w.li(t1, DATA + from);
        w.li(t2, DATA + from + len);
        let next = w.at();
        w.lw(t4, t1, 0);
        w.r(4, 0, t0, t0, t4);
        w.r(0, 1, t0, t0, t3);
        w.i(0x13, 5, t4, t0, 15);
        w.r(4, 0, t0, t0, t4);
        w.addi(t1, t1, 4);
        w.branch(BNE, t1, t2, next);
    }
    w.li(S0, DATA + VARIABLES);
    w.lw(S1, S0, 0);
    w.li(t1, DATA + RESULTS);
    w.i(0x13, 1, t2, S1, 2);
    w.r(0, 0, t1, t1, t2);
    w.sw(t0, t1, 0);
    w.addi(S1, S1, 1);
    w.sw(S1, S0, 0);
    w.jump(again);
    assert!(w.at() <= FIELD);
    let mut bytes = Vec::new();
    for word in &w.0 {
        bytes.extend(word.to_le_bytes());
    }
    while bytes.len() < VARIABLES as usize {
        bytes.extend(0x9002_u16.to_le_bytes());
    }
    bytes.resize(END as usize, 0);
    let mut put = |at: u32, word: u32| {
        bytes[at as usize..][..4].copy_from_slice(&word.to_le_bytes());
    };
    let count = u32::try_from(encodings.len()).unwrap();
    for (n, word) in [0, count, 0x1234_5679, fill.mask, fill.base]
        .into_iter()
        .enumerate()
    {
        put(VARIABLES + 4 * n as u32, word);
    }
    for (n, encoding) in encodings.iter().enumerate() {
        put(TABLE + 4 * n as u32, *encoding);
    }
    bytes
}

/// The memory of the program, which is at both addresses.
struct Desk {
    memory: Vec<u8>,
    is_run: Vec<bool>,
    rewritten: bool,
}

impl Desk {
    fn place(at: u32) -> usize {
        at.wrapping_sub(if at >= CODE { CODE } else { DATA }) as usize
    }
}

impl Bus for Desk {
    fn code(&self, at: u32) -> Option<u32> {
        (at >= CODE).then(|| self.near(at).map(u32::from_le_bytes))?
    }

    fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        self.memory.get(Self::place(at)..)?.first_chunk().copied()
    }

    fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool {
        let at = Self::place(at);
        if at + N > self.memory.len() || self.is_run[at / 64] || self.is_run[(at + N - 1) / 64] {
            return false;
        }
        self.memory[at..at + N].copy_from_slice(&bytes);
        true
    }

    fn read(&mut self, _: u32, _: u32, _: u64) -> Result<u32, Refused> {
        Err(Refused::Absent)
    }

    fn write(&mut self, at: u32, len: u32, value: u32, _: u64) -> Result<(), Refused> {
        let (at, len) = (Self::place(at), len as usize);
        let place = self.memory.get_mut(at..at + len).ok_or(Refused::Absent)?;
        place.copy_from_slice(&value.to_le_bytes()[..len]);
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
        for at in (from..to).step_by(2) {
            self.is_run[Self::place(at) / 64] = true;
        }
    }
}

fn results(memory: &[u8], count: usize) -> Vec<u32> {
    let words = memory[RESULTS as usize..].as_chunks::<4>().0;
    words[..count]
        .iter()
        .map(|w| u32::from_le_bytes(*w))
        .collect()
}

fn here(image: &[u8], count: usize) -> Vec<u32> {
    let mut desk = Desk {
        memory: image.to_vec(),
        is_run: vec![false; image.len() / 64 + 1],
        rewritten: false,
    };
    let (mut cpu, mut pieces) = (Cpu::new(CODE), Pieces::new());
    let is_done = |desk: &Desk| desk.near(DATA + VARIABLES + 28) == Some(0x600d_u32.to_le_bytes());
    while !is_done(&desk) {
        let until = cpu.cycles + 1_000_000;
        assert!(until < 2_000_000_000, "it never ends");
        while pieces.run(&mut cpu, &mut desk, until) == Left::Turned {}
    }
    results(&desk.memory, count)
}

/// The same program in QEMU, whose memory is written to a file at the end.
fn there(qemu: &Path, image: &[u8], count: usize) -> Vec<u32> {
    let folder = std::env::temp_dir().join(format!(
        "protobench-riscv-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&folder).unwrap();
    let (program, flash) = (folder.join("program"), folder.join("flash"));
    let memory = folder.join("memory");
    std::fs::write(&program, image).unwrap();
    std::fs::write(&flash, vec![0xff; 4 << 20]).unwrap();
    let mut child = Command::new(qemu.join("bin/qemu-system-riscv32"))
        .arg("-L")
        .arg(qemu.join("share/qemu"))
        .args(["-machine", "esp32c3", "-display", "none", "-serial", "none"])
        .args([
            "-global",
            "driver=timer.esp32c3.timg,property=wdt_disable,value=true",
        ])
        .args(["-monitor", "none", "-qmp", "stdio"])
        .arg("-drive")
        .arg(format!("file={},if=mtd,format=raw", flash.display()))
        .arg("-device")
        .arg(format!(
            "loader,file={},addr={CODE:#x},force-raw=on",
            program.display()
        ))
        .arg("-device")
        .arg(format!("loader,addr={CODE:#x},cpu-num=0"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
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
            .unwrap()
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
    while save(DATA + VARIABLES + 28, 4) != 0x600d_u32.to_le_bytes() {
        assert!(begun.elapsed().as_secs() < 100, "it never ends in QEMU");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let bytes = save(DATA, END);
    ask(r#"{"execute":"quit"}"#);
    child.wait().unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    results(&bytes, count)
}

/// Whether both can be asked: not where it goes to itself for ever, and not
/// for the instructions on bits (Zba, Zbb, Zbs) and the atomic ones (A), which
/// that processor of QEMU has and the chip has not.
fn is_fair(word: u32) -> bool {
    let (op, _) = super::decode(word, CODE + SPOT);
    let is_loop = match op.kind {
        Kind::Jal | Kind::Beq | Kind::Bne | Kind::Blt | Kind::Bge | Kind::Bltu | Kind::Bgeu => {
            op.imm == CODE + SPOT
        }
        _ => false,
    };
    !is_loop && !(op.kind == Kind::Illegal && matches!(word & 0x7f, 0x13 | 0x2f | 0x33))
}

fn hold(encodings: &[u32], fill: Fill) {
    let qemu = std::env::var("PROTOBENCH_QEMU").expect("the folder of QEMU");
    let encodings: Vec<u32> = encodings.iter().copied().filter(|w| is_fair(*w)).collect();
    for some in encodings.chunks(MOST) {
        let image = image(some, fill);
        let (here, there) = (
            here(&image, some.len()),
            there(Path::new(&qemu), &image, some.len()),
        );
        // What is in the memory goes on to the next: the first is the one.
        if let Some(n) = (0..some.len()).find(|n| here[*n] != there[*n]) {
            let (op, _) = super::decode(some[n], CODE + SPOT);
            panic!("number {n}, {:08x}, {op:?}", some[n]);
        }
    }
}

/// Each list on its own processors, side by side.
fn hold_all(lists: [(Vec<u32>, Fill); 3]) {
    std::thread::scope(|scope| {
        for (encodings, fill) in &lists {
            scope.spawn(|| hold(encodings, *fill));
        }
    });
}

/// The three kinds of 16-bit instructions, by what their registers have to be.
fn short(what: fn(u32) -> bool) -> Vec<u32> {
    (0..0x1_0000)
        .filter(|word| word & 3 != 3 && what(*word))
        .map(|word| 0x9002 << 16 | word)
        .collect()
}

/// One that goes where a register says.
const fn goes(word: u32) -> bool {
    word & 0xe003 == 0x8002 && word >> 2 & 31 == 0
}

/// One that loads or writes.
const fn loads(word: u32) -> bool {
    matches!(word & 3, 0 | 2) && !matches!(word >> 13, 0 | 4)
}

#[test]
#[ignore = "needs Espressif's QEMU, in PROTOBENCH_QEMU"]
fn short_instructions_do_what_they_do_in_qemu() {
    hold_all([
        (short(|word| !goes(word) && !loads(word)), NUMBERS),
        (short(loads), POINTERS),
        (short(goes), CODES),
    ]);
}

/// Instructions with these bits, and the others drawn.
fn draw(all: &mut Vec<u32>, seed: &mut u32, count: usize, bits: u32, free: u32) {
    for _ in 0..count {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        all.push(bits | *seed & free);
    }
}

const REGISTERS: u32 = 31 << 20 | 31 << 15 | 31 << 7;

#[test]
#[ignore = "needs Espressif's QEMU, in PROTOBENCH_QEMU"]
fn long_instructions_do_what_they_do_in_qemu() {
    let (mut numbers, mut pointers, mut codes) = (Vec::new(), Vec::new(), Vec::new());
    let mut seed = 0x2545_f491;
    for function in 0..8 {
        let function = function << 12;
        for more in [0, 0x20, 1] {
            draw(
                &mut numbers,
                &mut seed,
                1_000,
                more << 25 | function | 0x33,
                REGISTERS,
            );
            // The immediate ones, whose shifts are not all there.
            draw(
                &mut numbers,
                &mut seed,
                500,
                more << 25 | function | 0x13,
                REGISTERS,
            );
        }
        draw(
            &mut numbers,
            &mut seed,
            1_000,
            function | 0x13,
            0xfff0_0000 | REGISTERS,
        );
        draw(
            &mut numbers,
            &mut seed,
            1_000,
            function | 0x63,
            0xfe00_0000 | REGISTERS,
        );
        draw(
            &mut pointers,
            &mut seed,
            1_000,
            function | 0x03,
            0xfff0_0000 | REGISTERS,
        );
        draw(
            &mut pointers,
            &mut seed,
            1_000,
            function | 0x23,
            0xfe00_0000 | REGISTERS,
        );
        draw(
            &mut codes,
            &mut seed,
            500,
            function | 0x67,
            0x7ff0_0000 | REGISTERS,
        );
    }
    for opcode in [0x37, 0x17] {
        draw(&mut numbers, &mut seed, 1_000, opcode, !0x7f);
    }
    draw(&mut numbers, &mut seed, 1_000, 0x6f, 0x7e00_0000 | 31 << 7);
    // Operations this processor does not have.
    for opcode in (3..0x80).step_by(4) {
        let is_there = matches!(
            opcode,
            0x03 | 0x0f | 0x13 | 0x17 | 0x23 | 0x33 | 0x37 | 0x63 | 0x67 | 0x6f | 0x73
        );
        if !is_there {
            draw(&mut numbers, &mut seed, 50, opcode, !0x7f);
        }
    }
    hold_all([(numbers, NUMBERS), (pointers, POINTERS), (codes, CODES)]);
}
