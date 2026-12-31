use eframe::egui::{Event, Theme, pos2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::Project;

use super::*;
use crate::{
    app::tests::{at, drag, picture, place, window},
    choose::tests::{PHONE, down, slide, tap, up},
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1360.0, 860.0);

fn start(size: Vec2, theme: Theme) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(6);
    harness
}

fn types(harness: &mut Window, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.run_steps(2);
}

/// Clicks a button of the editor or of the inspector.
fn press(harness: &mut Window, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(3);
}

fn done(harness: &mut Window) {
    press(harness, tr("Done", "Concluir"));
}

fn project(harness: &Window) -> &Project {
    &harness.state().sim.opened.project
}

/// Every note, with the part it is on.
fn said(harness: &Window) -> Vec<(On, String)> {
    let all = project(harness).all_notes();
    all.map(|(on, note)| (on.map(|part| part.id.clone()), note.text.clone()))
        .collect()
}

fn card(harness: &Window, text: &str) -> Rect {
    let name = format!("{}: {text}", tr("Note", "Nota"));
    harness.get_by_label(&name).rect()
}

fn note(text: &str, color: Paper, to: Option<&str>) -> Note {
    Note {
        text: text.to_owned(),
        color,
        to: to.map(|to| Terminal::parse(to).unwrap()),
        at: None,
    }
}

#[test]
fn a_note_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("note", "note"),
        ("sticky", "note"),
        ("anotar", "note"),
        ("lembrete", "note"),
    ]);
}

#[test]
fn an_arrow_leaves_from_the_edge_of_its_card() {
    let card = Rect::from_center_size(pos2(100.0, 100.0), vec2(80.0, 20.0));
    assert_eq!(leaves(card, pos2(300.0, 100.0)), pos2(140.0, 100.0));
    assert_eq!(leaves(card, pos2(100.0, 0.0)), pos2(100.0, 90.0));
    // Not past what it points at.
    assert_eq!(leaves(card, pos2(105.0, 100.0)), pos2(105.0, 100.0));
    assert!(leaves(card, card.center()).is_finite());
}

