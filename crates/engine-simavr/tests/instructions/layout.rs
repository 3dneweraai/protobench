//! Lays many cases of an instruction out in the flash of one chip, and reads
//! what each did off the pins.
//!
//! A case puts the 32 registers, the flags, the stack pointer and a few bytes
//! of the RAM as it wants them, raises PB0, runs its instruction, takes PB0
//! down, and then puts everything out on port D: every register, the flags,
//! the stack pointer and the bytes it asked to look at. So the time PB0 is up
//! tells the cycles the instruction took, and what follows tells all it did.

use std::ops::Range;

use protobench_contracts::{Drive, Engine, Input, Output, PinId, Stop, Time, Volt};

use super::{
    Random,
    asm::{
        DDRB, DDRC, DDRD, PORTB, PORTD, cbi, inp, ldi, lds, out, rjmp, sbi, serial::mov, sts, words,
    },
    rig::{B, C, D, PORTS, Rig},
};

/// Words the Z register reaches alone: 128 KB.
const PAGE: usize = 0x1_0000;
/// What erased flash reads as, which is no instruction.
const ERASED: u16 = 0xffff;
/// Cycles PB0 is up for besides those of the instruction: CBI takes it down
/// as it ends.
const MARK: u64 = 2;
const JMP: u16 = 0x940c;
const SPL: u16 = 0x3d;
const SPH: u16 = 0x3e;
const SREG: u16 = 0x3f;
/// `EIND`, among the data.
const EIND: u16 = 0x5c;
/// Up on port B while the instruction runs, and once every case is over.
const RUNNING: u8 = 1;
const OVER: u8 = 2;

/// The levels outside on the pins of each port, all along.
pub(crate) const LEVELS: [u8; PORTS] = [
    0x6c, 0xa6, 0x35, 0x5a, 0xc3, 0x59, 0x26, 0x8d, 0x71, 0xe2, 0x1b,
];

/// Where the program goes on after the instruction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Goes {
    /// At the word after `words`.
    On,
    /// This many words from the one after the instruction.
    By(i16),
    /// At the word after it, though it names another: a branch not taken.
    Not,
    /// Where its second word says.
    ToWord,
    /// Where Z points, whatever `EIND` holds.
    ToZ,
    /// Where `EIND` and Z point.
    ToFarZ,
    /// Where the top of the stack says.
    ToStack,
}

/// An instruction, how the chip stands when it comes, and what to look at
/// after it.
#[derive(Debug, Clone)]
pub(crate) struct Case {
    /// The instruction, and what comes right after it.
    pub(crate) words: Vec<u16>,
    /// The cycles of what comes right after it.
    pub(crate) after: u64,
    pub(crate) goes: Goes,
    pub(crate) registers: [u8; 32],
    pub(crate) flags: u8,
    pub(crate) stack: u16,
    /// Bytes to put in the data space first, by address.
    pub(crate) memory: Vec<(u16, u8)>,
    /// And those to look at after.
    pub(crate) looks: Vec<u16>,
}

/// Cases in the flash.
pub(crate) struct Program {
    pub(crate) words: Vec<u16>,
    /// For each case, the cycles PB0 is up for that are not of the
    /// instruction.
    extras: Vec<u64>,
    /// No run takes longer, in cycles.
    limit: u64,
}

/// How many cases fit in the flash with room for where they jump to.
pub(crate) const fn most(is_far: bool) -> usize {
    if is_far { 70 } else { 110 }
}

/// Room for things in the flash after the cases.
struct Land {
    rig: Rig,
    words: Vec<u16>,
    taken: Vec<bool>,
    from: usize,
}

impl Land {
    fn is_free(&self, at: usize, size: usize) -> bool {
        at >= self.from
            && at + size <= self.rig.flash
            && self.taken[at..at + size].iter().all(|t| !t)
    }

    fn take(&mut self, at: usize, size: usize) {
        self.taken[at..at + size].fill(true);
    }

    fn put(&mut self, at: usize, words: &[u16]) {
        self.words[at..at + words.len()].copy_from_slice(words);
    }

    /// Any place where so many words are free.
    fn any(&self, random: &mut Random, size: usize) -> usize {
        self.any_of(random, size, 0..self.rig.flash)
    }

    /// The same, in a part of the flash.
    fn any_of(&self, random: &mut Random, size: usize, part: Range<usize>) -> usize {
        for _ in 0..100_000 {
            let at = self.from + random.far(self.rig.flash);
            if part.contains(&at) && self.is_free(at, size) {
                return at;
            }
        }
        panic!("the flash is full");
    }
}

/// Where an instruction that jumps is, where it lands, and whether it gets
/// from there to the end of its case in two hops, one word being free there.
#[derive(Clone, Copy)]
struct Jump {
    from: usize,
    lands: usize,
    hop: Option<usize>,
}

