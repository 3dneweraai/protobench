use protobench_contracts::{Span, Time};
use protobench_core::BenchError;
use protobench_engine_avr::parse_hex;
use serde_json::{Value, json};

use super::Replay;
use crate::{Built, Kind, Project, Terminal, Wave, build};

// The same files as in the tests of the snapshots, which are a module of
// their own.
#[allow(clippy::duplicate_mod)]
#[path = "../../tests/all/mod.rs"]
mod all;
#[allow(clippy::duplicate_mod)]
#[path = "../../tests/all/hand.rs"]
mod hand;

const MS: Span = Span::from_ms(1);

fn example(name: &str) -> (Project, Vec<u16>) {
    let found = all::EXAMPLES.into_iter().find(|(known, ..)| *known == name);
    let (_, project, hex) = found.unwrap();
    (Project::read(project).unwrap(), parse_hex(hex).unwrap())
}

fn written(project: &Project, program: &[u16]) -> Built {
    let mut built = build(project, program).unwrap();
    built.write_down(project);
    built
}

fn state(built: &Built) -> Vec<u8> {
    let mut state = Vec::new();
    built.snapshot(&mut state).unwrap();
    state
}

/// Goes on for so many steps, with a hand on it.
fn goes(built: &mut Built, project: &Project, steps: std::ops::Range<u32>) {
    for n in steps {
        if n % 11 == 5 {
            built.type_in(b"on\nknob\n");
        } else {
            hand::does(n, project, built).unwrap();
        }
        let long = if n % 5 == 4 { 370 } else { 1_000 };
        built
            .run_until(built.bench.now() + Span::from_us(long))
            .unwrap();
        built.did();
    }
}

/// Another bench, that did all that is written of this one.
fn again(built: &Built, project: &Project, program: &[u16]) -> (Built, Replay) {
    let (first, replay) = built.replay(project).unwrap();
    let text = replay.write().to_string();
    let told: Value = serde_json::from_str(&text).unwrap();
    let read = Replay::read(&told, &first).unwrap();
    assert_eq!(read, replay);
    let first = Project::read(&first.write().unwrap()).unwrap();
    let (mut other, mut left) = (written(&first, program), read.clone());
    while let Some(act) = left.next_act() {
        other.act(act).unwrap();
        assert_eq!(left.reached().0, other.bench.now());
    }
    assert_eq!(left.reached().0, left.reached().1);
    (other, read)
}

#[test]
fn every_example_goes_the_same_on_another_bench_from_what_is_written() {
    for (name, project, hex) in all::EXAMPLES {
        let project = Project::read(project).unwrap();
        let program = parse_hex(hex).unwrap();
        let mut built = written(&project, &program);
        goes(&mut built, &project, 0..120);
        // What is on the bench now is not what the run began with.
        let mut now = project.clone();
        for (n, part) in now.parts.iter_mut().enumerate() {
            part.kind = built.kind(n).unwrap();
        }
        let (mut other, replay) = again(&built, &now, &program);
        assert_eq!(replay.sum(), other.sum(), "{name}");
        assert!(state(&other) == state(&built), "{name}");
        // From there both go on the same, and it is written down too.
        goes(&mut built, &project, 120..150);
        goes(&mut other, &project, 120..150);
        assert!(state(&other) == state(&built), "{name}");
        assert_eq!(other.replay(&now), built.replay(&now), "{name}");
    }
}

#[test]
fn a_run_that_went_back_and_on_is_written_as_it_went_in_the_end() {
    let (project, program) = example("dimmer");
    let mut built = written(&project, &program);
    // What came before it was told to remember is written all the same.
    goes(&mut built, &project, 0..40);
    built.remember(16 << 20);
    goes(&mut built, &project, 40..300);
    let end = built.replay(&project).unwrap();
    let to = built.bench.now();
    // While it is only looked at, all of the run is there, but not what it
    // came to.
    let inside = Time::ZERO + Span::from_us(150_077);
    built.seek(inside).unwrap();
    let (first, looked) = built.replay(&project).unwrap();
    assert_eq!((&first, looked.reached()), (&end.0, end.1.reached()));
    assert_eq!(
        (looked.write()["acts"].clone(), looked.sum()),
        (end.1.write()["acts"].clone(), None)
    );
    built.seek(to).unwrap();
    assert_eq!(built.replay(&project).unwrap(), end);
    // It goes on from the middle of a step, and then what came after is not.
    built.seek(inside).unwrap();
    goes(&mut built, &project, 500..560);
    let (other, replay) = again(&built, &project, &program);
    assert_eq!(replay.reached().1, built.bench.now());
    assert!(state(&other) == state(&built));
    // The same when it is no longer to remember, or to begin again.
    for most in [None, Some(1 << 20)] {
        let back = built.bench.now().as_ps() - 5 * MS.as_ps();
        built.seek(Time::from_ps(back)).unwrap();
        match most {
            Some(most) => built.remember(most),
            None => built.forget(),
        }
        goes(&mut built, &project, 600..620);
        let (other, _) = again(&built, &project, &program);
        assert!(state(&other) == state(&built));
        built.remember(1 << 20);
        goes(&mut built, &project, 620..640);
    }
}

