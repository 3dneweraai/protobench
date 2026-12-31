use std::path::Path;

use eframe::egui::{Key, Modifiers, Theme, Vec2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::{EXAMPLES, Opened, app::tests::picture};

type Window = Harness<'static, App>;

const HELD: &str = "name: The button holds it on
steps:
  - press: S1
  - expect: { D1: lit }
    within: 100 ms
";

/// A folder of its own, that goes away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("protobench-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(folder.join("tests")).unwrap();
        Self(folder)
    }

    fn held(&self) -> PathBuf {
        self.0.join("tests/held.yaml")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn on_file(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn what_is_typed_goes_in_the_file_and_what_another_wrote_is_not_lost() {
    let folder = Folder::new("writing");
    let path = folder.held();
    std::fs::write(&path, "one").unwrap();
    let mut writing = Writing::default();
    writing.follow(path.clone(), "one");
    // Nothing was typed: what the file has is what shows.
    std::fs::write(&path, "two").unwrap();
    writing.follow(path.clone(), "two");
    assert_eq!(writing.text, "two");

    writing.text = "three".to_owned();
    writing.typed = Some(10.0);
    assert!(!writing.is_due(10.1) && writing.is_due(10.5));
    writing.keep(10.5);
    assert_eq!(on_file(&path), "three");
    assert!(writing.typed.is_none());

    // Another hand writes it right before it would be written over.
    writing.text = "mine".to_owned();
    writing.typed = Some(20.0);
    std::fs::write(&path, "theirs").unwrap();
    writing.keep(21.0);
    assert_eq!(on_file(&path), "theirs");
    assert_eq!(writing.other.as_deref(), Some("theirs"));
    assert_eq!(writing.text, "mine");
    assert!(!writing.is_due(30.0));
    // It comes to the same by itself, and there is nothing to ask.
    writing.follow(path, "mine");
    assert!(writing.other.is_none() && writing.typed.is_none());
}

#[test]
fn a_file_that_cannot_be_written_is_told_and_the_text_stays() {
    let mut writing = Writing::default();
    let nowhere = Folder::new("nowhere").0.join("gone/held.yaml");
    writing.follow(nowhere, "one");
    writing.text = "two".to_owned();
    writing.typed = Some(1.0);
    writing.keep(2.0);
    assert!(writing.trouble.is_some());
    assert_eq!(writing.text, "two");
    assert!(!writing.is_due(3.0) && writing.is_due(5.0));
}

/// A window on a project of a folder, with one scenario beside it.
fn window(folder: &Folder, size: Vec2, theme: Theme) -> Window {
    let [.., blink] = &EXAMPLES;
    let path = folder.0.join("project.json");
    std::fs::write(&path, blink.project).unwrap();
    std::fs::write(folder.0.join("blink.hex"), blink.hex).unwrap();
    std::fs::write(folder.held(), HELD).unwrap();
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(theme)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(2)
        .wgpu()
        .build_eframe(move |cc| {
            let opened = Opened::from_file(&path).unwrap();
            let mut app = App::new(cc, opened).unwrap();
            app.follow(path);
            app
        });
    harness.run_steps(4);
    let app = harness.state_mut();
    app.files.chosen = Some("tests/held.yaml".to_owned());
    app.toggle_files();
    app.files.listing = false;
    harness.run_steps(30);
    harness
}

fn retype(harness: &mut Window, text: &str) {
    harness.get_by_role(Role::MultilineTextInput).focus();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run_steps(1);
    harness
        .get_by_role(Role::MultilineTextInput)
        .type_text(text);
    harness.run_steps(2);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_scenario_is_typed_in_beside_the_bench_and_played_from_there() {
    for (size, theme, name) in [
        (vec2(1360.0, 860.0), Theme::Dark, "1360"),
        (vec2(1000.0, 800.0), Theme::Light, "1000"),
        (vec2(390.0, 760.0), Theme::Light, "390"),
    ] {
        let folder = Folder::new(&format!("scenario-{name}"));
        let mut harness = window(&folder, size, theme);
        let good = tr("It is in the file", "Está no arquivo");
        assert!(harness.query_by_label_contains(good).is_some());
        picture(&mut harness, &format!("files-scenario-{name}.png"));

        // What is wrong is told on its line, and is in the file all the same.
        let wrong = HELD.replace("S1", "S9");
        retype(&mut harness, &wrong);
        harness.run_steps(40);
        let line = format!("{} 3: ", tr("Line", "Linha"));
        assert!(harness.query_by_label_contains(&line).is_some(), "{name}");
        assert_eq!(on_file(&folder.held()), wrong);
        assert_eq!(harness.state().files.writing.text, wrong);
        picture(&mut harness, &format!("files-scenario-{name}-wrong.png"));

        // The file is written by another while something was typed.
        retype(&mut harness, HELD);
        std::fs::write(folder.held(), "steps: []\n").unwrap();
        harness.run_steps(60);
        picture(&mut harness, &format!("files-scenario-{name}-both.png"));
        let mine = tr("Keep my text", "Ficar com o meu texto");
        harness.get_by_label(mine).click();
        harness.run_steps(40);
        assert_eq!(on_file(&folder.held()), HELD, "{name}");

        let play = tr("Play the scenarios", "Tocar os cenários");
        harness.get_by_label(play).click();
        harness.run_steps(40);
        let all = tr("Try them all", "Testar todos");
        assert!(harness.query_by_label(all).is_some(), "{name}");
        let held = harness.query_by_label_contains("The button holds it on");
        assert!(held.is_some(), "{name}");
    }
}
