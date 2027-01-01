use eframe::egui::{self, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_library::{FILE, hash, pack_folder};
use protobench_view::Thing;

use super::*;
use crate::{
    Opened,
    app::tests::{picture, window},
    explain,
    sim::Sim,
};

const SIZE: Vec2 = vec2(1360.0, 860.0);

#[test]
fn the_libraries_are_found_by_their_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("libraries of parts", "packs"),
        ("bibliotecas de pecas", "packs"),
        ("import parts", "packs"),
    ]);
}

#[test]
fn what_is_typed_is_a_repository_and_perhaps_a_version() {
    let one = |text: &str| asked(text).unwrap();
    assert_eq!(one("ada/lamps"), ("ada/lamps".to_owned(), None));
    let version = Some("v1.2.0".to_owned());
    assert_eq!(
        one(" ada/lamps  v1.2.0 "),
        ("ada/lamps".to_owned(), version)
    );
    assert_eq!(one("https://github.com/ada/lamps").0, "ada/lamps");
    assert!(asked("lamps").is_err());
}

#[test]
fn what_was_let_in_is_asked_of_again_only_when_a_project_names_another_file() {
    let pin = |from: &str, digit: &str| Pin {
        from: from.to_owned(),
        version: None,
        commit: "1".repeat(40),
        sha256: digit.repeat(64),
    };
    let (one, other) = (pin("ada/lamps", "a"), pin("ada/lamps", "b"));
    let need = |pin: &Pin| Errand::Need(pin.clone());
    let mut packs = Packs::default();
    assert!(!packs.is_known(&one, &need(&one)) && !packs.is_known(&one, &Errand::Add));
    packs.know(&one);
    // The next window knows it too.
    let mut packs = Packs::default();
    assert!(packs.is_known(&one, &need(&one)) && packs.is_known(&other, &Errand::Add));
    assert!(!packs.is_known(&other, &need(&other)));
    assert!(!packs.is_known(&pin("eva/lamps", "a"), &Errand::Add));
}

/// The library of the tests, as its file.
fn lamps() -> Vec<u8> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/lamps");
    pack_folder(folder.as_ref()).unwrap()
}

/// A project with a flasher and a lamp of a library of `owner`.
fn flashing(owner: &str) -> Opened {
    let text = serde_json::json!({
        "format": 2, "name": "Flash", "license": "MIT", "firmware": "blink.hex",
        "libraries": [{"from": format!("{owner}/lamps"), "commit": "1".repeat(40), "sha256": hash(&lamps())}],
        "parts": [
            {"id": "U1", "kind": format!("{owner}/lamps:flasher"), "ms": 20.0, "legs": ["a10", "a11", "a12"]},
            {"id": "E1", "kind": format!("{owner}/lamps:lamp"), "ohms": 470.0, "legs": ["c11", "c16"]},
        ],
        "wires": [
            {"from": "5V", "to": "b10", "color": "#ff0000"},
            {"from": "GND", "to": "b12", "color": "#000000"},
            {"from": "GND2", "to": "d16", "color": "#000000"},
        ],
    });
    let project = Project::read(&text.to_string()).unwrap();
    // A program that jumps to itself.
    Opened {
        project,
        program: vec![0xcfff],
    }
}

#[test]
fn a_part_that_did_not_come_is_shown_with_nothing_to_tell() {
    assert!(Sim::new(flashing("ivo")).is_err());
    let mut sim = Sim::to_see(flashing("ivo")).unwrap();
    assert!(sim.waits());
    for part in 0..2 {
        assert_eq!((sim.voltage(part), sim.current(part)), (0.0, 0.0));
        assert_eq!(sim.built.volt_seconds(part), 0.0);
        let thing = Thing::Part(part);
        assert_ne!(explain::name(thing, &sim), "");
        explain::explain(thing, &sim);
    }
    sim.running = true;
    sim.frame(1.0);
    assert_eq!((sim.seconds(), &sim.error), (0.0, &None));
}

/// Its owner publishes the library.
fn published(harness: &Harness<'static, App>, owner: &str) {
    let _ = harness;
    sharing::with_github(|github| {
        github.connect(owner);
        github.hold_up(owner, "lamps", None);
        github.push_bytes(&format!("{owner}/lamps"), FILE, &lamps());
        github.release(&format!("{owner}/lamps"), "v1.0.0");
    });
}

