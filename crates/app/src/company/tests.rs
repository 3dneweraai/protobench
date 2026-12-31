use std::path::{Path, PathBuf};

use eframe::egui::{self, Vec2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::{Changes, Kind, Part, Project, Terminal};
use protobench_view::Thing;
use serde_json::{Value, json};

use super::{lasting, told};
use crate::{
    App,
    app::tests::picture,
    carry::Carry,
    live::{self, Act, Live},
    mcp::tests::{ask, call},
    text::tr,
};

const WIDE: Vec2 = vec2(1360.0, 860.0);
static GREEN: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "green"));

/// A folder of its own for a test, empty, and a project file to be in it.
fn file(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("protobench-company-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder.join("lamp.json")
}

fn lamp(path: &Path) -> Value {
    json!({
        "path": path,
        "name": "Lamp",
        "parts": [
            {"id": "R1", "kind": "resistor", "ohms": 220},
            {"id": "D1", "kind": "led", "color": "red"},
        ],
        "nets": [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    })
}

/// The same with a button, as an assistant that knows of nothing else tells it.
fn with_button(path: &Path) -> Value {
    let mut more = lamp(path);
    let parts = more["parts"].as_array_mut().unwrap();
    parts.push(json!({"id": "S1", "kind": "button"}));
    let nets = more["nets"].as_array_mut().unwrap();
    nets.extend([json!(["D2", "S1.1"]), json!(["GND", "S1.2"])]);
    more
}

fn built(args: &Value) {
    let (told, wrong) = call("build", args);
    assert!(!wrong, "{told}");
}

/// An assistant connects, as Claude Code does.
fn connect() {
    let client = json!({"name": "claude-code", "version": "2.1.0"});
    ask(
        "initialize",
        &json!({"protocolVersion": "2025-06-18", "clientInfo": client}),
    );
}

fn window(path: &Path, size: Vec2, theme: egui::Theme) -> Harness<'static, App> {
    let file = path.to_owned();
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(theme)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(2)
        .wgpu()
        .build_eframe(move |cc| {
            let mut app = App::new(cc, crate::follow::read(&file).unwrap()).unwrap();
            app.follow(file);
            app
        });
    harness.run_steps(6);
    harness
}

fn on_file(path: &Path) -> Project {
    Project::read(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn legs(names: [&str; 2]) -> Vec<Terminal> {
    names.map(|name| Terminal::parse(name).unwrap()).to_vec()
}

fn part(harness: &Harness<'static, App>, id: &str) -> Option<Part> {
    harness.state().sim.opened.project.part(id).cloned()
}

fn index(harness: &Harness<'static, App>, id: &str) -> usize {
    let parts = &harness.state().sim.opened.project.parts;
    parts.iter().position(|part| part.id == id).unwrap()
}

fn shows(harness: &Harness<'static, App>, label: &str) -> bool {
    harness.query_all_by_label_contains(label).next().is_some()
}

/// A second of the window, by its own clock.
const SECOND: usize = 60;

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn who_is_connected_shows_and_goes_when_they_go() {
    let path = file("presence");
    connect();
    built(&lamp(&path));
    live::leave();
    let mut harness = window(&path, WIDE, egui::Theme::Dark);
    let here = format!("Claude Code · {}", tr("connected", "conectado"));
    harness.run_steps(SECOND / 2);
    assert!(!harness.state().has_company());
    assert!(!shows(&harness, &here));

    // It connects, on no project yet: that shows, and is told apart.
    connect();
    harness.run_steps(SECOND / 2);
    let nowhere = tr("connected, on no project", "conectado, sem projeto");
    assert!(shows(&harness, &format!("Claude Code · {nowhere}")));
    picture(&mut harness, "company-nowhere.png");
    // Then it reads this one.
    call("read", &json!({"path": path}));
    harness.run_steps(SECOND / 2);
    assert!(shows(&harness, &here));
    assert!(shows(&harness, tr("read the project", "leu o projeto")));

    // And it is gone.
    live::leave();
    harness.run_steps(SECOND / 2);
    assert!(!harness.state().has_company());
    assert!(!shows(&harness, &here));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_an_assistant_builds_shows_within_a_second_and_nothing_is_lost_of_the_window() {
    let path = file("shows");
    connect();
    built(&lamp(&path));
    let mut harness = window(&path, WIDE, egui::Theme::Dark);
    // A person looks from close, has the LED chosen, a wire in hand, the
    // files open and code half written.
    let led = index(&harness, "D1");
    let from = Terminal::parse("D5").unwrap();
    {
        let app = harness.state_mut();
        app.asked = Some(Thing::Part(led));
        app.files.open = true;
        app.talk.open = true;
        app.code.text.push_str("\n// half a thought");
        let mut near = app.camera.unwrap();
        near.zoom(1.4);
        app.camera = Some(near);
    }
    // A wire stays in hand for as long as the button is down: here it is
    // held on the edge of a panel, where nothing answers it.
    let edge = harness.state().panels[1].left_top() + vec2(3.0, 3.0);
    harness.drag_at(edge);
    harness.run_steps(2);
    harness.state_mut().carry = Some(Carry::Wire { from, to: None });
    let camera = harness.state().camera.unwrap();

    // The assistant puts a button before the others, so that every part has
    // another place in the list.
    let mut more = with_button(&path);
    more["parts"].as_array_mut().unwrap().rotate_right(1);
    built(&more);
    harness.run_steps(SECOND);
    assert!(part(&harness, "S1").is_some());
    let app = harness.state();
    assert_eq!(app.sim.opened.project, on_file(&path));
    assert_eq!(app.sim.error, None);
    assert_ne!(index(&harness, "D1"), led);
    assert_eq!(app.asked, Some(Thing::Part(index(&harness, "D1"))));
    assert!(matches!(app.carry, Some(Carry::Wire { from: at, .. }) if at == from));
    assert!(app.files.open && app.talk.open);
    assert!(app.code.text.ends_with("// half a thought"));
    let now = app.camera.unwrap();
    assert!((now.distance - camera.distance).abs() < 1e-3);
    assert!(now.target.distance(camera.target) < 1e-3);

    // What it did is told, and marked where it is.
    let wires = harness.state().company.feed.last().unwrap().act.clone();
    let (text, is_wrong) = told(&wires);
    assert!(text.contains("S1") && !is_wrong, "{text}");
    assert!(shows(&harness, &text), "{text}");
    let marks = &harness.state().company.marks;
    assert!(marks.contains(&(super::Marked::Part("S1".to_owned()), marks[0].1)));
    picture(&mut harness, "company-files.png");
    harness.state_mut().carry = None;
    harness.drop_at(edge);
    harness.run_steps(8 * SECOND);
    assert_eq!(harness.state().company.marks, []);
    live::leave();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn both_change_different_things_at_once_and_both_stay() {
    let path = file("both");
    connect();
    built(&lamp(&path));
    let mut harness = window(&path, WIDE, egui::Theme::Dark);
    // The person puts an LED, and before the window wrote it the assistant
    // builds what it knows, with a button more.
    harness.state_mut().change(|project| {
        project.add_part(*GREEN, legs(["c25", "c26"]));
    });
    harness.run_steps(2);
    assert!(on_file(&path).part("D2").is_none());
    built(&with_button(&path));
    assert!(on_file(&path).part("D2").is_none());
    harness.run_steps(SECOND / 2);
    assert!(part(&harness, "S1").is_some() && part(&harness, "D2").is_some());
    // And the file has both, for the assistant to read.
    harness.run_steps(SECOND);
    assert_eq!(on_file(&path), harness.state().sim.opened.project);
    let (read, _) = call("read", &json!({"path": path}));
    assert!(read.contains("\"D2\"") && read.contains("\"S1\""), "{read}");

    // Of the same thing, the last one stays: the person sets the resistor
    // after the assistant did, and then the assistant after the person.
    let mut more = with_button(&path);
    let parts = more["parts"].as_array_mut().unwrap();
    parts.push(json!({"id": "D2", "kind": "led", "color": "green"}));
    parts[0]["ohms"] = json!(330);
    built(&more);
    let resistor = index(&harness, "R1");
    let ohms = |harness: &Harness<'static, App>| part(harness, "R1").unwrap().kind;
    harness.state_mut().change(|project| {
        project.parts[resistor].kind = Kind::ours("resistor").with("ohms", 470.0);
    });
    harness.run_steps(2 * SECOND);
    assert_eq!(ohms(&harness), Kind::ours("resistor").with("ohms", 470.0));
    assert_eq!(
        on_file(&path).part("R1").unwrap().kind,
        Kind::ours("resistor").with("ohms", 470.0)
    );
    call("read", &json!({"path": path}));
    more["parts"][0]["ohms"] = json!(1_000);
    built(&more);
    harness.run_steps(SECOND);
    assert_eq!(ohms(&harness), Kind::ours("resistor").with("ohms", 1_000.0));
    assert_eq!(harness.state().sim.error, None);
    live::leave();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn undo_takes_back_what_the_person_did_and_not_what_the_assistant_did() {
    let path = file("undo");
    connect();
    built(&lamp(&path));
    let mut harness = window(&path, WIDE, egui::Theme::Dark);
    harness.state_mut().change(|project| {
        project.add_part(*GREEN, legs(["c25", "c26"]));
    });
    harness.run_steps(SECOND);
    assert!(on_file(&path).part("D2").is_some());
    built(&with_button(&path));
    harness.run_steps(SECOND);
    assert_eq!(harness.state().past.len(), 1);

    // Undo is of the person: the LED goes and the button stays.
    harness.get_by_label(tr("Undo", "Desfazer")).click();
    harness.run_steps(2);
    assert!(part(&harness, "D2").is_none() && part(&harness, "S1").is_some());
    assert_eq!(harness.state().past, []);
    harness.get_by_label(tr("Redo", "Refazer")).click();
    harness.run_steps(2);
    assert!(part(&harness, "D2").is_some() && part(&harness, "S1").is_some());

    // What the assistant did is taken back where it is told, by name.
    let state = tr("connected", "conectado");
    harness
        .get_by_label_contains(&format!("Claude Code · {state}"))
        .click();
    harness.run_steps(3);
    picture(&mut harness, "company-open.png");
    let back = tr(
        "Take back its last change",
        "Desfazer a última mudança dele",
    );
    harness.get_by_label(back).click();
    harness.run_steps(3);
    assert!(part(&harness, "D2").is_some() && part(&harness, "S1").is_none());
    assert!(!shows(&harness, back));
    harness.run_steps(SECOND);
    assert!(on_file(&path).part("S1").is_none());
    // That was a change of the person's, and undo is of those.
    harness.state_mut().undo();
    harness.run_steps(2);
    assert!(part(&harness, "S1").is_some());
    live::leave();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn code_being_written_stays_when_another_program_comes() {
    let path = file("code");
    connect();
    built(&lamp(&path));
    let mut harness = window(&path, WIDE, egui::Theme::Dark);
    harness.state_mut().code.text = "int main(void) { mine(); }".to_owned();
    // A program that was compiled elsewhere, as `build` writes one.
    std::fs::write(path.with_extension("c"), "int main(void) { theirs(); }").unwrap();
    std::fs::write(path.with_extension("hex"), crate::code::START_HEX).unwrap();
    let before = harness.state().sim.opened.program.clone();
    harness.run_steps(SECOND);
    let app = harness.state();
    assert_ne!(app.sim.opened.program, before);
    assert_eq!(app.code.text, "int main(void) { mine(); }");
    assert!(app.code.is_edited() && app.code.known);
    assert!(app.said.as_ref().unwrap().0.contains(tr("stays", "fica")));
    // With nothing being written, the text is the one of the program.
    harness.state_mut().code.text = "int main(void) { theirs(); }".to_owned();
    std::fs::write(path.with_extension("c"), "int main(void) {}").unwrap();
    std::fs::write(path.with_extension("hex"), crate::IDLE).unwrap();
    harness.run_steps(SECOND);
    assert_eq!(harness.state().code.text, "int main(void) {}");
    live::leave();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_window_goes_to_the_project_the_assistant_is_on() {
    let (path, other) = (file("here"), file("there"));
    connect();
    built(&lamp(&path));
    let mut harness = window(&path, WIDE, egui::Theme::Light);
    built(&with_button(&other));
    harness.run_steps(SECOND / 2);
    let label = format!(
        "Claude Code · {} lamp.json",
        tr("connected, on", "conectado, em")
    );
    harness.get_by_label(&label).click();
    harness.run_steps(3);
    picture(&mut harness, "company-elsewhere.png");
    harness
        .get_by_label(tr("Go to its project", "Ir para o projeto dele"))
        .click();
    harness.run_steps(SECOND);
    assert_eq!(harness.state().sim.opened.project, on_file(&other));
    assert!(shows(
        &harness,
        &format!("Claude Code · {}", tr("connected", "conectado"))
    ));
    // What is changed now is of that file, and what was there comes back
    // with undo, and is not written over it.
    harness
        .state_mut()
        .change(|project| project.name = "Two".to_owned());
    harness.run_steps(SECOND);
    assert_eq!(on_file(&other).name, "Two");
    harness.state_mut().undo();
    harness.state_mut().undo();
    harness.run_steps(2 * SECOND);
    assert_eq!(harness.state().sim.opened.project, on_file(&path));
    assert_eq!(on_file(&other).name, "Two");
    live::leave();
    for path in [path, other] {
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn who_is_connected_fits_every_window() {
    let path = file("fits");
    connect();
    built(&lamp(&path));
    for (name, size, theme) in [
        ("1360-night", WIDE, egui::Theme::Dark),
        ("1360-day", WIDE, egui::Theme::Light),
        ("1000-night", vec2(1000.0, 760.0), egui::Theme::Dark),
        ("1000-day", vec2(1000.0, 760.0), egui::Theme::Light),
        ("390-night", vec2(390.0, 760.0), egui::Theme::Dark),
        ("390-day", vec2(390.0, 760.0), egui::Theme::Light),
    ] {
        built(&lamp(&path));
        let mut harness = window(&path, size, theme);
        built(&with_button(&path));
        call(
            "build",
            &json!({"path": path, "parts": [{"id": "R1", "kind": "toaster"}]}),
        );
        call("run", &json!({"path": path, "steps": [{"ms": 20}]}));
        harness.run_steps(SECOND);
        picture(&mut harness, &format!("company-{name}.png"));
        // Over the bench, and over no other panel.
        let panels = harness.state().panels.clone();
        let company = *panels.last().unwrap();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        assert!(screen.contains_rect(company), "{name}: {company:?}");
        for other in &panels[..panels.len() - 1] {
            assert!(!company.intersects(*other), "{name}: {company:?} {other:?}");
        }
    }
    live::leave();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn what_was_done_is_told_in_a_line() {
    let end = |name: &str| Terminal::parse(name).unwrap();
    let mut act = Act {
        tool: "build".to_owned(),
        changes: Changes {
            added: vec!["R3".to_owned(), "D2".to_owned()],
            wired: vec![[end("D3"), end("a5")]],
            ..Changes::default()
        },
        program: Some(924),
        ..Act::default()
    };
    let (text, is_wrong) = told(&act);
    assert!(!is_wrong);
    for says in ["R3, D2", tr("1 wire", "1 fio"), "924 bytes"] {
        assert!(text.contains(says), "{text}");
    }
    act.refused = Some("no kind called toaster".to_owned());
    assert!(told(&act).1 && told(&act).0.contains("toaster"));
    let run = Act {
        tool: "run".to_owned(),
        ran: Some(2_000),
        danger: true,
        ..Act::default()
    };
    assert!(told(&run).1 && told(&run).0.contains("2.0 s"));
    // What a fix changed is told as what a build did.
    let mut fix = Act {
        tool: "fix".to_owned(),
        changes: act.changes.clone(),
        ..Act::default()
    };
    assert!(!told(&fix).1 && told(&fix).0.contains("R3, D2"));
    fix.tool = "check".to_owned();
    let looked = tr("looked for problems", "procurou problemas");
    assert_eq!(told(&fix), (looked.to_owned(), false));
    fix.danger = true;
    assert!(told(&fix).1);
    assert_eq!(lasting(400), tr("now", "agora"));
    assert_eq!(lasting(12_400), "12 s");
    assert_eq!(lasting(180_000), "3 min");
    assert_eq!(lasting(7_200_000), "2 h");
}

/// A server of another process counts as one of this does.
#[test]
fn two_assistants_on_one_project_are_both_there() {
    let folder = std::env::temp_dir().join(format!("protobench-two-{}", std::process::id()));
    let key = "/bench/lamp.json".to_owned();
    let mut company = super::Company::default();
    let mut servers = ["claude-code", "cursor"].map(|client| {
        let mut live = Live::new(&folder, client, None).unwrap();
        live.begin("build", Some(key.clone()));
        live.end(Some(Act {
            project: key.clone(),
            tool: "build".to_owned(),
            ..Act::default()
        }));
        live
    });
    company.look(&folder);
    company.look(&folder);
    let (there, is_here) = company.at(Some(&key));
    assert!(is_here);
    assert_eq!((there.len(), company.feed.len()), (2, 2));
    // One goes on to another project: it is not here any more.
    servers[1].begin("read", Some("/bench/other.json".to_owned()));
    company.look(&folder);
    let (there, is_here) = company.at(Some(&key));
    assert_eq!((there.len(), is_here), (1, true));
    // On another bench, all that are connected are told of.
    let (there, is_here) = company.at(None);
    assert_eq!((there.len(), is_here), (2, false));
    drop(servers);
    company.look(&folder);
    assert_eq!(company.present, []);
    std::fs::remove_dir_all(folder).unwrap();
}
