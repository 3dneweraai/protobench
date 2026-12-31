use std::{cell::RefCell, rc::Rc};

use eframe::egui::{Context, Key, Rect, Theme, Vec2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use pollster::block_on;
use protobench_flash::fake::Fake;
use protobench_project::Kind;
use protobench_selftest::Table;

use super::*;
use crate::{
    app::tests::{picture, window},
    board::{Ear, Found, News, Port, Ports, Post, What},
    reports,
    selftest::errand::{self, Next},
};

type Window = Harness<'static, App>;

/// A board on a table, on the only port there is.
#[derive(Debug, Clone)]
pub(crate) struct Desk(Rc<RefCell<Inside>>);

#[derive(Debug)]
struct Inside {
    board: Table,
    /// What the port says when it is opened, instead.
    trouble: Option<Trouble>,
    /// The rates the port was opened at to hear a program.
    heard_at: Vec<u32>,
    visits: usize,
    /// Whether a visit waits to be let go on, and the one that does.
    holds: bool,
    held: Option<(Errand, Post<Word>)>,
}

impl Ports for Desk {
    fn look(&self, found: Post<Found>) {
        found.say(Found {
            ports: vec![Port {
                name: "COM3".to_owned(),
                what: What::Uno,
            }],
            ..Found::default()
        });
    }

    fn ask(&self, _: Post<String>) {}

    fn send(&self, _: &str, _: Image, news: Post<News>) {
        news.say(News::Done(Err(Trouble::Gone)));
    }

    fn visit(&self, port: &str, errand: Errand, word: Post<Word>) {
        assert_eq!(port, "COM3");
        let mut inside = self.0.borrow_mut();
        inside.visits += 1;
        if inside.holds {
            inside.held = Some((errand, word));
        } else {
            inside.visit(&errand, &word);
        }
    }

    fn listen(&self, _: &str, _: u32, _: Receiver<Vec<u8>>, ear: Ear) {
        ear.close(Err(Trouble::Gone));
    }
}

impl Inside {
    /// All of it at once: the time of this board is counted.
    fn visit(&mut self, errand: &Errand, word: &Post<Word>) {
        let tell = |at| word.say(Word::At(at));
        let brought = if let Some(trouble) = &self.trouble {
            Err(trouble.clone())
        } else {
            match block_on(errand::run(&mut self.board, errand, &tell)) {
                Ok(Next::Over(brought)) => Ok(brought),
                Ok(Next::Hear { baud, time }) => {
                    self.heard_at.push(baud);
                    let said = block_on(errand::hear(&mut self.board, time, tell));
                    Ok(Brought::Said(said.unwrap()))
                }
                Err(trouble) => Err(trouble),
            }
        };
        word.say(Word::Over(brought));
    }
}

impl Desk {
    pub(crate) fn new(there: Project) -> Self {
        Self(Rc::new(RefCell::new(Inside {
            board: Table::new(there, Fake::new()),
            trouble: None,
            heard_at: Vec::new(),
            visits: 0,
            holds: false,
            held: None,
        })))
    }

    /// Lets the visit that waits go on.
    fn let_go(&self) {
        let mut inside = self.0.borrow_mut();
        let (errand, word) = inside.held.take().unwrap();
        inside.visit(&errand, &word);
    }

    /// Whether the program of the bench, and nothing behind it, is on it.
    fn has_its_own(&self, app: &App) -> bool {
        let own = Image::from_words(protobench_flash::Way::UNO, &app.sim.opened.program).unwrap();
        self.0.borrow().board.flash().starts_with(own.bytes())
    }
}

/// The window with its project, and on the table what `wire` makes of that.
fn desk(size: Vec2, theme: Theme, wire: impl FnOnce(&mut Project)) -> (Window, Desk) {
    let harness = window(size, theme);
    on_table(harness, wire)
}

fn on_table(mut harness: Window, wire: impl FnOnce(&mut Project)) -> (Window, Desk) {
    let mut there = harness.state().sim.opened.project.clone();
    wire(&mut there);
    let desk = Desk::new(there);
    harness.state_mut().states.get_mut::<Board>().ports = Box::new(desk.clone());
    harness.run_steps(4);
    harness.key_press(Key::U);
    harness.run_steps(6);
    (harness, desk)
}

fn backwards(project: &mut Project) {
    let led = project.parts.iter_mut().find(|part| part.id == "D1");
    led.unwrap().legs.swap(0, 1);
}

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

fn press(harness: &mut Window, name: &str) {
    harness.get_by_label(name).scroll_to_me();
    harness.run_steps(3);
    harness.get_by_label(name).click();
    harness.run_steps(4);
}

fn test_it(harness: &mut Window) {
    press(harness, tr("Test the wiring", "Testar a montagem"));
}

fn compare_it(harness: &mut Window) {
    let name = tr("Compare with the simulated one", "Comparar com a simulada");
    press(harness, name);
}

/// Runs frames until there is something to tell.
fn wait(harness: &mut Window) {
    for _ in 0..4_000 {
        if harness.state().states.get::<Selftest>().came.is_some() {
            // What came of it is brought into sight.
            harness.run_steps(30);
            return;
        }
        harness.run_steps(1);
    }
    panic!("nothing came of it");
}

/// The name of the sign over that on the bench.
fn mark(of: &str) -> String {
    let says = tr(
        "What the real board says of {it}",
        "O que a placa de verdade diz de {it}",
    );
    says.replace("{it}", of)
}

fn clear_marks() -> &'static str {
    tr("Clear the marks", "Limpar as marcas")
}

