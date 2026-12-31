use eframe::egui::{OutputCommand, Theme, pos2};
use egui_kittest::kittest::Queryable;
use protobench_project::Refusal;
use protobench_view::place;

use super::*;
use crate::{
    app::tests::{at, picture, window},
    choose::tests::{PHONE, on, rest, tap, up},
    select::locked_word,
    together::tests::{CHAIN, WIRES, Window, ends, legs, press, project, seen, shows, with},
};

/// From a hole to another one.
fn from_to(from: &str, to: &str) -> Vec3 {
    let end = |name| place(Terminal::parse(name).unwrap());
    (end(to) - end(from)).with_y(0.0)
}

fn send(harness: &mut Window, event: Event) {
    harness.event(event);
    harness.run_steps(1);
}

/// Copies what is selected, and answers what goes on the clipboard.
pub(crate) fn copied(harness: &mut Window) -> String {
    send(harness, Event::Copy);
    let commands = &harness.output().platform_output.commands;
    let text = commands.iter().find_map(|command| match command {
        OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    });
    text.expect("nothing was copied")
}

/// Takes the pointer with what is in hand that far from where it was copied.
fn carry(harness: &mut Window, by: Vec3) -> Pos2 {
    let from = harness.state().copies().unwrap().from;
    let to = seen(harness, from + by);
    assert!(!harness.state().is_covered(to), "{to:?} is under a panel");
    harness.hover_at(to);
    harness.run_steps(2);
    to
}

/// Whether what is in hand is drawn right under a pointer that is there.
fn is_drawn_under(harness: &Window, at: Pos2) -> bool {
    let mut shapes = harness.output().shapes.iter();
    shapes.any(|shown| {
        let room = shown.shape.visual_bounding_rect();
        let is_as_large = (room.size() - vec2(76.0, 76.0)).length() < 1.0;
        is_as_large && room.center().distance(at - vec2(0.0, 6.0)) < 1.0
    })
}

fn click(harness: &mut Window, to: Pos2) {
    harness.drag_at(to);
    harness.run_steps(1);
    harness.drop_at(to);
    harness.run_steps(3);
}