/// Finds places for a jump and for where it lands, and writes in the case
/// where that is.
fn place(case: &mut Case, land: &mut Land, random: &mut Random) -> Option<Jump> {
    let size = case.words.len();
    let jump = match case.goes {
        Goes::On => return None,
        Goes::Not => {
            let from = land.any(random, size + 2);
            land.take(from, size + 2);
            Jump {
                from,
                lands: from + size,
                hop: None,
            }
        }
        Goes::By(k) => loop {
            let from = land.any(random, size);
            let Some(lands) = (from + 1).checked_add_signed(isize::from(k)) else {
                continue;
            };
            if lands == from || !land.is_free(lands, 1) {
                continue;
            }
            land.take(from, size);
            if land.is_free(lands, 2) {
                land.take(lands, 2);
                break Jump {
                    from,
                    lands,
                    hop: None,
                };
            }
            land.take(lands, 1);
            let near = (lands + 1..land.rig.flash)
                .find(|at| land.is_free(*at, 2))
                .unwrap();
            land.take(near, 2);
            break Jump {
                from,
                lands,
                hop: Some(near),
            };
        },
        Goes::ToWord | Goes::ToZ | Goes::ToFarZ | Goes::ToStack => {
            let from = land.any(random, size);
            land.take(from, size);
            // A jump of two words has the highest bit of where it goes in
            // the first. Z alone stays in the first 128 KB.
            let lands = match case.goes {
                Goes::ToWord if case.words[0] & 1 == 1 => {
                    land.any_of(random, 2, PAGE..land.rig.flash)
                }
                Goes::ToWord | Goes::ToZ => land.any_of(random, 2, 0..PAGE),
                _ => land.any(random, 2),
            };
            land.take(lands, 2);
            Jump {
                from,
                lands,
                hop: None,
            }
        }
    };
    let [low, high, page, ..] = jump.lands.to_le_bytes();
    match case.goes {
        Goes::ToWord => case.words[1] = u16::from_le_bytes([low, high]),
        Goes::ToZ | Goes::ToFarZ => {
            (case.registers[30], case.registers[31]) = (low, high);
            if case.goes == Goes::ToFarZ {
                case.memory.push((EIND, page));
            } else if land.rig.is_mega() {
                let any = u8::try_from(random.below(2)).unwrap();
                case.memory.push((EIND, any));
            }
        }
        // The highest byte is the first to come off it.
        Goes::ToStack => {
            let bytes = &[low, high, page][..usize::from(land.rig.back)];
            case.memory
                .extend((case.stack + 1..).zip(bytes.iter().rev().copied()));
        }
        _ => {}
    }
    Some(jump)
}

/// Puts the chip as the case wants it. `number` is on port D when PB0 rises.
fn before(case: &Case, number: u16) -> Vec<u16> {
    let mut all = Vec::new();
    for port in [DDRB, DDRC, DDRD] {
        all.extend([ldi(16, 0xff), out(port, 16)]);
    }
    all.extend([ldi(16, 0), out(PORTB, 16)]);
    for &(at, value) in &case.memory {
        all.extend(words![ldi(16, u16::from(value)), sts(at, 16)]);
    }
    all.extend([ldi(16, number), out(PORTD, 16)]);
    let [low, high] = case.stack.to_le_bytes().map(u16::from);
    all.extend([ldi(16, high), out(SPH, 16), ldi(16, low), out(SPL, 16)]);
    let registers = (0..).zip(case.registers.map(u16::from));
    for (r, value) in registers.clone().take(16) {
        all.extend([ldi(16, value), mov(r, 16)]);
    }
    all.extend([ldi(16, u16::from(case.flags)), out(SREG, 16)]);
    all.extend(registers.skip(16).map(|(r, value)| ldi(r, value)));
    all.push(sbi(PORTB, 0));
    all
}

/// Takes PB0 down and puts everything out.
fn after(case: &Case) -> Vec<u16> {
    let mut all = vec![cbi(PORTB, 0)];
    all.extend((0..32).map(|r| out(PORTD, r)));
    for at in [SREG, SPL, SPH] {
        all.extend([inp(31, at), out(PORTD, 31)]);
    }
    for at in &case.looks {
        all.extend(words![lds(31, *at), out(PORTD, 31)]);
    }
    all
}

