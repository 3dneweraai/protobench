//! A watched point tells every move of its voltage at the instant it came.

use protobench_contracts::{Span, Time};
use protobench_core::Moment;
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Kind, Project, Terminal, build};

macro_rules! example {
    ($name:literal, $firmware:literal) => {{
        let project = Project::read(include_str!(concat!(
            "../../../examples/",
            $name,
            "/",
            $name,
            ".json"
        )));
        let hex = include_str!(concat!("../../../examples/", $firmware));
        let project = project.unwrap();
        let built = build(&project, &parse_hex(hex).unwrap()).unwrap();
        (project, built)
    }};
}

fn run(built: &mut Built, span: Span) {
    built.run_until(built.bench.now() + span).unwrap();
}

/// How long it was high each time, and how long from one rise to the next.
fn pulses(seen: &[Moment]) -> (Vec<Span>, Vec<Span>) {
    let is_high = |v: Option<protobench_contracts::Volt>| v.is_some_and(|v| v.0 > 2.5);
    let (mut high, mut period) = (Vec::new(), Vec::new());
    let mut rose: Option<Time> = None;
    for moment in seen {
        match (is_high(moment.before), is_high(moment.after)) {
            (false, true) => {
                period.extend(rose.map(|before| moment.at - before));
                rose = Some(moment.at);
            }
            (true, false) => high.extend(rose.map(|rose| moment.at - rose)),
            _ => {}
        }
    }
    (high, period)
}

#[test]
fn a_pwm_pin_is_told_to_the_cycle() {
    let (project, mut built) = example!("dimmer", "dimmer/dimmer.hex");
    let knob = project.parts.iter().position(|p| p.id == "R1").unwrap();
    let ohms = 10_000.0;
    built
        .set(
            knob,
            Kind::ours("potentiometer")
                .with("ohms", ohms)
                .with("turn", 0.25),
        )
        .unwrap();
    run(&mut built, Span::from_ms(50));
    let probe = built.watch(Terminal::Digital(9)).unwrap();
    run(&mut built, Span::from_ms(100));
    let seen = built.bench.seen(probe);
    let (high, period) = pulses(&seen);
    // Timer 1, phase correct on 8 bits, its clock divided by 64: 510 steps of
    // 4 µs a turn, and it is up for twice what OCR1A says.
    assert!(period.len() > 45, "{}", period.len());
    assert!(period.iter().all(|p| p.as_ps() == 510 * 4_000_000));
    let level = high[0].as_ps() / 8_000_000;
    assert!((62..=65).contains(&level), "{level}");
    assert!(high.iter().all(|h| h.as_ps() == level * 8_000_000));
    // What was taken is not told again, and what was let go of tells nothing.
    assert_eq!(built.bench.seen(probe), []);
    built.bench.unwatch(probe);
    run(&mut built, Span::from_ms(10));
    assert_eq!(built.bench.seen(probe), []);
}

#[test]
fn a_capacitor_that_fills_is_told_along_its_curve() {
    let (project, mut built) = example!("stored", "blink/blink.hex");
    let part = |id: &str| project.parts.iter().position(|p| p.id == id).unwrap();
    let is_capacitor = |k: &Kind| k.is("electrolytic");
    let store = project.parts.iter().find(|p| is_capacitor(&p.kind));
    let probe = built.watch(store.unwrap().legs[0]).unwrap();
    // Long still before it starts to fill.
    run(&mut built, Span::from_ms(500));
    let pressed = built.bench.now();
    built.press(part("S1"), true).unwrap();
    run(&mut built, Span::from_ms(400));
    let seen = built.bench.seen(probe);
    let volts = |m: &Moment| m.after.map_or(0.0, |v| v.0);
    // Still until the press, and not one long slope up to the first step.
    let start = seen.iter().rposition(|m| m.at <= pressed).unwrap();
    assert!(volts(&seen[start]) < 0.01, "{:?}", seen[start]);
    let rising = &seen[start..];
    assert!(rising.len() > 10, "{}", rising.len());
    assert!(rising.windows(2).all(|p| p[0].at <= p[1].at));
    let steepest = rising.windows(2).map(|p| volts(&p[1]) - volts(&p[0]));
    assert!(steepest.fold(0.0, f64::max) < 1.0);
    assert!(volts(rising.last().unwrap()) > 2.0);
}

#[test]
fn a_bare_pin_can_be_watched_and_an_empty_hole_cannot() {
    let (_, mut built) = example!("chaser", "chaser/chaser.hex");
    assert_eq!(built.watch(Terminal::parse("a30").unwrap()), None);
    // Nothing is plugged into 5, and the program leaves it alone.
    let bare = built.watch(Terminal::Digital(5)).unwrap();
    let clock = built.watch(Terminal::Digital(13)).unwrap();
    run(&mut built, Span::from_ms(100));
    let still = built.bench.seen(bare);
    assert!(still.iter().all(|m| m.after.is_none()), "{still:?}");
    // Two bytes of eight ticks at 4 MHz: 125 ns high each.
    let (high, _) = pulses(&built.bench.seen(clock));
    assert_eq!(high.len(), 16);
    assert!(high.iter().all(|h| h.as_ps() == 125_000), "{high:?}");
    // A probe let go of leaves its place, and the next one starts afresh.
    built.bench.unwatch(bare);
    let supply = built.watch(Terminal::Five).unwrap();
    let first = built.bench.seen(supply);
    assert_eq!(first.len(), 1);
    assert!((first[0].after.unwrap().0 - 5.0).abs() < 0.1);
}
