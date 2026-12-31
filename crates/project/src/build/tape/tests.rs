use std::io::{self, Write};

use protobench_contracts::{Span, Time};
use protobench_core::BenchError;
use protobench_engine_avr::parse_hex;

use super::{AGES, Act, Acts, Built, EVERY, FURTHEST, Tape, pack, unpack};
use crate::{Kind, Part, Project, Terminal, Wave, build};

// The same files as in the tests of the snapshots, which are a module of
// their own.
#[allow(clippy::duplicate_mod)]
#[path = "../../../tests/all/mod.rs"]
pub(super) mod all;
#[allow(clippy::duplicate_mod)]
#[path = "../../../tests/all/hand.rs"]
pub(super) mod hand;

/// What the web may take for it, the least of all, and how long that is to
/// last for any of the examples.
const LEAST: usize = 16 << 20;
const LASTS: usize = 5 * 60;

const MS: Span = Span::from_ms(1);

/// Straight to the log, where a test that passes shows nothing: what it costs
/// is there to be read.
fn tells(what: &str) {
    writeln!(io::stderr(), "{what}").unwrap();
}

fn at(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

fn example(name: &str) -> (Project, Vec<u16>) {
    let (_, project, hex) = all::EXAMPLES
        .into_iter()
        .find(|(known, ..)| *known == name)
        .unwrap();
    (Project::read(project).unwrap(), parse_hex(hex).unwrap())
}

fn state(built: &Built) -> Vec<u8> {
    let mut state = Vec::new();
    built.snapshot(&mut state).unwrap();
    state
}

/// A run with a hand on it, and what it was at before each step of it: after
/// all that was done at that instant.
struct Run {
    project: Project,
    built: Built,
    was: Vec<(Time, Vec<u8>)>,
}

impl Run {
    fn new(project: &Project, program: &[u16], most: usize) -> Self {
        let mut built = build(project, program).unwrap();
        built.remember(most);
        Self {
            project: project.clone(),
            built,
            was: Vec::new(),
        }
    }

    /// Goes on for so many steps, not all as long.
    fn steps(&mut self, count: u32) {
        for _ in 0..count {
            let n = u32::try_from(self.was.len()).unwrap();
            // What is typed is remembered when it goes by the bench.
            if n % 11 == 5 {
                self.built.type_in(b"on\nknob\n");
            } else {
                hand::does(n, &self.project, &mut self.built).unwrap();
            }
            let now = self.built.bench.now();
            self.was.push((now, state(&self.built)));
            self.goes(n);
        }
    }

    /// The `n`th step itself, with nothing done before it.
    fn goes(&mut self, n: u32) {
        let long = if n % 5 == 4 { 370 } else { 1_000 };
        let until = self.built.bench.now() + Span::from_us(long);
        self.built.run_until(until).unwrap();
        self.built.did();
    }

    /// Goes to where it was before a step, and it is what it was.
    fn sees(&mut self, step: usize) {
        let (at, was) = &self.was[step];
        self.built.seek(*at).unwrap();
        assert_eq!(self.built.bench.now(), *at, "step {step}");
        assert!(state(&self.built) == *was, "step {step} is not what it was");
    }
}

#[test]
fn every_example_goes_to_any_instant_of_its_run_and_goes_on_the_same() {
    for (name, project, hex) in all::EXAMPLES {
        let (project, program) = (Project::read(project).unwrap(), parse_hex(hex).unwrap());
        println!("{name}");
        let mut run = Run::new(&project, &program, LEAST);
        run.steps(260);
        let (end, last) = (run.built.bench.now(), state(&run.built));
        for step in [259, 130, 131, 3, 0, 199] {
            run.sees(step);
        }
        run.built.seek(end).unwrap();
        assert!(state(&run.built) == last, "{name} is not at its end again");
        assert!(!run.built.past().unwrap().is_behind, "{name}");

        // From the middle of it, with the same done to it, it goes the same.
        run.sees(150);
        run.was.truncate(151);
        run.goes(150);
        let past = run.built.past().unwrap();
        assert_eq!((past.to, past.is_behind), (past.now, false), "{name}");
        run.steps(109);
        assert_eq!(run.built.bench.now(), end, "{name}");
        assert!(state(&run.built) == last, "{name} went another way");
    }
}

#[test]
fn what_came_after_is_there_until_something_is_done() {
    let (project, program) = example("blink");
    let mut run = Run::new(&project, &program, LEAST);
    run.steps(250);
    let end = run.built.bench.now();
    run.sees(120);
    let past = run.built.past().unwrap();
    assert_eq!((past.from, past.to), (Time::ZERO, end));
    assert!(past.is_behind);
    assert_eq!(past.dropped, 0);
    run.sees(240);

    // An instant inside of a step is one to look at: the step is still whole.
    let inside = run.was[60].0 + Span::from_us(123);
    run.built.seek(inside).unwrap();
    assert_eq!(run.built.bench.now(), inside);
    run.sees(61);
    run.sees(249);

    // And one to go on from: from then on it did end there.
    run.built.seek(inside).unwrap();
    let was = state(&run.built);
    run.built.type_in(b"x");
    let past = run.built.past().unwrap();
    assert_eq!((past.now, past.to), (inside, inside));
    assert_eq!((past.is_behind, past.dropped), (false, 1));
    let typed = state(&run.built);
    assert!(typed != was, "what is typed is of the state");
    for n in 1..=150 {
        run.built.run_until(inside + Span::from_ms(n)).unwrap();
        run.built.did();
    }
    let last = state(&run.built);
    for (to, what) in [(inside, &typed), (inside + Span::from_ms(150), &last)] {
        run.built.seek(to).unwrap();
        assert!(state(&run.built) == *what, "{to:?} is not what it was");
    }
    // What was before it is as it was.
    run.sees(59);
}

#[test]
fn an_instant_it_does_not_remember_is_the_nearest_it_does() {
    let (project, program) = example("blink");
    let mut built = build(&project, &program).unwrap();
    // One that remembers nothing stays where it is.
    built.run_until(at(1)).unwrap();
    built.seek(Time::ZERO).unwrap();
    assert_eq!(built.bench.now(), at(1));
    assert_eq!(built.past(), None);

    built.remember(LEAST);
    built.seek(Time::ZERO).unwrap();
    assert_eq!(built.bench.now(), at(1));
    built.run_until(at(9)).unwrap();
    built.seek(Time::ZERO).unwrap();
    assert_eq!(built.bench.now(), at(1));
    built.seek(at(500)).unwrap();
    assert_eq!(built.bench.now(), at(9));
}

/// All there is to see on the bench: what the chip has in it, as the program
/// would read it, and what goes through every part and went since the start.
fn seen(built: &Built, parts: usize) -> (Vec<Option<u8>>, Vec<u64>, String) {
    let chip = built.avr().unwrap();
    let data = (0..0x900).map(|at| chip.data(at)).collect();
    let mut volts = Vec::new();
    for part in 0..parts {
        volts.extend([built.voltage(part), built.volt_seconds(part)]);
        volts.extend(built.currents(part));
        volts.extend(built.charges(part));
    }
    let chip = format!(
        "{:?} {} {} {} {} {} {:?} {:?}",
        built.bench.now(),
        chip.program_counter(),
        chip.stack_pointer(),
        chip.deepest_stack(),
        chip.cycles(),
        chip.is_asleep(),
        chip.timers(),
        chip.converter(),
    );
    (data, volts.into_iter().map(f64::to_bits).collect(), chip)
}

/// What is seen, and not the whole state: a stop cuts what the chip does at
/// once, and what it remembers of a loop, only to be fast, is then another.
#[test]
fn a_debugger_does_not_stop_it_on_the_way_and_what_it_stopped_goes_the_same() {
    let (project, program) = example("crossing");
    let mut run = Run::new(&project, &program, LEAST);
    run.steps(60);
    let parts = project.parts.len();
    let here = run.built.avr().unwrap().program_counter();
    run.built.avr_mut().unwrap().stop_at(&[here]);
    let from = run.built.bench.now();
    let mut stops = Vec::new();
    while run.built.bench.now() < from + Span::from_ms(40) && stops.len() < 300 {
        let ran = run.built.run_until(from + Span::from_ms(40));
        assert!(matches!(ran, Ok(()) | Err(BenchError::Paused)));
        if stops.len() % 9 == 4 {
            // One instruction, and whatever a timer does before it is over.
            let stepped = run.built.step(MS);
            assert!(matches!(stepped, Ok(()) | Err(BenchError::Paused)));
        }
        stops.push((run.built.bench.now(), seen(&run.built, parts)));
    }
    assert!(stops.len() > 20, "it stopped {} times", stops.len());
    // Of what stopped twice at an instant, that is what it was after both.
    stops.reverse();
    stops.dedup_by_key(|(at, _)| *at);
    for (at, was) in stops.iter().step_by(3).chain(stops.iter().rev().step_by(4)) {
        run.built.seek(*at).unwrap();
        let now = seen(&run.built, parts);
        assert_eq!(now.2, was.2);
        assert!(now == *was, "{at:?} is not what it was");
    }
    assert_eq!(run.built.avr().unwrap().stops(), [here]);
}

#[test]
fn a_part_burns_again_at_its_instant_and_is_whole_before_it() {
    let (project, program) = example("blink");
    let is_led = |part: &Part| matches!(part.kind, Kind::Led { .. });
    let led = project.parts.iter().position(is_led).unwrap();
    let mut run = Run::new(&project, &program, LEAST);
    run.steps(140);
    assert!(run.built.burn(led).unwrap());
    run.steps(140);
    run.built.replace(led).unwrap();
    run.steps(20);
    for (step, is_burnt) in [
        (299, false),
        (279, true),
        (140, true),
        (139, false),
        (280, false),
    ] {
        run.sees(step);
        assert_eq!(run.built.is_burnt(led), is_burnt, "step {step}");
    }
}

#[test]
fn a_generator_plays_again_what_it_was_told_at_its_instant() {
    let (mut project, program) = example("blink");
    let square = |hertz| Wave::Square { hertz, duty: 0.3 };
    project.add_generator(square(700.0), vec![Terminal::parse("D7")]);
    let mut run = Run::new(&project, &program, LEAST);
    let mut now = project.generators[0].clone();
    run.steps(140);
    now.wave = square(1_300.0);
    run.built.set_generator(0, &now);
    run.steps(140);
    now.on = false;
    run.built.set_generator(0, &now);
    run.steps(20);
    let end = run.built.bench.now();
    for step in [299, 279, 141, 139, 281, 150] {
        run.sees(step);
    }
    // To change it is another run from there on.
    run.built.set_generator(0, &now);
    let past = run.built.past().unwrap();
    assert!(!past.is_behind && past.dropped == 1 && past.to < end);
}

#[test]
fn what_a_generator_is_told_counts_in_what_it_takes() {
    let (mut project, program) = example("blink");
    let steps = (0..2_000).map(|n| (f64::from(n) / 1e3, Some(1.0)));
    let table = Wave::Table {
        steps: steps.collect(),
        every: None,
    };
    project.add_generator(table, vec![Terminal::parse("D7")]);
    let most = 800_000;
    let mut run = Run::new(&project, &program, most);
    for _ in 0..60 {
        run.built.set_generator(0, &project.generators[0]);
        run.steps(20);
    }
    // Some 48 kB each time.
    let past = run.built.past().unwrap();
    assert!(past.bytes <= most && past.from > Time::ZERO, "{past:?}");
}

#[test]
fn what_went_wrong_is_gone_back_from() {
    // Two loops, one in the other, of some 12 ms; and then no instruction:
    // ldi r18,0; ldi r19,0; dec r19; brne .-4; dec r18; brne .-8.
    let program = [0xe020, 0xe030, 0x953a, 0xf7f1, 0x952a, 0xf7e1, 0xffff];
    let (project, _) = example("blink");
    let mut run = Run::new(&project, &program, LEAST);
    run.steps(10);
    let mut last = Ok(());
    let mut good = run.built.bench.now();
    while last.is_ok() && good < at(100) {
        good = run.built.bench.now();
        last = run.built.run_until(good + MS);
    }
    let error = last.unwrap_err();
    // Up to the instruction that is none, which is the last of the program.
    let past = run.built.past().unwrap();
    assert!(good < past.to && past.to < good + MS);
    assert_eq!(past.now, past.to);
    run.sees(5);
    run.built.seek(at(1_000)).unwrap();
    assert_eq!(run.built.bench.now(), past.to);
    assert_eq!(run.built.avr().unwrap().program_counter(), 12);
    // Nothing changed: it goes wrong again, in the same way.
    assert_eq!(run.built.run_until(good + MS), Err(error));
    assert_eq!(run.built.past().unwrap().to, past.to);
}

#[test]
fn it_takes_no_more_than_it_may_and_still_goes_back_to_all_it_says() {
    let (project, program) = example("blink");
    let most = 40_000;
    let mut run = Run::new(&project, &program, most);
    let mut froms = Vec::new();
    for _ in 0..30 {
        run.steps(100);
        let past = run.built.past().unwrap();
        assert!(past.bytes <= most, "{past:?}");
        froms.push(past.from);
    }
    assert!(froms.is_sorted() && froms[0] < froms[29], "{froms:?}");
    let from = froms[29];
    let first = run.was.iter().position(|(at, _)| *at >= from).unwrap();
    for step in [first, first + 40, 2_999] {
        run.sees(step);
    }
}

/// States of no bench, a little of each not as in the one before.
fn runs(tape: &mut Tape, tenths: u32) {
    let mut state = vec![0; 4_000];
    let mut now = Time::ZERO;
    for n in 0..tenths {
        for (k, byte) in n.to_le_bytes().into_iter().enumerate() {
            state[k * 900 + 7] = byte;
        }
        tape.keep(now, &state);
        for _ in 0..100 {
            now = now + MS;
            tape.write(Act::Run(now), now);
            tape.write(Act::Count, now);
        }
    }
}

#[test]
fn long_ago_is_there_with_less_of_it_than_a_minute_ago() {
    let mut tape = Tape::new(LEAST, Time::ZERO);
    runs(&mut tape, 12_000);
    let (now, bytes) = (tape.at, tape.bytes());
    tells(&format!(
        "{} states of twenty minutes, {bytes} bytes",
        tape.kept.len()
    ));
    assert_eq!(tape.kept[0].at, Time::ZERO);
    let mut before = Time::ZERO;
    for kept in tape.kept.iter().skip(1) {
        let (gap, age) = (kept.at - before, now - before);
        let most = (age.as_ps() / AGES).clamp(EVERY.as_ps(), FURTHEST.as_ps());
        assert!(gap.as_ps() <= most + EVERY.as_ps(), "{gap:?} at {before:?}");
        before = kept.at;
    }
    assert!(tape.kept.len() < 4_100, "{}", tape.kept.len());
    // However long, the same step over and over is one thing to remember.
    assert_eq!(tape.acts.len(), 1);
    assert!(bytes < LEAST / 4, "{bytes}");
}

#[test]
fn the_same_step_over_and_over_is_cut_anywhere() {
    let whole = || {
        let mut tape = Tape::new(LEAST, Time::ZERO);
        tape.write(Act::Press(1, true), Time::ZERO);
        for n in 1..=5 {
            tape.write(Act::Run(at(n)), at(n));
            tape.write(Act::Count, at(n));
        }
        tape.write(Act::Settle, at(5));
        tape
    };
    let acts = |tape: &Tape| -> Vec<_> { (0..tape.end).map_while(|n| tape.act(n)).collect() };
    let all = acts(&whole());
    assert_eq!(all.len(), 12);
    assert!(matches!(whole().acts[1].acts, Acts::Steps(MS, 5)));
    for place in 0..=12 {
        let mut tape = whole();
        (tape.place, tape.at) = (place, at((place / 2).min(5)));
        tape.drop_future();
        let kept = usize::try_from(place).unwrap();
        assert_eq!(acts(&tape), all[..kept], "up to {place}");
        assert_eq!(tape.act(place), None);
        // And it goes on from there.
        tape.write(Act::Count, at((place / 2).min(5)));
        assert_eq!(acts(&tape)[..kept], all[..kept], "on from {place}");
        assert_eq!(tape.act(place), Some(Act::Count));
    }
}

#[test]
fn a_state_is_the_same_after_it_was_made_smaller() {
    let mut seed = 7_u32;
    let mut random = move |below: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % below
    };
    let first: Vec<u8> = (0..3_000).map(|_| random(256).to_le_bytes()[0]).collect();
    for changes in [0, 1, 5, 40, 900] {
        for long in [0, 1, 2_999, 3_000, 3_001, 3_400] {
            let mut other = first.clone();
            other.resize(long, 9);
            for _ in 0..changes.min(long) {
                other[random(long)] = random(256).to_le_bytes()[0];
            }
            let packed = pack(&first, &other);
            assert!(unpack(&first, &packed) == other, "{changes} of {long}");
            assert!(packed.len() <= 8 + changes * 6 + long.saturating_sub(3_000));
        }
    }
}

#[test]
fn what_it_costs_every_example_is_little_enough_to_be_always_on() {
    let ms = 500;
    for (name, project, hex) in all::EXAMPLES {
        let (project, program) = (Project::read(project).unwrap(), parse_hex(hex).unwrap());
        let mut run = Run::new(&project, &program, LEAST);
        let before = run.built.avr().unwrap().cycles();
        for n in 1..=ms {
            run.built.run_until(at(n)).unwrap();
            run.built.did();
        }
        let past = run.built.past().unwrap();
        let cycles = run.built.avr().unwrap().cycles() - before;
        // The first state is whole, and there is one of it.
        let first = run.built.tape.as_ref().unwrap().kept[0].first.len();
        let each = (past.bytes - first) * 1_000 / usize::try_from(ms).unwrap();
        tells(&format!(
            "{name}: a state of {first} bytes, {} kept in {ms} ms; {each} bytes for each \
             second; {} bytes written for {cycles} cycles",
            past.states, past.taken,
        ));
        assert!(each * LASTS < LEAST, "{name} takes {each} bytes a second");
        // Less than a byte for each hundred cycles.
        assert!(past.taken * 100 < cycles, "{name}: {}", past.taken);
    }
}
