use eframe::egui::{Key, OutputCommand, Pos2, Rect, Theme, Vec2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_arrange::{change_board, is_same_circuit};
use protobench_assembly::{Assembly, Stage, What};
use protobench_project::{Kind, Project, Terminal};
use protobench_view::Thing;

use super::panel::Guide;
use crate::{
    app::{
        App,
        tests::{picture, window},
    },
    bars::tests::press,
    board::Board,
    feature,
    palette::tests::finds,
    schematic::Diagram,
    selftest::Desk,
    store,
    text::{self, Language, tr},
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1280.0, 800.0);
const PHONE: Vec2 = vec2(390.0, 760.0);

const DIMMER: &str = include_str!("../../../../examples/dimmer/dimmer.json");
const BLINK: &str = include_str!("../../../../examples/blink/blink.json");
/// The knob and the lights.
const VOLUME: &str = include_str!("../../../../examples/volume/volume.json");
const CHASER: &str = include_str!("../../../../examples/chaser/chaser.json");
const THERMOMETER: &str = include_str!("../../../../examples/thermometer/thermometer.json");

fn read(text: &str) -> Project {
    Project::read(text).unwrap()
}

fn with(size: Vec2, theme: Theme, project: Project) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(3);
    harness.state_mut().turn_to(project);
    harness.state_mut().see_all();
    harness.run_steps(45);
    harness
}

fn opens(harness: &mut Window) {
    harness.key_press(Key::D);
    harness.run_steps(60);
    assert!(harness.state().is_building());
}

/// The step that shows, and how many there are.
fn step(harness: &Window) -> (usize, usize) {
    let guide = harness.state().states.get::<Guide>();
    let table = guide.open.as_ref().unwrap();
    (table.at, table.assembly.steps().len())
}

fn next() -> &'static str {
    tr("Next", "Próximo")
}

/// Goes on to the first step that is like this.
fn on_to(harness: &mut Window, is_it: impl Fn(&Assembly, What) -> bool) {
    loop {
        let guide = harness.state().states.get::<Guide>();
        let table = guide.open.as_ref().unwrap();
        let what = table.step().expect("no step is like that").what;
        if is_it(&table.assembly, what) {
            break;
        }
        harness.key_press(Key::ArrowRight);
        harness.run_steps(2);
    }
    harness.run_steps(60);
}

