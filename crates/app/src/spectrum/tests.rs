use eframe::egui::{Theme, Vec2};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::{
    Opened,
    app::tests::{picture, window},
    palette::tests::finds,
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1360.0, 860.0);
const MIDDLE: Vec2 = vec2(1000.0, 700.0);
const PHONE: Vec2 = vec2(390.0, 800.0);

#[test]
fn both_views_are_found_by_their_words() {
    finds(&[
        ("spectrum", "spectrum"),
        ("fft", "spectrum"),
        ("espectro", "spectrum"),
        ("bode", "bode"),
        ("frequency response", "bode"),
        ("diagrama de bode", "bode"),
        ("diagrama", "schematic"),
    ]);
}

fn bench(example: &str) -> Sim {
    let mut sim = Sim::new(Opened::from_example(example).unwrap()).unwrap();
    sim.budget = 60.0;
    sim
}

#[test]
fn a_signal_is_followed_and_told_by_its_fundamental() {
    let mut sim = bench("filter");
    let mut looks = Looks {
        long: 100,
        ..Looks::default()
    };
    looks.look_at(Of::Point(Terminal::Digital(9)), &mut sim);
    for n in 0..20 {
        sim.frame(0.016);
        looks.follow(&mut sim, &[], f64::from(n));
    }
    let (_, tones) = looks.spectrum.as_ref().unwrap();
    let first = tones.as_ref().unwrap().fundamental;
    assert!((first.hertz - 1_000.0).abs() < 1.0, "{first:?}");
    // Only as much is kept as is looked at.
    let kept = looks.seen.len();
    assert!((190..=220).contains(&kept), "{kept}");
    looks.let_go(&mut sim);
    assert!(looks.probe.is_none() && looks.seen.is_empty());
}

#[test]
fn a_run_that_goes_back_is_listened_to_from_there() {
    let ms = |ms: u64| Time::from_ps(ms * SECOND / 1_000);
    let mut sim = bench("filter");
    sim.built.remember(64 << 20);
    let mut looks = Looks {
        long: 100,
        ..Looks::default()
    };
    let pwm = Of::Point(Terminal::Digital(9));
    looks.look_at(pwm, &mut sim);
    let run = |looks: &mut Looks, sim: &mut Sim, from: u64, to: u64| {
        for at in from..=to {
            sim.built.run_until(ms(at)).unwrap();
            looks.follow(sim, &[], 1e3 * f64::from(u32::try_from(at).unwrap()));
        }
        let now = sim.built.bench.now();
        assert!(looks.seen.iter().is_sorted_by_key(|moment| moment.at));
        assert!(looks.seen.back().unwrap().at <= now);
    };
    run(&mut looks, &mut sim, 1, 150);
    sim.built.seek(ms(80)).unwrap();
    // Both when it is looked at there, and when it is already on its way.
    looks.follow(&mut sim, &[], 1e6);
    assert!(looks.seen.back().is_none_or(|last| last.at <= ms(80)));
    assert!(looks.seen.iter().is_sorted_by_key(|moment| moment.at));
    run(&mut looks, &mut sim, 81, 150);
    sim.built.seek(ms(100)).unwrap();
    run(&mut looks, &mut sim, 101, 250);
    let (_, tones) = looks.spectrum.as_ref().unwrap();
    let first = tones.as_ref().unwrap().fundamental;
    assert!((first.hertz - 1_000.0).abs() < 1.0, "{first:?}");
}

#[test]
fn a_curve_of_the_plotter_is_told_by_lines() {
    let mut plot = Plot::default();
    for n in 0..200_u32 {
        let turn = f64::from(n) * std::f64::consts::TAU / 20.0;
        for letter in format!("light:{:.3}\n", turn.sin()).chars() {
            plot.put(letter);
        }
    }
    assert_eq!(plot.curves().collect::<Vec<_>>(), ["light"]);
    let mut looks = Looks {
        of: Some(Of::Curve(0)),
        ..Looks::default()
    };
    looks.follow(&mut bench("filter"), &moves(&plot, 0), 1.0);
    let (_, tones) = looks.spectrum.as_ref().unwrap();
    let every = 1.0 / tones.as_ref().unwrap().fundamental.hertz;
    assert!((every - 20.0).abs() < 0.1, "{every}");
}

