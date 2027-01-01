//! The window with a board whose chip is no AVR: an ESP32-C3 runs in it, what
//! only looks inside an AVR is not there, and what cannot be done yet says so.

use std::{path::PathBuf, sync::Arc};

use eframe::egui::{self, Key, Modifiers, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::{Board, Project, Terminal, program_of_image};
use protobench_view::Thing;

use crate::{
    App, Opened,
    app::tests::picture,
    explain::explain,
    feature,
    firmware::avr_only,
    sim::Sim,
    text::{Language, tr},
};

const PROGRAM: &[u8] = include_bytes!("../../engine-esp/programs/first.bin");

fn opened() -> Opened {
    let project = include_str!("../../project/tests/esp32c3.json");
    Opened {
        project: Project::read(project).unwrap(),
        program: program_of_image(PROGRAM),
    }
}

fn window() -> Harness<'static, App> {
    Harness::builder()
        .with_size(vec2(1360.0, 860.0))
        .with_theme(egui::Theme::Dark)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(2)
        .wgpu()
        .build_eframe(|cc| App::new(cc, opened()).unwrap())
}

/// A project is a file with its program beside it, as text, whatever its chip.
#[test]
fn a_project_of_it_is_opened_from_its_files() {
    let folder = std::env::temp_dir().join(format!("protobench-c3-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let Opened { project, program } = opened();
    let hex = protobench_publish::write_hex(&program);
    // What a page keeps between visits has room for some five million letters.
    assert!(hex.len() < program.len() * 2 * 9 / 4, "{}", hex.len());
    std::fs::write(folder.join("first.hex"), hex).unwrap();
    std::fs::write(folder.join("project.json"), project.write().unwrap()).unwrap();
    let read = Opened::from_file(&folder.join("project.json")).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(read, opened());
}

#[test]
fn where_there_is_only_the_compiler_of_an_avr_it_says_what_to_do() {
    let error = avr_only(opened().project.board, Language::English).unwrap_err();
    assert!(
        error.contains("ESP32-C3") && error.contains(".merged.bin"),
        "{error}"
    );
    assert_eq!(avr_only(Board::default(), Language::English), Ok(()));
}

/// A sketch goes the whole way: the core of Espressif, its compiler and what
/// puts the flash together, and then the bench.
#[test]
#[ignore = "needs arduino-cli with the core of Espressif, or its container"]
fn a_sketch_is_compiled_and_runs() {
    let board = opened().project.board;
    let sketch = include_str!("../../engine-esp/programs/first.ino");
    let (hex, said) = crate::firmware::compile(board, sketch).unwrap();
    assert_eq!(said, "");
    let program = protobench_engine_avr::parse_hex(&hex).unwrap();
    assert!(board.chip().starts(&program));
    let project = opened().project;
    let mut built = protobench_project::build(&project, &program).unwrap();
    let until = protobench_contracts::Time::ZERO + protobench_contracts::Span::from_ms(400);
    built.bench.run_until(until).unwrap();
    let told = String::from_utf8(built.serial.take()).unwrap();
    assert!(told.contains("hello"), "{told}");
    // What is wrong is told as for any other, with the line it is at.
    let broken = sketch.replace("void loop() {", "void loop() {\n  nothing();");
    let error = crate::firmware::compile(board, &broken).unwrap_err();
    assert!(
        error.contains("sketch.ino:") && error.contains("nothing"),
        "{error}"
    );
    assert!(
        !error.contains("/work") && !error.contains("/opt"),
        "{error}"
    );
}

#[test]
fn what_is_told_of_it_is_of_a_board_of_3_3_volts() {
    let sim = Sim::new(opened()).unwrap();
    let told = |thing| explain(thing, &sim).about;
    let pin = |name: &str| told(Thing::Pin(Terminal::parse(name).unwrap()));
    for (name, says) in [
        ("D10", tr("gives 3.3 V or 0 V", "dá 3,3 V ou 0 V")),
        ("D10", tr("5 V on it would damage", "5 V nele estragaria")),
        ("D3", tr("from 0 to 4095", "de 0 a 4095")),
        (
            "D8",
            tr(
                "lights while the pin is low",
                "acende com o pino em nível baixo",
            ),
        ),
        ("D20", "Serial0"),
    ] {
        assert!(pin(name).contains(says), "{name}: {}", pin(name));
    }
    assert!(!pin("D10").contains("4095"), "{}", pin("D10"));
    let chip = explain(Thing::Chip, &sim);
    assert!(chip.name.contains("ESP32-C3"), "{}", chip.name);
    assert!(chip.about.contains(" 160 mi") && chip.about.contains("400 KB"));
    assert_eq!(
        explain(Thing::BoardLed, &sim).name,
        tr("LED on pin 8", "LED no pino 8")
    );
    for thing in [
        Thing::Crystal,
        Thing::Regulator,
        Thing::BoardLed,
        Thing::Chip,
    ] {
        let all = explain(thing, &sim);
        assert!(!(all.name + &all.about).contains('{'), "{thing:?}");
    }
}

/// A file as it is dropped on the window.
#[derive(Debug)]
struct Dropped(PathBuf, Vec<u8>);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.1.clone())
    }
}

