//! Every instruction of a real program, held to what the disassembler of GCC
//! says it is.
//!
//! `PROTOBENCH_DISASSEMBLY` is what `xtensa-esp32-elf-objdump -d` writes of
//! the program. Where it takes numbers for code, both have to be as wrong.

use std::collections::BTreeMap;

use super::{
    Kind, Op, decode,
    op::{Mac, SIGNED, UNSIGNED, Way, is_special},
};

/// The special registers, as the disassembler calls them.
const SPECIAL: &[(&str, u32)] = &[
    ("lbeg", 0),
    ("lend", 1),
    ("lcount", 2),
    ("sar", 3),
    ("br", 4),
    ("litbase", 5),
    ("scompare1", 12),
    ("acclo", 16),
    ("acchi", 17),
    ("m0", 32),
    ("m1", 33),
    ("m2", 34),
    ("m3", 35),
    ("windowbase", 72),
    ("windowstart", 73),
    ("mmid", 89),
    ("ibreakenable", 96),
    ("memctl", 97),
    ("atomctl", 99),
    ("ddr", 104),
    ("ibreaka0", 128),
    ("ibreaka1", 129),
    ("dbreaka0", 144),
    ("dbreaka1", 145),
    ("dbreakc0", 160),
    ("dbreakc1", 161),
    ("configid0", 176),
    ("configid1", 208),
    ("depc", 192),
    ("cpenable", 224),
    ("interrupt", 226),
    ("intset", 226),
    ("intclear", 227),
    ("intenable", 228),
    ("ps", 230),
    ("vecbase", 231),
    ("exccause", 232),
    ("debugcause", 233),
    ("ccount", 234),
    ("prid", 235),
    ("icount", 236),
    ("icountlevel", 237),
    ("excvaddr", 238),
];

/// The user's registers.
const USER: &[(&str, u32)] = &[
    ("expstate", 230),
    ("threadptr", 231),
    ("fcr", 232),
    ("fsr", 233),
    ("f64r_lo", 234),
    ("f64r_hi", 235),
    ("f64s", 236),
];

fn special(name: &str) -> u32 {
    for (group, first) in [
        ("epc", 176),
        ("eps", 192),
        ("excsave", 208),
        ("ccompare", 240),
        ("misc", 244),
    ] {
        if let Some(Ok(which)) = name.strip_prefix(group).map(str::parse::<u32>) {
            return first + which;
        }
    }
    look(SPECIAL, name)
}

fn look(names: &[(&str, u32)], name: &str) -> u32 {
    let found = names.iter().find(|one| one.0 == name);
    found.unwrap_or_else(|| panic!("no register {name}")).1
}

/// An operand: a register of any kind by its number, or a number.
fn number(text: &str) -> u32 {
    // Of several booleans, the first.
    let text = text.split(':').next().unwrap();
    let (is_less, text) = text
        .strip_prefix('-')
        .map_or((false, text), |text| (true, text));
    let value = if let Some(digits) = text.strip_prefix("0x") {
        u32::from_str_radix(digits, 16).unwrap()
    } else {
        let digits = text.trim_start_matches(|c: char| c.is_ascii_lowercase());
        digits.parse().unwrap()
    };
    if is_less { value.wrapping_neg() } else { value }
}

