//! Every instruction of a chip, in each way it can be written, with the cycles the instruction set manual gives it and all the words it is
//! written as.
//!
//! What the manual leaves undefined is no case here: a pointer that moves
//! while it is loaded or stored. Nor is a jump to itself, which never ends.
//! SPM, SLEEP and BREAK are looked at apart.

use super::{
    Random,
    asm::inc,
    layout::{Case, Goes, LEVELS},
    rig::{MEGA, Rig, UNO},
};

/// GPIOR2, which nothing else here writes.
const GPIOR2: u16 = 0x4b;
/// `RAMPZ`, which goes before Z in ELPM.
pub(crate) const RAMPZ: u16 = 0x5b;
/// Where the I/O registers begin among the data.
const IO: u16 = 0x20;

/// One way of writing an instruction.
pub(crate) struct Form {
    /// As the manual writes it.
    pub(crate) name: &'static str,
    /// The cycles the manual gives it.
    pub(crate) cycles: u64,
    /// Every first word it is written as, but for what is not defined.
    pub(crate) words: Vec<u16>,
    /// How many there are, when some are not among `words`.
    pub(crate) of: usize,
    /// Whether it goes somewhere else in the flash.
    pub(crate) is_far: bool,
    pub(crate) make: Make,
}

/// Makes a case of a word.
type Make = fn(u16, &mut Random) -> Case;

fn form(name: &'static str, cycles: u64, words: impl Iterator<Item = u16>, make: Make) -> Form {
    let words: Vec<u16> = words.collect();
    Form {
        name,
        cycles,
        of: words.len(),
        words,
        is_far: false,
        make,
    }
}

impl Form {
    /// There are this many, not only those it was given.
    fn of(self, of: usize) -> Self {
        Self { of, ..self }
    }

    fn far(self) -> Self {
        Self {
            is_far: true,
            ..self
        }
    }
}

/// All the words with these bits under this mask.
fn written(mask: u16, bits: u16) -> impl Iterator<Item = u16> {
    (0..=u16::MAX).filter(move |word| word & mask == bits)
}

/// A byte, more often one of those where flags change.
fn byte(random: &mut Random) -> u8 {
    const EDGES: [u8; 8] = [0x00, 0x01, 0x0f, 0x10, 0x7f, 0x80, 0xf0, 0xff];
    let any = u8::try_from(random.below(256)).unwrap();
    if random.below(4) == 0 {
        EDGES[usize::from(any % 8)]
    } else {
        any
    }
}

/// The register in bits 4 to 8, and the one in bits 0 to 3 and 9.
fn first(word: u16) -> usize {
    usize::from(word >> 4 & 0x1f)
}

fn second(word: u16) -> usize {
    usize::from(word >> 5 & 0x10 | word & 0x0f)
}

/// The address in SBI, CBI, SBIC and SBIS.
fn low_address(word: u16) -> u16 {
    word >> 3 & 0x1f
}

/// And in IN and OUT.
fn address(word: u16) -> u16 {
    word >> 5 & 0x30 | word & 0x0f
}

/// Anything in the registers and the flags, and the program going on after
/// the word.
fn plain(word: u16, random: &mut Random) -> Case {
    Case {
        words: vec![word],
        after: 0,
        goes: Goes::On,
        registers: [0; 32].map(|_: u8| byte(random)),
        flags: byte(random),
        stack: random.rig.ram + 0x100 + random.below(random.rig.room - 0xc0),
        memory: Vec::new(),
        looks: Vec::new(),
    }
}

/// Two registers, now and then with the same in both.
fn pair(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    if random.below(8) == 0 {
        case.registers[first(word)] = case.registers[second(word)];
    }
    case
}

/// A byte of the RAM and the two beside it, to find there and to look at
/// after.
fn around(case: &mut Case, at: u16, random: &mut Random) {
    for at in at - 1..=at + 1 {
        case.memory.push((at, byte(random)));
        case.looks.push(at);
    }
}

/// LD and ST through a pointer that stays, moves after or moves before, and
/// LDD and STD, which reach past it.
fn indirect(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let at = random.rig.ram + 0x40 + random.below(random.rig.room);
    let (pointer, value) = if word & 0xd000 == 0x8000 {
        let past = word >> 8 & 0x20 | word >> 7 & 0x18 | word & 7;
        (if word & 8 == 0 { 30 } else { 28 }, at - past)
    } else {
        let pointer = match word & 0x0c {
            0x0 => 30,
            0x8 => 28,
            _ => 26,
        };
        (pointer, at + u16::from(word & 3 == 2))
    };
    let [low, high] = value.to_le_bytes();
    (case.registers[pointer], case.registers[pointer + 1]) = (low, high);
    around(&mut case, at, random);
    case
}

