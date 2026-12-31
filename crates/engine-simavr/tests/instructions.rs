//! Every instruction of the `ATmega328P`, and of the `ATmega2560`, on the Rust
//! engine and on simavr, written in every way the chip has a word for: all it
//! does to the registers, the flags, the stack pointer and the RAM, and the
//! cycles it takes, which are also those of the instruction set manual.
//!
//! What comes out goes to the folder `PROTOBENCH_ACCURACY` names, as
//! [`protobench_accuracy`] says. Needs the bridge:
//! `make -C tools/simavr-bridge`, then
//! `cargo test -p protobench-engine-simavr --test instructions -- --ignored`.

#[path = "../../engine-avr/tests/asm/mod.rs"]
mod asm;
#[path = "instructions/forms.rs"]
mod forms;
#[path = "instructions/layout.rs"]
mod layout;
mod rig;

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use forms::{Form, RAMPZ};
use layout::{Case as Trial, Did, Goes, Program, lay_out, most};
use protobench_accuracy::{Case, Measure, Reference, Unit};
use protobench_contracts::Hertz;
use rig::{B, C, D, MEGA, Rig, UNO};

/// A cycle of the clock, in picoseconds.
const CYCLE: u64 = 62_500;
/// The fewest times an instruction is tried, however few words it has.
const LEAST: usize = 200;

fn bridge() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/simavr-bridge/simavr-bridge")
}

fn clock() -> Hertz {
    Hertz::new(16_000_000).unwrap()
}

/// A small xorshift, so that a run is the same as the one before it, and the
/// chip the cases are for.
pub(crate) struct Random {
    state: u64,
    pub(crate) rig: Rig,
}

impl Random {
    pub(crate) fn below(&mut self, n: u16) -> u16 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        u16::try_from(self.state >> 33 & 0xffff).unwrap() % n
    }

    /// A word of the flash, or a byte of it.
    pub(crate) fn far(&mut self, n: usize) -> usize {
        if let Ok(n) = u16::try_from(n) {
            return self.below(n).into();
        }
        let high = usize::from(self.below(0x8000)) << 15;
        (high | usize::from(self.below(0x8000))) % n
    }
}

/// The trials of a form, a flash full at a time, always the same ones.
fn trials(rig: Rig, form: &Form, number: usize) -> Vec<(Vec<Trial>, Program)> {
    let seed = 0x9e37_79b9_7f4a_7c15 ^ (u64::try_from(number).unwrap() + 1) << 20;
    let mut random = rig.random(seed);
    let words: Vec<u16> = form
        .words
        .iter()
        .copied()
        .cycle()
        .take(form.words.len().max(LEAST))
        .collect();
    words
        .chunks(most(form.is_far))
        .map(|words| {
            let mut trials: Vec<Trial> = words
                .iter()
                .map(|word| (form.make)(*word, &mut random))
                .collect();
            let program = lay_out(&mut trials, &mut random);
            (trials, program)
        })
        .collect()
}

fn on_ours(rig: Rig, program: &Program) -> (Vec<Option<Did>>, Option<String>) {
    program.run(rig, &mut *rig.ours(&program.words))
}

fn on_simavr(rig: Rig, program: &Program) -> (Vec<Option<Did>>, Option<String>) {
    program.run(rig, &mut *rig.simavr(&program.words))
}

/// What to say of a trial that did not come out the same.
fn difference(
    rig: Rig,
    trial: &Trial,
    ours: Option<&Did>,
    theirs: Option<&Did>,
    why: &str,
) -> String {
    let next = trial.words.get(1).copied().unwrap_or(0);
    let text = rig.text(trial.words[0], next);
    let (ours, theirs) = match (ours, theirs) {
        (Some(ours), Some(theirs)) => {
            let at = ours.iter().zip(theirs).take_while(|(a, b)| a == b).count();
            (
                format!("{:02x?}", ours.get(at)),
                format!("{:02x?}", theirs.get(at)),
            )
        }
        (ours, theirs) => (
            format!("got there: {}", ours.is_some()),
            format!("got there: {}", theirs.is_some()),
        ),
    };
    format!(
        "{text}: ours {ours}, simavr {theirs}; words {:04x?}, registers {:02x?}, flags {:#04x}{why}",
        trial.words, trial.registers, trial.flags
    )
}

