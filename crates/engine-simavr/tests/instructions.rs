//! Every instruction of the `ATmega328P` on the Rust engine and on simavr,
//! written in every way the chip has a word for: all it does to the
//! registers, the flags, the stack pointer and the RAM, and the cycles it
//! takes, which are also those of the instruction set manual.
//!
//! What comes out goes to the folder `PROTOBENCH_ACCURACY` names, as
//! [`protobench_conformance::accuracy`] says. Needs the bridge:
//! `make -C tools/simavr-bridge`, then
//! `cargo test -p protobench-engine-simavr --test instructions -- --ignored`.

#[path = "../../engine-avr/tests/asm/mod.rs"]
mod asm;
#[path = "instructions/forms.rs"]
mod forms;
#[path = "instructions/layout.rs"]
mod layout;

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use forms::Form;
use layout::{Case as Trial, Did, Goes, Program, lay_out, most};
use protobench_conformance::accuracy::{Case, Measure, Reference, Unit};
use protobench_contracts::{Hertz, Volt};
use protobench_engine_avr::{Atmega328p, disassemble};
use protobench_engine_simavr::Simavr;

/// A cycle of the clock, in picoseconds.
const CYCLE: u64 = 62_500;
const SUPPLY: Volt = Volt(5.0);
/// The fewest times an instruction is tried, however few words it has.
const LEAST: usize = 200;

fn bridge() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/simavr-bridge/simavr-bridge")
}

fn clock() -> Hertz {
    Hertz::new(16_000_000).unwrap()
}

/// A small xorshift, so that a run is the same as the one before it.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn below(&mut self, n: u16) -> u16 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u16::try_from(self.0 >> 33 & 0xffff).unwrap() % n
    }
}

/// The trials of a form, a flash full at a time, always the same ones.
fn trials(form: &Form, number: usize) -> Vec<(Vec<Trial>, Program)> {
    let seed = 0x9e37_79b9_7f4a_7c15 ^ (u64::try_from(number).unwrap() + 1) << 20;
    let mut random = Random(seed);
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

fn on_ours(program: &Program) -> (Vec<Option<Did>>, Option<String>) {
    let mut chip = Atmega328p::new(&program.words, clock(), SUPPLY).unwrap();
    program.run(&mut chip)
}

fn on_simavr(program: &Program) -> (Vec<Option<Did>>, Option<String>) {
    let mut chip = Simavr::new(bridge(), &program.words, clock(), SUPPLY).unwrap();
    program.run(&mut chip)
}

/// What to say of a trial that did not come out the same.
fn difference(trial: &Trial, ours: Option<&Did>, theirs: Option<&Did>, why: &str) -> String {
    let next = trial.words.get(1).copied().unwrap_or(0);
    let text = disassemble(trial.words[0], next, 0).0;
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
fn compare(form: &Form, number: usize) -> Case {
    let mut case = Case::new(form.name);
    let mut tried = BTreeSet::new();
    let mut took = BTreeSet::new();
    for (trials, program) in trials(form, number) {
        let (ours, our_end) = on_ours(&program);
        let (theirs, their_end) = on_simavr(&program);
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
            case.saw(same, apart, || difference(trial, ours, theirs, &why));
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
    let measure = Measure {
        id: "instructions".into(),
        against: Reference::Simavr,
        unit: Unit::Cycles,
        cases: for_all(&forms::all(), compare),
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
    let wrong = for_all(&forms::all(), |form, number| {
        let mut wrong = Vec::new();
        for (trials, program) in trials(form, number) {
            let (all, end) = on_ours(&program);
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
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn where_simavr_is_wrong_the_datasheet_is_right() {
    let mut random = Random(0x3c6e_f372_fe94_f82b);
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

    let mut cases = Vec::new();
    for (name, trials) in [
        ("SBI on PINx turns over one pin", toggles),
        ("a skip over ADIW or SBIW goes over one word", skips),
    ] {
        let (mut trials, right): (Vec<Trial>, Vec<u8>) = trials.into_iter().unzip();
        let program = lay_out(&mut trials, &mut random);
        let is_toggle = trials[0].words.len() == 1;
        // What port C shows right after SBI, or the 17th thing put out on
        // port D, which is r16.
        let is_right = |did: Option<&Did>, n: usize| {
            let Some(did) = did else { return false };
            let down = did.iter().position(|(_, ports)| ports[0] & 1 == 0);
            let Some(down) = down else { return false };
            if program.cycles(n, did) != Some(2) {
                return false;
            }
            if is_toggle {
                return did[down].1[1] == right[n];
            }
            let at = did[down].0 + 17;
            let shown = did.iter().take_while(|(cycle, _)| *cycle <= at).last();
            shown.is_some_and(|(_, ports)| ports[2] == right[n])
        };
        let (ours, theirs) = (on_ours(&program).0, on_simavr(&program).0);
        let mut case = Case::new(name);
        for (n, trial) in trials.iter().enumerate() {
            case.saw(is_right(ours[n].as_ref(), n), 0.0, || {
                difference(trial, ours[n].as_ref(), theirs[n].as_ref(), "")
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
