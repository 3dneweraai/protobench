//! Instructions as text, the way avr-objdump writes them.

use crate::{
    chip::{Chip, M328p},
    op::{Imm, Mode, One, Op, Two, decode, is_long},
};

/// The instruction `word`, which is at the address `at`, in bytes, as text,
/// and the bytes it takes. `next` is the word after it, for the long ones. A
/// register of the I/O is told by its name, and where a jump goes by its
/// address.
pub fn disassemble(word: u16, next: u16, at: u16) -> (String, u16) {
    text::<M328p>(word, next, at)
}

/// The same, on any chip.
pub(crate) fn text<C: Chip>(word: u16, next: u16, at: u16) -> (String, u16) {
    let Some(op) = decode(word, next) else {
        let text = if word == 0x9598 {
            "break".to_owned()
        } else {
            format!(".word {word:#06x}")
        };
        return (text, 2);
    };
    let size = if is_long(word) { 4 } else { 2 };
    (write::<C>(op, word, at), size)
}

fn write<C: Chip>(op: Op, word: u16, at: u16) -> String {
    // The flash goes around: 32 KB of it.
    let to = |words: i16| {
        at.wrapping_add_signed(words.wrapping_mul(2))
            .wrapping_add(2)
            & 0x7fff
    };
    match op {
        Op::Nop => "nop".into(),
        Op::Wdr => "wdr".into(),
        Op::Sleep => "sleep".into(),
        Op::Two { op, d, r } => {
            let name = match op {
                Two::Add if d == r => return format!("lsl r{d}"),
                Two::Adc if d == r => return format!("rol r{d}"),
                Two::And if d == r => return format!("tst r{d}"),
                Two::Eor if d == r => return format!("clr r{d}"),
                Two::Add => "add",
                Two::Adc => "adc",
                Two::Sub => "sub",
                Two::Sbc => "sbc",
                Two::Cp => "cp",
                Two::Cpc => "cpc",
                Two::And => "and",
                Two::Or => "or",
                Two::Eor => "eor",
                Two::Mov => "mov",
            };
            format!("{name} r{d}, r{r}")
        }
        Op::Imm { op, d, k } => {
            let name = match op {
                Imm::Ldi => "ldi",
                Imm::Cpi => "cpi",
                Imm::Subi => "subi",
                Imm::Sbci => "sbci",
                Imm::Andi => "andi",
                Imm::Ori => "ori",
            };
            format!("{name} r{d}, {k:#04x}")
        }
        Op::One { op, d } => {
            let name = match op {
                One::Com => "com",
                One::Neg => "neg",
                One::Swap => "swap",
                One::Inc => "inc",
                One::Asr => "asr",
                One::Lsr => "lsr",
                One::Ror => "ror",
                One::Dec => "dec",
            };
            format!("{name} r{d}")
        }
        Op::Movw { d, r } => format!("movw r{d}, r{r}"),
        Op::Word { d, k, sub } => {
            format!("{} r{d}, {k:#04x}", if sub { "sbiw" } else { "adiw" })
        }
        Op::Mul {
            d,
            r,
            signed,
            fraction,
        } => {
            let name = match (fraction, signed) {
                (false, (false, _)) => "mul",
                (false, (true, true)) => "muls",
                (false, (true, false)) => "mulsu",
                (true, (false, _)) => "fmul",
                (true, (true, true)) => "fmuls",
                (true, (true, false)) => "fmulsu",
            };
            format!("{name} r{d}, r{r}")
        }
        Op::In { d, a } => format!("in r{d}, {}", io::<C>(a)),
        Op::Out { a, r } => format!("out {}, r{r}", io::<C>(a)),
        Op::Bit { a, bit, set } => {
            format!("{} {}, {bit}", if set { "sbi" } else { "cbi" }, io::<C>(a))
        }
        Op::SkipBit { a, bit, set } => {
            format!(
                "{} {}, {bit}",
                if set { "sbis" } else { "sbic" },
                io::<C>(a)
            )
        }
        Op::SkipReg { r, bit, set } => {
            format!("{} r{r}, {bit}", if set { "sbrs" } else { "sbrc" })
        }
        Op::Cpse { d, r } => format!("cpse r{d}, r{r}"),
        Op::Branch { flag, on, k } => {
            const SET: [&str; 8] = [
                "brcs", "breq", "brmi", "brvs", "brlt", "brhs", "brts", "brie",
            ];
            const CLEAR: [&str; 8] = [
                "brcc", "brne", "brpl", "brvc", "brge", "brhc", "brtc", "brid",
            ];
            let names = if on { SET } else { CLEAR };
            format!("{} {:#06x}", names[usize::from(flag & 7)], to(k.into()))
        }
        Op::Flag { flag, on } => {
            const NAMES: [char; 8] = ['c', 'z', 'n', 'v', 's', 'h', 't', 'i'];
            let name = NAMES[usize::from(flag & 7)];
            format!("{}{name}", if on { "se" } else { "cl" })
        }
        Op::Bst { d, bit } => format!("bst r{d}, {bit}"),
        Op::Bld { d, bit } => format!("bld r{d}, {bit}"),
        Op::Rjmp { k } => format!("rjmp {:#06x}", to(k)),
        Op::Rcall { k } => format!("rcall {:#06x}", to(k)),
        Op::Jmp { k } => format!("jmp {:#06x}", u32::from(k) * 2),
        Op::Call { k } => format!("call {:#06x}", u32::from(k) * 2),
        Op::Ijmp => "ijmp".into(),
        Op::Icall => "icall".into(),
        Op::Ret { interrupt } => if interrupt { "reti" } else { "ret" }.into(),
        Op::Push { r } => format!("push r{r}"),
        Op::Pop { d } => format!("pop r{d}"),
        Op::Load { d, pointer, mode } => match address(pointer, mode) {
            (true, at) => format!("ldd r{d}, {at}"),
            (false, at) => format!("ld r{d}, {at}"),
        },
        Op::Store { r, pointer, mode } => match address(pointer, mode) {
            (true, at) => format!("std {at}, r{r}"),
            (false, at) => format!("st {at}, r{r}"),
        },
        Op::Lds { d, k } => format!("lds r{d}, {}", data::<C>(k)),
        Op::Sts { r, k } => format!("sts {}, r{r}", data::<C>(k)),
        // The first of the three names no register: it is always r0.
        Op::Lpm { .. } if word == 0x95c8 => "lpm".into(),
        Op::Spm => "spm".into(),
        Op::Lpm { d, after } => format!("lpm r{d}, Z{}", if after { "+" } else { "" }),
    }
}