#[test]
fn it_is_found_by_what_a_person_would_call_it() {
    finds(&[
        ("build it for real", "assembly"),
        ("assemble", "assembly"),
        ("montar", "assembly"),
        ("montagem guiada", "assembly"),
    ]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_person_is_led_from_the_empty_table_to_the_circuit() {
    let project = read(VOLUME);
    let mut harness = with(WIDE, Theme::Light, project.clone());
    let was = harness.state().sim.opened.clone();
    let undos = harness.state().past.len();
    picture(&mut harness, "assembly-button.png");
    harness
        .get_by_label(tr("Build it for real", "Montar de verdade"))
        .click();
    harness.run_steps(60);

    let assembly = Assembly::new(&project);
    let steps = assembly.steps().to_vec();
    for (at, now) in steps.iter().enumerate() {
        assert_eq!(step(&harness), (at, steps.len()));
        picture(&mut harness, &format!("assembly-volume-{:02}.png", at + 1));
        // How far it is, and all that the step says, can be read.
        let [english, portuguese] = now.stage.title();
        let far = format!(
            "{}, {} {} {}",
            tr(english, portuguese),
            at + 1,
            tr("of", "de"),
            steps.len()
        );
        harness.get_by_label(&far);
        let words = assembly.words(*now);
        harness.get_by_label(&text::of(words.title.clone()));
        for spot in &words.spots {
            let place = text::of(spot.words.clone());
            let leg = spot.leg.clone().map(text::of);
            let told = leg.map_or(place.clone(), |leg| format!("{leg}: {place}"));
            harness.get_by_label(&told);
        }
        // One that goes wrong is not left for the end.
        assert!(
            harness.state().sim.opened == was,
            "nothing of theirs changes"
        );
        let button = match now.what {
            What::Cable => tr("It is on", "Está ligado"),
            _ => next(),
        };
        harness.get_by_label(button).click();
        harness.run_steps(60);
    }

    // All of it is on the table, it is the same circuit, and it runs.
    assert_eq!(step(&harness), (steps.len(), steps.len()));
    harness.get_by_label(tr("It is all built", "Está tudo montado"));
    picture(&mut harness, "assembly-volume-done.png");
    assert!(is_same_circuit(&project, &assembly.built(steps.len())));

    harness.get_by_label(tr("Finish", "Concluir")).click();
    harness.run_steps(60);
    let app = harness.state();
    assert!(!app.is_building() && app.not_built_yet().is_empty());
    assert_eq!(app.sim.opened, was);
    assert_eq!(app.past.len(), undos);
    picture(&mut harness, "assembly-left.png");
}

#[test]
fn only_what_is_built_shows_and_what_goes_in_now() {
    let uno = read(DIMMER);
    for project in [on_a_nano(&uno), uno] {
        let assembly = Assembly::new(&project);
        let steps = assembly.steps();
        for at in 0..=steps.len() {
            let hidden = super::bench::not_yet(&assembly, at);
            for (n, step) in steps.iter().enumerate() {
                let thing = super::bench::thing(*step);
                let stands = project.board.is_on_breadboard();
                let always = thing == Thing::Usb || (thing == Thing::Board && !stands);
                assert_eq!(hidden.contains(&thing), n > at && !always, "{at}: {n}");
            }
        }
    }
}

/// The same circuit on an Arduino Nano.
fn on_a_nano(project: &Project) -> Project {
    let nano = protobench_project::Board::named("nano").unwrap();
    change_board(project, nano).unwrap().project
}

#[test]
fn a_real_nano_feels_what_is_in_the_columns_of_its_pins() {
    let assembly = Assembly::new(&on_a_nano(&read(BLINK)));
    let steps = assembly.steps();
    // The breadboard and the board, and nothing is felt yet.
    assert!(!super::bench::is_felt(&assembly, 2));
    assert!(super::bench::is_felt(&assembly, steps.len()));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_keys_go_on_and_back_and_escape_leaves_it() {
    let mut harness = with(WIDE, Theme::Dark, read(DIMMER));
    let from = harness.state().camera.unwrap();
    opens(&mut harness);
    // There is nothing before the first.
    harness.key_press(Key::ArrowLeft);
    harness.run_steps(3);
    assert_eq!(step(&harness).0, 0);
    for _ in 0..5 {
        harness.key_press(Key::ArrowRight);
        harness.run_steps(3);
    }
    assert_eq!(step(&harness).0, 5);
    harness.key_press(Key::ArrowLeft);
    harness.run_steps(60);
    assert_eq!(step(&harness).0, 4);

    // Seen from above, where a hole is found by its letter and its number.
    harness.key_press(Key::T);
    harness.run_steps(90);
    assert!(harness.state().is_above() && harness.state().is_building());
    picture(&mut harness, "assembly-above.png");
    harness.key_press(Key::ArrowRight);
    harness.run_steps(60);
    assert!(harness.state().is_above(), "it stays above");
    picture(&mut harness, "assembly-above-next.png");
    harness.key_press(Key::T);
    harness.run_steps(60);
    assert!(!harness.state().is_above());

    harness.key_press(Key::Escape);
    harness.run_steps(90);
    let app = harness.state();
    assert!(!app.is_building());
    assert!((app.camera.unwrap().distance - from.distance).abs() < 1.0);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn how_far_it_is_is_there_the_next_time() {
    let mut harness = with(WIDE, Theme::Light, read(DIMMER));
    opens(&mut harness);
    for _ in 0..6 {
        harness.key_press(Key::ArrowRight);
        harness.run_steps(2);
    }
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    // The window was closed, and a knob is not where it was.
    let mut project = read(DIMMER);
    for part in &mut project.parts {
        if let Kind::Potentiometer { turn, .. } = &mut part.kind {
            *turn = 0.9;
        }
    }
    let mut harness = with(WIDE, Theme::Light, project);
    opens(&mut harness);
    assert_eq!(step(&harness).0, 6);
    let first = tr("Back to the first step", "Voltar pro primeiro passo");
    harness.get_by_label(first).click();
    harness.run_steps(3);
    assert_eq!(step(&harness).0, 0);
    assert!(harness.query_by_label(first).is_none());

    // Another circuit begins at its own start, and one built to its end too.
    harness.key_press(Key::ArrowRight);
    harness.run_steps(3);
    harness.state_mut().turn_to(read(CHASER));
    harness.run_steps(3);
    assert_eq!(step(&harness).0, 0);
    let count = step(&harness).1;
    for _ in 0..count + 3 {
        harness.key_press(Key::ArrowRight);
        harness.run_steps(1);
    }
    assert_eq!(step(&harness).0, count);
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    opens(&mut harness);
    assert_eq!(step(&harness).0, 0);
    // What cannot be read is as nothing kept.
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    store::save_text("assembly", "of another time");
    opens(&mut harness);
    assert_eq!(step(&harness).0, 0);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_fits_any_window_in_either_language() {
    let system = text::language();
    for language in Language::ALL {
        text::speak(language);
        for (size, theme) in [
            (WIDE, Theme::Dark),
            (vec2(1000.0, 640.0), Theme::Light),
            (PHONE, Theme::Light),
            (PHONE, Theme::Dark),
        ] {
            let hour = if theme == Theme::Dark { "night" } else { "day" };
            let name = format!("{}-{hour}-{}", size.x, language.code());
            let mut harness = with(size, theme, read(DIMMER));
            store::save_text("assembly", "");
            opens(&mut harness);
            let whole = Rect::from_min_size(Pos2::ZERO, size);
            for (what, is_it) in [
                ("board", (|_, what| what == What::Board) as fn(&_, _) -> _),
                ("knob", |of: &Assembly, what| {
                    let project = of.project();
                    matches!(what, What::Part(n)
                        if matches!(project.parts[n].kind, Kind::Potentiometer { .. }))
                }),
                ("resistor", |of: &Assembly, what| {
                    let project = of.project();
                    matches!(what, What::Part(n)
                        if matches!(project.parts[n].kind, Kind::Resistor { .. }))
                }),
                ("wire", |_, what| matches!(what, What::Wire(_))),
            ] {
                on_to(&mut harness, is_it);
                picture(&mut harness, &format!("assembly-{what}-{name}.png"));
                for label in [
                    next(),
                    tr("Back", "Voltar"),
                    tr("Close (Esc)", "Fechar (Esc)"),
                    tr("From above (T)", "Vista de cima (T)"),
                ] {
                    let place = harness.get_by_label(label).rect();
                    assert!(whole.contains_rect(place), "{name}: {label} {place:?}");
                    assert!(place.height() >= 32.0, "{name}: {label} {place:?}");
                }
            }
        }
    }
    text::speak(system);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_chip_a_button_and_a_display_are_led_too() {
    for (size, tag) in [(WIDE, "wide"), (PHONE, "phone")] {
        let mut harness = with(size, Theme::Light, read(CHASER));
        store::save_text("assembly", "");
        opens(&mut harness);
        on_to(
            &mut harness,
            |of, what| matches!(what, What::Part(n) if of.project().parts[n].kind == Kind::ShiftRegister),
        );
        picture(&mut harness, &format!("assembly-chip-{tag}.png"));

        let mut harness = with(size, Theme::Light, read(DIMMER));
        store::save_text("assembly", "");
        opens(&mut harness);
        on_to(
            &mut harness,
            |of, what| matches!(what, What::Part(n) if of.project().parts[n].kind == Kind::Button),
        );
        picture(&mut harness, &format!("assembly-button-{tag}.png"));

        let mut harness = with(size, Theme::Light, read(THERMOMETER));
        opens(&mut harness);
        on_to(
            &mut harness,
            |of, what| matches!(what, What::Part(n) if of.project().parts[n].is_loose()),
        );
        picture(&mut harness, &format!("assembly-display-{tag}.png"));
        // A wire of its own to each of its legs.
        on_to(&mut harness, |of, what| {
            let is_loose = |at| matches!(at, Terminal::Loose(_));
            matches!(what, What::Wire(n) if {
                let wire = &of.project().wires[n];
                is_loose(wire.from) || is_loose(wire.to)
            })
        });
        picture(&mut harness, &format!("assembly-display-wire-{tag}.png"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn an_empty_bench_has_nothing_to_build_and_a_phone_has_the_button_too() {
    let button = tr("Build it for real", "Montar de verdade");
    let harness = with(WIDE, Theme::Light, Project::empty("one", "blink.hex"));
    assert!(harness.query_by_label(button).is_none());
    let action = feature::action("assembly").unwrap();
    assert!((action.stop)(harness.state()).is_some());

    let mut harness = with(PHONE, Theme::Light, read(DIMMER));
    press(&mut harness, &format!("{button} (D)"));
    harness.run_steps(3);
    assert!(harness.state().is_building());
}

/// With so many steps done, and a real board that is wired as `there` on the
/// cable.
fn on_a_desk(size: Vec2, theme: Theme, text: &str, done: usize, there: Project) -> Window {
    let mut harness = with(size, theme, read(text));
    harness.state_mut().states.get_mut::<Board>().ports = Box::new(Desk::new(there));
    opens(&mut harness);
    // It opens where the last window left it.
    let table = harness.state_mut().states.get_mut::<Guide>().open.as_mut();
    table.unwrap().go_to(done);
    harness.run_steps(60);
    assert_eq!(step(&harness).0, done);
    harness
}

/// Asks the board, and waits for what it says.
fn asks(harness: &mut Window) {
    harness
        .get_by_label(tr("Test the wiring", "Testar a montagem"))
        .click();
    for _ in 0..4_000 {
        harness.run_steps(1);
        if harness
            .query_by_label(tr("Test again", "Testar de novo"))
            .is_some()
        {
            harness.run_steps(20);
            return;
        }
    }
    panic!("it never ends");
}

fn so_far() -> &'static str {
    tr("Is it right so far?", "Está certo até aqui?")
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_real_board_says_whether_it_is_right_so_far() {
    let assembly = Assembly::new(&read(BLINK));
    let steps = assembly.steps().iter();
    let done = steps.take_while(|step| step.stage <= Stage::Ground).count() - 1;
    for (size, theme, called) in [(WIDE, Theme::Light, "wide"), (PHONE, Theme::Dark, "phone")] {
        let mut harness = on_a_desk(size, theme, BLINK, done, assembly.built(done + 1));
        picture(&mut harness, &format!("assembly-can-ask-{called}.png"));
        harness.get_by_label(so_far()).click();
        harness.run_steps(10);
        picture(&mut harness, &format!("assembly-ask-{called}.png"));
        asks(&mut harness);
        harness.get_by_label(tr(
            "All that the board can feel is wired as the project says.",
            "Tudo o que a placa consegue sentir está montado como no projeto.",
        ));
        let changed = tr(
            "The project changed after that.",
            "O projeto mudou depois disso.",
        );
        assert!(harness.query_by_label(changed).is_none());
        picture(&mut harness, &format!("assembly-right-{called}.png"));

        // The next step puts it away, and it is asked again of what is there.
        harness.key_press(Key::ArrowRight);
        harness.run_steps(3);
        assert!(!harness.state().is_checking());
        assert_eq!(step(&harness).0, done + 1);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_board_that_feels_nothing_yet_does_not_say_that_all_is_right() {
    let assembly = Assembly::new(&read(DIMMER));
    let steps = assembly.steps().iter();
    // The wires of the signals, and none to ground.
    let done = steps
        .take_while(|step| step.stage <= Stage::Signals)
        .count()
        - 1;
    let there = assembly.built(done + 1);
    let mut harness = on_a_desk(WIDE, Theme::Light, DIMMER, done, there);
    harness.get_by_label(so_far()).click();
    harness.run_steps(10);
    asks(&mut harness);
    harness.get_by_label(tr(
        "The board feels nothing of this yet.",
        "A placa ainda não sente nada disto.",
    ));
    picture(&mut harness, "assembly-blind.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_wire_in_the_wrong_hole_is_told_and_the_step_is_a_click_away() {
    let assembly = Assembly::new(&read(BLINK));
    let steps = assembly.steps().iter();
    let done = steps.take_while(|step| step.stage <= Stage::Ground).count();
    let mut there = assembly.built(done);
    let wire = there.wires.iter_mut().find(|wire| {
        let is_it = |at| at == Terminal::Digital(8);
        is_it(wire.from) || is_it(wire.to)
    });
    let wire = wire.unwrap();
    for end in [&mut wire.from, &mut wire.to] {
        if let Terminal::Hole { column, .. } = end {
            *column -= 1;
        }
    }
    let mut harness = on_a_desk(WIDE, Theme::Dark, BLINK, done - 1, there);
    harness.get_by_label(so_far()).click();
    harness.run_steps(10);
    asks(&mut harness);
    harness.get_by_label(tr(
        "The board is not wired as the project says.",
        "A placa não está montada como no projeto.",
    ));
    // It is on the bench too, and a click there takes the bench to it.
    let marked = tr(
        "What the real board says of",
        "O que a placa de verdade diz de",
    );
    assert!(harness.query_all_by_label_contains(marked).next().is_some());
    picture(&mut harness, "assembly-wrong.png");
    let was = harness.state().camera;
    let see = tr("on the bench", "na bancada");
    let all = harness.query_all_by_label_contains(see);
    all.last().unwrap().click();
    harness.run_steps(60);
    assert_ne!(harness.state().camera, was);
    picture(&mut harness, "assembly-wrong-there.png");
    // It can be told from here, and the keys are of what is being told.
    let was = step(&harness);
    press(&mut harness, tr("Report this", "Relatar isto"));
    harness.run_steps(6);
    assert!(harness.state().offers.is_asking());
    picture(&mut harness, "assembly-wrong-told.png");
    for key in [Key::ArrowRight, Key::Escape] {
        harness.key_press(key);
        harness.run_steps(3);
        assert_eq!(step(&harness), was);
    }
    assert!(!harness.state().offers.is_asking());
    harness.get_by_label(tr("Back", "Voltar")).click();
    harness.run_steps(3);
    harness.get_by_label(so_far());
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn with_no_wire_on_a_pin_there_is_nothing_to_ask() {
    let harness = on_a_desk(WIDE, Theme::Light, DIMMER, 3, read(DIMMER));
    assert!(harness.query_by_label(so_far()).is_none());
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_steps_are_kept_as_a_page_and_the_panel_says_where() {
    let folder = std::env::temp_dir().join(format!("protobench steps-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for (size, theme, called) in [(WIDE, Theme::Dark, "wide"), (PHONE, Theme::Light, "phone")] {
        let mut harness = with(size, theme, read(DIMMER));
        harness.state_mut().states.get_mut::<Diagram>().folder = Some(folder.clone());
        opens(&mut harness);
        harness.run_steps(20);
        harness
            .get_by_label(tr("Page to print", "Página para imprimir"))
            .click();
        let mut opened = Vec::new();
        for _ in 0..4 {
            harness.run_steps(1);
            opened.extend(harness.output().platform_output.commands.clone());
        }
        let [OutputCommand::OpenUrl(page)] = &opened[..] else {
            panic!("{opened:?}");
        };
        // A folder with a space in its name is a folder too.
        let to = &page.url;
        assert!(to.starts_with("file:///") && to.contains("%20"), "{to}");
        assert!(to.contains(".html"), "{to}");
        harness.run_steps(3);
        let said = harness.state().said.clone().unwrap().0;
        assert!(said.contains(".html"), "{said}");
        harness.get_by_label(&said);
        picture(&mut harness, &format!("assembly-page-{called}.png"));
    }
    // Two of them, and none over the other.
    let pages: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
    assert_eq!(pages.len(), 2);
    for page in pages {
        let page = std::fs::read_to_string(page.unwrap().path()).unwrap();
        assert!(page.starts_with("<!DOCTYPE html>") && page.ends_with("</html>\n"));
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
