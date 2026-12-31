use eframe::egui::{Theme, Vec2, pos2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_scenario::{Act, read};

use super::*;
use crate::{
    app::tests::{picture, window},
    palette::tests::finds,
};

type Window = Harness<'static, App>;

/// Where the button of the example is, in a window like that.
fn button(harness: &Window, size: Vec2) -> Pos2 {
    let app = harness.state();
    let body = app.sim.scene.bodies[2];
    let middle = (body.min + body.max) / 2.0;
    let camera = app.camera.unwrap();
    let at = camera.project(middle, size.x / size.y).unwrap();
    pos2(at.x * size.x, at.y * size.y)
}

#[test]
fn it_is_found_by_what_a_person_would_call_it() {
    finds(&[("record", "record-scenario"), ("gravar", "record-scenario")]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_done_on_the_bench_becomes_a_scenario_that_does_it_again() {
    for (size, theme, name) in [
        (vec2(1360.0, 860.0), Theme::Dark, "recording-1360.png"),
        (vec2(1000.0, 800.0), Theme::Light, "recording-1000.png"),
        (vec2(390.0, 760.0), Theme::Light, "recording-390.png"),
    ] {
        let mut harness = window(size, theme);
        harness.run_steps(60);
        harness.state_mut().record_scenario();
        harness.run_steps(12);
        assert!(harness.state().sim.seconds() < 0.5, "it began again");
        let at = button(&harness, size);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(12);
        assert!(harness.state().sim.is_held(2), "{name}");
        picture(&mut harness, name);
        harness.drop_at(at);
        harness.run_steps(6);
        harness.state_mut().sim.type_line("hello");
        harness.run_steps(6);
        harness.get_by_label(tr("Stop", "Parar")).click();
        harness.run_steps(6);

        let app = harness.state();
        assert!(!app.is_recording() && app.has_scenarios_open());
        let (file, text) = &app.states.get::<Tape>().made[0];
        assert_eq!(file, "tests/recorded.yaml");
        assert!(text.contains("- expect: { D1: lit }"), "{text}");
        let project = &app.sim.opened.project;
        let scenario = read(text, "", project, tr).unwrap().remove(0);
        let done = protobench_scenario::run(
            project,
            &app.sim.opened.program,
            &std::sync::Arc::new(scenario),
            tr,
            None,
        );
        assert!(done.is_passed(), "{}", done.why());
        let acts: Vec<&Act> = done.done.iter().map(|(_, act)| act).collect();
        let hold = |down| Act::Hold {
            part: 2,
            key: None,
            down,
        };
        let typed = Act::Type("hello".to_owned());
        assert_eq!(acts, [&hold(true), &hold(false), &typed], "{text}");
        assert!(done.ms > 500, "{}: up to when it was stopped", done.ms);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn one_with_nothing_in_it_is_not_kept_and_starting_over_leaves_it() {
    let mut harness = window(vec2(1360.0, 860.0), Theme::Light);
    harness.run_steps(6);
    harness.state_mut().record_scenario();
    harness.run_steps(6);
    harness.get_by_label(tr("Stop", "Parar")).click();
    harness.run_steps(3);
    let app = harness.state();
    assert!(!app.is_recording() && !app.has_scenarios_open());
    assert_eq!(app.states.get::<Tape>().made, []);
    assert!(app.said.is_some());

    harness.state_mut().record_scenario();
    harness.run_steps(3);
    harness.state_mut().sim.restart();
    harness.run_steps(3);
    assert!(!harness.state().is_recording());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn each_is_kept_in_a_file_that_was_not_there() {
    let folder = format!("protobench-recorded-{}", std::process::id());
    let folder = std::env::temp_dir().join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let project = folder.join("project.json");
    for (text, name) in [
        ("one", "tests/recorded.yaml"),
        ("two", "tests/recorded-2.yaml"),
    ] {
        assert_eq!(crate::trials::keep(&project, text).unwrap(), name);
        let kept = std::fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(kept, text);
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
