//! Registers, the program counter and port B. Knows cycles, not time.

use crate::Port;

const PINB: u8 = 0x03;
const DDRB: u8 = 0x04;
const PORTB: u8 = 0x05;

/// Flash of the `ATmega328P`, in 16-bit words.
pub(crate) const FLASH_WORDS: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Nop,
    Ldi {
        d: u8,
        k: u8,
    },
    Eor {
        d: u8,
        r: u8,
    },
    Dec {
        d: u8,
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
    /// BRBS and BRBC, and so BRNE, BREQ and the rest.
    Branch {
        flag: u8,
        on: bool,
        k: i16,
    },
    Rjmp {
        k: i16,
    },
}

#[allow(clippy::cast_possible_truncation)]
fn decode(word: u16) -> Option<Op> {
    let d = (word >> 4 & 0x1f) as u8;
    let a = (word >> 5 & 0x30 | word & 0x0f) as u8;
    Some(match word >> 12 {
        0 if word == 0 => Op::Nop,
        0x2 if word & 0xfc00 == 0x2400 => Op::Eor {
            d,
            r: (word >> 5 & 0x10 | word & 0x0f) as u8,
        },
        0x9 if word & 0xfe0f == 0x940a => Op::Dec { d },
        0x9 if word & 0xfd00 == 0x9800 => Op::Bit {
            a: (word >> 3 & 0x1f) as u8,
            bit: (word & 7) as u8,
            set: word & 0x0200 != 0,
        },
        0xb if word & 0x0800 == 0 => Op::In { d, a },
        0xb => Op::Out { a, r: d },
        0xc => Op::Rjmp {
            k: (word << 4).cast_signed() >> 4,
        },
        0xe => Op::Ldi {
            d: 16 + (d & 0x0f),
            k: (word >> 4 & 0xf0 | word & 0x0f) as u8,
        },
        0xf if word & 0x0800 == 0 => Op::Branch {
            flag: (word & 7) as u8,
            on: word & 0x0400 == 0,
            k: (word << 6).cast_signed() >> 9,
        },
        _ => return None,
    })
}

#[derive(Debug)]
pub(crate) struct Cpu {
    /// The program, for messages.
    flash: Vec<u16>,
    /// The same, decoded once: decoding is most of what an instruction costs.
    ops: Vec<Option<Op>>,
    regs: [u8; 32],
    sreg: u8,
    pc: usize,
    pub(crate) cycles: u64,
    pub(crate) port_b: Port,
    /// What the input buffers of port B read.
    pub(crate) pin_b: u8,
}

const Z: u8 = 1;
const N: u8 = 2;
const V: u8 = 3;
const S: u8 = 4;