#[test]
fn a_card_nobody_put_anywhere_covers_no_other() {
    let card = |x: f32, y: f32| Rect::from_center_size(pos2(x, y), vec2(80.0, 20.0));
    let there = [card(100.0, 100.0), card(100.0, 124.0)];
    // With room it is where it would be.
    assert_eq!(clear_of(card(300.0, 100.0), &there), card(300.0, 100.0));
    // Over another it goes to the nearest side that is free.
    assert_eq!(clear_of(card(110.0, 98.0), &there), card(110.0, 76.0));
    let mut all = there.to_vec();
    for _ in 0..12 {
        let next = clear_of(card(105.0, 110.0), &all);
        assert!(!all.iter().any(|other| other.intersects(next)), "{next}");
        all.push(next);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_note_is_written_pointed_moved_changed_and_taken_away() {
    let mut harness = start(WIDE, Theme::Light);
    let ran = harness.state().sim.opened.program.clone();
    harness.key_press(Key::M);
    harness.run_steps(3);
    types(&mut harness, "PWM comes from here");
    press(&mut harness, tr("Blue", "Azul"));
    press(&mut harness, tr("Point at something", "Apontar para algo"));
    let pin = at(&harness, "D9", WIDE);
    tap(&mut harness, pin);
    harness.run_steps(3);
    picture(&mut harness, "note-writing-day.png");
    done(&mut harness);
    let kept = project(&harness).notes.clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].text, "PWM comes from here");
    assert_eq!(kept[0].color, Paper::Blue);
    assert_eq!(kept[0].to, Terminal::parse("D9"));
    // In one step to take back, and the program is the same one.
    assert_eq!(harness.state().past.len(), 1);
    assert_eq!(harness.state().sim.opened.program, ran);

    // It follows the hand, and stays where it is let go.
    let from = card(&harness, "PWM comes from here").center();
    let to = from + vec2(-160.0, -30.0);
    drag(&mut harness, from, to);
    harness.drop_at(to);
    harness.run_steps(3);
    let now = card(&harness, "PWM comes from here").center();
    assert!(now.distance(to) < 2.0, "{now} {to}");
    let moved = project(&harness).notes[0].clone();
    assert_ne!(moved.at, kept[0].at);
    assert_eq!(moved.to, kept[0].to);

    // A click on it opens it again.
    tap(&mut harness, now);
    harness.run_steps(3);
    harness.key_press(Key::End);
    types(&mut harness, "!");
    done(&mut harness);
    assert_eq!(said(&harness), [(None, "PWM comes from here!".to_owned())]);
    let now = card(&harness, "PWM comes from here!").center();
    tap(&mut harness, now);
    harness.run_steps(3);
    press(&mut harness, tr("Remove", "Apagar"));
    assert_eq!(said(&harness), []);
    harness.state_mut().undo();
    harness.run_steps(3);
    assert_eq!(said(&harness).len(), 1);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_button_beside_the_bench_writes_one_on_it() {
    let mut harness = start(WIDE, Theme::Light);
    press(&mut harness, tr("New note", "Nova nota"));
    types(&mut harness, "Built on a Sunday");
    done(&mut harness);
    assert_eq!(said(&harness), [(None, "Built on a Sunday".to_owned())]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_note_with_nothing_on_it_is_none_and_escape_gives_up() {
    let mut harness = start(WIDE, Theme::Dark);
    harness.key_press(Key::M);
    harness.run_steps(3);
    types(&mut harness, "  ");
    done(&mut harness);
    assert_eq!(said(&harness), []);
    assert_eq!(harness.state().past, []);
    harness.key_press(Key::M);
    harness.run_steps(3);
    types(&mut harness, "Not this");
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(harness.state().notes.writing.is_none());
    assert_eq!(said(&harness), []);
    // A click anywhere else keeps it.
    harness.key_press(Key::M);
    harness.run_steps(3);
    types(&mut harness, "This");
    tap(&mut harness, pos2(420.0, 760.0));
    harness.run_steps(3);
    assert_eq!(said(&harness), [(None, "This".to_owned())]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_note_of_a_part_goes_where_the_part_goes() {
    let mut harness = start(WIDE, Theme::Dark);
    let part = place(&harness, Thing::Part(1), WIDE);
    tap(&mut harness, part);
    harness.run_steps(20);
    picture(&mut harness, "note-button-night.png");
    press(
        &mut harness,
        tr("Write a note (M)", "Escrever uma nota (M)"),
    );
    types(&mut harness, "The long leg is +");
    done(&mut harness);
    let id = project(&harness).parts[1].id.clone();
    assert_eq!(said(&harness), [(Some(id), "The long leg is +".to_owned())]);
    let before = card(&harness, "The long leg is +").center();
    let from = place(&harness, Thing::Part(1), WIDE);
    let by = vec2(110.0, 0.0);
    drag(&mut harness, from, from + by);
    harness.drop_at(from + by);
    harness.run_steps(3);
    let moved = place(&harness, Thing::Part(1), WIDE) - from;
    assert!(moved.x > 40.0, "{moved}");
    let after = card(&harness, "The long leg is +").center();
    assert!(
        (after - before - moved).length() < 12.0,
        "{before} {after} {moved}"
    );
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_notes_are_read_in_3d_and_from_above_in_every_window() {
    for (theme, light) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        for size in [WIDE, vec2(1000.0, 700.0), PHONE] {
            let mut harness = start(size, theme);
            harness.state_mut().change(|project| {
                let long = "Press it and hold: the light goes on and stays on while the \
                            finger is there, and off again when it leaves the button";
                project.notes = vec![
                    note("Built on a Sunday", Paper::Yellow, None),
                    note("PWM pin", Paper::Green, Some("D9")),
                ];
                project.parts[1].notes = vec![note("The long leg is +", Paper::Pink, None)];
                project.parts[2].notes = vec![note(long, Paper::Blue, None)];
            });
            harness.run_steps(4);
            let all = said(&harness);
            assert_eq!(all.len(), 4);
            let cards: Vec<Rect> = all.iter().map(|(_, text)| card(&harness, text)).collect();
            for (n, one) in cards.iter().enumerate() {
                let covers = |other: &Rect| other.intersects(*one);
                assert!(!cards[n + 1..].iter().any(covers), "{cards:?}");
            }
            picture(&mut harness, &format!("notes-3d-{light}-{}.png", size.x));
            harness.key_press(Key::T);
            harness.run_steps(80);
            picture(&mut harness, &format!("notes-above-{light}-{}.png", size.x));
        }
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_finger_writes_a_note_and_moves_it() {
    let mut harness = start(PHONE, Theme::Light);
    harness.state_mut().start_note();
    harness.run_steps(3);
    types(&mut harness, "Buy more LEDs");
    picture(&mut harness, "note-writing-day-390.png");
    done(&mut harness);
    let from = card(&harness, "Buy more LEDs").center();
    let to = from + vec2(-40.0, -50.0);
    down(&mut harness, from);
    slide(&mut harness, from, to);
    up(&mut harness, to);
    harness.run_steps(2);
    let now = card(&harness, "Buy more LEDs").center();
    assert!(now.distance(to) < 3.0, "{now} {to}");
}

#[test]
fn only_a_project_with_notes_gives_them_a_margin() {
    let page = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 700.0));
    assert!(margin::margin(false, page).abs() < f32::EPSILON);
    let wide = margin::margin(true, page);
    assert!((88.0..=170.0).contains(&wide));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_schematic_has_the_notes_in_its_margin() {
    for (theme, size) in [
        (Theme::Light, WIDE),
        (Theme::Dark, vec2(1000.0, 700.0)),
        (Theme::Dark, PHONE),
    ] {
        let mut harness = start(size, theme);
        harness.state_mut().change(|project| {
            project.notes = vec![
                note("Built on a Sunday", Paper::Yellow, None),
                note("PWM pin", Paper::Green, Some("D9")),
            ];
            project.parts[1].notes = vec![note("The long leg is +", Paper::Pink, None)];
        });
        harness.key_press(Key::S);
        harness.run_steps(20);
        picture(&mut harness, &format!("notes-schematic-{}.png", size.x));
        let name = format!("{}: The long leg is +", tr("Note", "Nota"));
        let mut cards = harness.query_all_by_label(&name);
        assert!(cards.any(|card| card.rect().right() <= size.x));
    }
}