#[test]
fn copying_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("duplicate", "duplicate"),
        ("duplicar", "duplicate"),
        ("copy", "copy"),
        ("copiar", "copy"),
        ("recortar", "cut"),
        ("paste", "paste"),
        ("colar", "paste"),
    ]);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_copied_is_pasted_under_the_pointer_and_put_down_with_a_click() {
    for (theme, name) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = with(theme, &*CHAIN, &WIRES, 3);
        let mut named = project(&harness).clone();
        named.parts[1].name = Some("Porch light".to_owned());
        harness.state_mut().swap(named);
        harness.run_steps(2);
        let before = project(&harness).clone();
        let steps = harness.state().past.len();

        let text = copied(&mut harness);
        assert_eq!(Copied::read(&text).unwrap().parts().len(), 3);
        harness.run_steps(2);
        picture(&mut harness, &format!("copy-told-{name}.png"));

        send(&mut harness, Event::Paste(text));
        let to = carry(&mut harness, from_to("c8", "h8"));
        assert_eq!(harness.state().copies().unwrap().refused(), None);
        assert_eq!(project(&harness), &before);
        let hint = tr(
            "Click where all of them fit. Esc cancels.",
            "Clique onde todos couberem. Esc cancela.",
        );
        assert_eq!(shows(&harness, hint), 1);
        picture(&mut harness, &format!("paste-ghost-{name}.png"));

        click(&mut harness, to);
        assert_eq!(harness.state().carry, None);
        let there = [["h8", "h12"], ["i12", "i13"], ["i16", "i20"]];
        assert_eq!(legs(&harness)[3..], there);
        let wire = ("f13".to_owned(), "f16".to_owned());
        assert_eq!(ends(&harness)[3..], [wire]);
        let parts = &project(&harness).parts;
        let ids: Vec<&str> = parts[3..].iter().map(|part| &*part.id).collect();
        assert_eq!(ids, ["R3", "D2", "R4"]);
        assert_eq!(parts[4].called(), "Porch light 2");
        assert_eq!(parts[..3], before.parts[..]);
        // They are the ones selected, and it is one step to take back.
        assert_eq!(harness.state().several(), [3, 4, 5]);
        assert_eq!(harness.state().past.len(), steps + 1);
        picture(&mut harness, &format!("paste-done-{name}.png"));
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(project(&harness), &before);
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn where_they_do_not_fit_they_stay_in_hand() {
    let mut harness = with(Theme::Light, &*CHAIN, &WIRES, 3);
    let before = project(&harness).clone();
    let text = copied(&mut harness);
    send(&mut harness, Event::Paste(text));
    let to = carry(&mut harness, Vec3::ZERO);
    let taken = reason(Refusal::Taken(Terminal::Ground));
    let refused = |harness: &Window| harness.state().copies().unwrap().refused();
    assert_eq!(refused(&harness), Some(taken));
    assert_eq!(shows(&harness, taken), 1);
    picture(&mut harness, "paste-refused-day.png");
    click(&mut harness, to);
    assert_eq!(refused(&harness), Some(taken));
    assert_eq!(project(&harness), &before);

    // Over a panel they are only counted, and a click there leaves them.
    let panel = pos2(120.0, 420.0);
    harness.hover_at(panel);
    harness.run_steps(2);
    assert!(harness.state().copies().unwrap().is_away());
    assert!(is_drawn_under(&harness, panel));
    picture(&mut harness, "paste-over-panel-day.png");

    // With no breadboard there is nothing they could be plugged in.
    let mut empty = Project::empty("Empty", "blink.hex");
    empty.breadboard = false;
    harness.state_mut().swap(empty);
    harness.state_mut().paste_parts();
    harness.run_steps(2);
    let to = carry(&mut harness, from_to("c8", "h8"));
    assert_eq!(refused(&harness), Some(needs_a_breadboard()));
    picture(&mut harness, "paste-no-breadboard-day.png");
    click(&mut harness, to);
    assert_eq!(project(&harness).parts, []);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(harness.state().carry, None);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_text_that_is_not_parts_does_nothing_and_it_is_said() {
    let mut harness = with(Theme::Dark, &*CHAIN, &WIRES, 1);
    let before = project(&harness).clone();
    for text in ["void setup() {}", "{\"protobench_parts\":1,\"parts\":[]}"] {
        harness.state_mut().said = None;
        send(&mut harness, Event::Paste(text.to_owned()));
        harness.run_steps(2);
        assert_eq!(harness.state().carry, None);
        assert_eq!(shows(&harness, not_parts()), 1);
        assert_eq!(project(&harness), &before);
        assert_eq!(harness.state().selection(), [0]);
    }
    picture(&mut harness, "paste-not-parts-night.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_is_cut_leaves_the_bench_and_what_is_locked_stays() {
    let mut harness = with(Theme::Light, &*CHAIN, &WIRES, 3);
    harness.state_mut().lock(&[0], true);
    harness.run_steps(2);
    let steps = harness.state().past.len();
    send(&mut harness, Event::Cut);
    harness.run_steps(2);
    assert_eq!(legs(&harness), [["c8", "c12"]]);
    assert_eq!(harness.state().past.len(), steps + 1);
    assert!(shows(&harness, locked_word()) > 0);
    // What stayed is not in the copy.
    let kept = harness.state().copied.clone().unwrap();
    let ids: Vec<&str> = kept.parts().iter().map(|part| &*part.id).collect();
    assert_eq!(ids, ["D1", "R2"]);

    // With nothing selected, a button under the measurements pastes.
    harness.state_mut().select(Vec::new());
    harness.state_mut().said = None;
    harness.run_steps(3);
    picture(&mut harness, "paste-button-day.png");
    let name = format!("{} {}", tr("Paste", "Colar"), parts_told(2));
    harness.get_by_label(&name).click();
    harness.run_steps(3);
    assert_eq!(harness.state().copies().unwrap().count(), 2);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_duplicate_goes_beside_and_is_joined_to_nothing_there() {
    for (theme, name) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = with(theme, &*CHAIN, &WIRES, 3);
        let before = project(&harness).clone();
        let steps = harness.state().past.len();
        if theme == Theme::Dark {
            press(&mut harness, Modifiers::COMMAND, Key::D);
        } else {
            harness.get_by_label(tr("Duplicate", "Duplicar")).click();
            harness.run_steps(3);
        }
        assert_eq!(harness.state().carry, None);
        let now = project(&harness);
        assert_eq!((now.parts.len(), now.wires.len()), (6, 4));
        assert_eq!(now.check(), Ok(()));
        let used = before.parts.iter().flat_map(|part| part.legs.clone());
        let used: Vec<Terminal> = used
            .chain(before.wires.iter().flat_map(|w| [w.from, w.to]))
            .collect();
        for leg in now.parts[3..].iter().flat_map(|part| &part.legs) {
            assert!(!used.iter().any(|end| end.is_joined_to(*leg)), "{leg}");
        }
        assert_eq!(harness.state().several(), [3, 4, 5]);
        assert_eq!(harness.state().past.len(), steps + 1);
        picture(&mut harness, &format!("duplicate-{name}.png"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_buttons_have_room_in_a_window_1000_wide() {
    let size = vec2(1000.0, 700.0);
    for (theme, name) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = window(size, theme);
        harness.run_steps(4);
        harness.state_mut().select(vec![0, 1, 2]);
        send(&mut harness, Event::Copy);
        harness.run_steps(3);
        for button in [
            tr("Duplicate", "Duplicar"),
            tr("Paste (Ctrl+V)", "Colar (Ctrl+V)"),
        ] {
            let rect = harness.get_by_label(button).rect();
            assert!(harness.state().is_covered(rect.right_bottom()), "{rect:?}");
        }
        picture(&mut harness, &format!("copy-1000-{name}.png"));
        // Pasted, the inspector gives its place back to the measurements.
        harness.state_mut().paste_parts();
        let to = at(&harness, "h14", size);
        harness.hover_at(to);
        harness.run_steps(3);
        assert!(!harness.state().copies().unwrap().is_away());
        picture(&mut harness, &format!("paste-1000-{name}.png"));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn with_no_free_place_beside_it_a_duplicate_is_in_hand() {
    // Across the gap, one in each column: all of the breadboard is in use.
    let names: Vec<[String; 2]> = (1..=30)
        .map(|column| [format!("e{column}"), format!("f{column}")])
        .collect();
    let names: Vec<[&str; 2]> = names.iter().map(|[a, b]| [&**a, &**b]).collect();
    let all: Vec<(Kind, &[&str])> = names.iter().map(|legs| (CHAIN[0].0, &legs[..])).collect();
    let mut harness = with(Theme::Dark, &all, &[], 1);
    let before = project(&harness).clone();
    press(&mut harness, Modifiers::COMMAND, Key::D);
    assert_eq!(project(&harness), &before);
    assert_eq!(harness.state().copies().unwrap().count(), 1);
    assert_eq!(shows(&harness, nothing_beside()), 1);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_lies_on_the_desk_is_duplicated_beside_it_as_it_lies() {
    let light = Kind::ours("led").with_chosen("color", "green");
    let parts: [(Kind, &[&str]); 2] = [
        (light, &["~1", "~2"]),
        (Kind::ours("buzzer"), &["~3", "~4"]),
    ];
    let mut harness = with(Theme::Light, &parts, &[("~2", "~3")], 2);
    let stand = |harness: &Window, n: usize| point(harness.state().sim.scene.stand(n).unwrap());
    let was = [stand(&harness, 0), stand(&harness, 1)];
    press(&mut harness, Modifiers::COMMAND, Key::D);
    assert_eq!(project(&harness).parts.len(), 4);
    let (first, second) = (stand(&harness, 2), stand(&harness, 3));
    assert!((second - first).distance(was[1] - was[0]) < 0.01);
    assert!(first.distance(was[0]) > 1.0);
    // Those that were there did not make way.
    assert_eq!([stand(&harness, 0), stand(&harness, 1)], was);
    let wire = ("~6".to_owned(), "~7".to_owned());
    assert_eq!(ends(&harness)[1..], [wire]);
    picture(&mut harness, "duplicate-desk-day.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_finger_duplicates_from_the_bar_and_pastes_with_a_tap() {
    const LIGHT: usize = 1;
    let mut harness = window(PHONE, Theme::Dark);
    harness.run_steps(6);
    let light = on(&harness, LIGHT, PHONE);
    rest(&mut harness, light);
    up(&mut harness, light);
    let count = project(&harness).parts.len();
    harness.get_by_label(tr("Duplicate", "Duplicar")).click();
    harness.run_steps(3);
    assert_eq!(project(&harness).parts.len(), count + 1);
    assert_eq!(harness.state().selection(), [count]);
    assert!(harness.state().group.choosing);
    picture(&mut harness, "touch-duplicate-phone-night.png");
    harness.state_mut().undo();
    harness.state_mut().stop_choosing();
    harness.state_mut().select(vec![LIGHT]);
    harness.run_steps(2);
    let button = harness.get_by_label(tr("Duplicate", "Duplicar"));
    assert!(button.rect().height() >= 32.0);
    button.scroll_to_me();
    harness.run_steps(20);
    picture(&mut harness, "copy-inspector-phone-night.png");

    // The bar takes them out of the hand, where there is no Escape.
    let cancel = tr("Cancel", "Cancelar");
    send(&mut harness, Event::Copy);
    harness.state_mut().paste_parts();
    harness.run_steps(3);
    assert_eq!(shows(&harness, cancel), 1);
    // Not even a mouse on it brings what is in hand over its word.
    let button = harness.get_by_label(cancel).rect().center();
    harness.hover_at(button);
    harness.run_steps(2);
    assert!(harness.state().copies().unwrap().is_away());
    assert!(!is_drawn_under(&harness, button));
    picture(&mut harness, "touch-paste-phone-night.png");
    harness.get_by_label(cancel).click();
    harness.run_steps(3);
    assert_eq!(harness.state().carry, None);
    assert_eq!(project(&harness).parts.len(), count);

    harness.state_mut().paste_parts();
    harness.run_steps(3);
    let there = at(&harness, "h24", PHONE);
    assert!(!harness.state().is_covered(there));
    tap(&mut harness, there);
    assert_eq!(harness.state().carry, None);
    assert_eq!(project(&harness).parts.len(), count + 1);
}