#[test]
fn the_filter_on_the_bench_is_the_one_that_is_measured() {
    let sim = bench("filter");
    let ends = filter(&sim).unwrap();
    let net = |at| sim.built.net(at);
    assert_eq!(net(ends[0]), net(Terminal::Digital(9)));
    let mut looks = Looks {
        ends: ends.map(Some),
        range: Some([0.1, 1e3]),
        ..Looks::default()
    };
    looks.measure(&sim);
    assert_eq!(looks.wrong, None);
    while looks.is_sweeping {
        looks.go_on();
    }
    let corners = looks.sweeping.unwrap().response().corners();
    // 10 kΩ and 10 µF: 1/(2πRC), to a percent.
    let at = corners[0].at.hertz;
    assert!((at / 1.5915 - 1.0).abs() < 0.01, "{at}");
    // A bench with none has none.
    assert_eq!(filter(&bench("running-light")), None);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_is_found_in_the_head_of_the_oscilloscope() {
    for (name, size) in [("1280", vec2(1280.0, 800.0)), ("phone", PHONE)] {
        let mut harness = window(size, Theme::Light);
        harness.run_steps(3);
        harness.state_mut().toggle_scope();
        harness.run_steps(20);
        picture(&mut harness, &format!("spectrum-found-{name}.png"));
        let button = tr("Spectrum of a signal", "Espectro de um sinal");
        let place = harness.get_by_label(button).rect();
        let whole = egui::Rect::from_min_size(Pos2::ZERO, size);
        assert!(whole.contains_rect(place), "{name}: {place:?}");
        harness.get_by_label(button).click();
        harness.run_steps(4);
        assert!(harness.state().states.get::<Looks>().open, "{name}");
    }
}

/// The window with one of the views open over an example.
fn shown(example: &str, size: Vec2, theme: Theme, view: View) -> Window {
    let mut harness = window(size, theme);
    harness.run_steps(3);
    let app = harness.state_mut();
    app.sim
        .open(Opened::from_example(example).unwrap())
        .unwrap();
    app.sim.budget = 60.0;
    app.open_spectrum(view);
    harness.run_steps(40);
    assert!(harness.state().states.get::<Looks>().open);
    harness
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_two_views_fit_every_window_by_day_and_by_night() {
    let sizes = [("wide", WIDE), ("middle", MIDDLE), ("phone", PHONE)];
    for (name, size) in sizes {
        for (light, theme) in [("day", Theme::Light), ("night", Theme::Dark)] {
            let mut harness = shown("filter", size, theme, View::Signal);
            let looks = harness.state().states.get::<Looks>();
            assert!(looks.spectrum.as_ref().unwrap().1.is_some());
            picture(&mut harness, &format!("spectrum-{name}-{light}.png"));

            let bode = tr("Bode plot", "Diagrama de Bode");
            harness.get_by_label(bode).click();
            harness.run_steps(4);
            let looks = harness.state_mut().states.get_mut::<Looks>();
            assert_eq!(looks.view, View::Filter);
            looks.range = Some([0.1, 1e3]);
            harness.run_steps(1);
            harness.get_by_label(tr("Measure", "Medir")).click();
            harness.run_steps(2);
            for _ in 0..2_000 {
                if !harness.state().states.get::<Looks>().is_sweeping {
                    break;
                }
                harness.run_steps(1);
            }
            let looks = harness.state().states.get::<Looks>();
            assert!(!looks.is_sweeping && looks.wrong.is_none());
            let corners = looks.sweeping.as_ref().unwrap().response().corners();
            assert_eq!(corners.len(), 1);
            harness.run_steps(2);
            picture(&mut harness, &format!("bode-{name}-{light}.png"));
        }
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_lets_go_of_the_bench_when_it_is_put_away() {
    let mut harness = shown("filter", WIDE, Theme::Dark, View::Signal);
    assert!(harness.state().states.get::<Looks>().probe.is_some());
    harness.key_press(Key::Escape);
    harness.run_steps(4);
    let looks = harness.state().states.get::<Looks>();
    assert!(!looks.open && looks.probe.is_none());
}
