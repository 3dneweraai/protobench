use super::{Cpu, Pieces};
use crate::riscv::{Bus, Left, Refused};

/// 64 KB of memory at 0x40000000, a port at 0x60000000 that says the cycle it
/// was read at, and turns what is around when written, and one at 0x60000008
/// that keeps a word.
struct Desk {
    memory: Vec<u8>,
    wrote: Vec<(u32, u64)>,
    kept: u32,
    is_turned: bool,
    /// Whether every access to a port is put off once, and those that were:
    /// the cycle, and whether it writes.
    is_shy: bool,
    put_off: Vec<(u64, bool)>,
}

const BASE: u32 = 0x4000_0000;
/// The programs, where [`CODE`] has them.
const COUNTS: u32 = BASE + 0x400;
const ALARM: u32 = BASE + 0x440;
const CALLS: u32 = BASE + 0x480;
const REFUSED: u32 = BASE + 0x4c0;
const HOST: u32 = BASE + 0x4e0;
const SHARES: u32 = BASE + 0x500;
/// A place of the memory they work on.
const PLACE: u32 = BASE + 0x8000;
/// Where the calls keep what they have.
const STACK: u32 = PLACE + 0x4000;
const PS: u32 = 230;
/// The windows are in use, and interrupts are let in.
const RUNS: u32 = 1 << 18;

/// What is run, and where in the memory. The first three are vectors: those
/// that put four windows away and bring them back, and that of a fault, which
/// here is an alarm and nothing else.
const CODE: [(usize, u32); 81] = [
    (0x080, 0x49_c900), // s32e a0, a9, -16
    (0x083, 0x09_d100), // l32e a0, a1, -12
    (0x086, 0x49_d910), // s32e a1, a9, -12
    (0x089, 0x49_e920), // s32e a2, a9, -8
    (0x08c, 0x49_f930), // s32e a3, a9, -4
    (0x08f, 0x49_8040), // s32e a4, a0, -32
    (0x092, 0x49_9050), // s32e a5, a0, -28
    (0x095, 0x49_a060), // s32e a6, a0, -24
    (0x098, 0x49_b070), // s32e a7, a0, -20
    (0x09b, 0x00_3400), // rfwo
    (0x0c0, 0x09_c900), // l32e a0, a9, -16
    (0x0c3, 0x09_d910), // l32e a1, a9, -12
    (0x0c6, 0x09_e920), // l32e a2, a9, -8
    (0x0c9, 0x09_d170), // l32e a7, a1, -12
    (0x0cc, 0x09_f930), // l32e a3, a9, -4
    (0x0cf, 0x09_8740), // l32e a4, a7, -32
    (0x0d2, 0x09_9750), // l32e a5, a7, -28
    (0x0d5, 0x09_a760), // l32e a6, a7, -24
    (0x0d8, 0x09_b770), // l32e a7, a7, -20
    (0x0db, 0x00_3500), // rfwu
    (0x300, 0x03_ea70), // rsr.ccount a7
    (0x303, 0x02_6172), // s32i a7, a1, 8
    (0x306, 0x225a),    // add.n a2, a2, a5
    (0x308, 0x13_f020), // wsr.ccompare0 a2
    (0x30b, 0x00_3000), // rfe
    (0x400, 0xff_0001), // l32r a0, 0x40000000
    (0x403, 0xff_0011), // l32r a1, 0x40000004
    (0x406, 0x550c),    // movi.n a5, 5
    (0x408, 0x08_8576), // loop a5, 0x40000414
    (0x40b, 0x0128),    // l32i.n a2, a1, 0
    (0x40d, 0x221b),    // addi.n a2, a2, 1
    (0x40f, 0x82_3220), // mull a3, a2, a2
    (0x412, 0x0129),    // s32i.n a2, a1, 0
    (0x414, 0x0048),    // l32i.n a4, a0, 0
    (0x416, 0x1149),    // s32i.n a4, a1, 4
    (0x418, 0x0039),    // s32i.n a3, a0, 0
    (0x41a, 0xff_fa06), // j 0x40000406
    (0x440, 0x13_f020), // wsr.ccompare0 a2
    (0x443, 0x40_a032), // movi a3, 64
    (0x446, 0x13_e430), // wsr.intenable a3
    (0x449, 0x00_2010), // rsync
    (0x44c, 0x00_6040), // rsil a4, 0
    (0x44f, 0x661b),    // addi.n a6, a6, 1
    (0x451, 0xff_fe86), // j 0x4000044f
    (0x480, 0x28_a0a2), // movi a10, 40
    (0x483, 0x00_00a5), // call8 0x4000048c
    (0x486, 0x00_7000), // waiti 0
    (0x48c, 0x00_4136), // entry a1, 32
    (0x48f, 0x528c),    // beqz.n a2, 0x40000498
    (0x491, 0xa20b),    // addi.n a10, a2, -1
    (0x493, 0xff_ffa5), // call8 0x4000048c
    (0x496, 0x22aa),    // add.n a2, a2, a10
    (0x498, 0xf01d),    // retw.n
    (0x4c0, 0xfe_d021), // l32r a2, 0x40000000
    (0x4c3, 0x01_2232), // l32i a3, a2, 4
    (0x4e0, 0x750c),    // movi.n a5, 7
    (0x4e2, 0x00_5100), // simcall
    (0x500, 0xfe_c001), // l32r a0, 0x40000000
    (0x503, 0x350c),    // movi.n a5, 3
    (0x505, 0x07_8576), // loop a5, 0x40000510
    (0x508, 0x02_2022), // l32i a2, a0, 8
    (0x50b, 0x221b),    // addi.n a2, a2, 1
    (0x50d, 0x02_6022), // s32i a2, a0, 8
    (0x510, 0x07_8576), // loop a5, 0x4000051b
    (0x513, 0x00_6022), // s32i a2, a0, 0
    (0x516, 0x332a),    // add.n a3, a3, a2
    (0x518, 0x00_2022), // l32i a2, a0, 0
    (0x51b, 0x07_8576), // loop a5, 0x40000526
    (0x51e, 0x221b),    // addi.n a2, a2, 1
    (0x520, 0x02_f022), // s32ri a2, a0, 8
    (0x523, 0x00_b042), // l32ai a4, a0, 0
    (0x526, 0x07_8576), // loop a5, 0x40000531
    (0x529, 0x334a),    // add.n a3, a3, a4
    (0x52b, 0x02_b042), // l32ai a4, a0, 8
    (0x52e, 0x00_f032), // s32ri a3, a0, 0
    (0x531, 0x02_2022), // l32i a2, a0, 8
    (0x534, 0x13_0c20), // wsr.scompare1 a2
    (0x537, 0x05_8576), // loop a5, 0x40000540
    (0x53a, 0x01_c262), // addi a6, a2, 1
    (0x53d, 0x02_e062), // s32c1i a6, a0, 8
    (0x540, 0xff_efc6), // j 0x40000503
];