/// Whether it loads or stores the pointer it moves.
fn is_undefined(word: u16) -> bool {
    let pointer = match word & 0x0c {
        0x0 | 0x4 => 30,
        0x8 => 28,
        _ => 26,
    };
    first(word) & !1 == pointer
}

/// LDS and STS.
fn direct(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let at = random.rig.ram + 0x40 + random.below(random.rig.room);
    case.words.push(at);
    around(&mut case, at, random);
    case
}

/// PUSH and POP.
fn stacked(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let at = case.stack + u16::from(word & 0x0200 == 0);
    around(&mut case, at, random);
    case
}

/// LPM, from anywhere among the cases.
fn flash(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let [low, high] = random.below(20_000).to_le_bytes();
    (case.registers[30], case.registers[31]) = (low, high);
    // Z alone, whatever is in the register that goes before it.
    if random.rig.is_mega() {
        case.memory.push((RAMPZ, page(random)));
    }
    case
}

/// ELPM, from anywhere, and more often from where one 64 KB end and the next
/// begin.
fn far_flash(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let z = match random.below(3) {
        0 => 0xfffe + random.below(2),
        1 => random.below(2),
        _ => random.below(u16::MAX),
    };
    let [low, high] = z.to_le_bytes();
    (case.registers[30], case.registers[31]) = (low, high);
    // Going on past the last byte of the flash is not tried: `RAMPZ` has two
    // bits, and simavr 1.6 leaves a third one in it.
    let goes_on = word & 0xfe0f == 0x9007;
    let page = if goes_on && z == 0xffff {
        u8::try_from(random.below(3)).unwrap()
    } else {
        page(random)
    };
    case.memory.push((RAMPZ, page));
    case.looks.push(RAMPZ);
    case
}

/// One of the four 64 KB of the flash.
fn page(random: &mut Random) -> u8 {
    u8::try_from(random.below(4)).unwrap()
}

/// SBI and CBI, on a register that held anything.
fn bit(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let at = IO + low_address(word);
    // GPIOR0, DDRC, PORTC and those of the ports only the larger chip has:
    // the rest show on the pins by themselves.
    if at == 0x3e || is_plain_port(at) {
        case.memory.push((at, byte(random)));
    }
    case.looks.push(at);
    case
}

/// IN, from a register that holds anything a case can put there.
fn input(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let at = IO + address(word);
    if matches!(at, 0x3e | 0x4a | 0x4b) || is_plain_port(at) {
        case.memory.push((at, byte(random)));
    }
    if at == RAMPZ {
        case.memory.push((at, page(random)));
    }
    case
}

/// `DDRx` and `PORTx` of a port that says nothing of the case: C, and on the
/// larger chip A and E to G.
fn is_plain_port(at: u16) -> bool {
    matches!(at, 0x21 | 0x22 | 0x27 | 0x28 | 0x2d..=0x34) && !is_pin(at - IO)
}

/// OUT. What it writes leaves PB0 up, PB1 down, and port D out.
fn output(word: u16, random: &mut Random) -> Case {
    let mut case = plain(word, random);
    let value = &mut case.registers[first(word)];
    match address(word) {
        // A one written to PINB turns the pin over.
        0x03 => *value &= !3,
        0x04 => *value |= 3,
        0x05 => *value = *value & !3 | 1,
        0x0a => *value = 0xff,
        // "The number of bits actually used is implementation dependent", says
        // the datasheet of the stack pointer, and its two tables of SPH do not
        // agree. Ours has the 12 the RAM needs and simavr has 16: nobody can
        // tell who is right, nor a program whose stack is in the RAM.
        0x3e if !random.rig.is_mega() => *value &= 0x0f,
        // And of these two, how many the flash needs.
        0x3b => *value &= 0x03,
        0x3c => *value &= 0x01,
        _ => {}
    }
    // The stack pointer and the flags are put out anyway. And a pin is read
    // back as the level outside, which no write moves.
    if address(word) < 0x3d {
        case.looks.push(IO + address(word));
    }
    case
}

/// What a skip may skip: an instruction of one word, or one of two.
const ONE: [u16; 1] = [0x9503];
const TWO: [u16; 2] = [0x9200 | 17 << 4, GPIOR2];