fn shows(harness: &Window, words: &str) -> bool {
    harness.query_all_by_label_contains(words).next().is_some()
}

/// What starts so is inside the window.
fn fits(harness: &Window, size: Vec2, words: &str) {
    let place = harness.get_by_label_contains(words).rect();
    let window = Rect::from_min_size(egui::Pos2::ZERO, size).shrink(8.0);
    assert!(window.contains_rect(place), "{words}: {place:?}");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_wrong_on_the_table_is_told_and_the_program_goes_back() {
    for (size, theme, called) in [
        (vec2(1360.0, 860.0), Theme::Dark, "night-1360"),
        (vec2(1000.0, 760.0), Theme::Light, "day-1000"),
        (vec2(390.0, 760.0), Theme::Light, "day-phone"),
        (vec2(390.0, 760.0), Theme::Dark, "night-phone"),
    ] {
        let (mut harness, desk) = desk(size, theme, backwards);
        picture(&mut harness, &format!("selftest-before-{called}.png"));
        desk.0.borrow_mut().holds = true;
        test_it(&mut harness);
        assert!(harness.state().states.get::<Board>().is_busy());
        fits(&harness, size, tr("Getting ready", "Preparando"));
        // Nothing else is asked of a board that is being visited.
        let name = tr("Test the wiring", "Testar a montagem");
        assert!(harness.query_by_label(name).is_none());
        picture(&mut harness, &format!("selftest-going-{called}.png"));
        desk.let_go();
        wait(&mut harness);
        assert!(!harness.state().states.get::<Board>().is_busy());
        let title = tr("The board is not wired as", "A placa não está montada como");
        fits(&harness, size, title);
        let what = tr("D1 is the wrong way round", "D1 está ao contrário");
        fits(&harness, size, what);
        assert!(desk.has_its_own(harness.state()));
        picture(&mut harness, &format!("selftest-wrong-{called}.png"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_wrong_is_marked_on_the_bench_until_it_is_cleared() {
    for (size, theme, called) in [
        (vec2(1360.0, 860.0), Theme::Light, "day-1360"),
        (vec2(1000.0, 760.0), Theme::Dark, "night-1000"),
        (vec2(390.0, 760.0), Theme::Light, "day-phone"),
    ] {
        let (mut harness, _desk) = desk(size, theme, backwards);
        assert!(harness.query_by_label(&mark("D1")).is_none());
        test_it(&mut harness);
        wait(&mut harness);
        // From the words to the bench.
        let see = tr("See D1 on the bench", "Ver D1 na bancada");
        press(&mut harness, see);
        harness.run_steps(90);
        let sign = harness.get_by_label(&mark("D1")).rect();
        assert!(!harness.state().is_covered(sign.center()), "{sign:?}");
        picture(&mut harness, &format!("selftest-mark-close-{called}.png"));
        // It stays with the panel away, and brings it back.
        harness.key_press(Key::Escape);
        harness.run_steps(6);
        assert!(!harness.state().shows_board());
        harness.state_mut().see_all();
        harness.run_steps(90);
        picture(&mut harness, &format!("selftest-mark-{called}.png"));
        harness.get_by_label(&mark("D1")).click();
        harness.run_steps(30);
        assert!(harness.state().shows_board());
        let what = tr("D1 is the wrong way round", "D1 está ao contrário");
        fits(&harness, size, what);
        press(&mut harness, clear_marks());
        assert!(harness.query_by_label(&mark("D1")).is_none());
        assert!(!shows(&harness, what));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_right_board_is_told_so_until_the_project_changes() {
    let size = vec2(1360.0, 860.0);
    let (mut harness, desk) = desk(size, Theme::Light, |_| {});
    test_it(&mut harness);
    wait(&mut harness);
    let right = tr("All that the board can feel", "Tudo o que a placa consegue");
    fits(&harness, size, right);
    // The button changes nothing until it is pressed.
    assert!(shows(&harness, tr("are there: S1", "estão lá: S1")));
    assert!(desk.has_its_own(harness.state()));
    let changed = tr("The project changed after", "O projeto mudou depois");
    assert!(!shows(&harness, changed));
    // With nothing wrong there is no mark to clear.
    assert!(!shows(&harness, clear_marks()));
    picture(&mut harness, "selftest-right.png");
    harness.state_mut().change(backwards);
    harness.run_steps(3);
    assert!(shows(&harness, changed));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_circuit_that_is_not_safe_is_refused_with_no_port_opened() {
    let size = vec2(1000.0, 760.0);
    let (mut harness, desk) = desk(size, Theme::Dark, |_| {});
    harness.state_mut().change(|project| {
        project.add_wire(at("5V"), at("GND2"));
    });
    harness.run_steps(3);
    test_it(&mut harness);
    wait(&mut harness);
    let why = tr("The project joins 5V", "O projeto liga o 5V");
    fits(&harness, size, why);
    assert_eq!(desk.0.borrow().visits, 0);
    picture(&mut harness, "selftest-refused.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_pin_that_does_not_follow_the_program_is_told() {
    for (size, theme, called) in [
        (vec2(1360.0, 860.0), Theme::Light, "day-1360"),
        (vec2(390.0, 760.0), Theme::Dark, "night-phone"),
    ] {
        let (mut harness, desk) = desk(size, theme, |there| {
            there.add_wire(at("D8"), at("GND2"));
        });
        compare_it(&mut harness);
        wait(&mut harness);
        fits(&harness, size, tr("D8 stays low", "D8 fica em nível baixo"));
        let how = tr(
            "always low on the real",
            "sempre em nível baixo na de verdade",
        );
        assert!(shows(&harness, how));
        // The program with nothing behind it.
        assert!(desk.has_its_own(harness.state()));
        picture(&mut harness, &format!("compare-pins-{called}.png"));
        harness.key_press(Key::Escape);
        harness.run_steps(6);
        // It is on the pin, and not on what moved after.
        assert!(harness.query_by_label(&mark("D8")).is_some());
        picture(&mut harness, &format!("compare-mark-{called}.png"));
        harness.state_mut().change(backwards);
        harness.run_steps(3);
        assert!(harness.query_by_label(&mark("D8")).is_none());
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_the_board_did_is_reported_only_when_the_person_sends_it() {
    let with = tr(
        "With what the real board did",
        "Com o que a placa de verdade fez",
    );
    for (size, theme, goes, called) in [
        (vec2(1360.0, 860.0), Theme::Light, true, "day-1360"),
        (vec2(390.0, 760.0), Theme::Dark, false, "night-phone"),
    ] {
        let (mut harness, _desk) = desk(size, theme, |there| {
            there.add_wire(at("D8"), at("GND2"));
        });
        let line = reports::tests::sends(&mut harness);
        compare_it(&mut harness);
        wait(&mut harness);
        press(&mut harness, tr("Report this", "Relatar isto"));
        harness.run_steps(6);
        harness.get_by_label(with).scroll_to_me();
        harness.run_steps(4);
        fits(&harness, size, with);
        // It is there to be read before anything goes.
        assert!(shows(&harness, "D8 (driven)"));
        picture(&mut harness, &format!("report-board-{called}.png"));
        assert_eq!(reports::tests::sent(&line), [] as [&str; 0]);
        if !goes {
            harness.get_by_label(with).click();
            harness.run_steps(3);
        }
        harness.get_by_label(tr("Send", "Enviar")).click();
        harness.run_steps(4);
        // With neither that nor a word of theirs there is nothing to send.
        let sent = reports::tests::sent(&line);
        assert_eq!(sent.len(), usize::from(goes));
        assert!(sent.iter().all(|sent| sent.contains("D8 (driven)")));
        assert!(sent.iter().all(|sent| !sent.contains("project.json")));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_the_two_print_is_compared_at_the_speed_of_the_program() {
    for (is_same, theme) in [(true, Theme::Dark), (false, Theme::Light)] {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, theme);
        let weather = include_str!("../../../../../examples/weather/weather.json");
        harness.state_mut().turn_to(Project::read(weather).unwrap());
        let (mut harness, desk) = on_table(harness, |there| {
            for part in &mut there.parts {
                if let Kind::Dht11 { celsius, humidity } = &mut part.kind
                    && !is_same
                {
                    (*celsius, *humidity) = (27.0, 60.0);
                }
            }
        });
        compare_it(&mut harness);
        wait(&mut harness);
        let same = tr("The two do the same.", "As duas fazem a mesma coisa.");
        assert_eq!(shows(&harness, same), is_same);
        assert_eq!(desk.0.borrow().heard_at, [9_600]);
        assert!(desk.has_its_own(harness.state()));
        let one = harness.query_by_label(tr("Simulated", "Simulada"));
        assert_eq!(one.is_some(), !is_same);
        picture(&mut harness, &format!("compare-words-{is_same}.png"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_goes_on_with_the_panel_closed_and_a_port_that_fails_is_told() {
    let (mut harness, desk) = desk(vec2(1360.0, 860.0), Theme::Dark, |_| {});
    desk.0.borrow_mut().holds = true;
    desk.0.borrow_mut().trouble = Some(Trouble::Busy);
    test_it(&mut harness);
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().shows_board());
    desk.let_go();
    wait(&mut harness);
    let told = format!("{}.", title(&Trouble::Busy));
    assert_eq!(harness.state().said.as_ref().unwrap().0, told);
    assert!(!harness.state().states.get::<Board>().is_busy());
    harness.key_press(Key::U);
    harness.run_steps(6);
    assert!(shows(&harness, &title(&Trouble::Busy)));
}

#[test]
fn a_job_only_goes_forward_and_ends_with_what_it_was_asked() {
    let hex = include_str!("../../../../../examples/blink/blink.hex");
    let project = include_str!("../../../../../examples/blink/blink.json");
    let opened = crate::Opened::read(project, |_| Ok(hex.to_owned())).unwrap();
    let ctx = Context::default();
    for asked in [Asked::Wiring, Asked::Twin] {
        let mut there = opened.project.clone();
        backwards(&mut there);
        let board = &mut Board::default();
        board.ports = Box::new(Desk::new(there));
        let made = Job::new(asked, &opened.project, &opened.program, "COM3");
        let mut job = made.unwrap();
        let mut parts = vec![job.way().0];
        let what = loop {
            let what = job.go(board, &ctx);
            board.attend(&ctx, None);
            parts.push(job.way().0);
            if let Some(what) = what {
                break what;
            }
        };
        assert!(parts.is_sorted(), "{parts:?}");
        assert!(parts.iter().all(|part| (0.0..=1.0).contains(part)));
        assert_eq!(job.after, Some(After::Returned));
        let is_it = match what.unwrap() {
            Told::Wiring { verdict, .. } => {
                asked == Asked::Wiring && matches!(verdict, Verdict::Wrong { .. })
            }
            Told::Pins { .. } => asked == Asked::Twin,
            Told::Words { .. } => false,
        };
        assert!(is_it);
        assert!(!board.is_busy());
    }
}