fn drop_file(harness: &mut Harness<'static, App>, name: &str, bytes: &[u8]) -> String {
    let file = Dropped(PathBuf::from(name), bytes.to_vec());
    harness.input_mut().dropped_files.push(Arc::new(file));
    harness.run_steps(1);
    harness.input_mut().dropped_files.clear();
    harness.run_steps(3);
    harness.state().said.clone().unwrap_or_default().0
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_blinks_in_the_window_and_what_looks_inside_an_avr_is_not_there() {
    let mut harness = window();
    harness.run_steps(40);
    picture(&mut harness, "esp32c3.png");
    let sim = &harness.state().sim;
    assert!(sim.seconds() > 0.4, "{}", sim.seconds());
    assert_eq!(sim.error, None);
    for name in [
        tr("Inside the chip (I)", "Dentro do chip (I)"),
        tr("Real board (U)", "Placa de verdade (U)"),
    ] {
        assert!(harness.query_by_label(name).is_none(), "{name}");
    }
    for key in [Key::I, Key::U, Key::F9, Key::F10, Key::F11] {
        harness.key_press(key);
        harness.run_steps(2);
    }
    assert!(harness.state().column.is_none() && harness.state().sim.running);
    let app = harness.state();
    let gone: Vec<&str> = feature::listed()
        .filter(|action| !(action.there)(app))
        .map(|action| action.id)
        .collect();
    let steps = ["step over", "step into", "step out", "step instruction"];
    for id in steps.into_iter().chain(["inside", "board", "selftest"]) {
        assert!(gone.contains(&id), "{id}");
    }
    assert_eq!(gone.len(), 7, "{gone:?}");
    // And the palette finds none of them.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run_steps(3);
    harness
        .input_mut()
        .events
        .push(egui::Event::Text("debugger".into()));
    harness.run_steps(3);
    assert!(
        harness
            .query_by_label(tr("Inside the chip", "Dentro do chip"))
            .is_none()
    );
}

/// Every panel there is opens on it, one after the other.
#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn every_panel_shows_with_it_on_the_bench() {
    let mut harness = window();
    harness.run_steps(6);
    for id in [
        "files",
        "monitor",
        "schematic",
        "shopping",
        "scope",
        "analyzer",
        "generator",
        "from above",
        "first problem",
        // These stay over the others until they are done with.
        "pcb",
        "assembly",
    ] {
        let Some(action) = feature::action(id) else {
            panic!("no action is called {id}");
        };
        let ctx = harness.ctx.clone();
        for shown in ["", "-away"] {
            (action.act)(harness.state_mut(), &ctx);
            harness.run_steps(4);
            if shown.is_empty() {
                picture(&mut harness, &format!("esp32c3-{id}.png"));
            }
        }
        assert_eq!(harness.state().sim.error, None, "{id}");
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_flash_the_ide_exports_is_dropped_on_the_window_and_a_piece_of_it_is_refused() {
    let mut harness = window();
    harness.run_steps(4);
    let whole = harness.state().sim.opened.clone();
    let said = drop_file(&mut harness, "first.ino.bin", &PROGRAM[0x1_0000..]);
    assert!(
        said.contains(".merged.bin") && said.contains("ESP32-C3"),
        "{said}"
    );
    assert_eq!(harness.state().sim.opened, whole);
    let blink = include_str!("../../../examples/blink/blink.hex");
    let said = drop_file(&mut harness, "blink.hex", blink.as_bytes());
    assert!(said.contains(".merged.bin"), "{said}");
    assert_eq!(harness.state().sim.opened, whole);
    // The whole one, with its erased end and another byte in the program.
    let mut other = PROGRAM.to_vec();
    *other.last_mut().unwrap() ^= 1;
    other.resize(4 << 20, 0xff);
    let said = drop_file(&mut harness, "first.ino.merged.bin", &other);
    assert!(said.contains("bytes"), "{said}");
    let app = harness.state();
    assert_eq!(app.sim.opened.program, program_of_image(&other));
    assert_ne!(app.sim.opened.program, whole.program);
}