/// What a name stands for: its operation, the number it always has, and what
/// each operand is, in their order. `d`, `s` and `t` are the registers `rd`,
/// `rs1` and `rs2`, `=` is both `rd` and one that is read, `i` is a number,
/// `g` an address it goes to, `w` how many bits stay, `k` the last of those
/// bits, `c` and `u` a number out of the list with signs and of that with
/// none, and `_` is not looked at.
fn meaning(name: &str) -> Option<(Kind, u32, &'static str)> {
    let kind = |kind, with| Some((kind, 0, with));
    match name {
        "movi" => kind(Kind::Set, "di"),
        "l32r" => kind(Kind::L32r, "dg"),
        "add" => kind(Kind::Add, "dst"),
        "addx2" => kind(Kind::Addx2, "dst"),
        "addx4" => kind(Kind::Addx4, "dst"),
        "addx8" => kind(Kind::Addx8, "dst"),
        "sub" => kind(Kind::Sub, "dst"),
        "subx2" => kind(Kind::Subx2, "dst"),
        "subx4" => kind(Kind::Subx4, "dst"),
        "subx8" => kind(Kind::Subx8, "dst"),
        "addi" | "addmi" => kind(Kind::Addi, "dsi"),
        "mov" => kind(Kind::Addi, "ds"),
        "and" => kind(Kind::And, "dst"),
        "or" => kind(Kind::Or, "dst"),
        "xor" => kind(Kind::Xor, "dst"),
        "neg" => kind(Kind::Neg, "ds"),
        "abs" => kind(Kind::Abs, "ds"),
        "slli" => kind(Kind::Slli, "dsi"),
        "srli" => kind(Kind::Srli, "dsi"),
        "srai" => kind(Kind::Srai, "dsi"),
        "extui" => kind(Kind::Extui, "dstw"),
        "src" => kind(Kind::Src, "dst"),
        "srl" => kind(Kind::Srl, "ds"),
        "sll" => kind(Kind::Sll, "ds"),
        "sra" => kind(Kind::Sra, "ds"),
        "ssr" => kind(Kind::Ssr, "s"),
        "ssl" => kind(Kind::Ssl, "s"),
        "ssa8l" => kind(Kind::Ssa8l, "s"),
        "ssa8b" => kind(Kind::Ssa8b, "s"),
        "ssai" => kind(Kind::Ssai, "i"),
        "mul16u" => kind(Kind::Mul16u, "dst"),
        "mul16s" => kind(Kind::Mul16s, "dst"),
        "mull" => kind(Kind::Mull, "dst"),
        "muluh" => kind(Kind::Muluh, "dst"),
        "mulsh" => kind(Kind::Mulsh, "dst"),
        "quou" => kind(Kind::Quou, "dst"),
        "quos" => kind(Kind::Quos, "dst"),
        "remu" => kind(Kind::Remu, "dst"),
        "rems" => kind(Kind::Rems, "dst"),
        "sext" => kind(Kind::Sext, "dsk"),
        "clamps" => kind(Kind::Clamps, "dsk"),
        "min" => kind(Kind::Min, "dst"),
        "max" => kind(Kind::Max, "dst"),
        "minu" => kind(Kind::Minu, "dst"),
        "maxu" => kind(Kind::Maxu, "dst"),
        "nsa" => kind(Kind::Nsa, "ds"),
        "nsau" => kind(Kind::Nsau, "ds"),
        "moveqz" => kind(Kind::Moveqz, "dst"),
        "movnez" => kind(Kind::Movnez, "dst"),
        "movltz" => kind(Kind::Movltz, "dst"),
        "movgez" => kind(Kind::Movgez, "dst"),
        "movf" => kind(Kind::Movf, "dst"),
        "movt" => kind(Kind::Movt, "dst"),
        "andb" => kind(Kind::Andb, "dst"),
        "andbc" => kind(Kind::Andbc, "dst"),
        "orb" => kind(Kind::Orb, "dst"),
        "orbc" => kind(Kind::Orbc, "dst"),
        "xorb" => kind(Kind::Xorb, "dst"),
        "any4" => Some((Kind::Any, 4, "ds")),
        "any8" => Some((Kind::Any, 8, "ds")),
        "all4" => Some((Kind::All, 4, "ds")),
        "all8" => Some((Kind::All, 8, "ds")),
        "ldinc" => kind(Kind::Ldinc, "ds"),
        "lddec" => kind(Kind::Lddec, "ds"),
        "l8ui" => kind(Kind::L8ui, "dsi"),
        "l16ui" => kind(Kind::L16ui, "dsi"),
        "l16si" => kind(Kind::L16si, "dsi"),
        "l32i" => kind(Kind::L32i, "dsi"),
        "l32ai" => kind(Kind::L32ai, "dsi"),
        "s8i" => kind(Kind::S8i, "tsi"),
        "s16i" => kind(Kind::S16i, "tsi"),
        "s32i" | "s32nb" => kind(Kind::S32i, "tsi"),
        "s32ri" => kind(Kind::S32ri, "tsi"),
        "s32c1i" => kind(Kind::S32c1i, "=si"),
        "l32e" => kind(Kind::L32e, "dsi"),
        "s32e" => kind(Kind::S32e, "tsi"),
        "lsi" => kind(Kind::Lsi, "dsi"),
        "lsip" => kind(Kind::Lsip, "dsi"),
        "lsx" => kind(Kind::Lsx, "dst"),
        "lsxp" => kind(Kind::Lsxp, "dst"),
        "ssi" => kind(Kind::Ssi, "dsi"),
        "ssip" => kind(Kind::Ssip, "dsi"),
        "ssx" => kind(Kind::Ssx, "dst"),
        "ssxp" => kind(Kind::Ssxp, "dst"),
        "add.s" => kind(Kind::AddS, "dst"),
        "sub.s" => kind(Kind::SubS, "dst"),
        "mul.s" => kind(Kind::MulS, "dst"),
        "madd.s" => kind(Kind::MaddS, "dst"),
        "msub.s" => kind(Kind::MsubS, "dst"),
        "maddn.s" => kind(Kind::MaddnS, "dst"),
        "divn.s" => kind(Kind::StepS, "dst"),
        "round.s" => kind(Kind::RoundS, "dsi"),
        "trunc.s" => kind(Kind::TruncS, "dsi"),
        "floor.s" => kind(Kind::FloorS, "dsi"),
        "ceil.s" => kind(Kind::CeilS, "dsi"),
        "utrunc.s" => kind(Kind::UtruncS, "dsi"),
        "float.s" => kind(Kind::FloatS, "dsi"),
        "ufloat.s" => kind(Kind::UfloatS, "dsi"),
        "mov.s" => kind(Kind::MovS, "ds"),
        "abs.s" => kind(Kind::AbsS, "ds"),
        "neg.s" => kind(Kind::NegS, "ds"),
        "const.s" => kind(Kind::ConstS, "di"),
        "rfr" => kind(Kind::Rfr, "ds"),
        "wfr" => kind(Kind::Wfr, "ds"),
        "mkdadj.s" => kind(Kind::MkdadjS, "ds"),
        "mksadj.s" => kind(Kind::MksadjS, "ds"),
        "addexpm.s" => kind(Kind::AddexpmS, "ds"),
        "div0.s" | "sqrt0.s" | "nexp01.s" | "addexp.s" => kind(Kind::StepS, "ds"),
        "recip0.s" => kind(Kind::Recip0S, "ds"),
        "rsqrt0.s" => kind(Kind::Rsqrt0S, "ds"),
        "un.s" => kind(Kind::UnS, "dst"),
        "oeq.s" => kind(Kind::OeqS, "dst"),
        "ueq.s" => kind(Kind::UeqS, "dst"),
        "olt.s" => kind(Kind::OltS, "dst"),
        "ult.s" => kind(Kind::UltS, "dst"),
        "ole.s" => kind(Kind::OleS, "dst"),
        "ule.s" => kind(Kind::UleS, "dst"),
        "moveqz.s" => kind(Kind::MoveqzS, "dst"),
        "movnez.s" => kind(Kind::MovnezS, "dst"),
        "movltz.s" => kind(Kind::MovltzS, "dst"),
        "movgez.s" => kind(Kind::MovgezS, "dst"),
        "movf.s" => kind(Kind::MovfS, "dst"),
        "movt.s" => kind(Kind::MovtS, "dst"),
        "j" => kind(Kind::J, "g"),
        "jx" => kind(Kind::Jx, "s"),
        "beqz" => kind(Kind::Beqz, "sg"),
        "bnez" => kind(Kind::Bnez, "sg"),
        "bltz" => kind(Kind::Bltz, "sg"),
        "bgez" => kind(Kind::Bgez, "sg"),
        "beqi" => kind(Kind::Beqi, "scg"),
        "bnei" => kind(Kind::Bnei, "scg"),
        "blti" => kind(Kind::Blti, "scg"),
        "bgei" => kind(Kind::Bgei, "scg"),
        "bltui" => kind(Kind::Bltui, "sug"),
        "bgeui" => kind(Kind::Bgeui, "sug"),
        "beq" => kind(Kind::Beq, "stg"),
        "bne" => kind(Kind::Bne, "stg"),
        "blt" => kind(Kind::Blt, "stg"),
        "bge" => kind(Kind::Bge, "stg"),
        "bltu" => kind(Kind::Bltu, "stg"),
        "bgeu" => kind(Kind::Bgeu, "stg"),
        "bany" => kind(Kind::Bany, "stg"),
        "bnone" => kind(Kind::Bnone, "stg"),
        "ball" => kind(Kind::Ball, "stg"),
        "bnall" => kind(Kind::Bnall, "stg"),
        "bbc" => kind(Kind::Bbc, "stg"),
        "bbs" => kind(Kind::Bbs, "stg"),
        "bbci" => kind(Kind::Bbci, "stg"),
        "bbsi" => kind(Kind::Bbsi, "stg"),
        "bf" => kind(Kind::Bf, "sg"),
        "bt" => kind(Kind::Bt, "sg"),
        "loop" => kind(Kind::Loop, "sg"),
        "loopnez" => kind(Kind::Loopnez, "sg"),
        "loopgtz" => kind(Kind::Loopgtz, "sg"),
        "call0" => kind(Kind::Call0, "g"),
        "call4" | "call8" | "call12" => kind(Kind::Call, "g"),
        "callx0" => kind(Kind::Callx0, "s"),
        "callx4" | "callx8" | "callx12" => kind(Kind::Callx, "s"),
        "ret" => kind(Kind::Ret, ""),
        "retw" => kind(Kind::Retw, ""),
        "entry" => kind(Kind::Entry, "si"),
        "movsp" => kind(Kind::Movsp, "ds"),
        "rotw" => kind(Kind::Rotw, "i"),
        "rfwo" => kind(Kind::Rfwo, ""),
        "rfwu" => kind(Kind::Rfwu, ""),
        "nop" | "memw" | "extw" | "excw" | "dsync" | "esync" | "rsync" => kind(Kind::Nop, ""),
        "isync" => kind(Kind::Isync, ""),
        "rsil" => kind(Kind::Rsil, "di"),
        "waiti" => kind(Kind::Waiti, "i"),
        "rfe" => kind(Kind::Rfe, ""),
        "rfde" => kind(Kind::Rfde, ""),
        "rfi" => kind(Kind::Rfi, "i"),
        "syscall" => kind(Kind::Syscall, ""),
        "simcall" => kind(Kind::Simcall, ""),
        "break" => Some((Kind::Break, 8, "__")),
        "break.n" => Some((Kind::Break, 16, "_")),
        "rer" => kind(Kind::Rer, "ds"),
        "wer" => kind(Kind::Wer, "ts"),
        "ritlb0" => kind(Kind::Rtlb0, "ds"),
        "rdtlb0" => Some((Kind::Rtlb0, 1, "ds")),
        "ritlb1" => kind(Kind::Rtlb1, "ds"),
        "rdtlb1" => Some((Kind::Rtlb1, 1, "ds")),
        "pitlb" => kind(Kind::Ptlb, "ds"),
        "pdtlb" => Some((Kind::Ptlb, 1, "ds")),
        "witlb" => kind(Kind::Wtlb, "ts"),
        "wdtlb" => Some((Kind::Wtlb, 1, "ts")),
        "iitlb" => kind(Kind::Itlb, "s"),
        "idtlb" => Some((Kind::Itlb, 1, "s")),
        _ => None,
    }
}

