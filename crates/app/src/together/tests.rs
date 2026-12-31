use std::{f32::consts::PI, sync::LazyLock};

use eframe::egui::{Key, Modifiers, Theme, pos2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::Kind;
use protobench_view::Camera;

use super::*;
use crate::app::tests::{drag, picture, place, window};

const SIZE: Vec2 = vec2(1360.0, 860.0);
static LED: LazyLock<Kind> = LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));
static RESISTOR: LazyLock<Kind> = LazyLock::new(|| Kind::ours("resistor").with("ohms", 220.0));

pub(crate) type Window = Harness<'static, App>;

/// A part, and where its legs are.
type Placed<'a> = (Kind, &'a [&'a str]);

/// Two resistors with a light between them, one wire among them and one out
/// of each end.
pub(crate) static CHAIN: LazyLock<[Placed<'static>; 3]> = LazyLock::new(|| {
    [
        (*RESISTOR, &["c8", "c12"]),
        (*LED, &["d12", "d13"]),
        (*RESISTOR, &["d16", "d20"]),
    ]
});
pub(crate) const WIRES: [(&str, &str); 3] = [("D8", "a8"), ("a13", "a16"), ("a20", "B-20")];

/// A window with these parts and wires on its bench, and the first ones
/// selected.
pub(crate) fn with(
    theme: Theme,
    parts: &[(Kind, &[&str])],
    wires: &[(&str, &str)],
    selected: usize,
) -> Window {
    let end = |name: &str| Terminal::parse(name).unwrap();
    let mut project = Project::empty("Together", "blink.hex");
    for (kind, legs) in parts {
        project.add_part(*kind, legs.iter().map(|leg| end(leg)).collect());
    }
    for (from, to) in wires {
        project.add_wire(end(from), end(to));
    }
    let mut harness = window(SIZE, theme);
    harness.run_steps(3);
    harness.state_mut().swap(project);
    harness.state_mut().select((0..selected).collect());
    harness.run_steps(3);
    harness
}

pub(crate) fn project(harness: &Window) -> &Project {
    &harness.state().sim.opened.project
}

pub(crate) fn legs(harness: &Window) -> Vec<Vec<String>> {
    let parts = project(harness).parts.iter();
    parts
        .map(|part| part.legs.iter().map(ToString::to_string).collect())
        .collect()
}

pub(crate) fn ends(harness: &Window) -> Vec<(String, String)> {
    let wires = project(harness).wires.iter();
    wires
        .map(|wire| (wire.from.to_string(), wire.to.to_string()))
        .collect()
}

/// Where a point of the desk is in the window.
pub(crate) fn seen(harness: &Window, point: Vec3) -> Pos2 {
    let camera = harness.state().camera.unwrap();
    let at = camera.project(point, SIZE.x / SIZE.y).unwrap();
    pos2(at.x * SIZE.x, at.y * SIZE.y)
}

/// Drags a part that far, in millimeters, and holds it there.
fn hold(harness: &mut Window, part: usize, by: Vec3) -> Pos2 {
    let thing = Thing::Part(part);
    let from = place(harness, thing, SIZE);
    let top = harness.state().sim.scene.top(thing).unwrap();
    let to = seen(harness, top + by);
    drag(harness, from, to);
    to
}

fn let_go(harness: &mut Window, at: Pos2) {
    harness.drop_at(at);
    harness.run_steps(3);
}

/// So many columns to the right, and so many rows to the back.
fn holes(columns: f32, rows: f32) -> Vec3 {
    Vec3::new(columns, 0.0, -rows) * PITCH
}

fn load(harness: &Window) -> &Load {
    match &harness.state().carry {
        Some(Carry::Several(load)) => load,
        other => panic!("{other:?} in hand"),
    }
}

pub(crate) fn shows(harness: &Window, label: &str) -> usize {
    harness.query_all_by_label(label).count()
}

pub(crate) fn press(harness: &mut Window, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run_steps(3);
}

