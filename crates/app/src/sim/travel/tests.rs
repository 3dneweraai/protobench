use protobench_project::{Kind, Project, Trouble};

use super::*;
use crate::Opened;

const MOST: Option<usize> = Some(16_000_000);

pub(in crate::sim) fn example(name: &str) -> Sim {
    let example = crate::EXAMPLES
        .iter()
        .find(|e| e.firmware == format!("{name}.hex"))
        .unwrap();
    let project = Project::read(example.project).unwrap();
    let program = Opened::program_called(&project.firmware).unwrap();
    Sim::new(Opened { project, program }).unwrap()
}

pub(in crate::sim) fn part(sim: &Sim, id: &str) -> usize {
    let parts = &sim.opened.project.parts;
    parts.iter().position(|part| part.id == id).unwrap()
}

/// Picture by picture, as the window goes.
pub(in crate::sim) fn run(sim: &mut Sim, pictures: u32) {
    for _ in 0..pictures {
        sim.frame(1.0 / 60.0);
    }
    assert_eq!(sim.error, None);
}

/// All that a person sees of the bench, but for what is evened out over the
/// last pictures.
#[derive(Debug, PartialEq)]
pub(in crate::sim) struct Seen {
    at: Time,
    state: Vec<u8>,
    said: Vec<(String, bool)>,
    project: Project,
    pressed: Vec<bool>,
    traces: Vec<VecDeque<f32>>,
    /// As text: what floats is no number, and is not even itself.
    moves: Vec<String>,
    found: Vec<String>,
}

pub(in crate::sim) fn seen(sim: &Sim) -> Seen {
    let mut state = Vec::new();
    sim.built.snapshot(&mut state).unwrap();
    Seen {
        at: sim.built.bench.now(),
        state,
        said: sim
            .heard
            .lines()
            .map(|(line, typed)| (line.to_owned(), typed))
            .collect(),
        project: sim.opened.project.clone(),
        pressed: sim.pressed.clone(),
        traces: sim.traces.clone(),
        moves: sim
            .channels
            .iter()
            .map(|channel| format!("{:?}", channel.trace.points().collect::<Vec<_>>()))
            .collect(),
        found: sim.findings.iter().map(|f| format!("{f:?}")).collect(),
    }
}

// Going to an instant takes all that was done at it, so what is compared with
// one is seen before the hand does anything else.

#[test]
fn all_of_the_window_goes_back_to_an_instant_and_forward_again() {
    let mut sim = example("talk");
    sim.remember(MOST);
    sim.watch(&[Terminal::Digital(13), Terminal::Analog(0)]);
    let knob = part(&sim, "R1");
    run(&mut sim, 8);
    let quiet = seen(&sim);
    run(&mut sim, 1);
    sim.type_line("on");
    run(&mut sim, 8);
    let on = seen(&sim);
    let lamp = sim.scene.lamp_of[part(&sim, "D1")][0];
    assert!(sim.lamps[lamp] > 0.9);
    run(&mut sim, 1);
    let (ohms, turn) = (10_000.0, 0.8);
    sim.set(
        knob,
        Kind::ours("potentiometer")
            .with("ohms", ohms)
            .with("turn", turn),
    );
    run(&mut sim, 12);
    sim.type_line("off");
    run(&mut sim, 12);
    let end = seen(&sim);
    assert!(sim.lamps[lamp] < 0.01);
    assert!(end.said.len() > on.said.len() && on.said.len() > quiet.said.len());

    for (then, is_lit) in [(&on, true), (&quiet, false), (&on, true), (&end, false)] {
        assert!(!sim.go_to(then.at));
        assert_eq!(&seen(&sim), then);
        assert_eq!(sim.lamps[lamp] > 0.9, is_lit, "{:?}", sim.lamps);
        assert_eq!(sim.is_back(), then.at != end.at);
        assert!(!sim.running && !sim.heard.fresh);
    }
    // It was only looked at: the run goes on as if nothing had been.
    let mut other = example("talk");
    other.watch(&[Terminal::Digital(13), Terminal::Analog(0)]);
    run(&mut other, 9);
    other.type_line("on");
    run(&mut other, 9);
    other.set(
        knob,
        Kind::ours("potentiometer")
            .with("ohms", ohms)
            .with("turn", turn),
    );
    run(&mut other, 12);
    other.type_line("off");
    run(&mut other, 12);
    // To the same instant: how much of a step was owed is of each window.
    for sim in [&mut sim, &mut other] {
        let left = Time::ZERO + Span::from_ms(1_000) - sim.built.bench.now();
        sim.run_for(left);
    }
    let (went, never) = (seen(&sim), seen(&other));
    assert_eq!((went.said, went.state), (never.said, never.state));
}