/// What the disassembler wrote of `word`, as an [`Op`]. `None` for what it
/// does not know either.
fn read(name: &str, with: &str, word: u32) -> Option<Op> {
    let with: Vec<&str> = with
        .split(['<', '('])
        .next()
        .unwrap()
        .split([',', ' '])
        .filter(|part| !part.is_empty())
        .collect();
    let mut op = Op {
        kind: Kind::Illegal,
        rd: 0,
        rs1: 0,
        rs2: 0,
        imm: 0,
    };
    let register = |text: &str| u8::try_from(number(text)).unwrap();
    if name.starts_with("f64") || matches!(name, "rf64r" | "wf64r") {
        return Some(Op {
            kind: Kind::Wide,
            imm: word,
            ..op
        });
    }
    // What only a debugger that stopped the processor may do.
    if matches!(name, "lddr32.p" | "sddr32.p" | "rfdo" | "rfdd") {
        return Some(Op { imm: word, ..op });
    }
    if name == "read_impwire" || name.ends_with("b_expstate") || name == "wrmsk_expstate" {
        return Some(Op {
            kind: Kind::Port,
            imm: word,
            ..op
        });
    }
    if (name.starts_with("mul") || name.starts_with("umul"))
        && let Some(op) = multiplier(name, &with)
    {
        return Some(op);
    }
    for (way, kind, places, how) in [
        ("rsr.", Kind::Rsr, "d", Way::Read),
        ("wsr.", Kind::Wsr, "s", Way::Write),
        ("xsr.", Kind::Xsr, "=", Way::Swap),
        ("rur.", Kind::Rur, "d", Way::Read),
        ("wur.", Kind::Wur, "s", Way::Write),
    ] {
        if let Some(which) = name.strip_prefix(way) {
            let is_user = matches!(kind, Kind::Rur | Kind::Wur);
            let imm = if is_user {
                look(USER, which)
            } else {
                special(which)
            };
            // It has names for some that this processor does not have, or
            // does not let be written.
            if !is_user && !is_special(imm, how) {
                return Some(Op { imm: word, ..op });
            }
            let register = register(with[0]);
            return Some(Op {
                kind,
                rd: if places == "s" { 0 } else { register },
                rs1: if places == "d" { 0 } else { register },
                imm,
                ..op
            });
        }
    }
    if name.starts_with("ret") {
        // The disassembler does not say what is in the field that is not used.
        op.rs1 = (word >> 8 & 15) as u8;
    }
    let (kind, imm, places) = meaning(name).or_else(|| meaning(name.strip_suffix(".n")?))?;
    (op.kind, op.imm) = (kind, imm);
    if matches!(kind, Kind::Call | Kind::Callx) {
        op.rd = register(name.trim_start_matches("callx").trim_start_matches("call"));
    }
    assert_eq!(places.len(), with.len(), "{name} {with:?}");
    for (place, text) in places.bytes().zip(with) {
        match place {
            b'd' => op.rd = register(text),
            b's' => op.rs1 = register(text),
            b't' => op.rs2 = register(text),
            b'=' => (op.rd, op.rs2) = (register(text), register(text)),
            b'i' => op.imm = number(text),
            b'g' => op.imm = u32::from_str_radix(text.trim_start_matches("0x"), 16).unwrap(),
            b'w' => op.imm = (1 << number(text)) - 1,
            b'k' => op.imm = 31 - number(text),
            b'c' => op.rs2 = out_of(&SIGNED, number(text)),
            b'u' => op.rs2 = out_of(&UNSIGNED, number(text)),
            _ => {}
        }
    }
    Some(op)
}

