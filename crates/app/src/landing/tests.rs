use eframe::egui::{Event, Modifiers, Theme};
use egui_kittest::Harness;
use protobench_project::{Kind, Refusal};

use super::*;
use crate::{
    app::tests::{at, drag, picture, window},
    choose::tests::{PHONE, down, slide, up},
    together::tests::{ends, legs, seen},
};

type Window = Harness<'static, App>;

const DESK: Vec2 = vec2(1360.0, 860.0);
static LED: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));

fn hole(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

fn start(size: Vec2, theme: Theme) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(6);
    harness
}

/// Between two holes, in the window.
fn between(harness: &Window, one: &str, other: &str, size: Vec2) -> Pos2 {
    at(harness, one, size).lerp(at(harness, other, size), 0.5)
}

/// The legs a part in hand would have, and why it cannot.
fn held(harness: &Window) -> (Vec<String>, Option<&'static str>) {
    let Some(Carry::Part { legs, refused, .. }) = &harness.state().carry else {
        panic!("no part in hand");
    };
    let legs = legs.iter().flatten().map(ToString::to_string);
    (legs.collect(), *refused)
}

fn wire_to(harness: &Window) -> Option<Terminal> {
    match harness.state().carry {
        Some(Carry::Wire { to, .. }) => to,
        _ => None,
    }
}

#[test]
fn what_is_said_is_whole_in_the_window_and_over_a_finger() {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(390.0, 760.0));
    let size = vec2(200.0, 44.0);
    for by_finger in [false, true] {
        for at in [pos2(2.0, 3.0), pos2(388.0, 757.0), pos2(200.0, 400.0)] {
            let label = beside(at, size, by_finger, window);
            assert!(window.contains_rect(label), "{label} at {at}");
        }
    }
    let label = beside(pos2(200.0, 400.0), size, true, window);
    assert!(label.bottom() < 400.0 - 40.0);
    // With no room at all it is where the window starts.
    let narrow = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 40.0));
    assert_eq!(
        beside(pos2(50.0, 20.0), size, false, narrow).min,
        pos2(8.0, 8.0)
    );
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_part_held_over_another_shows_the_holes_beside_it_and_goes_there() {
    for (theme, light) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = start(DESK, theme);
        harness.state_mut().pick_up(*LED, true);
        // Over the end of the resistor, and the light beside it.
        let over = between(&harness, "c12", "c13", DESK);
        harness.hover_at(over);
        harness.run_steps(2);
        let (there, why) = held(&harness);
        assert_eq!(why, None);
        assert_eq!(there.len(), 2);
        assert_ne!(there, ["c12", "c13"]);
        picture(&mut harness, &format!("land-beside-{light}.png"));
        // Held free, it is where it is held, and says why it cannot.
        harness.event(Event::ModifiersChanged(Modifiers::ALT));
        harness.hover_at(over + vec2(0.5, 0.0));
        harness.run_steps(2);
        let (free, why) = held(&harness);
        assert!(free.contains(&"c12".to_owned()), "{free:?}");
        assert_eq!(why, Some(reason(Refusal::Taken(Terminal::Ground))));
        picture(&mut harness, &format!("land-refused-{light}.png"));
        harness.event(Event::ModifiersChanged(Modifiers::NONE));
        harness.hover_at(over);
        harness.run_steps(2);
        harness.drag_at(over);
        harness.run_steps(1);
        harness.drop_at(over);
        harness.run_steps(2);
        let project = &harness.state().sim.opened.project;
        assert_eq!(project.parts.len(), 4);
        let mut landed = legs(&harness)[3].clone();
        landed.sort();
        let mut there = there;
        there.sort();
        assert_eq!(landed, there);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_button_lights_the_holes_of_its_four_legs() {
    let wide = vec2(1280.0, 800.0);
    for (size, name) in [(wide, "land-button.png"), (PHONE, "land-button-phone.png")] {
        let mut harness = start(size, Theme::Dark);
        harness.state_mut().pick_up(Kind::ours("button"), true);
        let over = between(&harness, "e25", "f27", size);
        harness.hover_at(over);
        harness.run_steps(2);
        assert_eq!(
            held(&harness),
            (vec!["e25".to_owned(), "f27".to_owned()], None)
        );
        picture(&mut harness, name);
        harness.drag_at(over);
        harness.run_steps(1);
        harness.drop_at(over);
        harness.run_steps(2);
        let button = &harness.state().sim.opened.project.parts[3];
        assert_eq!(button.holes().len(), 4);
        picture(&mut harness, &name.replace("land", "landed"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_end_of_a_wire_says_what_it_goes_to() {
    let mut harness = start(DESK, Theme::Light);
    let from = at(&harness, "a25", DESK);
    // Behind the pin by more than a hole.
    let pin = harness.state().sim.scene.place(hole("D5"));
    let near = seen(&harness, pin - glam::Vec3::Z * 3.0);
    drag(&mut harness, from, near);
    assert_eq!(wire_to(&harness), Some(hole("D5")));
    picture(&mut harness, "land-wire-pin-day.png");
    // On the hole of a leg, it goes in the one beside it.
    let leg = at(&harness, "c8", DESK);
    harness.hover_at(leg);
    harness.run_steps(2);
    let there = wire_to(&harness).unwrap();
    assert!(
        there != hole("c8") && there.is_joined_to(hole("c8")),
        "{there}"
    );
    picture(&mut harness, "land-wire-leg-day.png");
    // Where a wire is already, it says why not.
    let taken = at(&harness, "D8", DESK);
    harness.hover_at(taken);
    harness.run_steps(2);
    assert_eq!(wire_to(&harness), Some(hole("D8")));
    picture(&mut harness, "land-wire-taken-day.png");
    harness.hover_at(leg);
    harness.run_steps(2);
    let before = ends(&harness).len();
    harness.drop_at(leg);
    harness.run_steps(2);
    let after = ends(&harness);
    assert_eq!(after.len(), before + 1);
    assert_eq!(after[before], ("a25".to_owned(), there.to_string()));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_finger_sees_what_its_wire_goes_to() {
    let mut harness = start(PHONE, Theme::Dark);
    let (from, to) = (at(&harness, "a25", PHONE), at(&harness, "D5", PHONE));
    down(&mut harness, from);
    slide(&mut harness, from, to);
    let reached = wire_to(&harness);
    assert!(reached.is_some_and(Terminal::is_on_board), "{reached:?}");
    picture(&mut harness, "land-wire-phone-night.png");
    up(&mut harness, to);
    assert_eq!(harness.state().carry, None);
}