#[test]
fn from_an_earlier_instant_the_run_goes_on_and_what_came_after_is_gone() {
    let mut sim = example("talk");
    sim.remember(MOST);
    run(&mut sim, 7);
    let first = seen(&sim);
    run(&mut sim, 1);
    let then = sim.built.bench.now();
    run(&mut sim, 1);
    sim.type_line("on");
    run(&mut sim, 12);
    let end = sim.built.bench.now();
    sim.go_to(then);
    // Only to look at it drops nothing, whatever the hand is not on.
    for _ in 0..3 {
        sim.hold(None);
        sim.frame(1.0 / 60.0);
    }
    assert!(sim.is_back() && sim.past().unwrap().to == end);

    sim.type_line("knob");
    assert!(!sim.is_back());
    sim.running = true;
    run(&mut sim, 8);
    let said: Vec<_> = sim.heard.lines().map(|(line, _)| line).collect();
    assert_eq!(said[1], "knob");
    assert!(said[2].starts_with("The knob is at "), "{said:?}");
    assert_eq!(said.len(), 3);

    // What never came is not found again by going back and forth.
    let end = seen(&sim);
    sim.go_to(first.at);
    assert_eq!(seen(&sim), first);
    sim.go_to(Time::MAX);
    assert_eq!(seen(&sim), end);
}

#[test]
fn a_button_that_was_held_is_held_again_and_a_switch_is_where_it_was() {
    let mut sim = example("blink");
    sim.remember(MOST);
    let button = (0..sim.opened.project.parts.len()).find(|part| sim.is_button(*part));
    let button = button.unwrap();
    let step = |sim: &mut Sim, held| {
        for _ in 0..6 {
            sim.hold(held);
            run(sim, 1);
        }
    };
    step(&mut sim, None);
    step(&mut sim, Some(button));
    let held = seen(&sim);
    step(&mut sim, Some(button));
    step(&mut sim, None);
    let end = seen(&sim);
    sim.go_to(held.at);
    assert!(sim.is_held(button));
    assert_eq!(seen(&sim), held);
    sim.hold(None);
    assert!(sim.is_held(button) && sim.is_back());
    sim.go_to(end.at);
    assert_eq!(seen(&sim), end);

    // Nobody holds it now: the run that goes on from there lets go of it.
    sim.go_to(held.at);
    sim.running = true;
    sim.hold(None);
    run(&mut sim, 1);
    assert!(!sim.is_held(button) && !sim.is_back());
}

#[test]
fn what_the_meters_and_the_lamps_say_is_what_they_said_then() {
    // A light that is dimmed by going on and off faster than the eye.
    let mut sim = example("dimmer");
    sim.remember(MOST);
    run(&mut sim, 30);
    let at = sim.built.bench.now();
    let lamps = sim.lamps.clone();
    let parts = 0..sim.opened.project.parts.len();
    let read = |sim: &Sim| -> Vec<(f64, f64)> {
        let parts = parts.clone();
        parts.map(|n| (sim.current(n), sim.voltage(n))).collect()
    };
    let then = read(&sim);
    run(&mut sim, 30);
    sim.go_to(at);
    for (now, then) in sim.lamps.iter().zip(&lamps) {
        assert!((now - then).abs() < 0.06, "{now} was {then}");
    }
    for (now, then) in read(&sim).iter().zip(&then) {
        assert!((now.0 - then.0).abs() < 2e-3, "{now:?} was {then:?}");
        assert!((now.1 - then.1).abs() < 0.2, "{now:?} was {then:?}");
    }
    // Before there was any power nothing shines.
    sim.go_to(Time::ZERO);
    assert_eq!(sim.seconds(), 0.0);
    assert!(sim.lamps.iter().all(|lamp| *lamp == 0.0));
}

#[test]
fn another_bench_is_recorded_from_its_start_and_no_longer_when_asked() {
    let mut sim = example("blink");
    run(&mut sim, 5);
    assert!(sim.past().is_none() && !sim.go_to(Time::ZERO));
    assert!(sim.running);
    sim.remember(MOST);
    let from = sim.built.bench.now();
    run(&mut sim, 5);
    // From where it was asked for, and not from before.
    assert_eq!(sim.past().unwrap().from, from);
    sim.restart();
    run(&mut sim, 5);
    let past = sim.past().unwrap();
    assert_eq!((past.from, sim.remembers()), (Time::ZERO, MOST));
    assert!(past.bytes < 100_000, "{past:?}");
    sim.go_to(before(past.to, Span::from_ms(30)));
    sim.remember(None);
    assert!(sim.past().is_none() && !sim.is_back());
    sim.running = true;
    run(&mut sim, 5);
}

#[test]
fn every_example_is_the_same_after_a_look_at_an_earlier_instant() {
    for example in &crate::EXAMPLES {
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        sim.remember(MOST);
        run(&mut sim, 7);
        let then = seen(&sim);
        run(&mut sim, 6);
        let end = seen(&sim);
        sim.go_to(then.at);
        assert_eq!(seen(&sim), then, "{}", example.firmware);
        sim.go_to(end.at);
        assert_eq!(seen(&sim), end, "{}", example.firmware);
    }
}