fn out_of(list: &[u32], number: u32) -> u8 {
    let place = list.iter().position(|one| *one == number).unwrap();
    u8::try_from(place).unwrap()
}

/// `mula.da.hl.ldinc m2, a0, m0, a15`: which way, whose registers, which
/// halves, and what it loads beside.
fn multiplier(name: &str, with: &[&str]) -> Option<Op> {
    let mut parts = name.split('.');
    let way = match parts.next()? {
        "umul" => 0,
        "mul" => 1,
        "mula" => 2,
        "muls" => 3,
        _ => return None,
    };
    let whose = parts.next()?;
    let mut what = way << 2;
    for (place, whose) in whose.bytes().enumerate() {
        what |= u32::from(whose == b'd') << (4 + place);
    }
    for (place, half) in parts.next()?.bytes().enumerate() {
        what |= u32::from(half == b'h') << place;
    }
    let step = match parts.next() {
        Some("ldinc") => 1,
        Some("lddec") => 2,
        _ => 0,
    };
    what |= step << 6;
    let register = |text: &str| u8::try_from(number(text)).unwrap();
    let [.., first, second] = with else {
        return None;
    };
    let mut op = Op {
        kind: Kind::Mac,
        rd: 0,
        rs1: register(first),
        rs2: register(second),
        imm: what,
    };
    if step != 0 {
        op.rd = register(with[0]);
        op.imm |= number(with[1]) << 8;
    } else if whose.starts_with('a') {
        // The field of the address is there with no address in it.
        op.imm |= number(first) << 8;
    }
    assert_eq!(Mac(op.imm).way(), way);
    Some(op)
}

