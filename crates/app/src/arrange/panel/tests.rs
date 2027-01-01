use eframe::egui::{Pos2, Rect, Theme, pos2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::{Kind, Terminal};
use protobench_view::Thing;

use super::*;
use crate::{
    app::tests::{picture, window},
    bars::tests::press,
    feature,
    palette::tests::finds,
    store::kept,
    text,
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1360.0, 860.0);
const PHONE: Vec2 = vec2(390.0, 760.0);

const CHASER: &str = include_str!("../../../../../examples/chaser/chaser.json");
const DIMMER: &str = include_str!("../../../../../examples/dimmer/dimmer.json");
const PARKING: &str = include_str!("../../../../../examples/parking/parking.json");
const VOLUME: &str = include_str!("../../../../../examples/volume/volume.json");

fn read(text: &str) -> Project {
    Project::read(text).unwrap()
}

/// A window with that on the bench.
fn with(size: Vec2, theme: Theme, project: Project) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(3);
    harness.state_mut().turn_to(project);
    harness.state_mut().see_all();
    harness.run_steps(45);
    harness
}

/// Opens the panel by its key.
fn opens(harness: &mut Window) {
    harness.key_press(Key::A);
    harness.run_steps(45);
    assert!(harness.state().is_arranging());
}

/// Opens the panel by its button, on the bar or beside the bench. Which of the
/// two depends on what else is on the bar.
fn press_its_button(harness: &mut Window) {
    let name = feature::action("arrange").unwrap().called().0;
    let beside = harness.query_by_label(name).map(|button| button.click());
    if beside.is_none() {
        press(harness, &format!("{name} (A)"));
    }
    harness.run_steps(3);
    assert!(harness.state().is_arranging());
}

fn table(harness: &Window) -> &Table {
    let order = harness.state().states.get::<Order>();
    order.open.as_ref().unwrap()
}

/// A way on the board every project had.
fn on_uno(way: Way) -> Pick {
    let board = Board::default();
    Pick { way, board }
}

/// Picks a way, and waits for what comes of it however long that takes.
fn pick(harness: &mut Window, way: Way) {
    pick_called(harness, words_of(way).0);
}

fn pick_called(harness: &mut Window, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(2);
    while table(harness).job.is_some() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        harness.run_steps(1);
    }
    // The view gets to where all of it shows.
    harness.run_steps(45);
}

fn use_it() -> &'static str {
    tr("Use this", "Usar assim")
}

fn keep_it() -> &'static str {
    tr("Keep it as it was", "Deixar como estava")
}

