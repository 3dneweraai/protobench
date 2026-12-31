use std::f32::consts::PI;

use eframe::egui::{Key, Theme, Vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::Project;
use protobench_view::{Camera, Thing};

use super::*;
use crate::{
    app::{
        Carry,
        tests::{at, drag, picture, window},
    },
    library,
};

const SIZE: Vec2 = vec2(1360.0, 860.0);
static LED: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));
static RANGER: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("distance_sensor").with("cm", 30.0));

/// A window with these parts and wires on its bench, the first one, if any,
/// selected.
fn with(
    size: Vec2,
    theme: Theme,
    parts: &[(Kind, &[&str])],
    wires: &[(&str, &str)],
) -> Harness<'static, App> {
    let end = |name: &str| Terminal::parse(name).unwrap();
    let mut project = Project::empty("Sides", "blink.hex");
    for (kind, legs) in parts {
        project.add_part(*kind, legs.iter().map(|leg| end(leg)).collect());
    }
    for (from, to) in wires {
        project.add_wire(end(from), end(to));
    }
    let mut harness = window(size, theme);
    harness.run_steps(3);
    let app = harness.state_mut();
    app.swap(project);
    app.asked = (!parts.is_empty()).then_some(Thing::Part(0));
    harness.run_steps(3);
    harness
}

fn legs(harness: &Harness<'static, App>, part: usize) -> Vec<String> {
    let legs = &harness.state().sim.opened.project.parts[part].legs;
    legs.iter().map(ToString::to_string).collect()
}

fn turn(harness: &Harness<'static, App>, part: usize) -> u8 {
    harness.state().sim.opened.project.parts[part].turn
}

fn said<'a>(harness: &'a Harness<'static, App>) -> &'a str {
    let said = harness.state().said.as_ref();
    said.map_or("", |(text, _)| text)
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.run_steps(2);
}

fn click(harness: &mut Harness<'static, App>, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(2);
}

