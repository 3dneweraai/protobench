use eframe::egui::{Event, Theme, Vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_instruments::{Limit, Want, Way};
use protobench_project::Terminal;

use super::{
    tape::{Kind, LINES, Tape, Waits, length_of, number},
    *,
};
use crate::{
    Opened,
    app::tests::{picture, window},
    palette::tests::finds,
    sim::Sim,
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1360.0, 860.0);
const MIDDLE: Vec2 = vec2(1000.0, 700.0);
const PHONE: Vec2 = vec2(390.0, 800.0);
const MS: u64 = 1_000_000_000;

fn bench(example: &str) -> Sim {
    let mut sim = Sim::new(Opened::from_example(example).unwrap()).unwrap();
    // As long as it takes: a test is on a slow machine too.
    sim.budget = 60.0;
    sim
}

/// The bench runs for so many frames of 16 ms, and the analyzer follows it.
fn run(analyzer: &mut Analyzer, sim: &mut Sim, frames: u32) {
    for n in 0..frames {
        sim.frame(0.016);
        analyzer.follow(sim, f64::from(n));
    }
}

fn awake(example: &str) -> (Analyzer, Sim) {
    let mut sim = bench(example);
    let mut analyzer = Analyzer {
        open: true,
        ..Analyzer::default()
    };
    analyzer.wake(&mut sim);
    (analyzer, sim)
}

#[test]
fn the_analyzer_is_found_by_its_words() {
    finds(&[
        ("logic analyzer", "analyzer"),
        ("analisador logico", "analyzer"),
        ("protocol", "analyzer"),
        ("vcd", "analyzer"),
    ]);
}

#[test]
fn it_records_the_pins_in_use_and_reads_the_bus_that_has_parts_on_it() {
    let (mut analyzer, mut sim) = awake("thermometer");
    let [sda, scl] = [4, 5].map(Terminal::Analog);
    assert!(analyzer.lines.contains(&sda) && analyzer.lines.contains(&scl));
    assert_eq!(analyzer.buses[0].kind, Kind::I2c);
    run(&mut analyzer, &mut sim, 12);
    let heard = &analyzer.heard[0];
    assert_ne!(heard.rows.first(), None);
    assert!(heard.names.contains_key(&0x27), "{:?}", heard.names);
    let text = analyzer.as_text();
    assert!(text.contains("\tI²C\t") && text.contains("0x27"), "{text}");
    assert_eq!(text.lines().count(), analyzer.table.len());

    analyzer.search = "no such thing".to_owned();
    analyzer.sift();
    assert_eq!(analyzer.as_text(), "");
    analyzer.search = "0X27".to_owned();
    analyzer.sift();
    let found = analyzer.table.len();
    assert!(found > 0 && analyzer.as_text().lines().all(|line| line.contains("0x27")));
}

#[test]
fn the_picture_is_held_where_what_was_waited_for_came() {
    let (mut analyzer, mut sim) = awake("filter");
    let at = Terminal::Digital(9);
    assert!(analyzer.lines.contains(&at));
    run(&mut analyzer, &mut sim, 4);
    analyzer.zoom(0.01, None);
    assert_eq!(analyzer.span, MS);
    analyzer.wait_for(Waits::Edge(at, Way::Up));
    run(&mut analyzer, &mut sim, 4);
    let found = analyzer.found.unwrap();
    // It has all that comes after it, and then it rests.
    assert_eq!(analyzer.stage, Stage::Stopped);
    assert!(matches!(analyzer.tape, Tape::Off(_)));
    let capture = analyzer.tape.capture().unwrap();
    assert!(capture.range().1 >= found + 10 * MS);
    let line = &capture.lines()[analyzer.lines.iter().position(|l| *l == at).unwrap()];
    assert_eq!(line.nearest(found), Some(found));
    assert_eq!(line.level(found), Level::High);
    // It is a fifth of the way across.
    assert_eq!(analyzer.start, tape::signed(found) - tape::signed(MS / 5));
    // The probes are not on the bench any more: it goes on as it was.
    let until = capture.range().1;
    run(&mut analyzer, &mut sim, 4);
    assert_eq!(analyzer.tape.capture().unwrap().range().1, until);

    // A pulse that never comes is still waited for.
    analyzer.wait_for(Waits::Pulse {
        at,
        level: Level::High,
        limit: Limit::Wider(900 * MS),
    });
    analyzer.record(&mut sim);
    run(&mut analyzer, &mut sim, 4);
    assert!(matches!(analyzer.stage, Stage::Waiting(_)));
    assert_eq!(analyzer.found, None);
}

#[test]
fn a_frame_is_waited_for_by_what_it_says() {
    let (mut analyzer, mut sim) = awake("thermometer");
    analyzer.wait_for(Waits::Said {
        bus: 0,
        want: Want::Address(0x27),
    });
    run(&mut analyzer, &mut sim, 30);
    let found = analyzer.found.unwrap();
    let mut rows = analyzer.heard[0].rows.iter();
    assert!(rows.any(|row| row.from <= found && found <= row.to && row.text.contains("0x27")));
    // What is waited for goes with the bus it was to be said on.
    analyzer.remove_bus(0);
    assert_eq!(analyzer.waits, Waits::Nothing);
}

#[test]
fn two_cursors_take_hold_of_the_edges_and_measure_between_them() {
    let (mut analyzer, mut sim) = awake("filter");
    run(&mut analyzer, &mut sim, 4);
    let line = Terminal::Digital(9);
    let line = analyzer.lines.iter().position(|at| *at == line).unwrap();
    let edges = analyzer.tape.capture().unwrap().lines()[line].edges();
    let [one, other] = [4, 6].map(|n| edges[n].at);
    // Near an edge it is on the edge, and far from all it is where it is put.
    assert_eq!(analyzer.snapped(one + 100_000, 200_000), one);
    assert_eq!(analyzer.snapped(one + 100_000, 50_000), one + 100_000);
    analyzer.follows = false;
    analyzer.show(one, other);
    analyzer.toggle_cursors();
    let [from, to] = analyzer.cursors.unwrap();
    assert!(one < from && from < to && to < other, "{from} {to}");
    analyzer.cursors = Some([other, one]);
    assert_eq!(analyzer.saved(), (one, other));
    let measure = analyzer.tape.capture().unwrap().lines()[line].measure(one, other);
    assert_eq!((measure.rises, measure.falls), (1, 1));
    analyzer.toggle_cursors();
    assert_eq!(analyzer.cursors, None);
    let all = analyzer.tape.capture().unwrap().range();
    assert_eq!(analyzer.saved(), all);
}

#[test]
fn what_is_looked_at_stays_under_the_hand_from_a_nanosecond_to_minutes() {
    let mut analyzer = Analyzer {
        span: MS,
        start: tape::signed(5 * MS),
        ..Analyzer::default()
    };
    let around = tape::signed(5 * MS + MS / 4);
    analyzer.zoom(0.5, Some(around));
    assert_eq!(analyzer.span, MS / 2);
    assert_eq!(around - analyzer.start, tape::signed(MS / 8));
    for _ in 0..60 {
        analyzer.zoom(0.5, Some(around));
    }
    assert_eq!(analyzer.span, 1_000);
    for _ in 0..80 {
        analyzer.zoom(2.0, Some(around));
    }
    assert_eq!(analyzer.span, 600_000 * MS);
}

#[test]
fn a_line_that_goes_takes_what_needs_it_along() {
    let (mut analyzer, mut sim) = awake("filter");
    analyzer.add_bus(&mut sim, Kind::Spi);
    // What may be left out was not there, and was not put there.
    let on = analyzer.buses[0].lines.clone();
    assert_eq!(on[..2], [13, 11].map(|pin| Some(Terminal::Digital(pin))));
    assert_eq!(on[2..], [None, None]);
    assert!(analyzer.lines.contains(&Terminal::Digital(13)));
    analyzer.wait_for(Waits::Edge(Terminal::Digital(11), Way::Up));
    let place = |analyzer: &Analyzer, pin| {
        let mut lines = analyzer.lines.iter();
        lines.position(|line| *line == Terminal::Digital(pin))
    };
    let gone = place(&analyzer, 11).unwrap();
    analyzer.remove(&mut sim, gone);
    assert_eq!(analyzer.buses, []);
    assert_eq!(analyzer.waits, Waits::Nothing);
    assert_eq!(place(&analyzer, 11), None);
    let count = analyzer.lines.len();
    assert_eq!(analyzer.tape.capture().unwrap().lines().len(), count);

    // And there are never more than fit.
    for pin in 0..14 {
        analyzer.add(&mut sim, Terminal::Digital(pin));
    }
    for pin in 0..6 {
        analyzer.add(&mut sim, Terminal::Analog(pin));
    }
    assert_eq!(analyzer.lines.len(), LINES);
    run(&mut analyzer, &mut sim, 1);
    assert_eq!(analyzer.tape.capture().unwrap().lines().len(), LINES);
}

#[test]
fn another_project_on_the_bench_is_recorded_from_its_beginning() {
    let (mut analyzer, mut sim) = awake("thermometer");
    run(&mut analyzer, &mut sim, 4);
    sim.open(Opened::from_example("filter").unwrap()).unwrap();
    run(&mut analyzer, &mut sim, 2);
    let capture = analyzer.tape.capture().unwrap();
    assert!(capture.range().1 < 60 * MS, "{:?}", capture.range());
    assert_eq!(capture.lines().len(), analyzer.lines.len());
    assert_eq!(analyzer.stage, Stage::Rolling);
}

#[test]
fn a_time_and_a_byte_are_read_as_they_are_written() {
    assert_eq!(length_of("10 us"), Some(10_000_000));
    assert_eq!(length_of("1,5ms"), Some(1_500_000_000));
    for wrong in ["", "10", "us", "0 us", "-3 ms", "99 s"] {
        assert_eq!(length_of(wrong), None, "{wrong}");
    }
    assert_eq!(number("0x3c"), Some(0x3C));
    assert_eq!(number("60"), Some(60));
    assert_eq!(number("0xZZ"), None);
}

/// The window with the analyzer open over an example, after a while.
fn shown(example: &str, size: Vec2, theme: Theme) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(3);
    let app = harness.state_mut();
    app.sim
        .open(Opened::from_example(example).unwrap())
        .unwrap();
    app.sim.budget = 60.0;
    app.toggle_analyzer();
    harness.run_steps(40);
    assert!(state(&harness).open);
    harness
}