/// The same with the instruction after it run, or skipped: of one word, or
/// of two.
fn run_on(mut case: Case) -> Case {
    case.words.extend(ONE);
    case.after = 1;
    case
}

fn skip_one(mut case: Case) -> Case {
    case.words.extend(ONE);
    case
}

fn skip_two(mut case: Case) -> Case {
    case.words.extend(TWO);
    case.memory.push((GPIOR2, 0x5c));
    case.looks.push(GPIOR2);
    case
}

/// CPSE of two that are the same, or not.
fn same(word: u16, random: &mut Random, is_same: bool) -> Case {
    let mut case = plain(word, random);
    let other = case.registers[second(word)];
    case.registers[first(word)] = if is_same {
        other
    } else {
        other ^ 1 << random.below(8)
    };
    case
}

/// SBRC and SBRS, SBIC and SBIS with the bit as it has to be to skip, or not.
fn register_bit(word: u16, random: &mut Random, skips: bool) -> Case {
    let mut case = plain(word, random);
    let is_up = (word & 0x0200 != 0) == skips;
    let value = &mut case.registers[first(word)];
    *value = *value & !(1 << (word & 7)) | u8::from(is_up) << (word & 7);
    case
}

fn port_bit(word: u16, random: &mut Random, skips: bool) -> Case {
    let mut case = plain(word, random);
    let is_up = (word & 0x0200 != 0) == skips;
    if !is_pin(low_address(word)) {
        let value = byte(random) & !(1 << (word & 7)) | u8::from(is_up) << (word & 7);
        case.memory.push((IO + low_address(word), value));
    }
    case
}

/// `PINx`, the first of the three registers of each port, from A to G.
fn is_pin(address: u16) -> bool {
    address <= 0x12 && address.is_multiple_of(3)
}

/// Whether the chip has the port one of the lower registers belongs to, and
/// that pin of it.
fn has(rig: Rig, address: u16, bit: u16) -> bool {
    match address / 3 {
        6 => rig.is_mega() && bit < 6,
        2 => rig.is_mega() || bit < 7,
        1 | 3 => true,
        port => rig.is_mega() && port < 6,
    }
}

/// Whether SBIC or SBIS can be made to skip, or not to. What a pin reads is
/// the level outside, and a bit that is no pin reads as zero. Ports B and D
/// are left alone: they say when a case runs, and what it did.
fn can(rig: Rig, word: u16, skips: bool) -> bool {
    let bit = word & 7;
    match low_address(word) {
        at if at <= 0x14 && !has(rig, at, bit) => false,
        at if is_pin(at) => {
            let is_up = LEVELS[usize::from(at / 3)] >> bit & 1 == 1;
            (bit < 6 || rig.is_mega()) && ((word & 0x0200 != 0) == is_up) == skips
        }
        0x1e => true,
        at => is_plain_port(IO + at),
    }
}

/// BRBS and BRBC, taken or not.
fn branch(word: u16, random: &mut Random, is_taken: bool) -> Case {
    let mut case = plain(word, random);
    let is_up = (word & 0x0400 == 0) == is_taken;
    case.flags = case.flags & !(1 << (word & 7)) | u8::from(is_up) << (word & 7);
    case.goes = if is_taken {
        Goes::By((word << 6).cast_signed() >> 9)
    } else {
        Goes::Not
    };
    case
}

/// A call, or what goes back from one: the stack is looked at.
fn far(word: u16, random: &mut Random, goes: Goes) -> Case {
    let mut case = plain(word, random);
    case.goes = goes;
    if goes == Goes::ToWord {
        case.words.push(0);
    }
    case.looks = (0..random.rig.back).map(|n| case.stack - n).collect();
    case
}

fn relative(word: u16, random: &mut Random) -> Case {
    far(word, random, Goes::By((word << 4).cast_signed() >> 4))
}

/// The registers IN and OUT are tried on: the ports, those for the program's
/// own use, the stack pointer and the flags. What the others do when written
/// is of the peripheral they belong to.
fn is_tried(rig: Rig, address: u16) -> bool {
    let is_shared = matches!(address, 0x03..=0x0b | 0x1e | 0x2a | 0x2b | 0x3d..=0x3f);
    is_shared || rig.is_mega() && matches!(address, 0..=0x02 | 0x0c..=0x14 | 0x3b | 0x3c)
}

