//! From what asks for an interrupt to the first thing its handler does.
//!
//! "The interrupt execution response for all the enabled AVR interrupts is
//! four clock cycles minimum", the jump of the vector takes three, an
//! instruction under way is finished first, and asleep it takes four more
//! (6.7.1). The handler turns PB5 over with SBI, which takes two.

use super::*;
use crate::asm::*;
use protobench_engine_avr::{pb, pc, pd};

/// What the program does while it waits.
#[derive(Clone, Copy)]
struct Waits {
    name: &'static str,
    code: &'static [u16],
    /// The cycles of each instruction, in the order they run, over and over.
    /// None of them when it sleeps.
    takes: &'static [u64],
}

/// `lpm`, of 3 cycles, `rcall` over the next instruction, of 3, and `ret`,
/// of 4.
const LPM: u16 = 0x95c8;
const RCALL_OVER: u16 = 0xd001;
const RET: u16 = 0x9508;

const WAITS: [Waits; 5] = [
    Waits {
        name: "asleep",
        code: &[SLEEP, 0xcffe],
        takes: &[],
    },
    Waits {
        name: "in instructions of 2 cycles",
        code: &[0xcfff],
        takes: &[2],
    },
    Waits {
        name: "in instructions of 1 and 2 cycles",
        code: &[NOP, 0xcffe],
        takes: &[1, 2],
    },
    Waits {
        name: "in instructions of 2 and 3 cycles",
        code: &[LPM, 0xcffe],
        takes: &[3, 2],
    },
    Waits {
        name: "in instructions of 2 to 4 cycles",
        code: &[RCALL_OVER, 0xcffe, RET],
        takes: &[3, 4, 2],
    },
];

impl Waits {
    /// When PB5 turns over, with the flag up at the cycle `flag` and the wait
    /// begun at `began`.
    fn answers(&self, began: u64, flag: u64) -> u64 {
        if self.takes.is_empty() {
            return flag + 4 + 4 + 3 + 2;
        }
        let mut ends = began;
        let mut takes = self.takes.iter().cycle();
        while ends < flag {
            ends += takes.next().unwrap();
        }
        ends + 4 + 3 + 2
    }

    /// The program: `setup`, which starts at cycle 5, `late` cycles of
    /// nothing, `last`, SEI, and the wait. And when `last` is over, a cycle
    /// before the wait begins.
    fn program(&self, setup: &[u16], late: usize, last: &[u16], vector: usize) -> (Vec<u16>, u64) {
        // Each write is of three words and takes three cycles.
        let main = words![
            sbi(DDRB, 5),
            setup.to_vec(),
            vec![NOP; late],
            last.to_vec(),
            SEI,
            self.code.to_vec(),
        ];
        let over = 5 + setup.len() + late + last.len();
        let program = program(&main, vector, &[sbi(PINB, 5), RETI]);
        (program, u64::try_from(over).unwrap())
    }
}

/// The flags of a timer: its bit in `TIMSKn`, and its vector.
const FLAGS: [(&str, u16); 3] = [("compare A", 2), ("compare B", 4), ("overflow", 1)];

/// One flag of one timer, once: when PB5 turned over, and when it was to.
fn timed(timer: usize, flag: usize, waits: Waits, divided: u64, late: usize) -> (Option<u64>, u64) {
    let (control, compare, mask, vectors) = [
        (0x45, 0x47, TIMSK0, 14),
        (0x81, 0x88, TIMSK1, 11),
        (0xb1, 0xb3, TIMSK2, 7),
    ][timer];
    let select = match (divided, timer) {
        (1, _) => 1,
        (8, _) => 2,
        (_, 2) => 4,
        _ => 3,
    };
    let count = 40;
    let mut setup = [put(0x53, 1), put(mask, FLAGS[flag].1)].concat();
    if timer == 1 {
        for x in 0..2 {
            setup.extend(put(compare + 2 * x + 1, 0));
            setup.extend(put(compare + 2 * x, count));
        }
    } else {
        setup.extend(put(compare, count));
        setup.extend(put(compare + 1, count));
    }
    let start = put(control, select);
    let (program, starts) = waits.program(&setup, late, &start, vectors + flag);
    // The prescaler runs from the reset, whatever the timer does (16.2). The
    // flag of a match goes up a count after it (figure 14-10), and that of an
    // overflow as the count goes around.
    let counts = match (flag, timer) {
        (2, 1) => 65_536,
        (2, _) => 256,
        _ => u64::from(count) + 1,
    };
    let up = divided * (starts / divided + counts);
    let said = waits.answers(starts + 1, up);
    let trace = follow(&program, Vec::new(), said + 20);
    (flips(&trace, pb(5)).first().copied(), said)
}