fn shows(harness: &Harness<'static, App>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_library_is_added_by_its_repository_and_its_parts_are_in_the_list() {
    for (n, (size, theme)) in [
        (SIZE, egui::Theme::Dark),
        (SIZE, egui::Theme::Light),
        (vec2(390.0, 760.0), egui::Theme::Light),
    ]
    .into_iter()
    .enumerate()
    {
        let owner = format!("gil{n}");
        let mut harness = window(size, theme);
        harness.run_steps(4);
        published(&harness, &owner);
        let ours = library::kinds().len();
        harness.state_mut().show_packs();
        harness.state_mut().states.get_mut::<Packs>().from = format!("{owner}/lamps");
        harness.run_steps(3);
        let ctx = harness.ctx.clone();
        harness
            .state_mut()
            .bring_pack(&ctx, &format!("{owner}/lamps"), None);
        harness.run_steps(8);
        // Nothing is in before the person says so.
        assert_eq!(harness.state().sim.opened.project.libraries, []);
        for told in ["2 parts, 1 with code", "Nobody at Protobench checked it"] {
            assert!(shows(&harness, told), "{told}");
        }
        picture(&mut harness, &format!("packs-asks-{n}.png"));
        harness.get_by_label("Use it").click();
        harness.run_steps(4);
        let project = &harness.state().sim.opened.project;
        let [pin] = &project.libraries[..] else {
            panic!("{:?}", harness.state().states.get::<Packs>().trouble);
        };
        assert_eq!(pin.version.as_deref(), Some("v1.0.0"));
        assert_eq!(library::kinds().len(), ours + 2);
        assert_eq!(harness.state().portraits.len(), ours + 2);
        // Found by its name, and by whose it is.
        for words in ["flasher", owner.as_str()] {
            let found = library::find(words);
            let is_its = |entry: &library::Entry| library::origin(entry.kind).is_some();
            assert!(found.iter().any(is_its), "{words}");
        }
        assert!(shows(&harness, &format!("{owner}/lamps · v1.0.0")));
        picture(&mut harness, &format!("packs-{n}.png"));
        // Undo takes it back, and its parts with it.
        harness.state_mut().undo();
        harness.run_steps(3);
        assert_eq!(harness.state().sim.opened.project.libraries, []);
        assert_eq!(library::kinds().len(), ours);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_project_waits_for_its_library_and_then_runs() {
    let mut harness = window(SIZE, egui::Theme::Dark);
    harness.run_steps(4);
    let opened = flashing("hal");
    let came = opened.project.write().unwrap();
    harness.state_mut().exchange(opened);
    harness.run_steps(6);
    let app = harness.state();
    assert!(app.sim.waits());
    assert_eq!(app.sim.seconds(), 0.0);
    assert!(app.waits_for().unwrap().contains("hal/lamps"));
    // It did not come, and what to do is told where it is asked.
    harness.state_mut().press_run();
    harness.run_steps(3);
    assert!(shows(&harness, "github_pat") || shows(&harness, "GitHub"));
    picture(&mut harness, "packs-waits.png");

    published(&harness, "hal");
    let past = harness.state().past.len();
    harness.state_mut().states.get_mut::<Packs>().failed.clear();
    harness.run_steps(20);
    let asks = harness.state().waits_for().unwrap();
    assert!(asks.contains("let in the library hal/lamps"), "{asks}");
    // Left out, it stays out until it is asked for again.
    harness.get_by_label("Leave it out").click();
    harness.run_steps(8);
    assert!(harness.state().sim.waits());
    assert!(shows(&harness, "You left it out."));
    harness.get_by_label("Try again").click();
    harness.run_steps(8);
    harness.get_by_label("Use it").click();
    harness.run_steps(20);
    let app = harness.state();
    assert!(!app.sim.waits(), "{:?}", app.waits_for());
    assert!(app.sim.seconds() > 0.0);
    assert_eq!(app.sim.error, None);
    // It is the same project: nothing to take back, and written the same.
    assert_eq!(app.past.len(), past);
    assert_eq!(app.sim.opened.project.write().unwrap(), came);
    picture(&mut harness, "packs-runs.png");
}