/// The instructions that go on to the next one and take every word with these
/// bits under this mask: the name, the cycles, the mask, the bits, and what
/// makes a case of it.
const WHOLE: &[(&str, u64, u16, u16, Make)] = &[
    ("NOP", 1, 0xffff, 0x0000, plain),
    ("MOVW Rd, Rr", 1, 0xff00, 0x0100, plain),
    ("MULS Rd, Rr", 2, 0xff00, 0x0200, pair),
    ("MULSU Rd, Rr", 2, 0xff88, 0x0300, pair),
    ("FMUL Rd, Rr", 2, 0xff88, 0x0308, pair),
    ("FMULS Rd, Rr", 2, 0xff88, 0x0380, pair),
    ("FMULSU Rd, Rr", 2, 0xff88, 0x0388, pair),
    ("CPC Rd, Rr", 1, 0xfc00, 0x0400, pair),
    ("SBC Rd, Rr", 1, 0xfc00, 0x0800, pair),
    ("ADD Rd, Rr", 1, 0xfc00, 0x0c00, pair),
    ("CP Rd, Rr", 1, 0xfc00, 0x1400, pair),
    ("SUB Rd, Rr", 1, 0xfc00, 0x1800, pair),
    ("ADC Rd, Rr", 1, 0xfc00, 0x1c00, pair),
    ("AND Rd, Rr", 1, 0xfc00, 0x2000, pair),
    ("EOR Rd, Rr", 1, 0xfc00, 0x2400, pair),
    ("OR Rd, Rr", 1, 0xfc00, 0x2800, pair),
    ("MOV Rd, Rr", 1, 0xfc00, 0x2c00, pair),
    ("CPI Rd, K", 1, 0xf000, 0x3000, plain),
    ("SBCI Rd, K", 1, 0xf000, 0x4000, plain),
    ("SUBI Rd, K", 1, 0xf000, 0x5000, plain),
    ("ORI Rd, K", 1, 0xf000, 0x6000, plain),
    ("ANDI Rd, K", 1, 0xf000, 0x7000, plain),
    ("LDI Rd, K", 1, 0xf000, 0xe000, plain),
    ("COM Rd", 1, 0xfe0f, 0x9400, plain),
    ("NEG Rd", 1, 0xfe0f, 0x9401, plain),
    ("SWAP Rd", 1, 0xfe0f, 0x9402, plain),
    ("INC Rd", 1, 0xfe0f, 0x9403, plain),
    ("ASR Rd", 1, 0xfe0f, 0x9405, plain),
    ("LSR Rd", 1, 0xfe0f, 0x9406, plain),
    ("ROR Rd", 1, 0xfe0f, 0x9407, plain),
    ("DEC Rd", 1, 0xfe0f, 0x940a, plain),
    ("ADIW Rd, K", 2, 0xff00, 0x9600, plain),
    ("SBIW Rd, K", 2, 0xff00, 0x9700, plain),
    ("MUL Rd, Rr", 2, 0xfc00, 0x9c00, pair),
    ("BSET s", 1, 0xff8f, 0x9408, plain),
    ("BCLR s", 1, 0xff8f, 0x9488, plain),
    ("BLD Rd, b", 1, 0xfe08, 0xf800, plain),
    ("BST Rd, b", 1, 0xfe08, 0xfa00, plain),
    ("WDR", 1, 0xffff, 0x95a8, plain),
    ("LDD Rd, Z+q", 2, 0xd208, 0x8000, indirect),
    ("LDD Rd, Y+q", 2, 0xd208, 0x8008, indirect),
    ("STD Z+q, Rr", 2, 0xd208, 0x8200, indirect),
    ("STD Y+q, Rr", 2, 0xd208, 0x8208, indirect),
    ("LD Rd, X", 2, 0xfe0f, 0x900c, indirect),
    ("ST X, Rr", 2, 0xfe0f, 0x920c, indirect),
    ("LDS Rd, k", 2, 0xfe0f, 0x9000, direct),
    ("STS k, Rr", 2, 0xfe0f, 0x9200, direct),
    ("PUSH Rr", 2, 0xfe0f, 0x920f, stacked),
    ("POP Rd", 2, 0xfe0f, 0x900f, stacked),
    ("LPM", 3, 0xffff, 0x95c8, flash),
    ("LPM Rd, Z", 3, 0xfe0f, 0x9004, flash),
];