#[test]
fn it_is_found_by_what_a_person_would_call_it() {
    finds(&[
        ("arrange", "arrange"),
        ("tidy", "arrange"),
        ("organizar", "arrange"),
        ("arrumar", "arrange"),
    ]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn each_way_is_shown_before_anything_changes_and_one_undo_brings_it_back() {
    for (text, name) in [(CHASER, "chaser"), (VOLUME, "volume")] {
        for (way, told) in [(Way::Breadboard, "breadboard"), (Way::Direct, "direct")] {
            let name = format!("arrange-{name}-{told}");
            let mut harness = with(WIDE, Theme::Light, read(text));
            let was = harness.state().sim.opened.clone();
            let undos = harness.state().past.len();
            picture(&mut harness, &format!("{name}-1-before.png"));

            press_its_button(&mut harness);
            pick(&mut harness, way);
            assert_eq!(harness.state().sim.opened, was, "it is only shown");
            assert_eq!(harness.state().past.len(), undos);
            assert_eq!(table(&harness).drawn, Some(on_uno(way)));
            let found = table(&harness).found().unwrap();
            let done = found.project.clone();
            let (before, after) = (was.project.wires.len(), done.wires.len());
            let wires = format!("{}: {before} → {after}", tr("Wires", "Fios"));
            harness.get_by_label(&wires);
            picture(&mut harness, &format!("{name}-2-shown.png"));

            harness.get_by_label(use_it()).click();
            harness.run_steps(45);
            let app = harness.state();
            assert!(!app.is_arranging());
            assert_eq!(app.sim.opened.project, done);
            assert_eq!(app.sim.opened.program, was.program);
            assert_eq!(app.past.len(), undos + 1, "one step");
            assert!(app.said.is_some());
            picture(&mut harness, &format!("{name}-3-after.png"));

            harness.state_mut().undo();
            harness.run_steps(2);
            assert_eq!(harness.state().sim.opened, was);
        }
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn its_button_takes_the_place_of_no_other_and_is_there_in_any_window() {
    let on_bar = format!("{} (A)", feature::action("arrange").unwrap().called().0);
    let in_panel = tr("Arrange the circuit", "Organizar o circuito");
    let sound = tr("Turn the sound off", "Desligar o som");
    // In the window of a laptop, the others stay and it is in the panel.
    let mut harness = with(vec2(1280.0, 800.0), Theme::Light, read(DIMMER));
    harness.get_by_label(sound);
    assert!(harness.query_by_label(&on_bar).is_none());
    picture(&mut harness, "arrange-button-1280.png");
    harness.get_by_label(in_panel).click();
    harness.run_steps(3);
    assert!(harness.state().is_arranging());

    // With room for it, it is on the bar and nowhere else.
    let mut harness = with(vec2(1920.0, 1080.0), Theme::Light, read(DIMMER));
    harness.get_by_label(sound);
    assert!(harness.query_by_label(in_panel).is_none());
    harness.get_by_label(&on_bar).click();
    harness.run_steps(3);
    assert!(harness.state().is_arranging());

    // On a phone, on the bar or in the menu of what left.
    let mut harness = with(PHONE, Theme::Light, read(DIMMER));
    press(&mut harness, &on_bar);
    assert!(harness.state().is_arranging());
}

/// Opens something beside the bench, or puts it away.
type Opens = fn(&mut App);

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_click_reaches_it_at_every_width_whatever_else_is_open() {
    let on_bar = format!("{} (A)", feature::action("arrange").unwrap().called().0);
    let in_panel = tr("Arrange the circuit", "Organizar o circuito");
    let states: [(&str, Opens); 6] = [
        ("measures", |_| {}),
        ("closed", |app| app.inspecting = false),
        ("part", |app| app.asked = Some(Thing::Part(0))),
        ("problems", |app| app.open_in_column(&problems::COLUMN)),
        ("schematic", |app| {
            (feature::action("schematic").unwrap().act)(app, &Context::default());
        }),
        ("scope", |app| app.toggle_scope()),
    ];
    for wide in [820.0, 1000.0, 1180.0, 1280.0, 1340.0, 1440.0] {
        let mut harness = with(vec2(wide, 760.0), Theme::Light, read(DIMMER));
        for (name, open) in &states {
            let app = harness.state_mut();
            (app.inspecting, app.asked) = (true, None);
            app.clear_column();
            open(app);
            harness.run_steps(8);
            let alone = harness.query_all_by_label(&on_bar);
            let buttons = alone.chain(harness.query_all_by_label(in_panel));
            let places: Vec<Rect> = buttons.map(|button| button.rect()).collect();
            let [place] = places[..] else {
                panic!("{wide} {name}: there is one of it, not {places:?}");
            };
            let over = |panel: &&Rect| panel.contains(place.center());
            let app = harness.state();
            let count = app.panels.iter().filter(over).count();
            assert_eq!(count, 1, "{wide} {name}: something is over it");
            picture(&mut harness, &format!("arrange-reach-{wide}-{name}.png"));

            harness.hover_at(place.center());
            for is_down in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos: place.center(),
                    button: egui::PointerButton::Primary,
                    pressed: is_down,
                    modifiers: Modifiers::NONE,
                });
                harness.run_steps(2);
            }
            assert!(harness.state().is_arranging(), "{wide} {name}");
            harness.state_mut().close_arrange();
            harness.run_steps(3);
        }
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn who_looks_from_above_goes_on_doing_so() {
    for size in [WIDE, PHONE] {
        let mut harness = with(size, Theme::Light, read(DIMMER));
        harness.state_mut().toggle_above();
        harness.run_steps(90);
        let from = harness.state().camera.unwrap();
        assert!(from.is_from_above());
        let is_above = |harness: &Window| harness.state().camera.unwrap().is_from_above();

        opens(&mut harness);
        harness.run_steps(45);
        assert!(is_above(&harness), "{size} opened");
        for way in WAYS {
            pick(&mut harness, way);
            harness.run_steps(45);
            assert!(is_above(&harness), "{size} {way:?}");
            picture(
                &mut harness,
                &format!("arrange-above-{}-{way:?}.png", size.x),
            );
        }
        // Left as it was, it is where it was, and used, it is from above too.
        harness.key_press(Key::Escape);
        harness.run_steps(90);
        assert!(harness.state().camera.unwrap().is_at(&from), "{size}");
        opens(&mut harness);
        pick(&mut harness, Way::Breadboard);
        harness.get_by_label(use_it()).click();
        harness.run_steps(90);
        assert!(!harness.state().is_arranging());
        assert!(is_above(&harness), "{size} used");
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn escape_and_the_buttons_leave_the_bench_as_it_was() {
    let mut harness = with(WIDE, Theme::Dark, read(DIMMER));
    let was = harness.state().sim.opened.clone();
    let undos = harness.state().past.len();
    let from = harness.state().camera;
    for leave in [None, Some(keep_it()), Some(tr("Close", "Fechar"))] {
        opens(&mut harness);
        pick(&mut harness, Way::Direct);
        assert!(table(&harness).drawn.is_some());
        match leave {
            Some(name) => harness.get_by_label(name).click(),
            None => harness.key_press(Key::Escape),
        }
        harness.run_steps(90);
        let app = harness.state();
        assert!(!app.is_arranging(), "{leave:?}");
        assert_eq!(app.sim.opened, was);
        assert_eq!(app.past.len(), undos);
        // It is seen from where it was.
        let far = |camera: Option<Camera>| camera.unwrap().distance;
        assert!((far(app.camera) - far(from)).abs() < 1.0);
    }
    picture(&mut harness, "arrange-left.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_fits_any_window_and_a_finger_finds_everything_in_either_language() {
    let system = text::language();
    for language in Language::ALL {
        text::speak(language);
        for (size, theme) in [
            (WIDE, Theme::Light),
            (vec2(1000.0, 700.0), Theme::Dark),
            (PHONE, Theme::Light),
            (PHONE, Theme::Dark),
        ] {
            let hour = if theme == Theme::Dark { "night" } else { "day" };
            let name = format!("{}-{hour}-{}", size.x, language.code());
            let mut harness = with(size, theme, read(DIMMER));
            opens(&mut harness);
            picture(&mut harness, &format!("arrange-open-{name}.png"));
            pick(&mut harness, Way::Breadboard);
            picture(&mut harness, &format!("arrange-shown-{name}.png"));
            let whole = Rect::from_min_size(Pos2::ZERO, size);
            for label in [
                words_of(Way::Breadboard).0,
                words_of(Way::Direct).0,
                use_it(),
                keep_it(),
                tr("Close", "Fechar"),
            ] {
                let place = harness.get_by_label(label).rect();
                assert!(whole.contains_rect(place), "{name}: {label} {place:?}");
                assert!(place.height() >= 32.0, "{name}: {label} {place:?}");
            }
        }
    }
    text::speak(system);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn why_not_is_said_and_there_is_nothing_to_use() {
    let mut project = read(DIMMER);
    project.parts[0].locked = true;
    let mut harness = with(WIDE, Theme::Light, project);
    let was = harness.state().sim.opened.clone();
    opens(&mut harness);
    pick(&mut harness, Way::Direct);
    let why = say(&Why::Held { part: 0 }, on_uno(Way::Direct), &was.project);
    harness.get_by_label(&why);
    assert!(harness.query_by_label(use_it()).is_none());
    assert_eq!(table(&harness).drawn, None);
    assert_eq!(harness.state().sim.opened, was);
    picture(&mut harness, "arrange-held.png");

    // An empty bench has no way to pick.
    let mut harness = with(WIDE, Theme::Light, Project::empty("one", "blink.hex"));
    opens(&mut harness);
    let why = say(
        &Why::Empty,
        on_uno(Way::Direct),
        &Project::empty("one", "one.hex"),
    );
    harness.get_by_label(&why);
    assert!(harness.query_by_label(words_of(Way::Direct).0).is_none());
    picture(&mut harness, "arrange-empty.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn one_where_wires_cross_more_is_told_and_is_no_gain() {
    // On the breadboard, where it is: fewer wires, but harder to follow.
    let project = read(PARKING);
    let mut harness = with(WIDE, Theme::Light, project.clone());
    opens(&mut harness);
    let order = harness.state_mut().states.get_mut::<Order>();
    let open = order.open.as_mut().unwrap();
    let before = open.before;
    let after = Measure {
        wires: before.wires - 6,
        crossings: before.crossings + 3,
        length: before.length,
    };
    let sim = Sim::new(open.of.clone()).unwrap();
    let is_better = is_worth_it(&project, Way::Breadboard, before, after);
    let found = Answer::Done(Box::new(Preview {
        project,
        after,
        is_better,
        sim,
    }));
    open.answers.push((on_uno(Way::Breadboard), found));
    pick(&mut harness, Way::Breadboard);
    harness.get_by_label(&crossed(before, after));
    assert!(harness.query_by_label(use_it()).is_none());
    assert_eq!(table(&harness).drawn, None);
    picture(&mut harness, "arrange-crosses-more-stays.png");

    // The other way can be used, for whoever wants it, and is told as it is.
    let mut harness = with(WIDE, Theme::Dark, read(CHASER));
    opens(&mut harness);
    pick(&mut harness, Way::Direct);
    let after = table(&harness).found().unwrap().after;
    assert!(crosses_more(table(&harness).before, after));
    let told = tr(
        "Yours is easier to follow.",
        "O seu é mais fácil de acompanhar.",
    );
    harness.get_by_label_contains(told);
    harness.get_by_label(use_it());
    picture(&mut harness, "arrange-crosses-more-told.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_circuit_that_is_in_order_has_nothing_to_gain() {
    // Each time takes less than the one before, so this ends.
    let mut project = read(DIMMER);
    let takes = |project: &Project| measure(project, &protobench_view::Scene::new(project));
    loop {
        let next = protobench_arrange::arrange(&project, Way::Breadboard);
        let next = next.unwrap().project;
        if !is_worth_it(&project, Way::Breadboard, takes(&project), takes(&next)) {
            break;
        }
        project = next;
    }
    let mut harness = with(WIDE, Theme::Light, project);
    opens(&mut harness);
    pick(&mut harness, Way::Breadboard);
    assert!(table(&harness).answer().is_some());
    assert!(harness.query_by_label(use_it()).is_none());
    assert_eq!(table(&harness).drawn, None);
    picture(&mut harness, "arrange-nothing-to-gain.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_would_burn_is_told_and_leads_to_the_list_of_problems() {
    // The light with no resistor before it.
    let mut project = read(DIMMER);
    let pin = Terminal::parse("D9").unwrap();
    let wire = project.wires.iter_mut().find(|wire| wire.from == pin);
    wire.unwrap().to = Terminal::parse("a14").unwrap();
    let mut harness = with(WIDE, Theme::Light, project);
    let was = harness.state().sim.opened.clone();
    opens(&mut harness);
    pick(&mut harness, Way::Breadboard);
    picture(&mut harness, "arrange-burns.png");
    harness.get_by_label(use_it());
    let see = tr("See the problems", "Ver os problemas");
    harness.get_by_label(see).click();
    harness.run_steps(3);
    let app = harness.state();
    assert!(!app.is_arranging() && app.shows_problems());
    assert_eq!(app.sim.opened, was);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_played_with_while_it_is_shown_is_not_kept() {
    let mut project = read(DIMMER);
    project.parts[3].kind = Kind::ours("switch").with("closed", 0.0);
    project.parts[3].legs = ["c22", "c24"]
        .map(|leg| Terminal::parse(leg).unwrap())
        .into();
    let mut harness = with(WIDE, Theme::Light, project);
    let was = harness.state().sim.opened.clone();
    opens(&mut harness);
    pick(&mut harness, Way::Breadboard);
    let switch = |harness: &Window| {
        let sim = &table(harness).found().unwrap().sim;
        (
            sim.opened.project.parts[3].kind,
            sim.scene.body(Thing::Part(3)),
        )
    };
    let body = switch(&harness).1.unwrap();
    let camera = harness.state().camera.unwrap();
    let at = camera.project((body.min + body.max) / 2.0, WIDE.x / WIDE.y);
    let at = at.unwrap();
    let at = pos2(at.x * WIDE.x, at.y * WIDE.y);
    harness.hover_at(at);
    harness.run_steps(2);
    harness.drag_at(at);
    harness.run_steps(1);
    harness.drop_at(at);
    harness.run_steps(3);
    assert_eq!(switch(&harness).0, Kind::ours("switch").with("closed", 1.0));
    assert_eq!(harness.state().sim.opened, was);
    assert_eq!(kept::project(), Some(was.project));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn when_the_bench_changes_under_it_what_was_found_is_let_go() {
    let mut harness = with(WIDE, Theme::Light, read(DIMMER));
    opens(&mut harness);
    pick(&mut harness, Way::Breadboard);
    assert!(table(&harness).found().is_some());
    harness
        .state_mut()
        .change(|project| "Other".clone_into(&mut project.name));
    harness.run_steps(3);
    assert_eq!(table(&harness).picked, None);
    assert_eq!(table(&harness).drawn, None);
    assert_eq!(table(&harness).of, harness.state().sim.opened);
    assert!(harness.query_by_label(use_it()).is_none());
}

#[test]
fn every_reason_is_told_in_words() {
    let project = Project::empty("one", "one.hex");
    let pins = vec![Terminal::Digital(3), Terminal::Digital(5)];
    for way in WAYS {
        for why in [
            Why::Empty,
            Why::Broken("R1".to_owned()),
            Why::NoRoom { part: None },
            // A part that is not there is no reason to stop.
            Why::NoRoom { part: Some(9) },
            Why::Held { part: 9 },
            Why::Pins { pins: pins.clone() },
            Why::Stands,
            Why::NoPin { pin: pins[0] },
            Why::NotTheSame,
            Why::Worse,
        ] {
            let told = say(&why, on_uno(way), &project);
            assert!(told.ends_with('.') && told.len() > 20, "{told}");
        }
    }
    let told = say(&Why::Pins { pins }, on_uno(Way::Direct), &project);
    assert!(told.starts_with("D3, D5 "), "{told}");
}

/// The board there is beside the Uno, and the project of an example on it.
fn nano() -> Board {
    Board::named("nano").unwrap()
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn another_board_is_shown_before_anything_changes_and_one_undo_brings_it_back() {
    for (size, text) in [(WIDE, DIMMER), (PHONE, VOLUME)] {
        let mut harness = with(size, Theme::Light, read(text));
        let was = harness.state().sim.opened.clone();
        let undos = harness.state().past.len();
        let act = feature::action("change board").unwrap().act;
        act(harness.state_mut(), &Context::default());
        harness.run_steps(45);
        // Its own board is not one to pick.
        assert!(
            harness
                .query_by_label(board_name(was.project.board))
                .is_none()
        );
        pick_called(&mut harness, board_name(nano()));
        assert_eq!(harness.state().sim.opened, was, "it is only shown");
        let found = table(&harness).found().unwrap().project.clone();
        assert_eq!(found.board, nano());
        picture(&mut harness, &format!("board-shown-{}.png", size.x));

        harness.get_by_label(use_it()).click();
        harness.run_steps(45);
        let app = harness.state();
        assert_eq!(app.sim.opened.project, found);
        assert_eq!(app.sim.opened.program, was.program, "the chip is the same");
        assert_eq!(app.past.len(), undos + 1, "one step");
        picture(&mut harness, &format!("board-after-{}.png", size.x));

        // There, a circuit is arranged in one way only.
        opens(&mut harness);
        assert!(harness.query_by_label(words_of(Way::Direct).0).is_none());
        harness.get_by_label(words_of(Way::Breadboard).0);
        harness.key_press(Key::Escape);
        harness.run_steps(3);

        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened, was);
    }
}

/// A compiler that makes a program of two words, or of none of it.
fn pretend(board: Board, code: &str) -> Result<(String, String), String> {
    assert_eq!(
        board.id(),
        "mega",
        "it is for the board the circuit goes to"
    );
    if code.contains("nothing") {
        return Err("main.c:1:1: error: 'nothing' undeclared".to_owned());
    }
    Ok((protobench_publish::write_hex(&[0xcfff, 7]), String::new()))
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_circuit_goes_to_another_chip_with_its_program_compiled_for_it() {
    let mega = Board::named("mega").unwrap();
    let goes = |harness: &mut Harness<'static, App>| {
        harness.state_mut().open_boards();
        harness.run_steps(45);
        pick_called(harness, board_name(mega));
        harness.get_by_label(use_it()).click();
        for _ in 0..200 {
            harness.run_steps(1);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let blink = include_str!("../../../../../examples/blink/blink.json");
    let mut harness = with(WIDE, Theme::Light, Project::read(blink).unwrap());
    harness.state_mut().code.compiler = pretend;
    let was = harness.state().sim.opened.clone();

    // What does not compile for it stays on the board it is on.
    let text = std::mem::replace(&mut harness.state_mut().code.text, "nothing".to_owned());
    goes(&mut harness);
    assert_eq!(harness.state().sim.opened, was);
    assert!(harness.state().code.turn.is_none());

    // The circuit and the program go together, and come back together.
    harness.state_mut().code.text = text;
    goes(&mut harness);
    let now = harness.state().sim.opened.clone();
    assert_eq!((now.project.board, &now.program), (mega, &vec![0xcfff, 7]));
    // It is the same but for the board, and for what the file says of it.
    let mut before = was.project.clone().on(mega);
    before.format = now.project.format;
    assert!(protobench_arrange::is_same_circuit(&before, &now.project));
    // `blink.c` names the ports of the chip.
    let said = harness.state().said.clone().unwrap().0;
    assert!(said.contains("PB5"), "{said}");
    picture(&mut harness, "board-mega.png");
    harness.state_mut().undo();
    harness.run_steps(3);
    assert_eq!(harness.state().sim.opened, was);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn an_empty_bench_goes_on_another_board() {
    let mut harness = with(WIDE, Theme::Light, Project::empty("one", "blink.hex"));
    harness.state_mut().open_boards();
    harness.run_steps(45);
    pick_called(&mut harness, board_name(nano()));
    harness.get_by_label(use_it()).click();
    harness.run_steps(45);
    let project = &harness.state().sim.opened.project;
    assert_eq!(*project, Project::empty("one", "blink.hex").on(nano()));
    picture(&mut harness, "board-empty.png");
}