fn state(harness: &Window) -> &Analyzer {
    harness.state().states.get::<Analyzer>()
}

fn click(harness: &mut Window, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(4);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_said_on_the_bus_shows_under_its_lines_in_every_window() {
    let sizes = [("wide", WIDE), ("middle", MIDDLE), ("phone", PHONE)];
    for (name, size) in sizes {
        for (light, theme) in [("day", Theme::Light), ("night", Theme::Dark)] {
            let mut harness = shown("thermometer", size, theme);
            let row = state(&harness).heard[0].rows[0].clone();
            let app = harness.state_mut();
            let analyzer = app.states.get_mut::<Analyzer>();
            analyzer.show(row.from, row.to);
            harness.run_steps(4);
            picture(&mut harness, &format!("analyzer-{name}-{light}.png"));
            // Nothing of it is out of the window.
            let whole = Rect::from_min_size(Pos2::ZERO, size);
            for name in [
                tr("Close", "Fechar"),
                tr("Points", "Pontos"),
                tr("Save", "Salvar"),
                tr("Traces", "Traços"),
                tr("Copy the table", "Copiar a tabela"),
            ] {
                let place = harness.get_by_label(name).rect();
                assert!(whole.contains_rect(place), "{name}: {place:?} in {size:?}");
            }
        }
    }
}

/// A person who looks for more than the oscilloscope shows finds it there.
#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_is_found_in_the_head_of_the_oscilloscope() {
    let sizes = [("1280", vec2(1280.0, 800.0)), ("phone", PHONE)];
    for (name, size) in sizes {
        let mut harness = window(size, Theme::Light);
        harness.run_steps(3);
        harness.state_mut().toggle_scope();
        harness.run_steps(20);
        picture(&mut harness, &format!("scope-instruments-{name}.png"));
        let whole = Rect::from_min_size(Pos2::ZERO, size);
        let button = tr("Logic analyzer", "Analisador lógico");
        let place = harness.get_by_label(button).rect();
        assert!(whole.contains_rect(place), "{name}: {place:?}");
        // What the oscilloscope is doing is told beside them, in a word or by
        // a light of that name.
        let doing = harness.get_by_label(tr("rolling", "correndo")).rect();
        assert!(doing.right() <= place.left(), "{name}: {doing:?}");
        click(&mut harness, button);
        assert!(state(&harness).open, "{name}");
        // Closed it goes on, and is still there.
        harness.key_press(Key::Escape);
        harness.run_steps(4);
        assert!(!state(&harness).open);
        assert_ne!(state(&harness).stage, Stage::Stopped);
        assert!(harness.state().scope.open);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_person_chooses_what_to_wait_for_and_finds_what_was_said() {
    let mut harness = shown("thermometer", WIDE, Theme::Dark);
    click(&mut harness, tr("Trigger", "Gatilho"));
    picture(&mut harness, "analyzer-trigger-none.png");
    click(&mut harness, "Frame");
    click(&mut harness, tr("Address", "Endereço"));
    let is_waiting = Waits::Said {
        bus: 0,
        want: Want::Address(0x27),
    };
    assert_eq!(state(&harness).waits, is_waiting);
    picture(&mut harness, "analyzer-trigger-address.png");
    harness.key_press(Key::Escape);
    harness.run_steps(4);
    // The menu went, and the sheet did not go with it.
    assert!(state(&harness).open);
    // The temperature does not change, so that nothing else is written, until
    // the bench starts again: then the display is set up.
    assert_eq!(state(&harness).found, None);
    harness.state_mut().sim.restart();
    harness.run_steps(40);
    assert_ne!(state(&harness).found, None);
    picture(&mut harness, "analyzer-caught.png");

    let field = tr("Search what was said", "Buscar no que foi dito");
    harness.get_by_label(field).focus();
    harness.run_steps(2);
    harness.event(Event::Text("zzz".into()));
    harness.run_steps(3);
    assert_eq!(state(&harness).search, "zzz");
    assert_eq!(state(&harness).table, []);
    picture(&mut harness, "analyzer-nothing-found.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_menus_change_the_lines_and_how_they_are_read() {
    let mut harness = shown("filter", WIDE, Theme::Light);
    click(&mut harness, tr("Read as", "Ler como"));
    click(&mut harness, "PWM");
    assert_eq!(state(&harness).buses[0].kind, Kind::Pwm);
    harness.run_steps(20);
    assert_ne!(state(&harness).heard[0].rows.first(), None);
    picture(&mut harness, "analyzer-read-as.png");
    harness.key_press(Key::Escape);
    harness.run_steps(4);

    let before = state(&harness).lines.len();
    click(&mut harness, tr("Points", "Pontos"));
    picture(&mut harness, "analyzer-points.png");
    let gone = crate::scope::name_of(state(&harness).lines[0], &harness.state().sim);
    click(&mut harness, &gone);
    assert_eq!(state(&harness).lines.len(), before - 1);
    harness.key_press(Key::Escape);
    harness.run_steps(4);

    click(&mut harness, tr("Cursors", "Cursores"));
    assert!(state(&harness).cursors.is_some());
    click(&mut harness, tr("Stop", "Parar"));
    assert_eq!(state(&harness).stage, Stage::Stopped);
    click(&mut harness, tr("All of it", "Tudo"));
    picture(&mut harness, "analyzer-cursors.png");
    harness.key_press(Key::Escape);
    harness.run_steps(4);
    assert!(!state(&harness).open);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_was_recorded_is_saved_as_files_and_the_window_says_where() {
    let folder = format!("protobench-signals-{}", std::process::id());
    let folder = std::env::temp_dir().join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let mut harness = shown("filter", WIDE, Theme::Dark);
    let app = harness.state_mut();
    app.states.get_mut::<Analyzer>().folder = Some(folder.clone());
    for (kind, begins) in [("VCD", "$"), ("CSV", "time_s,")] {
        click(&mut harness, tr("Save", "Salvar"));
        picture(&mut harness, "analyzer-save.png");
        let entry = harness.get_by_label_contains(kind);
        entry.click();
        harness.run_steps(4);
        let said = harness.state().said.clone().unwrap().0;
        let ending = kind.to_lowercase();
        assert!(said.ends_with(&ending), "{said}");
        let files = std::fs::read_dir(&folder).unwrap();
        let mut files = files.map(|file| file.unwrap().path());
        let file = files.find(|path| path.extension().is_some_and(|e| *e == *ending));
        let text = std::fs::read_to_string(file.unwrap()).unwrap();
        assert!(text.starts_with(begins), "{text:.80}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