#[test]
fn a_part_that_burned_is_whole_before_it_did_and_burnt_again_after() {
    let mut opened = Opened::blink().unwrap();
    let mut parts = opened.project.parts.iter_mut();
    let resistor = parts.find(|part| part.kind.is("resistor"));
    resistor.unwrap().kind = Kind::ours("resistor").with("ohms", 1.0);
    let mut sim = Sim::new(opened).unwrap();
    sim.let_burn(true);
    sim.remember(MOST);
    for _ in 0..80 {
        sim.run_for(Span::from_ms(100));
    }
    let light = (0..sim.opened.project.parts.len()).find(|part| sim.built.is_burnt(*part));
    let light = light.unwrap();
    let says = |sim: &Sim| {
        let mut all = sim.findings.iter();
        all.any(|found| matches!(found.trouble, Trouble::Burnt { .. }))
    };
    assert!(says(&sim));
    let end = sim.past().unwrap().to;
    sim.go_to(Time::ZERO + Span::from_ms(500));
    assert!(!sim.built.is_burnt(light) && !says(&sim));
    sim.go_to(end);
    assert!(sim.built.is_burnt(light) && says(&sim));
}

#[test]
fn what_a_scenario_took_note_of_is_left_when_the_run_goes_another_way() {
    let mut sim = example("dimmer");
    sim.remember(MOST);
    sim.recorder = Some(protobench_scenario::Recorder::default());
    let knob = part(&sim, "R1");
    let ohms = sim.opened.project.parts[knob]
        .kind
        .at("ohms")
        .expect("a knob");
    let turned = |turn| {
        Kind::ours("potentiometer")
            .with("ohms", ohms)
            .with("turn", turn)
    };
    run(&mut sim, 10);
    sim.set(knob, turned(0.9));
    run(&mut sim, 10);
    let end = sim.past().unwrap().to;
    // To look is nothing, and it goes on from the end as it was.
    sim.go_to(Time::from_ps(end.as_ps() / 2));
    sim.go_to(end);
    sim.set(knob, turned(0.8));
    assert!(
        sim.recorder
            .as_ref()
            .is_some_and(|recorder| !recorder.is_empty())
    );
    // Something done at an earlier instant is of another run.
    run(&mut sim, 5);
    sim.go_to(Time::from_ps(end.as_ps() / 2));
    sim.set(knob, turned(0.1));
    assert!(sim.recorder.is_none());
}

/// Blink, with next to nothing that holds the current of its light back.
fn hungry() -> Sim {
    let mut opened = Opened::blink().unwrap();
    let parts = &mut opened.project.parts;
    let is_resistor = |part: &&mut protobench_project::Part| part.kind.is("resistor");
    parts.iter_mut().find(is_resistor).unwrap().kind = Kind::ours("resistor").with("ohms", 10.0);
    Sim::new(opened).unwrap()
}

#[test]
fn where_each_problem_began_is_marked_until_the_run_goes_another_way() {
    let mut sim = hungry();
    run(&mut sim, 1);
    assert!(sim.marks().next().is_none(), "nothing is recorded");
    let mut sim = hungry();
    sim.remember(MOST);
    run(&mut sim, 150);
    let marks: Vec<(Time, Finding)> = sim.marks().map(|(at, it)| (at, it.clone())).collect();
    assert!(marks.is_sorted_by_key(|(at, _)| *at));
    // Each is there once, and is there when one goes to it, and not before.
    let (at, danger) = marks.last().unwrap().clone();
    assert!(at > Time::ZERO);
    assert_eq!(
        marks.iter().filter(|(_, it)| it.is_same(&danger)).count(),
        1
    );
    sim.go_to(at);
    assert!(sim.dangers().any(|it| it.is_same(&danger)));
    let before = Time::from_ps(at.as_ps() - Span::from_ms(40).as_ps().min(at.as_ps()));
    sim.go_to(before);
    assert!(!sim.dangers().any(|it| it.is_same(&danger)));
    // To look changes none of them.
    assert_eq!(sim.marks().count(), marks.len());
    // Going on from before it, it did not happen yet, and then it does again.
    sim.built.go_on();
    sim.goes_on();
    assert!(!sim.marks().any(|(_, it)| it.is_same(&danger)));
    sim.run_or_pause();
    run(&mut sim, 150);
    assert!(sim.marks().any(|(_, it)| it.is_same(&danger)));
    // Of what was so before the recording nobody knows when it began.
    sim.remember(MOST);
    run(&mut sim, 60);
    assert!(!sim.marks().any(|(_, it)| it.is_same(&danger)));
}
