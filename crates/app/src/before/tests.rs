use eframe::egui::{Rect, Vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::Kind;

use super::*;
use crate::app::tests::{picture, window};

const SIZES: [Vec2; 3] = [vec2(1360.0, 860.0), vec2(1024.0, 700.0), vec2(390.0, 760.0)];

#[test]
fn the_question_and_the_step_back_are_found_by_their_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("logo antes", "before"),
        ("last change", "before"),
        ("instrucao para tras", "step one back"),
        ("reverse", "step one back"),
    ]);
}

#[test]
fn what_a_point_did_is_said_with_when() {
    let at = Time::ZERO + Span::from_us(1_500);
    let pin = Terminal::Digital(13);
    let went = |after| moved(pin, after, at);
    let ends = tr("went high at", "foi para nível alto em");
    assert_eq!(went(Some(true)), format!("D13 {ends} 0.001500 s."));
    assert_ne!(went(Some(false)), went(Some(true)));
    assert_ne!(went(None), went(Some(false)));
}

/// A window with the blinking light, recorded for so many pictures.
fn recorded(size: Vec2, pictures: usize) -> Harness<'static, App> {
    let mut harness = window(size, eframe::egui::Theme::Dark);
    harness.run_steps(4);
    harness.state_mut().record();
    harness.run_steps(pictures);
    harness
}

/// Waits for what is being looked for.
fn looks(harness: &mut Harness<'static, App>) {
    for _ in 0..400 {
        harness.run_steps(1);
        let before = harness.state().states.get::<Before>();
        if before.search.is_none() {
            harness.run_steps(2);
            return;
        }
    }
    panic!("it looks for ever");
}

fn said(harness: &Harness<'static, App>) -> String {
    let before = harness.state().states.get::<Before>();
    before.found.as_ref().unwrap().2.clone()
}

fn question() -> &'static str {
    tr(
        "What happened just before this?",
        "O que aconteceu logo antes disto?",
    )
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_pin_that_is_asked_about_takes_the_bench_back_to_when_it_moved() {
    for size in SIZES {
        let mut harness = recorded(size, 150);
        let thing = Thing::Pin(Terminal::Digital(8));
        harness.state_mut().asked = Some(thing);
        harness.run_steps(3);
        let button = harness.get_by_label(question()).rect();
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        assert!(screen.contains_rect(button), "{button:?}");
        harness.get_by_label(question()).click();
        looks(&mut harness);
        picture(&mut harness, &format!("before-pin-{}.png", size.x));

        let now = |harness: &Harness<'static, App>| harness.state().sim.past().unwrap().now;
        let first = now(&harness);
        assert!(harness.state().sim.is_back() && !harness.state().sim.running);
        let told = said(&harness);
        assert!(told.starts_with("D8 "), "{told}");
        assert!(told.contains(&clock(first)), "{told}");
        assert!(harness.query_by_label(&told).is_some(), "{told}");

        // The one before it is half a blink earlier.
        harness.get_by_label(question()).click();
        looks(&mut harness);
        assert!(now(&harness) < first);
        assert_ne!(said(&harness), told);
        // What came after is still there.
        assert!(harness.state().sim.past().unwrap().to > first);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_changed_a_register_is_found_from_where_it_is_watched() {
    let mut harness = recorded(SIZES[0], 150);
    harness.state_mut().watch_name("PORTB");
    harness.state_mut().look_inside();
    harness.run_steps(5);
    let name = format!(
        "{} PORTB",
        tr("What last changed", "O que mudou por último")
    );
    harness.get_by_label(&name).click();
    looks(&mut harness);
    picture(&mut harness, "before-watched.png");
    let told = said(&harness);
    assert!(told.starts_with("PORTB "), "{told}");
    // What it held and what it was given are not the same.
    let (held, given) = told.split_once(" → ").unwrap();
    let held = held.split("0x").nth(1).unwrap();
    assert_ne!(held[..2], given[2..4], "{told}");

    // The program is about to write it, and a step back is one instruction.
    let sim = &harness.state().sim;
    let (at, address) = (
        sim.past().unwrap().now,
        sim.chip().unwrap().program_counter(),
    );
    harness.state_mut().step_back();
    harness.run_steps(2);
    let sim = &harness.state().sim;
    assert!(sim.past().unwrap().now < at);
    assert_ne!(sim.chip().unwrap().program_counter(), address);
    harness.state_mut().sim.step_instruction();
    harness.run_steps(2);
    let sim = &harness.state().sim;
    assert_eq!(sim.chip().unwrap().program_counter(), address);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_part_that_burned_is_shown_a_moment_before() {
    let mut harness = window(SIZES[0], eframe::egui::Theme::Light);
    harness.run_steps(4);
    let mut opened = harness.state().sim.opened.clone();
    let parts = &mut opened.project.parts;
    let is_resistor = |part: &Part| matches!(part.kind, Kind::Resistor { .. });
    let resistor = parts.iter().position(is_resistor).unwrap();
    parts[resistor].kind = Kind::Resistor { ohms: 1.0 };
    let is_light = |part: &Part| matches!(part.kind, Kind::Led { .. });
    let light = parts.iter().position(is_light).unwrap();
    harness.state_mut().exchange(opened);
    let ctx = harness.ctx.clone();
    let burn = crate::feature::action("burn").unwrap();
    (burn.act)(harness.state_mut(), &ctx);
    harness.run_steps(2);
    harness.state_mut().record();
    harness.state_mut().sim.run_for(Span::from_ms(8_000));
    assert!(harness.state().sim.built.is_burnt(light));
    harness.state_mut().asked = Some(Thing::Part(light));
    harness.run_steps(3);
    harness.get_by_label(question()).click();
    harness.run_steps(3);
    picture(&mut harness, "before-burned.png");
    let sim = &harness.state().sim;
    assert!(!sim.built.is_burnt(light) && sim.is_back());
    let told = said(&harness);
    assert!(harness.query_by_label(&told).is_some(), "{told}");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn with_no_recording_the_question_begins_one_and_says_so() {
    let mut harness = window(SIZES[0], eframe::egui::Theme::Dark);
    harness.run_steps(4);
    harness.state_mut().asked = Some(Thing::Pin(Terminal::Digital(13)));
    harness.run_steps(3);
    harness.get_by_label(question()).click();
    harness.run_steps(3);
    let app = harness.state();
    assert!(app.sim.remembers().is_some() && app.said.is_some() && app.sim.running);
}