/// Tries a form on both engines.
fn compare(rig: Rig, form: &Form, number: usize) -> Case {
    let mut case = Case::new(form.name);
    let mut tried = BTreeSet::new();
    let mut took = BTreeSet::new();
    for (trials, program) in trials(rig, form, number) {
        let (ours, our_end) = on_ours(rig, &program);
        let (theirs, their_end) = on_simavr(rig, &program);
        let why: String = [("ours", our_end), ("simavr", their_end)]
            .into_iter()
            .filter_map(|(who, end)| end.map(|end| format!("; {who} stopped: {end}")))
            .collect();
        for (n, trial) in trials.iter().enumerate() {
            tried.insert(trial.words[0]);
            let (ours, theirs) = (ours[n].as_ref(), theirs[n].as_ref());
            let cycles = |did: Option<&Did>| did.and_then(|did| program.cycles(n, did));
            let (our_cycles, their_cycles) = (cycles(ours), cycles(theirs));
            took.extend(our_cycles);
            let apart = match (our_cycles, their_cycles) {
                (Some(ours), Some(theirs)) => {
                    f64::from(u32::try_from(ours.abs_diff(theirs)).unwrap_or(u32::MAX))
                }
                _ => f64::NAN,
            };
            let same = ours == theirs && our_cycles == Some(form.cycles);
            case.saw(same, apart, || difference(rig, trial, ours, theirs, &why));
        }
    }
    let count = |n: usize| u64::try_from(n).unwrap();
    case.facts.insert("words".into(), count(tried.len()));
    case.facts.insert("words_of".into(), count(form.of));
    case.facts.insert("cycles".into(), form.cycles);
    if took.len() == 1 {
        case.facts
            .extend(took.pop_first().map(|n| ("ours".into(), n)));
    }
    case
}