impl Cpu {
    /// `program` fits in the flash; the rest of it stays erased.
    pub(crate) fn new(program: &[u16]) -> Self {
        let mut flash = vec![0xffff; FLASH_WORDS];
        flash[..program.len()].copy_from_slice(program);
        let ops = flash.iter().map(|&word| decode(word)).collect();
        Self {
            flash,
            ops,
            regs: [0; 32],
            sreg: 0,
            pc: 0,
            cycles: 0,
            port_b: Port::default(),
            pin_b: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.regs = [0; 32];
        self.sreg = 0;
        self.pc = 0;
        self.cycles = 0;
        self.port_b = Port::default();
        self.pin_b = 0;
    }

    fn flag(&self, flag: u8) -> bool {
        self.sreg & 1 << flag != 0
    }

    /// Flags of a logic or DEC result. C stays as it was.
    fn set_flags(&mut self, result: u8, overflow: bool) {
        let negative = result & 0x80 != 0;
        self.sreg &= !(1 << Z | 1 << N | 1 << V | 1 << S);
        self.sreg |= u8::from(result == 0) << Z
            | u8::from(negative) << N
            | u8::from(overflow) << V
            | u8::from(negative != overflow) << S;
    }

    fn read_io(&self, a: u8) -> Option<u8> {
        match a {
            PINB => Some(self.pin_b),
            DDRB => Some(self.port_b.ddr),
            PORTB => Some(self.port_b.port),
            _ => None,
        }
    }

    fn write_io(&mut self, a: u8, value: u8) -> Option<()> {
        match a {
            // Writing ones to PINB flips PORTB.
            PINB => self.port_b.port ^= value,
            DDRB => self.port_b.ddr = value,
            PORTB => self.port_b.port = value,
            _ => return None,
        }
        Some(())
    }

    /// Cycles the next instruction takes, from the registers as they are.
    #[inline]
    pub(crate) fn next_cost(&self) -> u64 {
        match self.ops[self.pc] {
            Some(Op::Rjmp { .. } | Op::Bit { .. }) => 2,
            Some(Op::Branch { flag, on, .. }) if self.flag(flag) == on => 2,
            _ => 1,
        }
    }

    /// Runs one instruction, which takes `cost`, its [`Cpu::next_cost`]. The
    /// error says what is not simulated.
    #[inline]
    pub(crate) fn step(&mut self, cost: u64) -> Result<(), String> {
        let at = self.pc;
        let word = self.flash[at];
        let unsupported = |what| format!("{what} {word:#06x} at {:#06x}", at * 2);
        let op = self.ops[at].ok_or_else(|| unsupported("instruction"))?;
        let mut next = at + 1;
        match op {
            Op::Nop => {}
            Op::Ldi { d, k } => self.regs[usize::from(d)] = k,
            Op::Eor { d, r } => {
                let result = self.regs[usize::from(d)] ^ self.regs[usize::from(r)];
                self.regs[usize::from(d)] = result;
                self.set_flags(result, false);
            }
            Op::Dec { d } => {
                let result = self.regs[usize::from(d)].wrapping_sub(1);
                self.regs[usize::from(d)] = result;
                self.set_flags(result, result == 0x7f);
            }
            Op::In { d, a } => {
                let value = self.read_io(a);
                self.regs[usize::from(d)] = value.ok_or_else(|| unsupported("I/O read"))?;
            }
            Op::Out { a, r } => {
                let done = self.write_io(a, self.regs[usize::from(r)]);
                done.ok_or_else(|| unsupported("I/O write"))?;
            }
            Op::Bit { a, bit, set } => {
                let mask = 1 << bit;
                // On PINB, SBI flips only its own bit and CBI does nothing.
                let old = if a == PINB { Some(0) } else { self.read_io(a) };
                let old = old.ok_or_else(|| unsupported("I/O bit"))?;
                let new = if set { old | mask } else { old & !mask };
                self.write_io(a, new);
            }
            Op::Branch { flag, on, k } => {
                if self.flag(flag) == on {
                    next = next.wrapping_add_signed(isize::from(k));
                }
            }
            Op::Rjmp { k } => next = next.wrapping_add_signed(isize::from(k)),
        }
        // The program counter wraps around the flash.
        self.pc = next % FLASH_WORDS;
        self.cycles += cost;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Cpu {
        fn run(&mut self) -> Result<(), String> {
            self.step(self.next_cost())
        }
    }

    #[test]
    fn decodes_what_avr_gcc_writes() {
        // Encodings from the AVR instruction set manual.
        assert_eq!(
            decode(0x9a25),
            Some(Op::Bit {
                a: DDRB,
                bit: 5,
                set: true
            })
        );
        assert_eq!(
            decode(0x982d),
            Some(Op::Bit {
                a: PORTB,
                bit: 5,
                set: false
            })
        );
        assert_eq!(decode(0xef0f), Some(Op::Ldi { d: 16, k: 0xff }));
        assert_eq!(
            decode(0xf7f1),
            Some(Op::Branch {
                flag: Z,
                on: false,
                k: -2
            })
        );
        assert_eq!(decode(0xcfff), Some(Op::Rjmp { k: -1 }));
        assert_eq!(decode(0xb115), Some(Op::In { d: 17, a: PORTB }));
        assert_eq!(decode(0xb915), Some(Op::Out { a: PORTB, r: 17 }));
        assert_eq!(decode(0x2712), Some(Op::Eor { d: 17, r: 18 }));
        assert_eq!(decode(0x951a), Some(Op::Dec { d: 17 }));
        assert_eq!(decode(0xffff), None);
    }

    #[test]
    fn dec_overflows_only_from_0x80() {
        let mut cpu = Cpu::new(&[0xe800, 0x950a, 0x950a]); // ldi r16,0x80; dec; dec
        cpu.run().unwrap();
        cpu.run().unwrap();
        assert!(cpu.flag(V) && cpu.flag(S) && !cpu.flag(N));
        cpu.run().unwrap();
        assert!(!cpu.flag(V));
    }

    #[test]
    fn sbi_on_pinb_flips_only_its_own_bit() {
        let mut cpu = Cpu::new(&[0x9a28, 0x9a1d, 0x981d, 0x9a1d]); // sbi PORTB,0; sbi, cbi, sbi PINB,5
        cpu.pin_b = 0xff;
        for port in [0x01, 0x21, 0x21, 0x01] {
            cpu.run().unwrap();
            assert_eq!(cpu.port_b.port, port);
        }
    }

    #[test]
    fn stops_at_what_it_does_not_know() {
        let error = Cpu::new(&[]).run().unwrap_err();
        assert_eq!(error, "instruction 0xffff at 0x0000");
    }
}
