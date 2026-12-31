use std::path::PathBuf;

use eframe::egui::{Theme, Vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::Project;
use protobench_scenario::run;

use super::{
    super::{OWN, own_of},
    *,
};
use crate::{
    EXAMPLES,
    app::tests::{picture, window},
    feature,
    palette::tests::finds,
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1360.0, 860.0);
const HOLDS: &str = "The button holds it on";
/// One that is wrong on purpose.
const WRONG: &str = include_str!("../../../../../.github/fixtures/failing/tests/held.yaml");

fn examples() -> impl Iterator<Item = Opened> {
    EXAMPLES.iter().map(|example| {
        let hex = |_: &str| Ok(example.hex.to_owned());
        Opened::read(example.project, hex).unwrap()
    })
}

/// The example of that program. More than one may run the same, and not all of
/// those have the parts its scenarios name.
fn example(program: &str) -> Opened {
    let all = examples().filter(|opened| opened.project.firmware == program);
    let example = all.max_by_key(|opened| own_of(&opened.project).len());
    example.unwrap_or_else(|| panic!("no example runs {program}"))
}

/// Goes through a scenario on the bench of the window, by its frames.
fn through(opened: &Opened, scenario: &Arc<Scenario>, speed: f64) -> Sim {
    let mut sim = Sim::new(opened.clone()).unwrap();
    sim.speed = speed;
    sim.play = Some(Play::new(Arc::clone(scenario), tr));
    while sim.running {
        sim.frame(1.0 / 60.0);
    }
    sim
}

/// What came of it there.
fn came(sim: &Sim) -> Outcome {
    let play = sim.play.as_ref().unwrap();
    assert!(play.is_over());
    play.outcome()
}

#[test]
fn it_is_found_by_what_a_person_would_call_it() {
    finds(&[
        ("scenarios", "scenarios"),
        ("cenarios", "scenarios"),
        ("automatic", "scenarios"),
    ]);
}

#[test]
fn the_bench_of_the_window_tells_the_same_as_the_command() {
    for (program, file, _) in OWN {
        assert_eq!(own_of(&example(program).project).len(), 1, "{file}");
    }
    for opened in examples() {
        for (file, text) in own_of(&opened.project) {
            let scenarios = read(&text, stem(&file), &opened.project, tr).unwrap();
            for scenario in scenarios.into_iter().map(Arc::new) {
                let name = format!("{}, {file}", opened.project.name);
                let alone = run(&opened.project, &opened.program, &scenario, tr, None);
                assert!(alone.is_passed(), "{name}: {}", alone.why());
                assert_eq!(came(&through(&opened, &scenario, 4.0)), alone, "{name}");
            }
        }
    }
}

#[test]
fn one_that_fails_does_so_at_any_pace_and_stands_there() {
    let opened = example("blink.hex");
    let scenarios = read(WRONG, "held", &opened.project, tr).unwrap();
    let scenario = Arc::new(scenarios.into_iter().next().unwrap());
    let alone = run(&opened.project, &opened.program, &scenario, tr, None);
    assert!(!alone.is_passed());
    for speed in [0.01, 0.1, 1.0, 4.0] {
        let mut sim = through(&opened, &scenario, speed);
        assert_eq!(came(&sim), alone, "{speed}");
        // It goes nowhere from there, even when it is asked to.
        let stood = sim.seconds();
        sim.running = true;
        sim.frame(0.1);
        assert!((sim.seconds() - stood).abs() < 1e-12);
        assert!(!sim.running);
    }
}

#[test]
fn a_scenario_that_needs_what_is_not_there_is_not_offered() {
    let [(program, file, text), ..] = OWN;
    let mut project = example(program).project;
    assert_eq!(own_of(&project), [(file.to_owned(), text.to_owned())]);
    project.parts.retain(|part| part.id != "S1");
    assert_eq!(own_of(&project), [] as [(String, String); 0]);
}

fn open(harness: &mut Window) {
    let action = feature::action("scenarios").unwrap();
    assert_eq!(action.called().0, tr("Scenarios", "Cenários"));
    harness.state_mut().open_scenarios();
    harness.run_steps(45);
}

fn tests(harness: &Window) -> &Tests {
    harness.state().states.get::<Shelf>().open.as_ref().unwrap()
}

fn told(name: &str, state: State) -> String {
    format!("{name}: {}", state.word())
}

/// Lets the one on the bench go to its end.
fn to_the_end(harness: &mut Window) {
    let is_over = |harness: &Window| {
        let on = tests(harness).on.as_ref().unwrap();
        on.sim.play.as_ref().unwrap().is_over()
    };
    while !is_over(harness) {
        harness.run_steps(5);
    }
    harness.run_steps(2);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_scenario_goes_on_a_bench_of_its_own_and_each_step_says_how_it_went() {
    let looks = [
        (WIDE, Theme::Dark, "1360"),
        (vec2(1000.0, 800.0), Theme::Light, "1000"),
        (vec2(390.0, 760.0), Theme::Light, "390"),
    ];
    for (size, theme, name) in looks {
        let mut harness = window(size, theme);
        harness.run_steps(6);
        let was = harness.state().sim.opened.clone();
        open(&mut harness);
        picture(&mut harness, &format!("scenarios-{name}-1-list.png"));
        harness.get_by_label(&told(HOLDS, State::Untried)).click();
        harness.run_steps(12);
        harness.get_by_label(&told(HOLDS, State::Going));
        let on = tests(&harness).on.as_ref().unwrap();
        assert!(on.sim.is_held(2), "the button is down on that bench");
        assert!(!harness.state().sim.is_held(2), "and not on the person's");
        picture(&mut harness, &format!("scenarios-{name}-2-going.png"));

        to_the_end(&mut harness);
        harness.get_by_label(&told(HOLDS, State::Passed));
        harness.get_by_label(&told("press: S1", State::Passed));
        picture(&mut harness, &format!("scenarios-{name}-3-passed.png"));

        // It begins again, and Escape gives the bench back, and then the
        // window.
        harness.key_press(Key::Space);
        harness.run_steps(3);
        harness.get_by_label(&told(HOLDS, State::Going));
        harness.key_press(Key::Escape);
        harness.run_steps(2);
        assert!(tests(&harness).on.is_none());
        harness.key_press(Key::Escape);
        harness.run_steps(2);
        assert!(!harness.state().has_scenarios_open());
        assert_eq!(harness.state().sim.opened, was);
        assert_eq!(harness.state().past, []);
    }
}

/// A project of its own as files, with that as its scenarios.
fn folder(name: &str, scenarios: &str) -> PathBuf {
    let folder = format!("protobench-scenarios-{}-{name}", std::process::id());
    let folder = std::env::temp_dir().join(folder);
    std::fs::create_dir_all(folder.join("tests")).unwrap();
    let [.., blink] = &EXAMPLES;
    let project = Project::read(blink.project).unwrap();
    std::fs::write(folder.join("project.json"), blink.project).unwrap();
    std::fs::write(folder.join(&project.firmware), blink.hex).unwrap();
    std::fs::write(folder.join("tests/held.yaml"), scenarios).unwrap();
    folder
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn all_are_tried_at_once_and_a_file_that_is_written_again_is_read_again() {
    const NAME: &str = "The button turns the light off";
    let folder = folder("all", WRONG);
    let mut harness = window(WIDE, Theme::Light);
    harness.state_mut().follow(folder.join("project.json"));
    harness.run_steps(3);
    open(&mut harness);
    let all = tr("Try them all", "Testar todos");
    harness.get_by_label(all).click();
    harness.run_steps(2);
    while tests(&harness).trying.is_some() {
        harness.run_steps(1);
    }
    harness.run_steps(2);
    harness.get_by_label(&told(NAME, State::Failed));
    let why = tests(&harness).files[0].scenes[0].outcome.as_ref();
    let why = why.unwrap().why();
    assert!(why.contains("D1"), "{why}");
    harness.get_by_label(&why);
    picture(&mut harness, "scenarios-failed.png");

    // On the bench it stands where it failed.
    harness.get_by_label(&told(NAME, State::Failed)).click();
    harness.run_steps(3);
    to_the_end(&mut harness);
    picture(&mut harness, "scenarios-failed-on-the-bench.png");

    let write = |text: &str| std::fs::write(folder.join("tests/held.yaml"), text).unwrap();
    write("steps:\n  - press: S9\n");
    harness.run_steps(40);
    assert!(tests(&harness).on.is_none(), "it was of what was written");
    let flaw = &tests(&harness).files[0].flaws[0];
    assert_eq!(flaw.line, 2);
    let said = format!("{} 2: {}", tr("Line", "Linha"), flaw.said);
    harness.get_by_label(&said);
    picture(&mut harness, "scenarios-flaw.png");

    write(&WRONG.replace("dark", "lit"));
    harness.run_steps(40);
    harness.get_by_label(&told(NAME, State::Untried));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_project_with_none_is_told_where_they_go() {
    let mut harness = window(WIDE, Theme::Dark);
    harness.run_steps(3);
    let project = example("filter.hex").project;
    harness.state_mut().turn_to(project);
    open(&mut harness);
    harness.get_by_label(tr("How one is written", "Como se escreve um"));
    assert!(
        harness
            .query_by_label(tr("Try them all", "Testar todos"))
            .is_none()
    );
    picture(&mut harness, "scenarios-none.png");
}
