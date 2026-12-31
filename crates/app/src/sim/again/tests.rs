use protobench_project::{Kind, Terminal};

use super::super::travel::tests::{example, part, run, seen};
use super::*;
use crate::Bundle;

const MOST: usize = 16_000_000;

/// The same run on another bench, by way of the text of it.
fn again(sim: &Sim, watched: &[Terminal]) -> (Sim, Went) {
    let (first, replay) = sim.replay().unwrap();
    let text = Bundle::write_run(&first.project, &first.program, None, &replay).unwrap();
    let bundle = Bundle::read(&text).unwrap();
    assert_eq!(bundle.opened, first);
    let run = bundle.run.unwrap().unwrap();
    let mut again = Again::new(bundle.opened, run, MOST, watched).unwrap();
    loop {
        let (at, to) = again.seconds();
        assert!(at <= to);
        let went = again.go(0.005);
        if went != Went::On {
            return (again.sim(), went);
        }
    }
}

#[test]
fn all_a_person_sees_of_a_run_is_there_when_it_is_done_again() {
    let mut sim = example("talk");
    let watched = [Terminal::Digital(13), Terminal::Analog(0)];
    sim.watch(&watched);
    let knob = part(&sim, "R1");
    let Kind::Potentiometer { ohms, .. } = sim.opened.project.parts[knob].kind else {
        panic!("a knob");
    };
    run(&mut sim, 20);
    sim.type_line("on");
    run(&mut sim, 5);
    for turn in 1_u8..9 {
        let turn = f64::from(turn) / 9.0;
        sim.set(knob, Kind::Potentiometer { ohms, turn });
        run(&mut sim, 1);
    }
    sim.type_line("knob");
    run(&mut sim, 30);
    // Slower, a picture is less than a step.
    sim.speed = 0.01;
    run(&mut sim, 30);
    let (mut other, went) = again(&sim, &watched);
    assert_eq!(went, Went::Through(Some(true)));
    assert!(!other.running && !other.is_back());
    assert_eq!(seen(&other), seen(&sim));
    // And it goes back in it, which the first one had not recorded.
    let past = other.past().unwrap();
    assert_eq!(past.from, Time::ZERO);
    other.go_to(Time::from_ps(past.to.as_ps() / 2));
    assert!(other.is_back());
}

#[test]
fn what_burned_and_was_replaced_burns_again_by_what_is_written_alone() {
    let mut sim = example("blink");
    sim.let_burn(true);
    run(&mut sim, 10);
    let led = 0;
    sim.burn(led, Some(0.25));
    run(&mut sim, 10);
    let (other, went) = again(&sim, &[]);
    assert_eq!(went, Went::Through(Some(true)));
    assert_eq!(other.built.burnt_by(led), sim.built.burnt_by(led));
    sim.replace(led);
    run(&mut sim, 10);
    let (other, went) = again(&sim, &[]);
    assert_eq!(went, Went::Through(Some(true)));
    assert!(!other.built.is_burnt(led));
}

#[test]
fn a_run_that_does_not_go_the_same_says_so_and_nothing_done_is_a_run_too() {
    let mut sim = example("blink");
    let (other, went) = again(&sim, &[]);
    assert_eq!((went, other.seconds()), (Went::Through(Some(true)), 0.0));
    run(&mut sim, 5);
    let (first, replay) = sim.replay().unwrap();
    let mut told = replay.write();
    told["sum"] = "1".into();
    let other = Replay::read(&told, &first.project).unwrap();
    let mut again = Again::new(first, other, MOST, &[]).unwrap();
    assert_eq!(again.go(60.0), Went::Through(Some(false)));
}
