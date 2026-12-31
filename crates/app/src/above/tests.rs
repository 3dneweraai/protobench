use eframe::egui::{Key, Pos2, Theme, Vec2, pos2, vec2};
use egui_kittest::kittest::Queryable;
use protobench_project::{Kind, LedColor, Project};
use protobench_view::Thing;

use crate::{
    app::tests::{at, drag, picture, window},
    bars::tests::press,
    choose::tests::{PHONE, down, rest, slide, up},
    text::tr,
    together::tests::{Window, ends, legs},
};

const WIDE: Vec2 = vec2(1360.0, 860.0);

/// A window that looks straight down on a project, at all of it.
fn above(size: Vec2, theme: Theme, project: Project) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(3);
    harness.state_mut().swap(project);
    harness.run_steps(3);
    let app = harness.state_mut();
    let whole = app.view_of_all(app.whole_rect);
    app.camera = Some(whole.from_above());
    harness.run_steps(3);
    harness
}

fn read(text: &str) -> Project {
    Project::read(text).unwrap()
}

fn let_go(harness: &mut Window, at: Pos2) {
    harness.drop_at(at);
    harness.run_steps(3);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn from_above_the_bench_reads_like_a_drawing() {
    let busy = include_str!("../../../../examples/crossing/crossing.json");
    let small = include_str!("../../../../examples/blink/blink.json");
    for (theme, light) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        for size in [WIDE, vec2(1000.0, 700.0), PHONE] {
            for (text, what) in [(busy, "busy"), (small, "small")] {
                let mut harness = above(size, theme, read(text));
                // Level rows and upright columns, wherever they are.
                let [a1, a30, j1] = ["a1", "a30", "j1"].map(|hole| at(&harness, hole, size));
                assert!((a1.y - a30.y).abs() < 0.1, "{a1} {a30}");
                assert!((a1.x - j1.x).abs() < 0.1, "{a1} {j1}");
                assert!(a1.x < a30.x && j1.y < a1.y, "{a1} {a30} {j1}");
                picture(
                    &mut harness,
                    &format!("above-{what}-{light}-{}.png", size.x),
                );
            }
        }
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_circuit_is_built_from_above_as_it_is_in_3d() {
    let light = Kind::Led {
        color: LedColor::Red,
    };
    let mut project = Project::empty("Above", "blink.hex");
    let hole = |name: &str| protobench_project::Terminal::parse(name).unwrap();
    project.add_part(light, vec![hole("c12"), hole("c13")]);
    let mut harness = above(WIDE, Theme::Light, project);
    let view = harness.state().camera;

    // A wire, from a pin to a hole.
    let (from, to) = (at(&harness, "D8", WIDE), at(&harness, "a12", WIDE));
    drag(&mut harness, from, to);
    picture(&mut harness, "above-wire-day.png");
    let_go(&mut harness, to);
    assert_eq!(ends(&harness), [("D8".to_owned(), "a12".to_owned())]);

    // The part is taken by its top, which is right over its legs.
    let top = harness.state().sim.scene.top(Thing::Part(0)).unwrap();
    let camera = view.unwrap();
    let on = camera.project(top, WIDE.x / WIDE.y).unwrap();
    let from = pos2(on.x * WIDE.x, on.y * WIDE.y);
    let middle = at(&harness, "c12", WIDE).lerp(at(&harness, "c13", WIDE), 0.5);
    assert!(from.distance(middle) < 2.0, "{from} {middle}");
    let to = at(&harness, "g20", WIDE).lerp(at(&harness, "g21", WIDE), 0.5);
    drag(&mut harness, from, to);
    picture(&mut harness, "above-part-day.png");
    let_go(&mut harness, to);
    assert_eq!(legs(&harness), [["g20", "g21"]]);
    assert_eq!(harness.state().camera, view);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_finger_selects_from_above() {
    let small = include_str!("../../../../examples/blink/blink.json");
    let mut harness = above(PHONE, Theme::Dark, read(small));
    let camera = harness.state().camera.unwrap();
    let top = |harness: &Window, part: usize| {
        let top = harness.state().sim.scene.top(Thing::Part(part)).unwrap();
        let on = camera.project(top, PHONE.x / PHONE.y).unwrap();
        pos2(on.x * PHONE.x, on.y * PHONE.y)
    };
    let first = top(&harness, 0);
    rest(&mut harness, first);
    up(&mut harness, first);
    assert_eq!(harness.state().selection(), [0]);
    // A rectangle around the button, drawn from the empty bench.
    let around = top(&harness, 2);
    let (from, to) = (around - vec2(12.0, 24.0), around + vec2(12.0, 24.0));
    down(&mut harness, from);
    slide(&mut harness, from, to);
    picture(&mut harness, "above-frame-night.png");
    up(&mut harness, to);
    assert_eq!(harness.state().selection(), [0, 2]);
    assert_eq!(harness.state().camera, Some(camera));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_key_goes_above_and_back_to_the_angle_there_was() {
    let mut harness = window(WIDE, Theme::Light);
    harness.run_steps(3);
    let mut camera = harness.state().camera.unwrap();
    camera.orbit(glam::Vec2::new(120.0, -40.0));
    harness.state_mut().camera = Some(camera);
    harness.run_steps(2);
    harness.key_press(Key::T);
    harness.run_steps(2);
    assert!(harness.state().is_above());
    picture(&mut harness, "above-on-the-way-day.png");
    harness.run_steps(80);
    let above = harness.state().camera.unwrap();
    assert!(above.is_from_above() && harness.state().flight.is_none());
    // A drag of the empty desk slides it, and does not turn it.
    let desk = pos2(700.0, 800.0);
    drag(&mut harness, desk, desk + vec2(60.0, -30.0));
    let_go(&mut harness, desk + vec2(60.0, -30.0));
    let slid = harness.state().camera.unwrap();
    assert!(slid.is_from_above() && slid.target != above.target);
    // And back: the angle is the one there was, over the same place.
    harness.key_press(Key::T);
    harness.run_steps(80);
    let back = harness.state().camera.unwrap();
    assert!((back.yaw - camera.yaw).abs() < 1e-4 && (back.pitch - camera.pitch).abs() < 1e-4);
    assert_eq!(back.target, slid.target);
    assert!(!harness.state().is_above());
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_hand_that_stops_it_halfway_up_leaves_it_above() {
    let mut harness = window(WIDE, Theme::Dark);
    harness.run_steps(3);
    harness.key_press(Key::T);
    harness.run_steps(1);
    assert!(!harness.state().camera.unwrap().is_from_above());
    let desk = pos2(700.0, 800.0);
    drag(&mut harness, desk, desk + vec2(40.0, 0.0));
    let_go(&mut harness, desk + vec2(40.0, 0.0));
    assert!(harness.state().camera.unwrap().is_from_above());
    // All of the bench is seen from there too.
    harness.state_mut().see_all();
    harness.run_steps(80);
    let app = harness.state();
    assert!(app.is_above() && app.is_seeing_all());
    picture(&mut harness, "above-all-night.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_full_bench_draws_no_more_for_what_is_not_asked_for() {
    let light = Kind::Led {
        color: LedColor::Red,
    };
    let mut project = Project::empty("Full", "blink.hex");
    for column in 1..=20_u8 {
        let legs = [0, 1].map(|row| protobench_project::Terminal::Hole { row, column });
        project.add_part(light, legs.to_vec());
    }
    let mut harness = above(WIDE, Theme::Dark, project);
    let shapes = |harness: &mut Window| {
        harness.run_steps(2);
        harness.output().shapes.len()
    };
    // Stopped, nothing that is measured is drawn anew.
    harness.state_mut().sim.running = false;
    harness.run_steps(20);
    let before = shapes(&mut harness);
    // With nothing selected the names of the pins are of nothing: there is not
    // one more thing for each part.
    harness.state_mut().names_pins = true;
    let after = shapes(&mut harness);
    assert!(after.abs_diff(before) < 20, "{before} {after}");
    // What is selected has a name for each leg, and only that. What they
    // cover of the rest is not drawn.
    harness.state_mut().asked = Some(Thing::Part(3));
    let without = {
        harness.state_mut().names_pins = false;
        shapes(&mut harness)
    };
    harness.state_mut().names_pins = true;
    let with = shapes(&mut harness);
    assert_eq!(harness.state().named_around(), Some(Thing::Part(3)));
    assert!(with < without + 30, "{without} {with}");
}

#[test]
fn the_view_from_above_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("from above", "from above"),
        ("vista de cima", "from above"),
        ("topo", "from above"),
        ("orthographic", "from above"),
        ("pinagem", "pin names"),
        ("terminals", "pin names"),
    ]);
}

#[test]
fn rows_too_close_to_be_named_keep_the_letters_of_their_edges() {
    use super::lettered;
    assert_eq!(lettered(9.3).len(), 10);
    assert_eq!(lettered(5.0), [0, 4, 5, 9]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_button_of_the_panel_looks_from_above_and_goes_back() {
    let mut harness = window(WIDE, Theme::Light);
    harness.run_steps(6);
    for is_above in [true, false] {
        harness
            .get_by_label(tr("From above", "Vista de cima"))
            .click();
        harness.run_steps(80);
        assert_eq!(harness.state().is_above(), is_above);
    }
    // On a phone the panel is away: it is on the bar, or in its menu.
    let mut harness = window(PHONE, Theme::Dark);
    harness.run_steps(6);
    for is_above in [true, false] {
        press(&mut harness, tr("From above (T)", "Vista de cima (T)"));
        harness.run_steps(80);
        assert_eq!(harness.state().is_above(), is_above);
        picture(&mut harness, &format!("above-button-390-{is_above}.png"));
    }
}
