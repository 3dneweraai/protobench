use eframe::egui::{Event, Key, Modifiers, Theme, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::{OnAir, Project, Served, Wireless, air::Went, program_of_image};

use super::*;
use crate::{Opened, app::tests::picture, palette::tests::finds, sim::Sim, text::tr};

type Window = Harness<'static, App>;

/// A board that joins the network `home`, and serves a page with a light to
/// turn on and off.
fn opened(network: Option<Wireless>) -> Opened {
    let project = include_str!("../../../project/tests/esp32c3.json");
    let mut project = Project::read(project).unwrap();
    project.network = network;
    let program = include_bytes!("../../../engine-esp/programs/serving.bin");
    Opened {
        project,
        program: program_of_image(program),
    }
}

fn home() -> Wireless {
    Wireless {
        name: "home".into(),
        password: Some("a good password".into()),
        pages: Vec::new(),
    }
}

/// The bench after so many seconds.
fn after(sim: &mut Sim, ms: u64) -> Standing {
    sim.run_for(protobench_contracts::Span::from_ms(ms));
    Standing::of(sim.built.air().unwrap())
}

#[test]
fn the_network_is_found_by_its_words_on_a_board_with_a_radio() {
    finds(&[]);
    let action = crate::feature::action("wifi").unwrap();
    assert!(action.called().0.contains("Wi-Fi"));
}

#[test]
fn how_a_program_is_doing_with_the_network_is_told() {
    let mut sim = Sim::new(opened(None)).unwrap();
    assert_eq!(after(&mut sim, 1), Standing::Quiet);
    let elsewhere = Standing::Elsewhere("home".into());
    assert_eq!(after(&mut sim, 2_000), elsewhere);
    assert!(elsewhere.is_stuck());

    let mut wrong = home();
    wrong.password = Some("another password".into());
    let mut sim = Sim::new(opened(Some(wrong))).unwrap();
    assert_eq!(after(&mut sim, 3_000), Standing::WrongPassword);

    let mut sim = Sim::new(opened(Some(home()))).unwrap();
    assert_eq!(after(&mut sim, 3_000), Standing::In([192, 168, 1, 100]));
    sim.on_air(OnAir::Switch(false));
    assert_eq!(after(&mut sim, 1), Standing::Off);
}

#[test]
fn another_answer_of_the_server_goes_to_the_bench_as_it_runs() {
    let mut sim = Sim::new(opened(Some(home()))).unwrap();
    sim.run_for(protobench_contracts::Span::from_ms(100));
    let (epoch, before) = (sim.epoch, sim.built.bench.now());
    let mut now = sim.opened.clone();
    let pages = &mut now.project.network.as_mut().unwrap().pages;
    pages.push(Served {
        path: "/level".into(),
        content: "99".into(),
        status: 200,
    });
    sim.open(now.clone()).unwrap();
    assert_eq!((sim.epoch, sim.built.bench.now()), (epoch, before));
    sim.run_for(protobench_contracts::Span::from_ms(4_000));
    let air = sim.built.air().unwrap();
    assert_eq!(air.network().web().requests()[0].status, 200);
    // A network of another name is another bench.
    now.project.network.as_mut().unwrap().name = "other".into();
    sim.open(now).unwrap();
    assert_eq!(sim.epoch, epoch + 1);
}

/// The window with the network beside the bench, once the board ran for so
/// long.
fn shown(network: Option<Wireless>, size: eframe::egui::Vec2, ms: u64) -> Window {
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(Theme::Dark)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(2)
        .wgpu()
        .build_eframe(move |cc| App::new(cc, opened(network)).unwrap());
    harness.run_steps(4);
    let app = harness.state_mut();
    app.sim.run_for(protobench_contracts::Span::from_ms(ms));
    app.open_in_column(&COLUMN);
    harness.run_steps(6);
    harness
}

fn click(harness: &mut Window, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(4);
}

/// Writes in a field over what is there, and leaves it.
fn write(harness: &mut Window, field: &str, text: &str) {
    let edit = harness.get_by_role_and_label(Role::TextInput, field);
    edit.focus();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run_steps(1);
    harness.event(Event::Text(text.to_owned()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(4);
}

fn network(harness: &Window) -> Wireless {
    harness.state().sim.opened.project.wireless().unwrap()
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_network_gets_the_name_and_the_password_the_program_has() {
    let size = vec2(1360.0, 860.0);
    let mut harness = shown(None, size, 2_000);
    picture(&mut harness, "wifi-elsewhere.png");
    click(&mut harness, tr("Call it home", "Chamar de home"));
    assert_eq!(network(&harness).name, "home");
    let field = tr("Password", "Senha");
    write(&mut harness, field, "a good password");
    assert_eq!(network(&harness), home());
    let standing = after(&mut harness.state_mut().sim, 3_000);
    assert!(matches!(standing, Standing::In(_)), "{standing:?}");
    // What can be no password is told, and changes nothing.
    write(&mut harness, field, "short");
    assert_eq!(network(&harness), home());
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_light_of_the_board_is_turned_on_from_its_page() {
    for (name, size) in [("wide", vec2(1360.0, 860.0)), ("phone", vec2(390.0, 800.0))] {
        let mut harness = shown(Some(home()), size, 5_000);
        click(&mut harness, tr("Open", "Abrir"));
        let run = |harness: &mut Window| {
            let sim = &mut harness.state_mut().sim;
            sim.run_for(protobench_contracts::Span::from_ms(300));
            harness.run_steps(4);
        };
        run(&mut harness);
        picture(&mut harness, &format!("wifi-page-{name}.png"));
        click(&mut harness, "Turn on");
        run(&mut harness);
        let sim = &harness.state().sim;
        let last = sim.built.air().unwrap().network().opened().back().unwrap();
        assert_eq!((last.went, last.status), (Went::Answered, 200));
        let page = String::from_utf8_lossy(&last.content);
        assert!(page.contains("The light is <b>on</b>"), "{name}: {page}");
        assert!(sim.built.current(1) > 1e-3, "{name}");

        write(&mut harness, "level", "42");
        run(&mut harness);
        assert!(
            harness.state().sim.heard.said().contains("level 42"),
            "{name}"
        );
        picture(&mut harness, &format!("wifi-pressed-{name}.png"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_the_board_asked_for_and_was_not_there_is_written() {
    let mut harness = shown(Some(home()), vec2(1360.0, 1200.0), 5_000);
    click(&mut harness, tr("Write its answer", "Escrever a resposta"));
    let field = tr("What it answers", "O que responde");
    let edit = harness.get_by_role_and_label(Role::TextInput, field);
    edit.focus();
    harness.run_steps(2);
    harness.event(Event::Text("77".to_owned()));
    harness.run_steps(2);
    picture(&mut harness, "wifi-answer.png");
    click(&mut harness, tr("Keep", "Guardar"));
    let pages = network(&harness).pages;
    assert_eq!(
        (&pages[0].path[..], &pages[0].content[..]),
        ("/level", "77")
    );
}