/// A register of the I/O by the address IN and OUT give it.
fn io<C: Chip>(a: u8) -> String {
    let register = C::register(0x20 + u16::from(a));
    register.map_or_else(|| format!("{a:#04x}"), |(_, name, ..)| name.to_owned())
}

/// What is at an address of the data: a register of the I/O by its name.
fn data<C: Chip>(at: u16) -> String {
    let register = C::register(at);
    register.map_or_else(|| format!("{at:#06x}"), |(_, name, ..)| name.to_owned())
}

/// Where an access by a pointer goes, and whether it is at a distance from
/// it, which has another name.
fn address(pointer: u8, mode: Mode) -> (bool, String) {
    let name = match pointer {
        26 => 'X',
        28 => 'Y',
        _ => 'Z',
    };
    match mode {
        Mode::Offset(0) => (false, name.into()),
        Mode::Offset(q) => (true, format!("{name}+{q}")),
        Mode::After => (false, format!("{name}+")),
        Mode::Before => (false, format!("-{name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instruction_reads_as_avr_objdump_writes_it() {
        for (word, next, at, text) in [
            (0x0000, 0, 0, "nop"),
            (0x9a25, 0, 0, "sbi DDRB, 5"),
            (0xe604, 0, 0, "ldi r16, 0x64"),
            (0xb98a, 0, 0, "out DDRD, r24"),
            (0xf7f1, 0, 0x08, "brne 0x0006"),
            (0xcffb, 0, 0x0a, "rjmp 0x0002"),
            (0x940e, 0x0053, 0, "call 0x00a6"),
            (0x9180, 0x0100, 0, "lds r24, 0x0100"),
            (0x9180, 0x00c0, 0, "lds r24, UCSR0A"),
            (0x93cf, 0, 0, "push r28"),
            (0x1f99, 0, 0, "rol r25"),
            (0x2411, 0, 0, "clr r1"),
            (0x8389, 0, 0, "std Y+1, r24"),
            (0x9001, 0, 0, "ld r0, Z+"),
            (0x9631, 0, 0, "adiw r30, 0x01"),
            (0x9518, 0, 0, "reti"),
            (0x94f8, 0, 0, "cli"),
            (0x95c8, 0, 0, "lpm"),
            (0x95e8, 0, 0, "spm"),
            (0x9598, 0, 0, "break"),
            (0xffff, 0, 0, ".word 0xffff"),
        ] {
            let size = if text.contains("call 0x") || text.starts_with("lds") {
                4
            } else {
                2
            };
            assert_eq!(disassemble(word, next, at), (text.to_owned(), size));
        }
    }
}