#[test]
fn turning_a_part_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("girar", "turn"),
        ("flip", "flip"),
        ("virar ao contrario", "flip"),
        ("melhor lado", "best side"),
    ]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_part_turns_and_flips_from_the_keys_and_from_the_inspector() {
    let straight = ["c12", "c13", "c14", "c15"];
    let back = ["c15", "c14", "c13", "c12"];
    let mut harness = with(SIZE, Theme::Dark, &[(*RANGER, &straight)], &[]);
    press(&mut harness, Key::V);
    assert_eq!(legs(&harness, 0), back);
    assert_eq!(harness.state().asked, Some(Thing::Part(0)));
    harness.state_mut().undo();
    harness.run_steps(2);
    assert_eq!(legs(&harness, 0), straight);
    // A quarter of a turn is the same holes: the next side is the back.
    press(&mut harness, Key::R);
    assert_eq!(legs(&harness, 0), back);
    click(&mut harness, turn_name());
    assert_eq!(legs(&harness, 0), straight);
    click(&mut harness, flip_name());
    assert_eq!(legs(&harness, 0), back);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_display_turns_on_the_desk_and_its_cable_in_the_holes() {
    let straight = ["a12", "a13", "a14", "a15"];
    let mut harness = with(SIZE, Theme::Light, &[(Kind::ours("lcd"), &straight)], &[]);
    let wide = |harness: &Harness<'static, App>| {
        let body = harness.state().sim.scene.bodies[0];
        body.max.x - body.min.x > body.max.z - body.min.z
    };
    assert!(wide(&harness));
    press(&mut harness, Key::R);
    assert_eq!((turn(&harness, 0), wide(&harness)), (1, false));
    assert_eq!(legs(&harness, 0), straight);
    picture(&mut harness, "facing-inspector-day.png");
    press(&mut harness, Key::V);
    assert_eq!(turn(&harness, 0), 1);
    assert_eq!(legs(&harness, 0), ["a15", "a14", "a13", "a12"]);
    harness.state_mut().undo();
    harness.state_mut().undo();
    harness.run_steps(2);
    assert_eq!((turn(&harness, 0), wide(&harness)), (0, true));
    assert_eq!(legs(&harness, 0), straight);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_flip_that_does_not_fit_says_why_and_moves_nothing() {
    // It is deeper in front: turned, it would be inside the *LED behind it.
    let own = ["c20", "c21", "c22", "c23"];
    let parts: [(Kind, &[&str]); 2] = [(*RANGER, &own), (*LED, &["e21", "e22"])];
    let mut harness = with(SIZE, Theme::Dark, &parts, &[]);
    let changes = harness.state().past.len();
    press(&mut harness, Key::V);
    assert_eq!(legs(&harness, 0), own);
    assert_eq!(harness.state().past.len(), changes);
    let why = tr(
        "There is another part in the way.",
        "Tem outro componente no caminho.",
    );
    assert_eq!(said(&harness), why);
    picture(&mut harness, "facing-refused.png");
    press(&mut harness, Key::R);
    assert_eq!(said(&harness), no_room());
    assert_eq!(legs(&harness, 0), own);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_button_has_no_other_side_and_says_so() {
    let own = ["e20", "f22"];
    let mut harness = with(SIZE, Theme::Dark, &[(Kind::ours("button"), &own)], &[]);
    let part = harness.state().sim.opened.project.parts[0].clone();
    click(&mut harness, flip_name());
    assert_eq!(legs(&harness, 0), own);
    press(&mut harness, Key::V);
    assert_eq!(said(&harness), fixed(&part).unwrap());
    press(&mut harness, Key::R);
    assert_eq!(legs(&harness, 0), own);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_best_side_turns_a_backwards_led_around_and_a_display_to_the_front() {
    let resistor = Kind::ours("resistor").with("ohms", 220.0);
    let parts: [(Kind, &[&str]); 3] = [
        (*LED, &["d13", "d12"]),
        (resistor, &["c8", "c12"]),
        (Kind::ours("lcd"), &["a20", "a21", "a22", "a23"]),
    ];
    let wires = [("D9", "a8"), ("a13", "B-13"), ("GND", "B-5")];
    let mut harness = with(SIZE, Theme::Dark, &parts, &wires);
    harness
        .state_mut()
        .change(|project| project.parts[2].turn = 2);
    harness.run_steps(2);
    picture(&mut harness, "facing-before.png");
    click(&mut harness, best_name());
    assert_eq!(legs(&harness, 0), ["d12", "d13"]);
    harness.state_mut().undo();
    harness.run_steps(2);
    assert_eq!(legs(&harness, 0), ["d13", "d12"]);
    harness.state_mut().redo();
    harness.run_steps(2);
    // Asked again, there is nothing to do.
    click(&mut harness, best_name());
    assert_eq!(legs(&harness, 0), ["d12", "d13"]);
    let already = tr(
        "This is its best side already.",
        "Esse já é o melhor lado dele.",
    );
    assert_eq!(said(&harness), already);
    harness.state_mut().asked = Some(Thing::Part(2));
    harness.run_steps(3);
    click(&mut harness, best_name());
    assert_eq!(turn(&harness, 2), 0);
    harness.state_mut().said = None;
    harness.run_steps(2);
    picture(&mut harness, "facing-after.png");
}

/// Takes a display from the list to over its holes, and holds it there.
fn hold_a_display(harness: &mut Harness<'static, App>) {
    let name = library::title(Kind::ours("lcd"));
    harness.state_mut().query.clone_from(&name);
    harness.run_steps(3);
    let from = harness.get_by_label(&name).rect().center();
    let to = over(harness, "b13", "b14");
    drag(harness, from, to);
}

fn over(harness: &Harness<'static, App>, one: &str, other: &str) -> Pos2 {
    at(harness, one, SIZE).lerp(at(harness, other, SIZE), 0.5)
}

/// The turn of what is in hand, whether it is flipped, and whether by hand.
fn held(harness: &Harness<'static, App>) -> (u8, bool, bool) {
    match harness.state().carry {
        Some(Carry::Part {
            turn,
            flip,
            by_hand,
            ..
        }) => (turn, flip, by_hand),
        _ => panic!("nothing in hand"),
    }
}

/// An empty bench seen from there.
fn seen_from(yaw: f32) -> Harness<'static, App> {
    let mut harness = with(SIZE, Theme::Dark, &[], &[]);
    harness.state_mut().camera = Some(Camera {
        // Over the breadboard, clear of the cards.
        target: glam::Vec3::new(120.0, 2.0, 35.0),
        yaw,
        ..Camera::whole(SIZE.x / SIZE.y)
    });
    harness.run_steps(3);
    harness
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_display_put_down_from_behind_faces_who_put_it_there() {
    let mut harness = seen_from(PI + 0.25);
    hold_a_display(&mut harness);
    assert_eq!(held(&harness), (2, false, false));
    let to = over(&harness, "b13", "b14");
    harness.drop_at(to);
    harness.run_steps(3);
    assert_eq!(turn(&harness, 0), 2);
    assert_eq!(legs(&harness, 0), ["b12", "b13", "b14", "b15"]);
    picture(&mut harness, "facing-display-from-behind.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn turned_in_the_hand_it_stays_as_the_person_turned_it() {
    let mut harness = seen_from(PI + 0.25);
    hold_a_display(&mut harness);
    press(&mut harness, Key::R);
    assert_eq!(held(&harness), (3, false, true));
    press(&mut harness, Key::V);
    assert_eq!(held(&harness), (3, true, true));
    // Over other holes it is not chosen again.
    let to = over(&harness, "b17", "b18");
    harness.hover_at(to);
    harness.run_steps(2);
    assert_eq!(held(&harness), (3, true, true));
    harness.drop_at(to);
    harness.run_steps(2);
    assert_eq!(turn(&harness, 0), 3);
    assert_eq!(legs(&harness, 0), ["b19", "b18", "b17", "b16"]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_sides_fit_a_phone() {
    let size = vec2(390.0, 760.0);
    let own = ["a12", "a13", "a14", "a15"];
    let mut harness = with(size, Theme::Dark, &[(Kind::ours("lcd"), &own)], &[]);
    harness.get_by_label(best_name()).scroll_to_me();
    harness.run_steps(6);
    for name in [turn_name(), flip_name(), best_name()] {
        let button = harness.get_by_label(name).rect();
        assert!(button.left() > 0.0 && button.right() < size.x, "{button:?}");
    }
    picture(&mut harness, "facing-phone.png");
}