/// Every form there is on a chip.
pub(crate) fn all(rig: Rig) -> Vec<Form> {
    let mut all: Vec<Form> = WHOLE
        .iter()
        .map(|&(name, cycles, mask, bits, make)| form(name, cycles, written(mask, bits), make))
        .collect();

    // Those that move a pointer, but for the ones that load or store it.
    for (name, bits) in [
        ("LD Rd, X+", 0x900d),
        ("LD Rd, -X", 0x900e),
        ("LD Rd, Y+", 0x9009),
        ("LD Rd, -Y", 0x900a),
        ("LD Rd, Z+", 0x9001),
        ("LD Rd, -Z", 0x9002),
        ("ST X+, Rr", 0x920d),
        ("ST -X, Rr", 0x920e),
        ("ST Y+, Rr", 0x9209),
        ("ST -Y, Rr", 0x920a),
        ("ST Z+, Rr", 0x9201),
        ("ST -Z, Rr", 0x9202),
    ] {
        let words = written(0xfe0f, bits).filter(|w| !is_undefined(*w));
        all.push(form(name, 2, words, indirect));
    }
    let words = written(0xfe0f, 0x9005).filter(|w| !is_undefined(*w));
    all.push(form("LPM Rd, Z+", 3, words, flash));
    if rig.is_mega() {
        let words = written(0xfe0f, 0x9007).filter(|w| !is_undefined(*w));
        all.extend([
            form("ELPM", 3, written(0xffff, 0x95d8), far_flash),
            form("ELPM Rd, Z", 3, written(0xfe0f, 0x9006), far_flash),
            form("ELPM Rd, Z+", 3, words, far_flash),
        ]);
    }

    // Bits 0 and 1 of port B say when a case runs, and port D is read all
    // along, so its direction stays.
    let turns = |word: &u16| match low_address(*word) {
        0x04 | 0x05 => word & 7 > 1,
        0x07 | 0x08 | 0x0b | 0x1e => true,
        at => rig.is_mega() && is_plain_port(IO + at),
    };
    let words = written(0xff00, 0x9a00).filter(turns);
    all.push(form("SBI A, b", 2, words, bit).of(256));
    let words = written(0xff00, 0x9800).filter(turns);
    all.push(form("CBI A, b", 2, words, bit).of(256));
    let words = written(0xf800, 0xb000).filter(|w| is_tried(rig, address(*w)));
    all.push(form("IN Rd, A", 1, words, input).of(2_048));
    let words = written(0xf800, 0xb800).filter(|w| is_tried(rig, address(*w)));
    all.push(form("OUT A, Rr", 1, words, output).of(2_048));

    all.extend(skips(rig));
    all.extend(jumps(rig));
    all
}

/// The skips, with the next instruction run, or skipped.
fn skips(rig: Rig) -> Vec<Form> {
    let different = |word: &u16| first(*word) != second(*word);
    let compares = || written(0xfc00, 0x1000);
    let registers = |bits| written(0xfe08, bits);
    let ports = |bits, skips| written(0xff00, bits).filter(move |w| can(rig, *w, skips));
    let mut all = vec![
        form(
            "CPSE Rd, Rr, no skip",
            1,
            compares().filter(different),
            |w, r| run_on(same(w, r, false)),
        ),
        form("CPSE Rd, Rr, over one word", 2, compares(), |w, r| {
            skip_one(same(w, r, true))
        }),
        form("CPSE Rd, Rr, over two words", 3, compares(), |w, r| {
            skip_two(same(w, r, true))
        }),
    ];
    let of_registers = [
        (
            0xfc00,
            [
                "SBRC Rr, b, no skip",
                "SBRC Rr, b, over one word",
                "SBRC Rr, b, over two words",
            ],
        ),
        (
            0xfe00,
            [
                "SBRS Rr, b, no skip",
                "SBRS Rr, b, over one word",
                "SBRS Rr, b, over two words",
            ],
        ),
    ];
    for (bits, [on, one, two]) in of_registers {
        all.extend([
            form(on, 1, registers(bits), |w, r| {
                run_on(register_bit(w, r, false))
            }),
            form(one, 2, registers(bits), |w, r| {
                skip_one(register_bit(w, r, true))
            }),
            form(two, 3, registers(bits), |w, r| {
                skip_two(register_bit(w, r, true))
            }),
        ]);
    }
    let of_ports = [
        (
            0x9900,
            [
                "SBIC A, b, no skip",
                "SBIC A, b, over one word",
                "SBIC A, b, over two words",
            ],
        ),
        (
            0x9b00,
            [
                "SBIS A, b, no skip",
                "SBIS A, b, over one word",
                "SBIS A, b, over two words",
            ],
        ),
    ];
    for (bits, [on, one, two]) in of_ports {
        all.extend([
            form(on, 1, ports(bits, false), |w, r| {
                run_on(port_bit(w, r, false))
            })
            .of(256),
            form(one, 2, ports(bits, true), |w, r| {
                skip_one(port_bit(w, r, true))
            })
            .of(256),
            form(two, 3, ports(bits, true), |w, r| {
                skip_two(port_bit(w, r, true))
            })
            .of(256),
        ]);
    }
    all
}