impl Desk {
    fn new() -> Self {
        let mut memory = vec![0; 0x1_0000];
        memory[..4].copy_from_slice(&0x6000_0000_u32.to_le_bytes());
        memory[4..8].copy_from_slice(&PLACE.to_le_bytes());
        // Where the first window of the calls would go to memory.
        let caller = STACK as usize - BASE as usize - 12;
        memory[caller..caller + 4].copy_from_slice(&(STACK + 0x100).to_le_bytes());
        // One of two bytes has the next one written over its third.
        for (at, word) in CODE {
            memory[at..at + 3].copy_from_slice(&word.to_le_bytes()[..3]);
        }
        Self {
            memory,
            wrote: Vec::new(),
            kept: 0,
            is_turned: false,
            is_shy: false,
            put_off: Vec::new(),
        }
    }

    /// Puts off what was not put off yet.
    fn puts_off(&mut self, cycle: u64, writes: bool) -> Result<(), Refused> {
        if !self.is_shy || self.put_off.contains(&(cycle, writes)) {
            return Ok(());
        }
        self.put_off.push((cycle, writes));
        Err(Refused::Later)
    }

    fn word(&self, at: u32) -> u32 {
        self.near(at).map(u32::from_le_bytes).unwrap()
    }
}

impl Bus for Desk {
    fn code(&self, at: u32) -> Option<u32> {
        self.near(at).map(u32::from_le_bytes)
    }

    fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        let at = at.wrapping_sub(BASE) as usize;
        self.memory.get(at..)?.first_chunk().copied()
    }

    fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool {
        let at = at.wrapping_sub(BASE) as usize;
        let Some(place) = self.memory.get_mut(at..).and_then(<[u8]>::first_chunk_mut) else {
            return false;
        };
        *place = bytes;
        true
    }

    fn read(&mut self, at: u32, _: u32, cycle: u64) -> Result<u32, Refused> {
        self.puts_off(cycle, false)?;
        match at {
            0x6000_0008 => Ok(self.kept),
            0x6000_0000 => Ok(u32::try_from(cycle).unwrap()),
            0x6000_0004 => Err(Refused::Unsupported("the port beside".into())),
            _ => Err(Refused::Absent),
        }
    }

    fn write(&mut self, at: u32, _: u32, value: u32, cycle: u64) -> Result<(), Refused> {
        self.puts_off(cycle, true)?;
        match at {
            0x6000_0000 => {}
            0x6000_0008 => self.kept = value,
            _ => return Err(Refused::Absent),
        }
        self.wrote.push((value, cycle));
        self.is_turned = true;
        Ok(())
    }

    fn turned(&mut self) -> bool {
        std::mem::take(&mut self.is_turned)
    }

    fn rewritten(&mut self) -> bool {
        false
    }

    fn runs(&mut self, _: u32, _: u32) {}
}

