//! Every instruction of a real program, held to what the disassembler of GCC
//! says it is.
//!
//! `PROTOBENCH_DISASSEMBLY` is what
//! `riscv32-esp-elf-objdump -d -M no-aliases,numeric` writes of the program.

use std::collections::BTreeMap;

use super::{Kind, Op, decode};

/// The registers of a trap that programs name.
const CONTROLS: &[(&str, u32)] = &[
    ("mstatus", 0x300),
    ("mie", 0x304),
    ("mtvec", 0x305),
    ("mepc", 0x341),
    ("mcause", 0x342),
    ("mtval", 0x343),
    ("tselect", 0x7a0),
    ("tdata1", 0x7a1),
    ("tdata2", 0x7a2),
    ("tcontrol", 0x7a5),
    ("vlenb", 0xc22),
    ("mhartid", 0xf14),
];

fn number(text: &str) -> u32 {
    let (is_less, text) = text
        .strip_prefix('-')
        .map_or((false, text), |text| (true, text));
    let value = text.strip_prefix("0x").map_or_else(
        || text.parse().unwrap(),
        |digits| u32::from_str_radix(digits, 16).unwrap(),
    );
    if is_less { value.wrapping_neg() } else { value }
}

fn register(text: &str) -> u8 {
    text.strip_prefix('x').unwrap().parse().unwrap()
}

/// `12(x2)`: how far, and from which register.
fn place(text: &str) -> (u32, u8) {
    let (far, register_) = text.strip_suffix(')').unwrap().split_once('(').unwrap();
    (number(far), register(register_))
}