#[test]
fn moving_by_a_hole_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("move left", "move left"),
        ("mover para a direita", "move right"),
    ]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn one_of_them_is_dragged_and_all_of_them_move_with_the_wires_among_them() {
    for (theme, name) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = with(theme, &*CHAIN, &WIRES, 3);
        let (before, view) = (project(&harness).clone(), harness.state().camera);
        let steps = harness.state().past.len();
        picture(&mut harness, &format!("group-selected-{name}.png"));

        let to = hold(&mut harness, 0, holes(5.0, 0.0));
        assert_eq!(load(&harness).parts, [0, 1, 2]);
        assert_eq!(load(&harness).refused(), None);
        // Only what is in hand leaves the bench.
        let mut gone: Vec<Thing> = (0..3).map(Thing::Part).collect();
        gone.push(Thing::Wire(1));
        assert_eq!(harness.state().away(), gone);
        assert_eq!(project(&harness), &before);
        let hint = tr(
            "Let go where all of them fit. Esc cancels.",
            "Solte onde todos couberem. Esc cancela.",
        );
        assert_eq!(shows(&harness, hint), 1);
        picture(&mut harness, &format!("group-drag-{name}.png"));

        let_go(&mut harness, to);
        assert_eq!(harness.state().carry, None);
        assert_eq!(harness.state().camera, view);
        let there = [["c13", "c17"], ["d17", "d18"], ["d21", "d25"]];
        assert_eq!(legs(&harness), there);
        let wires = [("D8", "a8"), ("a18", "a21"), ("a20", "B-20")];
        assert_eq!(
            ends(&harness),
            wires.map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        // They are still the ones selected, and it is one step to take back.
        assert_eq!(harness.state().several(), [0, 1, 2]);
        assert_eq!(harness.state().past.len(), steps + 1);
        picture(&mut harness, &format!("group-moved-{name}.png"));
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(project(&harness), &before);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn when_one_of_them_does_not_fit_none_moves_and_it_says_why() {
    // One would go in a hole that is taken, or stand inside a sensor.
    let ranger = Kind::ours("distance_sensor").with("cm", 30.0);
    let taken = reason(protobench_project::Refusal::Taken(Terminal::Ground));
    let in_the_way = tr(
        "There is another part in the way.",
        "Tem outro componente no caminho.",
    );
    let cases: [(Theme, Placed, f32, &str, &str); 2] = [
        (
            Theme::Dark,
            (*RESISTOR, &["c22", "c26"]),
            10.0,
            taken,
            "night",
        ),
        (
            Theme::Light,
            (ranger, &["c22", "c23", "c24", "c25"]),
            12.0,
            in_the_way,
            "day",
        ),
    ];
    for (theme, other, columns, why, name) in cases {
        let two: [(Kind, &[&str]); 2] = [(*RESISTOR, &["a8", "a12"]), (*LED, &["b12", "b13"])];
        // The first ends in the hole of the other one, or in front of it.
        let two = if why == taken {
            [CHAIN[0], CHAIN[1]]
        } else {
            two
        };
        let mut harness = with(theme, &[two[0], two[1], other], &[], 2);
        let before = project(&harness).clone();
        let steps = harness.state().past.len();
        let to = hold(&mut harness, 0, holes(columns, 0.0));
        assert_eq!(load(&harness).refused(), Some(why));
        assert_eq!(shows(&harness, why), 1);
        picture(&mut harness, &format!("group-refused-{name}.png"));
        let_go(&mut harness, to);
        assert_eq!(project(&harness), &before);
        assert_eq!(harness.state().past.len(), steps);
        assert_eq!(harness.state().several(), [0, 1]);
        assert_eq!(shows(&harness, why), 1);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn off_the_breadboard_they_are_not_taken_apart() {
    let mut harness = with(Theme::Dark, &*CHAIN, &WIRES, 3);
    let before = project(&harness).clone();
    let to = hold(&mut harness, 0, holes(0.0, -14.0));
    assert_eq!(load(&harness).refused(), Some(only_one_at_a_time()));
    picture(&mut harness, "group-off-night.png");
    let_go(&mut harness, to);
    assert_eq!(project(&harness), &before);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_locked_stays_and_the_others_move() {
    let mut harness = with(Theme::Light, &*CHAIN, &WIRES[1..2], 3);
    harness.state_mut().lock(&[1], true);
    harness.run_steps(2);
    let to = hold(&mut harness, 0, holes(-2.0, 0.0));
    assert_eq!(load(&harness).parts, [0, 2]);
    assert_eq!(shows(&harness, locked_stay()), 1);
    picture(&mut harness, "group-locked-day.png");
    let_go(&mut harness, to);
    let there = [["c6", "c10"], ["d12", "d13"], ["d14", "d18"]];
    assert_eq!(legs(&harness), there);
    // The wire has one end on what stayed, and so it stays.
    assert_eq!(ends(&harness), [("a13".to_owned(), "a16".to_owned())]);
    // By the one that is locked, nothing is dragged.
    let to = hold(&mut harness, 1, holes(3.0, 0.0));
    assert_eq!(harness.state().carry, None);
    assert!(shows(&harness, stays_there()) > 0);
    let_go(&mut harness, to);
    assert_eq!(legs(&harness), there);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn escape_leaves_them_where_they_were() {
    let mut harness = with(Theme::Dark, &*CHAIN, &WIRES, 3);
    let before = project(&harness).clone();
    let to = hold(&mut harness, 2, holes(-4.0, 1.0));
    assert_eq!(load(&harness).refused(), None);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(harness.state().carry, None);
    let_go(&mut harness, to);
    assert_eq!(project(&harness), &before);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_push_button_that_is_selected_takes_the_others_along() {
    let mut harness = window(SIZE, Theme::Dark);
    harness.run_steps(4);
    // The resistor and the button of the first project.
    harness.state_mut().select(vec![0, 2]);
    harness.run_steps(2);
    let to = hold(&mut harness, 2, holes(8.0, 0.0));
    assert_eq!(load(&harness).parts, [0, 2]);
    let_go(&mut harness, to);
    let there = [["c16", "c20"], ["d12", "d13"], ["e28", "f30"]];
    assert_eq!(legs(&harness), there);
    assert_eq!(harness.state().several(), [0, 2]);
    assert_eq!(harness.state().held, None);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_arrows_move_them_by_a_hole_and_with_shift_by_five() {
    let mut harness = with(Theme::Dark, &CHAIN[..2], &[], 2);
    let steps = harness.state().past.len();
    let to = |harness: &mut Window, modifiers, key, there: [[&str; 2]; 2]| {
        press(harness, modifiers, key);
        assert_eq!(legs(harness), there, "{key:?}");
    };
    let (one, five) = (Modifiers::NONE, Modifiers::SHIFT);
    to(
        &mut harness,
        one,
        Key::ArrowRight,
        [["c9", "c13"], ["d13", "d14"]],
    );
    to(
        &mut harness,
        five,
        Key::ArrowRight,
        [["c14", "c18"], ["d18", "d19"]],
    );
    to(
        &mut harness,
        one,
        Key::ArrowUp,
        [["d14", "d18"], ["e18", "e19"]],
    );
    // Each is a step to take back, and they are still selected.
    assert_eq!(harness.state().past.len(), steps + 3);
    assert_eq!(harness.state().several(), [0, 1]);
    // There is no hole over the gap: they go to the other side of it.
    to(
        &mut harness,
        one,
        Key::ArrowUp,
        [["f14", "f18"], ["g18", "g19"]],
    );
    to(
        &mut harness,
        one,
        Key::ArrowDown,
        [["d14", "d18"], ["e18", "e19"]],
    );
    to(
        &mut harness,
        one,
        Key::ArrowLeft,
        [["d13", "d17"], ["e17", "e18"]],
    );
    // Near the end, as far as there are holes, and then no farther.
    harness.state_mut().undo();
    for _ in 0..2 {
        press(&mut harness, five, Key::ArrowRight);
    }
    to(
        &mut harness,
        five,
        Key::ArrowRight,
        [["d25", "d29"], ["e29", "e30"]],
    );
    let steps = harness.state().past.len();
    to(
        &mut harness,
        one,
        Key::ArrowRight,
        [["d25", "d29"], ["e29", "e30"]],
    );
    assert_eq!(harness.state().past.len(), steps);
    assert_eq!(shows(&harness, no_holes_left()), 1);

    // Seen from behind, they still go to where the arrow points.
    let whole = Camera::whole(SIZE.x / SIZE.y);
    harness.state_mut().camera = Some(Camera {
        yaw: PI + 0.25,
        ..whole
    });
    harness.run_steps(2);
    to(
        &mut harness,
        one,
        Key::ArrowRight,
        [["d24", "d28"], ["e28", "e29"]],
    );

    // With a menu open they are for the menu.
    harness.get_by_label("GitHub").click();
    harness.run_steps(3);
    to(
        &mut harness,
        one,
        Key::ArrowRight,
        [["d24", "d28"], ["e28", "e29"]],
    );
    press(&mut harness, one, Key::Escape);
    harness.state_mut().select(vec![0, 1]);

    // One alone goes too, and with nothing selected nothing does.
    harness.state_mut().select(vec![1]);
    harness.run_steps(2);
    to(
        &mut harness,
        one,
        Key::ArrowLeft,
        [["d24", "d28"], ["e29", "e30"]],
    );
    press(&mut harness, one, Key::Escape);
    to(
        &mut harness,
        one,
        Key::ArrowRight,
        [["d24", "d28"], ["e29", "e30"]],
    );
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_lies_on_the_desk_moves_together_too() {
    let parts: [(Kind, &[&str]); 2] = [(*LED, &["~1", "~2"]), (*RESISTOR, &["~3", "~4"])];
    let mut harness = with(Theme::Light, &parts, &[("D8", "~1"), ("~2", "~3")], 2);
    let stands = [[125.0, 88.0], [95.0, 95.0]];
    harness.state_mut().change(|project| {
        for (part, stand) in project.parts.iter_mut().zip(stands) {
            part.stand = Some(stand);
        }
    });
    harness.run_steps(3);
    let before = project(&harness).clone();
    let far = |harness: &Window| {
        let parts = project(harness).parts.iter().zip(stands);
        let far = parts.map(|(part, was)| {
            let at = part.stand.unwrap();
            [at[0] - was[0], at[1] - was[1]]
        });
        far.collect::<Vec<_>>()
    };
    let is_near = |far: &[[f64; 2]], want: [f64; 2]| {
        let mut far = far.iter();
        far.all(|by| (by[0] - want[0]).abs() < 1.5 && (by[1] - want[1]).abs() < 1.5)
    };
    let to = hold(&mut harness, 1, Vec3::new(20.0, 0.0, -10.0));
    assert_eq!(load(&harness).refused(), None);
    picture(&mut harness, "group-desk-day.png");
    let_go(&mut harness, to);
    assert!(
        is_near(&far(&harness), [20.0, -10.0]),
        "{:?}",
        far(&harness)
    );
    // As far apart as they were, on the same legs and wires.
    let moved = far(&harness);
    assert!((moved[0][0] - moved[1][0]).abs() < 1e-3);
    assert_eq!(project(&harness).wires, before.wires);
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    let nudged = far(&harness);
    assert!(
        (moved[0][0] - nudged[0][0] - 2.54).abs() < 1e-3,
        "{nudged:?}"
    );
    for _ in 0..2 {
        harness.state_mut().undo();
    }
    assert_eq!(project(&harness), &before);
}
