use eframe::egui::{
    Event, Modifiers, PointerButton, Theme, TouchDeviceId, TouchId, TouchPhase, Vec2,
};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::app::{
    Carry,
    tests::{at, picture, place, window},
};

pub(crate) const PHONE: Vec2 = vec2(390.0, 760.0);
const TABLET: Vec2 = vec2(1180.0, 820.0);
/// The resistor, the light and the button of the first project.
const RESISTOR: usize = 0;
const LIGHT: usize = 1;
const BUTTON: usize = 2;

type Window = Harness<'static, App>;

fn start(size: Vec2, theme: Theme) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(6);
    harness
}

/// What a finger tells: a touch, and the pointer that goes with the first one.
fn touch(harness: &mut Window, id: u64, phase: TouchPhase, pos: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(Event::Touch {
        device_id: TouchDeviceId(0),
        id: TouchId(id),
        phase,
        pos,
        force: None,
    });
    if id > 1 {
        return;
    }
    match phase {
        TouchPhase::Start => {
            harness.event(Event::PointerMoved(pos));
            harness.event(button(true));
        }
        TouchPhase::Move => harness.event(Event::PointerMoved(pos)),
        TouchPhase::End | TouchPhase::Cancel => {
            harness.event(button(false));
            harness.event(Event::PointerGone);
        }
    }
}

pub(crate) fn down(harness: &mut Window, pos: Pos2) {
    touch(harness, 1, TouchPhase::Start, pos);
    harness.run_steps(1);
}

pub(crate) fn slide(harness: &mut Window, from: Pos2, to: Pos2) {
    for step in 1..=4_u8 {
        let pos = from.lerp(to, f32::from(step) / 4.0);
        touch(harness, 1, TouchPhase::Move, pos);
        harness.run_steps(1);
    }
}

pub(crate) fn up(harness: &mut Window, pos: Pos2) {
    touch(harness, 1, TouchPhase::End, pos);
    // Long enough not to be the first half of a double tap.
    harness.run_steps(24);
}

pub(crate) fn tap(harness: &mut Window, pos: Pos2) {
    down(harness, pos);
    up(harness, pos);
}

/// Rests a finger there for longer than it takes.
pub(crate) fn rest(harness: &mut Window, pos: Pos2) {
    down(harness, pos);
    harness.run_steps(36);
}

fn press(harness: &mut Window, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(3);
}

pub(crate) fn on(harness: &Window, part: usize, size: Vec2) -> Pos2 {
    let pos = place(harness, Thing::Part(part), size);
    assert!(!harness.state().is_covered(pos), "{part} is under a panel");
    pos
}

fn shows(harness: &Window, label: &str) -> usize {
    harness.query_all_by_label(label).count()
}

