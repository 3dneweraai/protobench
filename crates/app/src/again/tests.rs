use eframe::egui::{self, vec2};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::app::tests::{picture, window};

#[test]
fn saving_the_run_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("save the run", "save run"),
        ("salvar a execucao", "save run"),
    ]);
}

fn is_coming(harness: &Harness<'static, App>) -> bool {
    harness.state().states.get::<Coming>().run.is_some()
}

fn said(harness: &Harness<'static, App>) -> String {
    let said = harness.state().said.as_ref();
    said.map(|(said, _)| said.clone()).unwrap_or_default()
}

/// Opens an hour of a run, that no computer does in some pictures.
pub(crate) fn open_an_hour(app: &mut App) {
    let blink = crate::Opened::blink().unwrap();
    let hour = serde_json::json!({
        "version": 1, "acts": [{ "steps": [1_000_000_000, 3_600_000] }],
    });
    let hour = protobench_project::Replay::read(&hour, &blink.project).unwrap();
    let text = Bundle::write_run(&blink.project, &blink.program, None, &hour).unwrap();
    app.open_run("hour.json", &text);
}

/// Goes on until the run that is coming is on the bench.
fn arrives(harness: &mut Harness<'static, App>) {
    for _ in 0..2_000 {
        if !is_coming(harness) {
            harness.run_steps(3);
            return;
        }
        harness.step();
    }
    panic!("it never got there");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_run_that_was_saved_is_opened_in_another_window_and_gone_back_in() {
    let folder = std::env::temp_dir().join(format!("protobench-runs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut first = window(vec2(1360.0, 860.0), egui::Theme::Dark);
    let diagram = first
        .state_mut()
        .states
        .get_mut::<crate::schematic::Diagram>();
    diagram.folder = Some(folder.clone());
    first.run_steps(60);
    let mut parts = first.state().sim.opened.project.parts.iter();
    let button = parts.position(|part| part.kind == protobench_project::Kind::ours("button"));
    first.state_mut().sim.press(button.unwrap(), true);
    first.run_steps(30);
    first.state_mut().save_run();
    let end = first.state().sim.built.bench.now();
    let sum = first.state().sim.built.sum();
    let project = first.state().sim.opened.project.clone();
    let files: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
    let [Ok(file)] = files.as_slice() else {
        panic!("{files:?}");
    };
    let text = std::fs::read_to_string(file.path()).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();

    for size in [vec2(1360.0, 860.0), vec2(1024.0, 700.0), vec2(390.0, 760.0)] {
        let mut harness = window(size, egui::Theme::Light);
        harness
            .state_mut()
            .exchange(crate::Opened::blink().unwrap());
        harness.run_steps(4);
        let before = harness.state().sim.opened.clone();

        // One that did not want to wait has the bench it had.
        harness.state_mut().open_run("run.json", &text);
        assert!(is_coming(&harness));
        harness.state_mut().states.get_mut::<Coming>().run = None;
        assert_eq!(harness.state().sim.opened, before);

        harness.state_mut().open_run("run.json", &text);
        arrives(&mut harness);
        assert_eq!(said(&harness), "");
        let sim = &harness.state().sim;
        assert_eq!(sim.opened.project, project);
        assert_eq!((sim.built.bench.now(), sim.built.sum()), (end, sum));
        assert!(!sim.running);
        // Its line is there, from the start.
        let name = tr("Instant of the run", "Instante da execução");
        assert!(harness.query_by_label(name).is_some());
        let past = harness.state().sim.past().unwrap();
        assert_eq!((past.from.as_ps(), past.to), (0, end));
        picture(&mut harness, &format!("run-opened-{}.png", size.x));
        let half = protobench_contracts::Time::from_ps(end.as_ps() / 2);
        harness.state_mut().go_to(half);
        harness.run_steps(2);
        assert!(harness.state().sim.is_back());
        // What was on the bench can be taken back.
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run_steps(3);
        assert_eq!(harness.state().sim.opened, before);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn how_far_it_is_shows_while_it_is_done_again_and_it_can_be_left() {
    for size in [vec2(1360.0, 860.0), vec2(390.0, 760.0)] {
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(4);
        let before = harness.state().sim.opened.clone();
        open_an_hour(harness.state_mut());
        harness.run_steps(4);
        assert!(is_coming(&harness));
        assert_eq!(harness.state().sim.opened, before);
        picture(&mut harness, &format!("run-coming-{}.png", size.x));
        let stop = tr(
            "Stop, and keep my bench",
            "Parar, e ficar com a minha bancada",
        );
        harness.get_by_label(stop).click();
        harness.run_steps(3);
        assert!(!is_coming(&harness));
        assert_eq!(harness.state().sim.opened, before);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_file_that_is_no_run_is_told_and_one_of_later_opens_its_project() {
    let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
    harness.run_steps(4);
    let before = harness.state().sim.opened.clone();
    harness.state_mut().open_run("notes.json", "{}");
    harness.run_steps(2);
    assert!(
        said(&harness).starts_with("notes.json: "),
        "{}",
        said(&harness)
    );
    assert_eq!(harness.state().sim.opened, before);

    let blink = crate::Opened::blink().unwrap();
    let none = protobench_project::Replay::default();
    let text = Bundle::write_run(&blink.project, &blink.program, None, &none).unwrap();
    let mut later: serde_json::Value = serde_json::from_str(&text).unwrap();
    later["run"]["version"] = 2.into();
    harness
        .state_mut()
        .open_run("later.json", &later.to_string());
    assert!(said(&harness).contains("newer"), "{}", said(&harness));
    arrives(&mut harness);
    assert_eq!(harness.state().sim.opened.program, blink.program);
}

#[test]
fn the_code_of_a_run_is_called_as_its_project_says_and_never_leads_elsewhere() {
    let mut project = crate::Opened::blink().unwrap().project;
    let sketch = "void setup() {}\nvoid loop() {}\n";
    project.source = Some("lamp.ino".to_owned());
    assert_eq!(called(&project, sketch), "lamp.ino");
    project.source = None;
    let plain = called(&project, sketch);
    for away in [
        "../.bashrc",
        "/etc/passwd",
        "..\\run.bat",
        "C:run.bat",
        "..",
    ] {
        project.source = Some(away.to_owned());
        assert_eq!(called(&project, sketch), plain, "{away}");
    }
}