/// A processor that is about to run a program.
fn at(pc: u32) -> Cpu {
    let mut cpu = Cpu::new(0xcdcd);
    cpu.write_special(PS, RUNS, 0);
    cpu.pc = pc;
    cpu.set_register(1, PLACE);
    cpu
}

/// Runs to `end`, never asking for more than `slice` cycles at a time.
fn run(cpu: Cpu, slice: u64, end: u64) -> (Desk, Cpu, Left) {
    run_on(Desk::new(), cpu, slice, end)
}

fn run_on(mut desk: Desk, mut cpu: Cpu, slice: u64, end: u64) -> (Desk, Cpu, Left) {
    let mut pieces = Pieces::new();
    let mut until = 0;
    loop {
        until = (until + slice).min(end);
        loop {
            match pieces.run(&mut cpu, &mut desk, until) {
                Left::Turned => {}
                Left::There if until < end => break,
                left => return (desk, cpu, left),
            }
        }
    }
}

/// The same program cut in many ways, held to what it does whole.
fn cut(cpu: &Cpu, end: u64) -> (Desk, Cpu) {
    let (whole, last, left) = run(cpu.clone(), u64::MAX, end);
    for slice in [1, 2, 3, 7, 64, 1_009] {
        let (desk, other, way) = run(cpu.clone(), slice, end);
        assert_eq!(way, left, "cut in {slice}");
        assert!(desk.wrote == whole.wrote, "cut in {slice}");
        assert!(desk.memory == whole.memory, "cut in {slice}");
        assert!(other.bytes() == last.bytes(), "cut in {slice}");
    }
    (whole, last)
}

#[test]
fn how_a_run_is_cut_changes_nothing() {
    let (whole, _) = cut(&at(COUNTS), 20_000);
    assert!(whole.wrote.len() > 500);
}

#[test]
fn a_loop_goes_round_as_often_as_it_says() {
    let (whole, cpu) = cut(&at(COUNTS), 20_000);
    // Five times between two writes, each with one more.
    for (n, (value, _)) in (1..).zip(&whole.wrote) {
        assert_eq!(*value, (5 * n) * (5 * n));
    }
    let count = whole.wrote.len() as u32;
    assert!(whole.word(PLACE).abs_diff(5 * count) <= 5);
    assert_eq!(cpu.lend, COUNTS + 0x14);
}

#[test]
fn an_alarm_comes_at_its_cycle() {
    let mut cpu = at(ALARM);
    cpu.set_register(2, 1_000);
    cpu.set_register(5, 500);
    // Up to where it writes the alarm, which is far until then.
    let (desk, cpu) = cut(&cpu, 1_100);
    // It goes in after the instruction that runs then, and reads the count in
    // the first of its own.
    let read = desk.word(PLACE + 8);
    assert!((1_000..1_012).contains(&read), "{read}");
    assert_eq!(cpu.register(2), 1_500);
    assert_eq!(cpu.next_alarm(), 1_500);
    let (desk, _) = cut(&cpu, 10_100);
    let read = desk.word(PLACE + 8);
    assert!((10_000..10_012).contains(&read), "{read}");
}

#[test]
fn windows_go_to_memory_and_come_back() {
    let mut cpu = at(CALLS);
    cpu.write_special(231, BASE, 0);
    cpu.set_register(1, STACK);
    let (desk, cpu) = cut(&cpu, 100_000);
    assert!(cpu.waits);
    assert_eq!(cpu.register(10), 40 * 41 / 2);
    assert_eq!(cpu.register(1), STACK);
    assert_eq!(cpu.pc, CALLS + 9);
    // Forty calls deep, no registers hold them all.
    assert_ne!(desk.word(STACK - 0x200 - 12), 0);
}

#[test]
fn what_is_not_simulated_stops_before_it_is_done() {
    let (_, cpu, left) = run(at(REFUSED), 100, 100);
    assert_eq!(left, Left::Unsupported("the port beside".into()));
    assert_eq!(cpu.pc, REFUSED + 3);
    let (_, cpu, left) = run(at(HOST), 100, 100);
    assert_eq!(left, Left::Unsupported("SIMCALL".into()));
    assert_eq!((cpu.pc, cpu.register(5)), (HOST + 2, 7));
}