/// Lays the cases out, one after the other. What a case jumps to is decided
/// here, and written in it.
pub(crate) fn lay_out(cases: &mut [Case], random: &mut Random) -> Program {
    // Every case, and the few words after the last. A jump may put three more
    // bytes in the RAM, at three words each.
    let long = |case: &Case| {
        let there = if case.goes == Goes::On {
            case.words.len()
        } else {
            2
        };
        before(case, 0).len() + 3 * 3 + there + after(case).len()
    };
    let from = cases.iter().map(long).sum::<usize>() + 8;
    let rig = random.rig;
    let mut land = Land {
        rig,
        words: vec![ERASED; rig.flash],
        taken: vec![false; rig.flash],
        from,
    };
    let mut at = 0;
    let mut extras = Vec::new();
    for (number, case) in cases.iter_mut().enumerate() {
        let jump = place(case, &mut land, random);
        let start = before(case, u16::try_from(number).unwrap());
        land.put(at, &start);
        at += start.len();
        let mut extra = MARK + case.after;
        if let Some(jump) = jump {
            let to = |to: usize| {
                let [a, b, page, ..] = to.to_le_bytes();
                [JMP | u16::from(page), u16::from_le_bytes([a, b])]
            };
            land.put(at, &to(jump.from));
            at += 2;
            land.put(jump.from, &case.words);
            extra += 3 + 3;
            if let Some(near) = jump.hop {
                let by = i16::try_from(near - jump.lands - 1).unwrap();
                land.put(jump.lands, &[rjmp(by)]);
                land.put(near, &to(at));
                extra += 2;
            } else {
                land.put(jump.lands, &to(at));
            }
        } else {
            land.put(at, &case.words);
            at += case.words.len();
        }
        extras.push(extra);
        let end = after(case);
        land.put(at, &end);
        at += end.len();
    }
    land.put(at, &[sbi(PORTB, 1), rjmp(-1)]);
    assert!(at + 2 <= from, "the cases go past where they were to end");
    // What nothing runs is there to be read by ELPM.
    if rig.is_mega() {
        let free = land.words.iter_mut().zip(&land.taken).skip(from);
        for (word, _) in free.filter(|(_, taken)| !**taken) {
            *word = random.below(u16::MAX);
        }
    }
    Program {
        words: land.words,
        extras,
        limit: 1_000 + 400 * u64::try_from(cases.len()).unwrap(),
    }
}

/// What one case did: every port after each change of any, with the cycles
/// since PB0 went up.
pub(crate) type Did = Vec<(u64, [u8; PORTS])>;

impl Program {
    /// The cycles the instruction of a case took, from what the case did.
    pub(crate) fn cycles(&self, number: usize, did: &Did) -> Option<u64> {
        let (down, _) = did.iter().find(|(_, ports)| ports[B] & RUNNING == 0)?;
        down.checked_sub(self.extras[number])
    }

    /// Runs it on an engine: what each case did, as far as it got, and why it
    /// went no further.
    pub(crate) fn run(
        &self,
        rig: Rig,
        engine: &mut dyn Engine,
    ) -> (Vec<Option<Did>>, Option<String>) {
        let mut all = vec![None; self.extras.len()];
        let pins = rig.pins();
        for (pin, (port, bit)) in (0..).zip(pins.iter().copied()) {
            // PC6 is the reset of the smaller chip, and no pin of a program.
            if !rig.is_mega() && (port, bit) == (C, 6) {
                continue;
            }
            let volts = f64::from(LEVELS[port] >> bit & 1) * 5.0;
            let input = Input::Pin {
                pin: PinId(pin),
                voltage: Some(Volt(volts)),
            };
            if let Err(error) = engine.apply(Time::ZERO, input) {
                return (all, Some(error.to_string()));
            }
        }
        let end = Time::from_ps(self.limit * super::CYCLE);
        let mut ports = [0_u8; PORTS];
        let mut now: Option<(usize, u64)> = None;
        let mut out = Vec::new();
        while ports[B] & OVER == 0 {
            out.clear();
            match engine.advance(end, &mut out) {
                Ok(Stop::Output) => {}
                Ok(Stop::Deadline) => return (all, Some("it never got to the end".into())),
                Err(error) => return (all, Some(error.to_string())),
            }
            let cycle = engine.now().as_ps() / super::CYCLE;
            let was_running = ports[B] & RUNNING != 0;
            for output in &out {
                let Output::Drive { pin, drive } = *output else {
                    continue;
                };
                let high = matches!(drive, Drive::Source { voltage, .. } if voltage.0 > 2.5);
                let (port, bit) = pins[usize::from(pin.0)];
                ports[port] = ports[port] & !(1 << bit) | u8::from(high) << bit;
            }
            if !was_running && ports[B] & RUNNING != 0 {
                let number = usize::from(ports[D]);
                now = (number < all.len()).then_some((number, cycle));
                if now.is_some() {
                    all[number] = Some(Vec::new());
                }
            }
            if let Some((number, start)) = now
                && let Some(did) = &mut all[number]
            {
                did.push((cycle - start, ports));
            }
        }
        (all, None)
    }
}