/// What goes somewhere else. By -1 is to itself, and never ends.
fn jumps(rig: Rig) -> Vec<Form> {
    let mut all = Vec::new();
    for (bits, taken, not) in [
        (0xf000, "BRBS s, k, taken", "BRBS s, k, not taken"),
        (0xf400, "BRBC s, k, taken", "BRBC s, k, not taken"),
    ] {
        let words = written(0xfc00, bits).filter(|w| w >> 3 & 0x7f != 0x7f);
        all.push(form(taken, 2, words, |w, r| branch(w, r, true)).far());
        let words = written(0xfc00, bits);
        all.push(form(not, 1, words, |w, r| branch(w, r, false)).far());
    }
    let elsewhere = |bits| written(0xf000, bits).filter(|w| w & 0xfff != 0xfff);
    let one = std::iter::once;
    // Both halves of a flash of 128 K words.
    let to_word = |bits: u16| bits..=bits + u16::from(rig.is_mega());
    // Each byte of the program counter takes a cycle to go on the stack, or to
    // come back.
    let back = u64::from(rig.back);
    all.extend([
        form("RJMP k", 2, elsewhere(0xc000), relative).far(),
        form("RCALL k", 1 + back, elsewhere(0xd000), relative).far(),
        form("JMP k", 3, to_word(0x940c), |w, r| far(w, r, Goes::ToWord)).far(),
        form("CALL k", 2 + back, to_word(0x940e), |w, r| {
            far(w, r, Goes::ToWord)
        })
        .far(),
        form("IJMP", 2, one(0x9409), |w, r| far(w, r, Goes::ToZ)).far(),
        form("ICALL", 1 + back, one(0x9509), |w, r| far(w, r, Goes::ToZ)).far(),
        form("RET", 2 + back, one(0x9508), |w, r| {
            far(w, r, Goes::ToStack)
        })
        .far(),
        form("RETI", 2 + back, one(0x9518), |w, r| {
            far(w, r, Goes::ToStack)
        })
        .far(),
    ]);
    if rig.is_mega() {
        all.extend([
            form("EIJMP", 2, one(0x9419), |w, r| far(w, r, Goes::ToFarZ)).far(),
            form("EICALL", 4, one(0x9519), |w, r| far(w, r, Goes::ToFarZ)).far(),
        ]);
    }
    all
}

#[test]
fn what_a_skip_skips_is_what_it_says() {
    assert_eq!(ONE, [inc(16)]);
    assert_eq!(TWO, super::asm::sts(GPIOR2, 17));
}

#[test]
fn every_word_is_of_one_instruction() {
    for rig in [UNO, MEGA] {
        each_word_is_of_one(rig);
    }
}

fn each_word_is_of_one(rig: Rig) {
    let forms = all(rig);
    // Each word, and the instruction whose it is, by its first name.
    let mut whose = std::collections::BTreeMap::new();
    for form in &forms {
        let name = form.name.split([' ', ',']).next().unwrap();
        assert!(!form.words.is_empty() && form.words.len() <= form.of);
        for word in &form.words {
            assert_eq!(*whose.entry(*word).or_insert(name), name, "{word:#06x}");
        }
    }
    // Every word the chip has an instruction for is one of them, but for
    // those the head of this file leaves out, and the I/O registers IN, OUT,
    // SBI, CBI, SBIC and SBIS are not tried on.
    let names = ["IN", "OUT", "SBI", "CBI", "SBIC", "SBIS"];
    let left_out: Vec<String> = (0..=u16::MAX)
        .filter(|word| !whose.contains_key(word))
        .map(|word| rig.text(word, 0))
        .filter(|text| !text.starts_with(".word"))
        .filter(|text| {
            let name = text.split(' ').next().unwrap().to_uppercase();
            !names.contains(&name.as_str())
        })
        .collect();
    // LD, ST and LPM of the pointer they move, two registers each, the jumps
    // to themselves, SPM, SLEEP and BREAK. The larger chip has ELPM too.
    let known = (13 + usize::from(rig.is_mega())) * 2 + 2 + 3;
    assert_eq!(left_out.len(), known, "{left_out:?}");
}