#[test]
fn what_is_put_off_is_done_later_as_if_it_never_was() {
    const END: u64 = 1_000;
    let mut cpu = at(SHARES);
    // A word may be read and written at once.
    cpu.write_special(99, 0x15, 0);
    let (whole, last) = cut(&cpu, END);
    // All of it is run, and more than once.
    assert!(whole.wrote.len() > 60);
    let shy = || Desk {
        is_shy: true,
        ..Desk::new()
    };
    for slice in [1, 2, 7, END] {
        let (desk, other, left) = run_on(shy(), cpu.clone(), slice, END);
        assert_eq!(left, Left::There, "cut in {slice}");
        assert!(desk.wrote == whole.wrote, "cut in {slice}");
        assert!(desk.kept == whole.kept, "cut in {slice}");
        assert!(desk.memory == whole.memory, "cut in {slice}");
        assert!(other.bytes() == last.bytes(), "cut in {slice}");
        let writes = desk.put_off.iter().filter(|(_, writes)| *writes).count();
        assert_eq!(writes, whole.wrote.len(), "cut in {slice}");
        assert!(desk.put_off.len() > 2 * writes, "cut in {slice}");
    }
    // Each time, the processor is as if it had only been told to stop there.
    let (mut desk, mut pieces, mut other) = (shy(), Pieces::new(), cpu.clone());
    let mut seen = 0;
    while pieces.run(&mut other, &mut desk, END) == Left::Turned {
        if desk.put_off.len() > seen {
            seen = desk.put_off.len();
            let (cycle, _) = desk.put_off[seen - 1];
            let (_, mut stopped, _) = run(cpu.clone(), END, cycle);
            // Whether it waits for what was loaded is settled by then.
            stopped.loaded = 0;
            assert!(other.bytes() == stopped.bytes(), "at {cycle}");
        }
    }
    assert!(seen > 100);
}

#[test]
fn the_first_and_the_second_say_which_they_are() {
    for id in [0xcdcd, 0xabab] {
        assert_eq!(Cpu::new(id).read_special(235, 0), id);
    }
}

#[test]
fn a_state_comes_back_as_it_was_saved() {
    use protobench_contracts::State as _;
    let (_, cpu, _) = run(at(COUNTS), 100, 1_000);
    let bytes = cpu.bytes();
    let mut other = Cpu::new(0);
    other.restore(&mut bytes.as_slice()).unwrap();
    assert!(other.bytes() == bytes);
}

/// `len` bytes at an address of the program of the Arduino, out of its flash:
/// it begins at 64 KB, with 24 bytes and then its parts, each with where it
/// goes and its length.
fn of_the_program(at: u32, len: usize) -> Vec<u8> {
    let flash = include_bytes!("../../programs/esp32/connected.bin");
    let word = |at: usize| u32::from_le_bytes(flash[at..at + 4].try_into().unwrap());
    let mut from = 0x1_0018;
    loop {
        let (place, size) = (word(from), word(from + 4));
        if (place..place + size).contains(&at) {
            return flash[from + 8 + (at - place) as usize..][..len].to_vec();
        }
        from += 8 + size as usize;
    }
}

#[test]
fn what_the_compiler_divides_with_divides() {
    // `__divsf3`, from after its `entry` to its `retw.n`. It guesses, and
    // makes the guess better with what QEMU does not have.
    let code = of_the_program(0x4018_f967, 0x54);
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut number = || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        // None that has no number, which may come back as another that has none.
        f32::from_bits((random >> 32) as u32)
    };
    let mut pairs = vec![
        (1.0, 3.0),
        (-7.5, 2.5),
        (0.0, 4.0),
        (1.0, 0.0),
        (1e-40, 3.0),
    ];
    while pairs.len() < 20_000 {
        let pair = (number(), number());
        if !pair.0.is_nan() && !pair.1.is_nan() {
            pairs.push(pair);
        }
    }
    let mut desk = Desk::new();
    desk.memory[0x1000..][..code.len()].copy_from_slice(&code);
    let mut pieces = Pieces::new();
    for (one, other) in pairs {
        let mut cpu = at(BASE + 0x1000);
        (cpu.a[2], cpu.a[3]) = (one.to_bits(), other.to_bits());
        while cpu.pc < BASE + 0x1054 {
            let next = cpu.cycles + 1;
            assert_eq!(pieces.run(&mut cpu, &mut desk, next), Left::There);
        }
        let share = one / other;
        let is_same =
            cpu.a[2] == share.to_bits() || share.is_nan() && f32::from_bits(cpu.a[2]).is_nan();
        assert!(
            is_same,
            "{one:e} / {other:e} is {share:e}, and not {:e}",
            f32::from_bits(cpu.a[2])
        );
    }
}