/// What the disassembler wrote, as an [`Op`]. `None` for what it does not
/// know either.
fn read(name: &str, with: &str, at: u32) -> Option<Op> {
    let with = with.split([' ', '<']).next().unwrap();
    let with: Vec<&str> = with.split(',').filter(|part| !part.is_empty()).collect();
    let op = |kind, rd, rs1, rs2, imm| {
        Some(Op {
            kind,
            rd,
            rs1,
            rs2,
            imm,
        })
    };
    let to = |text: &str| u32::from_str_radix(text, 16).unwrap();
    let (name, is_short) = name
        .strip_prefix("c.")
        .map_or((name, false), |name| (name, true));
    let kind = match name {
        "beq" | "beqz" => Kind::Beq,
        "bne" | "bnez" => Kind::Bne,
        "blt" => Kind::Blt,
        "bge" => Kind::Bge,
        "bltu" => Kind::Bltu,
        "bgeu" => Kind::Bgeu,
        "lb" => Kind::Lb,
        "lh" => Kind::Lh,
        "lw" | "lwsp" => Kind::Lw,
        "lbu" => Kind::Lbu,
        "lhu" => Kind::Lhu,
        "sb" => Kind::Sb,
        "sh" => Kind::Sh,
        "sw" | "swsp" => Kind::Sw,
        "addi" | "li" | "addi16sp" | "addi4spn" => Kind::Addi,
        "slti" => Kind::Slti,
        "sltiu" => Kind::Sltiu,
        "xori" => Kind::Xori,
        "ori" => Kind::Ori,
        "andi" => Kind::Andi,
        "slli" => Kind::Slli,
        "srli" => Kind::Srli,
        "srai" => Kind::Srai,
        "add" | "mv" => Kind::Add,
        "sub" => Kind::Sub,
        "sll" => Kind::Sll,
        "slt" => Kind::Slt,
        "sltu" => Kind::Sltu,
        "xor" => Kind::Xor,
        "srl" => Kind::Srl,
        "sra" => Kind::Sra,
        "or" => Kind::Or,
        "and" => Kind::And,
        "mul" => Kind::Mul,
        "mulh" => Kind::Mulh,
        "mulhsu" => Kind::Mulhsu,
        "mulhu" => Kind::Mulhu,
        "div" => Kind::Div,
        "divu" => Kind::Divu,
        "rem" => Kind::Rem,
        "remu" => Kind::Remu,
        "csrrw" => Kind::Csrrw,
        "csrrs" => Kind::Csrrs,
        "csrrc" => Kind::Csrrc,
        "csrrwi" => Kind::Csrrwi,
        "csrrsi" => Kind::Csrrsi,
        "csrrci" => Kind::Csrrci,
        "lui" | "auipc" => {
            let from = if name == "auipc" { at } else { 0 };
            let value = from.wrapping_add(number(with[1]) << 12);
            return op(Kind::Set, register(with[0]), 0, 0, value);
        }
        "jal" if is_short => return op(Kind::Jal, 1, 0, 0, to(with[0])),
        "j" => return op(Kind::Jal, 0, 0, 0, to(with[0])),
        "jal" => return op(Kind::Jal, register(with[0]), 0, 0, to(with[1])),
        "jr" => return op(Kind::Jalr, 0, register(with[0]), 0, 0),
        "jalr" if is_short => return op(Kind::Jalr, 1, register(with[0]), 0, 0),
        "jalr" => {
            let (far, from) = place(with[1]);
            return op(Kind::Jalr, register(with[0]), from, 0, far);
        }
        "fence" | "fence.tso" => return op(Kind::Fence, 0, 0, 0, 0),
        "fence.i" => return op(Kind::FenceI, 0, 0, 0, 0),
        "ecall" => return op(Kind::Ecall, 0, 0, 0, 0),
        "ebreak" => return op(Kind::Ebreak, 0, 0, 0, 0),
        "mret" => return op(Kind::Mret, 0, 0, 0, 0),
        "wfi" => return op(Kind::Wfi, 0, 0, 0, 0),
        _ => return None,
    };
    let first = register(with[0]);
    match (kind, name) {
        (Kind::Beq | Kind::Bne, "beqz" | "bnez") => op(kind, 0, first, 0, to(with[1])),
        (Kind::Beq | Kind::Bne | Kind::Blt | Kind::Bge | Kind::Bltu | Kind::Bgeu, _) => {
            op(kind, 0, first, register(with[1]), to(with[2]))
        }
        (Kind::Lb | Kind::Lh | Kind::Lw | Kind::Lbu | Kind::Lhu, _) => {
            let (far, from) = place(with[1]);
            op(kind, first, from, 0, far)
        }
        (Kind::Sb | Kind::Sh | Kind::Sw, _) => {
            let (far, from) = place(with[1]);
            op(kind, 0, from, first, far)
        }
        (Kind::Csrrw | Kind::Csrrs | Kind::Csrrc, _) => {
            op(kind, first, register(with[2]), 0, control(with[1]))
        }
        (Kind::Csrrwi | Kind::Csrrsi | Kind::Csrrci, _) => {
            let number = u8::try_from(number(with[2])).unwrap();
            op(kind, first, number, 0, control(with[1]))
        }
        (_, "li") => op(kind, first, 0, 0, number(with[1])),
        (_, "mv") => op(kind, first, 0, register(with[1]), 0),
        // The rest, as `rd, rs1, last`, where a short one leaves `rs1` out.
        _ => {
            let from = if with.len() == 3 {
                register(with[1])
            } else {
                first
            };
            let last = with[with.len() - 1];
            if last.starts_with('x') {
                op(kind, first, from, register(last), 0)
            } else {
                op(kind, first, from, 0, number(last))
            }
        }
    }
}

fn control(name: &str) -> u32 {
    for (group, first) in [("pmpcfg", 0x3a0), ("pmpaddr", 0x3b0)] {
        if let Some(which) = name.strip_prefix(group) {
            return first + number(which);
        }
    }
    CONTROLS
        .iter()
        .find(|control| control.0 == name)
        .map_or_else(|| number(name), |control| control.1)
}

#[test]
#[ignore = "needs PROTOBENCH_DISASSEMBLY, from the compiler"]
fn a_real_program_reads_as_its_compiler_reads_it() {
    let path = std::env::var("PROTOBENCH_DISASSEMBLY").expect("PROTOBENCH_DISASSEMBLY");
    let text = std::fs::read_to_string(path).unwrap();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (Some(at), Some(word), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let at = u32::from_str_radix(at.trim().trim_end_matches(':'), 16).unwrap();
        let word = word.trim();
        let (op, len) = decode(u32::from_str_radix(word, 16).unwrap(), at);
        let Some(meant) = read(name, parts.next().unwrap_or(""), at) else {
            *unknown.entry(name.into()).or_default() += 1;
            continue;
        };
        assert_eq!((op, len as usize), (meant, word.len() / 2), "{line}");
        *seen.entry(name.into()).or_default() += 1;
    }
    println!(
        "{} instructions, {} names",
        seen.values().sum::<usize>(),
        seen.len()
    );
    println!("not known to the disassembler either: {unknown:?}");
    assert!(seen.len() > 40, "{seen:?}");
}