#[test]
fn what_burned_and_what_a_generator_was_told_are_written_too() {
    let (mut project, program) = example("dimmer");
    let square = |hertz| Wave::Square { hertz, duty: 0.3 };
    project.add_generator(square(700.0), vec![Terminal::parse("D7")]);
    let mut built = written(&project, &program);
    let led = project
        .parts
        .iter()
        .position(|part| matches!(part.kind, Kind::Led { .. }));
    goes(&mut built, &project, 0..20);
    assert!(built.burn_by(led.unwrap(), 0.1 + 0.2).unwrap());
    goes(&mut built, &project, 20..40);
    let (other, _) = again(&built, &project, &program);
    assert_eq!(other.burnt_by(led.unwrap()), Some(0.1 + 0.2));
    built.replace(led.unwrap()).unwrap();
    let mut now = project.generators[0].clone();
    now.wave = square(1_300.7);
    built.set_generator(0, &now);
    goes(&mut built, &project, 40..60);
    let (other, _) = again(&built, &project, &program);
    assert!(!other.is_burnt(led.unwrap()));
    assert!(state(&other) == state(&built));
}

#[test]
fn a_run_that_goes_wrong_is_written_up_to_the_instruction_that_did() {
    let (project, _) = example("blink");
    // Two loops, one in the other, of some 12 ms; and then no instruction:
    // ldi r18,0; ldi r19,0; dec r19; brne .-4; dec r18; brne .-8.
    let program = [0xe020, 0xe030, 0x953a, 0xf7f1, 0x952a, 0xf7e1, 0xffff];
    let mut built = written(&project, &program);
    let mut wrong = Ok(());
    while wrong.is_ok() && built.bench.now() < Time::ZERO + Span::from_ms(100) {
        built.did();
        wrong = built.run_until(built.bench.now() + MS);
    }
    assert!(matches!(wrong, Err(BenchError::Engine { .. })), "{wrong:?}");
    // What is done to it now leads nowhere, and is not written.
    built.did();
    let (first, mut replay) = built.replay(&project).unwrap();
    let mut other = written(&first, &program);
    while let Some(act) = replay.next_act() {
        other.act(act).unwrap();
    }
    assert!(other.bench.now() > Time::ZERO + Span::from_ms(10));
    assert_eq!(replay.sum(), None);
    // Whoever does it again sees the same go wrong next.
    assert_eq!(other.run_until(other.bench.now() + MS), wrong);
}

#[test]
fn a_run_that_nobody_touches_takes_no_more_room_for_being_long() {
    let (project, program) = example("blink");
    let mut built = written(&project, &program);
    let mut long = Vec::new();
    for steps in [100, 3_000] {
        for _ in 0..steps {
            built.run_until(built.bench.now() + MS).unwrap();
            built.did();
        }
        long.push(built.replay(&project).unwrap().1.write().to_string().len());
    }
    assert!(long[1] < 100 && long[1] <= long[0] + 4, "{long:?}");
    // One that nobody asked to write down says so.
    assert!(
        build(&project, &program)
            .unwrap()
            .replay(&project)
            .is_none()
    );
}

#[test]
fn what_could_not_have_been_done_is_refused() {
    let (project, _) = example("dimmer");
    let place = |is: fn(&Kind) -> bool| {
        project
            .parts
            .iter()
            .position(|part| is(&part.kind))
            .unwrap()
    };
    let knob = place(|kind| matches!(kind, Kind::Potentiometer { .. }));
    let button = place(|kind| matches!(kind, Kind::Button));
    let read = |acts: Value| Replay::read(&json!({ "version": 1, "acts": acts }), &project);
    let turned =
        |ohms: f64, turn: f64| json!({ "set": [knob, Kind::Potentiometer { ohms, turn }] });
    let Kind::Potentiometer { ohms, .. } = project.parts[knob].kind else {
        unreachable!()
    };
    let good = json!([{ "steps": [1_000_000_000, 3] }, turned(ohms, 0.7), { "press": [button, true] },
        { "run": 3_500_000_000_u64 }, "count"]);
    assert_eq!(
        read(good).unwrap().reached().1,
        Time::ZERO + Span::from_us(3_500)
    );
    let bad = [
        // Back in time, for too long at once, for longer than there is time.
        json!([{ "steps": [1_000, 3] }, { "run": 2_999 }]),
        json!([{ "run": u64::MAX }]),
        json!([{ "steps": [0, 3] }]),
        json!([{ "steps": [1_000, 0] }]),
        json!([{ "steps": [1_000_000_000_u64, u64::MAX] }]),
        // To what is not there, or is another thing.
        json!([{ "press": [99, true] }]),
        json!([{ "press": [knob, true] }]),
        json!([{ "key": [button, 0, true] }]),
        json!([{ "burn": [99, 1.0] }]),
        json!([{ "replace": [99] }]),
        json!([{ "generate": [0, { "id": "G1", "kind": "nothing" }] }]),
        json!([turned(ohms, 1.5)]),
        json!([turned(ohms + 1.0, 0.5)]),
        json!([{ "set": [button, Kind::Potentiometer { ohms, turn: 0.5 }] }]),
        // No act at all.
        json!([{ "explode": 1 }]),
        json!(7),
    ];
    for acts in bad {
        assert!(read(acts.clone()).is_err(), "{acts}");
    }
    let newer = Replay::read(&json!({ "version": 2, "acts": [] }), &project).unwrap_err();
    assert!(newer.contains("newer"), "{newer}");
    assert!(Replay::read(&json!([]), &project).is_err());
}