/// Does `each` for every form, on all the processors there are.
fn for_all<T: Send>(forms: &[Form], each: impl Fn(&Form, usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(2, usize::from) {
            scope.spawn(|| {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    let Some(form) = forms.get(number) else {
                        break;
                    };
                    let one = each(form, number);
                    done.lock().unwrap().push((number, one));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|(number, _)| *number);
    done.into_iter().map(|(_, one)| one).collect()
}

/// Every word of every instruction, each once at least and with anything in
/// the registers, the flags and the RAM.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn every_instruction_does_what_it_does_in_simavr() {
    on_both(UNO, "instructions");
}

/// The same on the larger chip: those it shares with the smaller one do the
/// same with more memory around, and those that reach past 64 KB of flash and
/// 128 are here too.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn every_instruction_of_the_atmega2560_does_what_it_does_in_simavr() {
    on_both(MEGA, "instructions-atmega2560");
}

fn on_both(rig: Rig, id: &str) {
    let measure = Measure {
        id: id.into(),
        against: Reference::Simavr,
        unit: Unit::Cycles,
        cases: for_all(&forms::all(rig), |form, number| compare(rig, form, number)),
    };
    println!("{}", measure.told());
    measure.keep().unwrap();
    // Each was tried, whatever came out.
    assert!(measure.compared() > 60_000, "{}", measure.compared());
    assert!(measure.is_whole(), "{}", measure.told());
}

/// The same trials on the Rust engine alone: each gets to its end, and takes
/// the cycles of the manual. This needs no simavr, so it runs everywhere.
#[test]
fn every_instruction_takes_the_cycles_of_the_manual() {
    takes_its_cycles(UNO);
}

#[test]
fn every_instruction_of_the_atmega2560_takes_the_cycles_of_the_manual() {
    takes_its_cycles(MEGA);
}

fn takes_its_cycles(rig: Rig) {
    let wrong = for_all(&forms::all(rig), |form, number| {
        let mut wrong = Vec::new();
        for (trials, program) in trials(rig, form, number) {
            let (all, end) = on_ours(rig, &program);
            for (n, (trial, did)) in trials.iter().zip(&all).enumerate() {
                let cycles = did.as_ref().and_then(|did| program.cycles(n, did));
                if cycles != Some(form.cycles) || end.is_some() {
                    wrong.push(format!(
                        "{}, {:04x?}: {cycles:?} cycles, not {}, {end:?}",
                        form.name, trial.words, form.cycles
                    ));
                }
            }
        }
        wrong
    });
    let wrong: Vec<String> = wrong.into_iter().flatten().collect();
    assert!(
        wrong.is_empty(),
        "{} trials: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(5)]
    );
}

/// Where simavr 1.6 is wrong and the datasheet says so. Nothing above tries
/// these on it.
///
/// - "Writing a logic one to `PINxn` toggles the value of `PORTxn`,
///   independent on the value of `DDRxn`. The SBI instruction can be used to
///   toggle one single bit in a port." (Toggling the Pin.) simavr writes the
///   whole register back, and turns over every pin that reads high.
/// - A skip goes over one word when one word follows. simavr takes ADIW and
///   SBIW of a constant that ends in 0xC to 0xF for a CALL or a JMP, and goes
///   over two.
/// - `RAMPZ` of the `ATmega2560` has the two bits that 256 KB of flash need,
///   and those it has not read as zero. ELPM of the last byte with Z+ goes
///   around to the first, and simavr leaves a third bit up.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn where_simavr_is_wrong_the_datasheet_is_right() {
    let mut random = UNO.random(0x3c6e_f372_fe94_f82b);
    let plain = |words: Vec<u16>, random: &mut Random| Trial {
        words,
        after: 0,
        goes: Goes::On,
        registers: [0; 32].map(|_: u8| u8::try_from(random.below(256)).unwrap()),
        flags: 0,
        stack: 0x8ff,
        memory: Vec::new(),
        looks: Vec::new(),
    };

    // SBI on PINC, with anything on port C: only the bit named moves.
    let mut toggles = Vec::new();
    for word in 0x9a30..=0x9a35_u16 {
        for _ in 0..8 {
            let mut trial = plain(vec![word], &mut random);
            let held = u8::try_from(random.below(128)).unwrap();
            trial.memory.push((0x28, held));
            toggles.push((trial, held ^ 1 << (word & 7)));
        }
    }
    // SBRS of a bit that is up, over ADIW or SBIW, and then INC of r16.
    let mut skips = Vec::new();
    for pair in 0..4 {
        for word in [0x960c, 0x970c, 0x96cf, 0x97cf] {
            let mut trial = plain(vec![0xfe17, word | pair << 4, 0x9503], &mut random);
            trial.registers[1] |= 0x80;
            trial.after = 1;
            let after = trial.registers[16].wrapping_add(1);
            skips.push((trial, after));
        }
    }

    // ELPM of the last byte of the flash, to any register but those of Z.
    let mut ends = Vec::new();
    for d in 0..30 {
        let mut trial = plain(vec![0x9007 | d << 4], &mut random);
        trial.stack = 0x21ff;
        (trial.registers[30], trial.registers[31]) = (0xff, 0xff);
        trial.memory.push((RAMPZ, 3));
        trial.looks.push(RAMPZ);
        ends.push((trial, 0));
    }

    let mut cases = Vec::new();
    // The cycles each takes, and those from its end to what tells it: r16, the
    // 17th thing put out on port D, or RAMPZ, after all the registers, the
    // three that are read before they are put out, and an LDS. For the first
    // it is what port C shows at once.
    for (name, rig, trials, cycles, told) in [
        ("SBI on PINx turns over one pin", UNO, toggles, 2, None),
        (
            "a skip over ADIW or SBIW goes over one word",
            UNO,
            skips,
            2,
            Some(17),
        ),
        (
            "ELPM with Z+ goes from the last byte to the first",
            MEGA,
            ends,
            3,
            Some(32 + 3 * 2 + 3),
        ),
    ] {
        random.rig = rig;
        let (mut trials, right): (Vec<Trial>, Vec<u8>) = trials.into_iter().unzip();
        let program = lay_out(&mut trials, &mut random);
        let is_right = |did: Option<&Did>, n: usize| {
            let Some(did) = did else { return false };
            let down = did.iter().position(|(_, ports)| ports[B] & 1 == 0);
            let Some(down) = down else { return false };
            if program.cycles(n, did) != Some(cycles) {
                return false;
            }
            let Some(told) = told else {
                return did[down].1[C] == right[n];
            };
            let at = did[down].0 + told;
            let shown = did.iter().take_while(|(cycle, _)| *cycle <= at).last();
            shown.is_some_and(|(_, ports)| ports[D] == right[n])
        };
        let (ours, theirs) = (on_ours(rig, &program).0, on_simavr(rig, &program).0);
        let mut case = Case::new(name);
        for (n, trial) in trials.iter().enumerate() {
            case.saw(is_right(ours[n].as_ref(), n), 0.0, || {
                difference(rig, trial, ours[n].as_ref(), theirs[n].as_ref(), "")
            });
        }
        let simavr = (0..trials.len()).filter(|n| is_right(theirs[*n].as_ref(), *n));
        let simavr = u64::try_from(simavr.count()).unwrap();
        // The day simavr has it right, it goes above with the rest.
        assert!(simavr < case.compared, "simavr has it right now: {name}");
        case.facts.insert("simavr".into(), simavr);
        cases.push(case);
    }
    let measure = Measure {
        id: "instructions-datasheet".into(),
        against: Reference::Datasheet,
        unit: Unit::Cycles,
        cases,
    };
    println!("{}", measure.told());
    measure.keep().unwrap();
    assert!(measure.is_whole(), "{}", measure.told());
}