#[test]
fn an_interrupt_is_answered_in_the_cycles_the_datasheet_says() {
    let mut cases = Vec::new();
    for timer in 0..3 {
        let mut case = Case::new(format!("timer {timer}"));
        for (flag, (name, _)) in FLAGS.into_iter().enumerate() {
            for waits in WAITS {
                for divided in [1, 8, 64] {
                    // Four million cycles, for nothing the others do not say.
                    if (timer, flag, divided) == (1, 2, 64) {
                        continue;
                    }
                    for late in 0..12 {
                        let (found, said) = timed(timer, flag, waits, divided, late);
                        let what = format!("{name}, over {divided}, {}, {late} late", waits.name);
                        same(&mut case, found, said, || what);
                    }
                }
            }
        }
        cases.push(case);
    }
    cases.push(outside());
    cases.push(changed());
    // The pin goes through a latch, a synchronizer and two more flip-flops
    // before PCIF, three edges of the clock (figure 12-1). Ours has none of
    // them, so it is three cycles early, or as much more or less as the
    // instruction under way hides.
    let early = [("a pin that changes", 6.0)];
    keep("interrupts", Unit::Cycles, cases, &early);
}

/// An edge on `INT0` or `INT1`. The datasheet draws no way in for it, so it is
/// held to the least there is.
fn outside() -> Case {
    let mut case = Case::new("an edge on INT0 or INT1");
    for n in 0..2_u16 {
        for (sense, name, before) in [
            (1, "any edge", 5.0),
            (1, "any edge", 0.0),
            (2, "falling", 5.0),
            (3, "rising", 0.0),
        ] {
            for waits in WAITS {
                let setup = [
                    put(0x53, 1),
                    put(EICRA, sense << (2 * n)),
                    // What was found while it was set up is forgotten.
                    put(0x3c, 3),
                ]
                .concat();
                let vector = INT0 + usize::from(n);
                let (program, over) = waits.program(&setup, 0, &put(0x3d, 1 << n), vector);
                for at in 200..212 {
                    let pin = pd(2 + n);
                    let inputs = vec![volts(0, pin, before), volts(at, pin, 5.0 - before)];
                    let trace = follow(&program, inputs, 260);
                    let found = flips(&trace, pb(5)).first().copied();
                    let what = format!("INT{n}, {name} at {at}, {}", waits.name);
                    same(&mut case, found, waits.answers(over + 1, at), || what);
                }
            }
        }
    }
    case
}

/// A pin that changes, on every pin but PB5, which tells, those of the
/// crystal and the reset.
fn changed() -> Case {
    let mut case = Case::new("a pin that changes");
    let pins = (0..5)
        .map(|n| (0_u16, n, pb(n)))
        .chain((0..6).map(|n| (1, n, pc(n))))
        .chain((0..8).map(|n| (2, n, pd(n))));
    for (port, n, pin) in pins {
        for waits in WAITS {
            let setup = [put(0x53, 1), put(PCMSK0 + port, 1 << n), put(0x3b, 7)].concat();
            let vector = PCINT0 + usize::from(port);
            let (program, over) = waits.program(&setup, 0, &put(PCICR, 1 << port), vector);
            for at in 200..206 {
                let inputs = vec![volts(0, pin, 0.0), volts(at, pin, 5.0)];
                let trace = follow(&program, inputs, 260);
                let found = flips(&trace, pb(5)).first().copied();
                let what = format!("PCINT{} at {at}, {}", 8 * port + n, waits.name);
                same(&mut case, found, waits.answers(over + 1, at + 3), || what);
            }
        }
    }
    case
}