#[test]
#[ignore = "needs PROTOBENCH_DISASSEMBLY, from the compiler"]
fn a_real_program_reads_as_its_compiler_reads_it() {
    let path = std::env::var("PROTOBENCH_DISASSEMBLY").expect("PROTOBENCH_DISASSEMBLY");
    let text = std::fs::read_to_string(path).unwrap();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut unknown = 0;
    let mut wrong = Vec::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (Some(at), Some(word), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let at = u32::from_str_radix(at.trim().trim_end_matches(':'), 16).unwrap();
        let word = word.trim();
        let bits = u32::from_str_radix(word, 16).unwrap();
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let (op, len) = decode(bits, at);
        // What it does not know it says is a byte, or an LSI of 24 bits that
        // is none.
        let is_unknown = name == ".byte" || name == "lsi" && (word.len() < 6 || bits & 0xf00f != 3);
        if is_unknown || name.starts_with("ill") {
            unknown += 1;
            if op.kind != Kind::Illegal && word.len() / 2 == len as usize {
                wrong.push(format!("{line}: {op:?}"));
            }
            continue;
        }
        let meant = read(name, parts.next().unwrap_or(""), bits)
            .unwrap_or_else(|| panic!("no such instruction: {line}"));
        if (op, len as usize) != (meant, word.len() / 2) {
            wrong.push(format!("{line}: {op:?}, not {meant:?}"));
        }
        *seen.entry(name.into()).or_default() += 1;
    }
    println!(
        "{} instructions, {} names, and {unknown} that are none",
        seen.values().sum::<usize>(),
        seen.len()
    );
    let some = &wrong[..wrong.len().min(40)];
    assert!(wrong.is_empty(), "{} wrong: {some:#?}", wrong.len());
    assert!(seen.len() > 40, "{seen:?}");
}
