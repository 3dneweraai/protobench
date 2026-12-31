use eframe::egui::{Event, PointerButton, Theme};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::{
    Opened,
    app::tests::{picture, window},
    palette::tests::finds,
    sim::Sim,
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1360.0, 860.0);
const MIDDLE: Vec2 = vec2(1000.0, 700.0);
const PHONE: Vec2 = vec2(390.0, 800.0);

#[test]
fn the_generators_are_found_by_their_words() {
    finds(&[
        ("signal generator", "generator"),
        ("gerador de sinais", "generator"),
        ("square wave", "generator"),
        ("turn all the generators off", "generators off"),
    ]);
}

#[test]
fn every_wave_that_is_offered_can_be_played() {
    for shape in Shapes::ALL {
        let wave = shape.usual();
        assert_eq!(wave.check(), Ok(()), "{shape:?}");
        assert_eq!(Shapes::of(&wave), shape);
        assert!(about(&wave).starts_with(shape.name()), "{}", about(&wave));
    }
}

#[test]
fn a_generator_is_turned_with_the_bench_going_on() {
    let mut sim = Sim::new(Opened::blink().unwrap()).unwrap();
    sim.budget = 60.0;
    let mut opened = sim.opened.clone();
    let to = vec![Some(Terminal::Digital(5))];
    opened.project.add_generator(Shapes::Square.usual(), to);
    sim.open(opened.clone()).unwrap();
    let epoch = sim.epoch;
    sim.frame(0.02);
    let before = sim.built.bench.now();
    let generator = &mut opened.project.generators[0];
    generator.wave = Wave::Ramp {
        start: 3.0,
        end: 3.0,
        seconds: 1.0,
    };
    sim.open(opened.clone()).unwrap();
    sim.frame(0.02);
    assert_eq!(sim.epoch, epoch);
    assert!(sim.built.bench.now() > before);
    let net = sim.built.net(Terminal::Digital(5)).unwrap();
    let volts = sim.built.bench.voltage(net).unwrap().0;
    assert!((volts - 3.0).abs() < 0.01, "{volts}");
    // It goes somewhere else: that is another circuit.
    opened.project.generators[0].to = vec![Some(Terminal::Digital(6))];
    sim.open(opened).unwrap();
    assert_eq!(sim.epoch, epoch + 1);
}

/// The window with the generators beside the bench, and a new one.
fn shown(size: Vec2, theme: Theme) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(4);
    harness.state_mut().open_in_column(&COLUMN);
    harness.run_steps(4);
    let new = harness.get_all_by_label(tr("New generator", "Gerador novo"));
    new.last().unwrap().click();
    harness.run_steps(6);
    assert_eq!(one(&harness).to, [None]);
    harness
}

fn one(harness: &Window) -> &Generator {
    &harness.state().sim.opened.project.generators[0]
}

fn click(harness: &mut Window, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(4);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn they_are_found_in_the_head_of_the_oscilloscope() {
    for (name, size) in [("1280", vec2(1280.0, 800.0)), ("phone", PHONE)] {
        let mut harness = window(size, Theme::Dark);
        harness.run_steps(3);
        harness.state_mut().toggle_scope();
        harness.run_steps(20);
        let button = tr("Signal generator", "Gerador de sinais");
        let place = harness.get_by_label(button).rect();
        let whole = Rect::from_min_size(Pos2::ZERO, size);
        assert!(whole.contains_rect(place), "{name}: {place:?}");
        click(&mut harness, button);
        harness.run_steps(20);
        assert!(harness.state().is_in_column(&COLUMN), "{name}");
        picture(&mut harness, &format!("generator-found-{name}.png"));
    }
}

/// Writes in a field over what is there, and leaves it.
fn write(harness: &mut Window, field: &str, text: &str) {
    let edit = harness.get_by_role_and_label(egui::accesskit::Role::TextInput, field);
    edit.focus();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run_steps(1);
    harness.event(Event::Text(text.to_owned()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(4);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_person_puts_a_generator_on_a_pin_and_sets_it() {
    let mut harness = shown(WIDE, Theme::Dark);
    picture(&mut harness, "generator-new.png");
    click(&mut harness, "D5");
    assert_eq!(one(&harness).to, [Some(Terminal::Digital(5))]);
    write(&mut harness, tr("Frequency", "Frequência"), "2k");
    let square = |hertz, duty| Wave::Square { hertz, duty };
    assert_eq!(one(&harness).wave, square(2_000.0, 0.5));
    write(&mut harness, tr("Time high", "Tempo em alto"), "25");
    assert_eq!(one(&harness).wave, square(2_000.0, 0.25));
    picture(&mut harness, "generator-square.png");
    // What none does changes nothing, and is said.
    write(&mut harness, tr("Frequency", "Frequência"), "2 GHz");
    write(&mut harness, tr("Frequency", "Frequência"), "900 MHz");
    assert_eq!(one(&harness).wave, square(2_000.0, 0.25));
    assert!(harness.state().said.is_some());

    click(&mut harness, tr("Off", "Desligado"));
    assert!(!one(&harness).on);
    click(&mut harness, tr("On", "Ligado"));
    assert!(one(&harness).on);
    let ctx = harness.ctx.clone();
    let off = crate::feature::action("generators off").unwrap();
    (off.act)(harness.state_mut(), &ctx);
    assert!(!one(&harness).on);

    click(&mut harness, tr("Take it away", "Tirar"));
    assert_eq!(harness.state().sim.opened.project.generators, []);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_wave_is_drawn_by_hand() {
    let mut harness = shown(WIDE, Theme::Light);
    click(&mut harness, tr("Drawn", "Desenhada"));
    let name = tr("Draw the wave here", "Desenhe a onda aqui");
    let place = harness.get_by_label(name).rect().shrink2(vec2(6.0, 8.0));
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    // From the lowest at the left to the highest at the right.
    let (from, to) = (place.left_bottom(), place.right_top());
    harness.hover_at(from);
    harness.run_steps(2);
    harness.event(button(from, true));
    harness.run_steps(1);
    for n in 1..=32_u8 {
        harness.hover_at(from + (to - from) * (f32::from(n) / 32.0));
        harness.run_steps(1);
    }
    harness.event(button(to, false));
    harness.run_steps(4);
    let Wave::Table { steps, every } = &one(&harness).wave else {
        panic!("{:?}", one(&harness).wave)
    };
    let levels: Vec<f64> = steps.iter().map(|(_, level)| level.unwrap()).collect();
    assert!(levels.len() > 16 && levels.is_sorted(), "{levels:?}");
    assert!(levels[0] < 0.3 && levels[levels.len() - 1] > 4.7);
    assert_eq!(*every, Some(0.01));
    picture(&mut harness, "generator-drawn.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_message_is_set_in_every_window() {
    let sizes = [("wide", WIDE), ("middle", MIDDLE), ("phone", PHONE)];
    for (name, size) in sizes {
        for (light, theme) in [("day", Theme::Light), ("night", Theme::Dark)] {
            let mut harness = shown(size, theme);
            harness.get_by_label("I²C").click();
            harness.run_steps(4);
            // One for the data, and one for the clock.
            assert_eq!(one(&harness).to, [None, None]);
            for pin in ["A4", "A5"] {
                harness.get_by_label(pin).click();
                harness.run_steps(4);
            }
            let to = [4, 5].map(|pin| Some(Terminal::Analog(pin)));
            assert_eq!(one(&harness).to, to);
            picture(&mut harness, &format!("generator-{name}-{light}.png"));
        }
    }
}
