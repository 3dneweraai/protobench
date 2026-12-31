//! What filters do to each frequency, against what the books say, and the
//! spectrum of what a program makes.

use std::f64::consts::{PI, TAU};

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_instruments::{Corner, Response, Spectrum};
use protobench_project::{Kind, Problem, Project, Sweep, Sweeping, Terminal, build};

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

/// Parts of two legs, each from a column of the breadboard to another, or to a
/// pin.
fn bench(parts: &[(Kind, [&str; 2])]) -> Project {
    let mut project = Project::empty("Test", "test.hex");
    for (kind, ends) in parts {
        let legs = project.loose(2);
        project.add_part(*kind, legs.clone());
        for (leg, end) in legs.into_iter().zip(ends) {
            project.add_wire(leg, at(end));
        }
    }
    project
}

fn ohms(ohms: f64) -> Kind {
    Kind::ours("resistor").with("ohms", ohms)
}

fn farads(farads: f64) -> Kind {
    Kind::ours("capacitor").with("farads", farads)
}

fn swept(project: &Project, from: f64, to: f64) -> Response {
    let sweep = Sweep {
        from,
        to,
        ..Sweep::new(at("D9"), at("A1"))
    };
    Sweeping::new(project, &sweep).unwrap().finish().unwrap()
}

fn near(one: f64, other: f64, part: f64) -> bool {
    (one - other).abs() <= other.abs() * part
}

#[test]
fn the_corner_of_a_low_pass_is_where_the_formula_puts_it() {
    for (r, c) in [(1_000.0, 100e-9), (10_000.0, 1e-6)] {
        let project = bench(&[(ohms(r), ["D9", "A1"]), (farads(c), ["A1", "GND"])]);
        let expected = 1.0 / (TAU * r * c);
        let response = swept(&project, expected / 100.0, expected * 100.0);
        let [Corner { at, is_upper }] = response.corners()[..] else {
            panic!("{response:?}")
        };
        assert!(is_upper);
        assert!(near(at.hertz, expected, 0.01), "{at:?}, not {expected}");
        assert!((at.phase + 45.0).abs() < 1.0, "{at:?}");
        // Every point, and not only that one: down to a hundredth, where what
        // is left is a few hundredths of a volt.
        for point in response.points() {
            let ratio = point.hertz / expected;
            let gain = 1.0 / (1.0 + ratio * ratio).sqrt();
            let part = if ratio < 10.0 { 0.01 } else { 0.1 };
            assert!(near(point.gain, gain, part), "{point:?}, not {gain}");
            let late = -libm::atan(ratio).to_degrees();
            assert!((point.phase - late).abs() < 3.0, "{point:?}, not {late}");
        }
    }
}

#[test]
fn a_high_pass_and_a_band_pass_have_theirs() {
    let project = bench(&[
        (farads(100e-9), ["D9", "A1"]),
        (ohms(10_000.0), ["A1", "GND"]),
    ]);
    let expected = 1.0 / (TAU * 1e-3);
    let response = swept(&project, 2.0, 16_000.0);
    let [
        Corner {
            at: corner,
            is_upper,
        },
    ] = response.corners()[..]
    else {
        panic!("{response:?}")
    };
    assert!(!is_upper);
    assert!(near(corner.hertz, expected, 0.01), "{corner:?}");
    assert!((corner.phase - 45.0).abs() < 1.0, "{corner:?}");

    // One after the other, the second a hundred times as hard to feed, so that
    // the first hardly feels it.
    let project = bench(&[
        (farads(1e-6), ["D9", "a5"]),
        (ohms(1_000.0), ["b5", "GND"]),
        (ohms(100_000.0), ["c5", "A1"]),
        (farads(100e-12), ["A1", "GND"]),
    ]);
    let corners = swept(&project, 2.0, 500_000.0).corners();
    let told: Vec<_> = corners.iter().map(|c| (c.is_upper, c.at.hertz)).collect();
    let [(false, low), (true, high)] = told[..] else {
        panic!("{told:?}")
    };
    assert!(near(low, 1.0 / (TAU * 1e-3), 0.03), "{low}");
    assert!(near(high, 1.0 / (TAU * 1e-5), 0.03), "{high}");
}

#[test]
fn a_sweep_leaves_the_project_alone_and_says_what_it_can_not_do() {
    let project = bench(&[(ohms(1_000.0), ["D9", "A1"])]);
    // With nothing that holds a charge all of it gets through.
    let response = swept(&project, 10.0, 1_000.0);
    assert!(response.points().iter().all(|p| near(p.gain, 1.0, 1e-3)));
    assert_eq!(response.corners(), []);
    assert_eq!(project.generators, []);

    let refused = |sweep: Sweep| match Sweeping::new(&project, &sweep) {
        Err(Problem::Unsound(why)) => why,
        other => panic!("{other:?}"),
    };
    let sweep = Sweep::new(at("D9"), at("c20"));
    assert_eq!(refused(sweep), "nothing is plugged in at c20");
    let out = at("A1");
    let (from, to) = (100.0, 10.0);
    assert!(
        refused(Sweep {
            out,
            from,
            to,
            ..sweep
        })
        .contains("up to another")
    );
    let per_decade = 0;
    assert!(
        refused(Sweep {
            out,
            per_decade,
            ..sweep
        })
        .contains("not 0")
    );
}

#[test]
fn the_spectrum_of_a_pin_has_the_harmonics_of_its_duty() {
    let text = include_str!("../../../examples/filter/filter.json");
    let project = Project::read(text).unwrap();
    let hex = parse_hex(include_str!("../../../examples/filter/filter.hex")).unwrap();
    let mut built = build(&project, &hex).unwrap();
    let start = built.bench.now() + Span::from_ms(100);
    built.run_until(start).unwrap();
    let probe = built.watch(at("D9")).unwrap();
    let end = start + Span::from_ms(100);
    built.run_until(end).unwrap();
    let seen = built.bench.seen(probe);
    let spectrum = Spectrum::of(&seen, start.as_ps(), end.as_ps(), 4_096).unwrap();
    let duty = spectrum.mean() / 5.0;
    let tones = spectrum.tones().unwrap();
    assert!(near(tones.fundamental.hertz, 1_000.0, 1e-4), "{tones:?}");
    // A pulse of this duty has so much of each.
    let expected = |times: u32| {
        let times = f64::from(times);
        (10.0 / (PI * times) * libm::sin(PI * times * duty)).abs()
    };
    let first = tones.fundamental.volts;
    assert!(near(first, expected(1), 0.02), "{first} at {duty}");
    let few = tones.harmonics.iter().take_while(|(times, _)| *times < 8);
    let few: Vec<_> = few.collect();
    assert!(few.len() >= 3, "{tones:?}");
    for (times, tone) in few {
        let apart = (tone.volts - expected(*times)).abs();
        assert!(apart < 0.03, "{times}: {tone:?} at {duty}");
    }
}