fn locked(harness: &Window) -> Vec<bool> {
    let parts = harness.state().sim.opened.project.parts.iter();
    parts.map(|part| part.locked).collect()
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn on_a_phone_a_finger_that_rests_starts_selecting_and_taps_go_on() {
    for (theme, name) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = start(PHONE, theme);
        let first = on(&harness, RESISTOR, PHONE);
        let view = harness.state().camera;
        rest(&mut harness, first);
        // The view does not move under the finger.
        assert_eq!(harness.state().camera, view);
        assert!(harness.state().group.choosing);
        assert_eq!(harness.state().selection(), [RESISTOR]);
        // The finger that lifts is not a tap that takes it out again.
        up(&mut harness, first);
        assert_eq!(harness.state().selection(), [RESISTOR]);
        assert_eq!(shows(&harness, &count(1)), 1);
        // The bar is in the place of the inspector.
        assert_eq!(shows(&harness, tr("Settings", "Ajustes")), 0);

        let light = on(&harness, LIGHT, PHONE);
        tap(&mut harness, light);
        assert_eq!(harness.state().selection(), [RESISTOR, LIGHT]);
        tap(&mut harness, light);
        assert_eq!(harness.state().selection(), [RESISTOR]);
        tap(&mut harness, light);

        // On the empty bench it draws a rectangle, and the view stays.
        let view = harness.state().camera;
        let around = on(&harness, BUTTON, PHONE);
        let (from, to) = (around - vec2(12.0, 24.0), around + vec2(12.0, 24.0));
        down(&mut harness, from);
        slide(&mut harness, from, to);
        picture(&mut harness, &format!("touch-frame-{name}.png"));
        up(&mut harness, to);
        assert_eq!(harness.state().selection(), [RESISTOR, LIGHT, BUTTON]);
        assert_eq!(harness.state().camera, view);
        assert_eq!(shows(&harness, &count(3)), 1);
        for word in [
            tr("Lock", "Travar"),
            tr("Remove", "Apagar"),
            tr("Done", "Concluir"),
        ] {
            let rect = harness.get_by_label(word).rect();
            assert!(rect.left() >= 0.0 && rect.right() <= PHONE.x, "{rect:?}");
            assert!(rect.height() >= 34.0, "{rect:?}");
        }
        picture(&mut harness, &format!("touch-bar-phone-{name}.png"));

        press(&mut harness, tr("Lock", "Travar"));
        assert_eq!(locked(&harness), [true; 3]);
        press(&mut harness, tr("Unlock", "Destravar"));
        assert_eq!(locked(&harness), [false; 3]);
        // The list of problems is in the same place: one of them at a time.
        harness.state_mut().toggle_problems();
        harness.run_steps(3);
        assert!(harness.state().shows_problems());
        assert!(!harness.state().group.choosing);
        assert_eq!(shows(&harness, &count(3)), 0);
        harness.state_mut().toggle_problems();
        harness.state_mut().start_choosing(RESISTOR);
        harness.run_steps(3);
        assert_eq!(shows(&harness, &count(1)), 1);
        press(&mut harness, tr("Done", "Concluir"));
        assert!(!harness.state().group.choosing);
        assert_eq!(harness.state().selection(), [] as [usize; 0]);
        // From here on a tap asks about a part again.
        tap(&mut harness, light);
        assert_eq!(harness.state().asked, Some(Thing::Part(LIGHT)));
        assert!(!harness.state().group.choosing);
        assert_eq!(shows(&harness, tr("Settings", "Ajustes")), 1);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn two_fingers_still_move_the_bench_while_selecting() {
    let mut harness = start(PHONE, Theme::Dark);
    let first = on(&harness, RESISTOR, PHONE);
    rest(&mut harness, first);
    up(&mut harness, first);
    let before = harness.state().camera.unwrap();
    let from = at(&harness, "c26", PHONE);
    let beside = vec2(0.0, 50.0);
    down(&mut harness, from);
    touch(&mut harness, 2, TouchPhase::Start, from + beside);
    harness.run_steps(1);
    for step in 1..=5_u8 {
        let by = vec2(-9.0, 5.0) * f32::from(step);
        touch(&mut harness, 1, TouchPhase::Move, from + by);
        touch(&mut harness, 2, TouchPhase::Move, from + beside + by);
        harness.run_steps(1);
    }
    let after = harness.state().camera.unwrap();
    assert!(after.target.distance(before.target) > 5.0, "{after:?}");
    assert!((after.yaw - before.yaw).abs() < 1e-6);
    assert!(harness.state().group.frame.is_none());
    assert_eq!(harness.state().selection(), [RESISTOR]);
    assert!(harness.state().group.choosing);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_finger_that_does_not_rest_does_what_it_did() {
    let mut harness = start(PHONE, Theme::Light);
    let view = harness.state().camera.unwrap();
    // Over the empty desk, one finger turns the view.
    let from = Pos2::new(60.0, 470.0);
    down(&mut harness, from);
    slide(&mut harness, from, from + vec2(60.0, 0.0));
    up(&mut harness, from + vec2(60.0, 0.0));
    assert!((harness.state().camera.unwrap().yaw - view.yaw).abs() > 0.01);
    harness.state_mut().camera = Some(view);
    harness.run_steps(2);

    // On a push button it presses, for as long as it stays.
    let button = on(&harness, BUTTON, PHONE);
    rest(&mut harness, button);
    assert_eq!(harness.state().held, Some(BUTTON));
    harness.run_steps(60);
    assert_eq!(harness.state().held, Some(BUTTON));
    assert!(!harness.state().group.choosing);
    up(&mut harness, button);
    assert_eq!(harness.state().held, None);
    // From its inspector the taps start, and then it is not pressed.
    assert_eq!(harness.state().asked, Some(Thing::Part(BUTTON)));
    picture(&mut harness, "touch-inspector-day.png");
    // It may be further down in the panel than what shows.
    let several = tr("Select several", "Selecionar vários");
    assert!(harness.get_by_label(several).rect().height() >= 32.0);
    harness.get_by_label(several).click_accesskit();
    harness.run_steps(3);
    assert_eq!(harness.state().selection(), [BUTTON]);
    down(&mut harness, button);
    assert_eq!(harness.state().held, None);
    up(&mut harness, button);
    assert_eq!(harness.state().selection(), [] as [usize; 0]);
    assert_eq!(shows(&harness, &count(0)), 1);
    picture(&mut harness, "touch-none-day.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_part_that_is_dragged_after_the_finger_rested_is_only_moved() {
    let mut harness = start(PHONE, Theme::Dark);
    let from = on(&harness, RESISTOR, PHONE);
    // Between the holes its legs are to go in.
    let to = at(&harness, "c16", PHONE);
    rest(&mut harness, from);
    // However long it rested.
    harness.run_steps(60);
    slide(&mut harness, from, to);
    assert!(matches!(harness.state().carry, Some(Carry::Part { .. })));
    up(&mut harness, to);
    let legs = &harness.state().sim.opened.project.parts[RESISTOR].legs;
    let legs: Vec<String> = legs.iter().map(ToString::to_string).collect();
    assert_eq!(legs, ["c14", "c18"]);
    assert!(!harness.state().group.choosing);
}

fn no_panel_is_over_another(harness: &Window) {
    let panels = &harness.state().panels;
    for (n, one) in panels.iter().enumerate() {
        for other in &panels[n + 1..] {
            let shared = one.intersect(*other);
            assert!(!shared.is_positive(), "{one:?} {other:?}");
        }
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_bar_and_the_panel_have_room_in_a_window_1000_wide() {
    for (theme, name) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = start(vec2(1000.0, 700.0), theme);
        harness.state_mut().select(vec![RESISTOR, LIGHT, BUTTON]);
        harness.run_steps(3);
        no_panel_is_over_another(&harness);
        picture(&mut harness, &format!("group-1000-{name}.png"));
        harness.state_mut().start_choosing(RESISTOR);
        harness.state_mut().tell(crate::select::stays_there());
        harness.run_steps(3);
        assert_eq!(shows(&harness, &count(3)), 1);
        no_panel_is_over_another(&harness);
        picture(&mut harness, &format!("touch-bar-1000-{name}.png"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn on_a_tablet_the_bar_is_under_the_bench_and_a_finger_moves_them_all() {
    let mut harness = start(TABLET, Theme::Light);
    let first = on(&harness, RESISTOR, TABLET);
    rest(&mut harness, first);
    up(&mut harness, first);
    let light = on(&harness, LIGHT, TABLET);
    tap(&mut harness, light);
    assert_eq!(harness.state().several(), [RESISTOR, LIGHT]);
    harness.state_mut().tell(crate::select::stays_there());
    harness.run_steps(3);
    picture(&mut harness, "touch-bar-tablet-day.png");
    no_panel_is_over_another(&harness);
    let far = at(&harness, "c11", TABLET) - at(&harness, "c8", TABLET);
    down(&mut harness, first);
    slide(&mut harness, first, first + far);
    assert!(matches!(harness.state().carry, Some(Carry::Several(_))));
    picture(&mut harness, "touch-drag-tablet-day.png");
    up(&mut harness, first + far);
    let parts = &harness.state().sim.opened.project.parts;
    let legs = |n: usize| parts[n].legs[0].to_string();
    assert_eq!([legs(RESISTOR), legs(LIGHT)], ["c11", "d15"]);
    // It goes on selecting, and Remove takes away the two.
    assert!(harness.state().group.choosing);
    harness.state_mut().remove_selected();
    harness.run_steps(3);
    assert_eq!(harness.state().sim.opened.project.parts.len(), 1);
    assert_eq!(shows(&harness, &count(0)), 1);
}
