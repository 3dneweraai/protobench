use std::f64::consts::{PI, TAU};

use super::*;
use crate::signal::tests::{drawn, stepped};

/// A tenth of a second, in steps of a microsecond.
const LONG: u64 = 100_000_000_000;

fn seen(volts: impl Fn(f64) -> f64) -> Spectrum {
    let moments = drawn(100_000, 1_000_000, volts);
    Spectrum::of(&moments, 0, LONG, 4_096).unwrap()
}

fn near(one: f64, other: f64, part: f64) -> bool {
    (one - other).abs() <= other.abs() * part
}

#[test]
fn the_transform_is_what_its_definition_says() {
    let noise = |n: u32| f64::from(n * 7_919 % 101) / 50.0 - 1.0;
    let samples: Vec<(f64, f64)> = (0..64).map(|n| (noise(n), noise(n + 64))).collect();
    let mut fast = samples.clone();
    fourier::transform(&mut fast);
    for (k, (re, im)) in (0..64_u32).zip(fast) {
        let mut sum = (0.0, 0.0);
        for (n, sample) in (0..64_u32).zip(&samples) {
            let (sin, cos) = libm::sincos(-TAU * f64::from(k * n) / 64.0);
            sum.0 += sample.0 * cos - sample.1 * sin;
            sum.1 += sample.0 * sin + sample.1 * cos;
        }
        assert!((sum.0 - re).abs() < 1e-9 && (sum.1 - im).abs() < 1e-9);
    }
}

#[test]
fn a_sine_is_one_tone_wherever_it_falls() {
    // On a frequency of the spectrum, and between two of them.
    for hertz in [1_000.0, 1_003.7, 12_345.6] {
        let spectrum = seen(|at| 2.5 + 1.5 * libm::sin(TAU * hertz * at));
        assert!((spectrum.mean() - 2.5).abs() < 0.01);
        let tones = spectrum.tones().unwrap();
        let Tone {
            hertz: found,
            volts,
        } = tones.fundamental;
        assert!(near(found, hertz, 1e-5), "{found}");
        assert!(near(volts, 1.5, 1e-3), "{volts}");
        assert_eq!(tones.harmonics, [], "{hertz}");
    }
}

#[test]
fn a_square_wave_has_the_odd_harmonics() {
    // A hair later than it is, for none of its edges to be on the fence.
    let square = |at: f64| {
        if (at * 500.0 + 1e-6).fract() < 0.5 {
            5.0
        } else {
            0.0
        }
    };
    let moments = stepped(drawn(100_000, 1_000_000, square));
    let spectrum = Spectrum::of(&moments, 0, LONG, 4_096).unwrap();
    let tones = spectrum.tones().unwrap();
    assert!(near(tones.fundamental.hertz, 500.0, 1e-6));
    assert!(near(tones.fundamental.volts, 10.0 / PI, 1e-3));
    for (n, &(times, tone)) in (1..).zip(&tones.harmonics) {
        assert_eq!(times, 2 * n + 1);
        let volts = 10.0 / PI / f64::from(times);
        assert!(near(tone.volts, volts, 0.01), "{times}: {tone:?}");
    }
    assert!(tones.harmonics.len() > 20);
    // All of them make 0.483, and those that are told a little less.
    assert!(
        near(tones.distortion(), 0.47, 0.03),
        "{}",
        tones.distortion()
    );
}

#[test]
fn what_repeats_is_found_when_there_is_none_of_it() {
    let spectrum = seen(|at| libm::sin(TAU * 2_000.0 * at) + libm::sin(TAU * 3_000.0 * at));
    let tones = spectrum.tones().unwrap();
    assert!(near(tones.fundamental.hertz, 1_000.0, 1e-4));
    assert!(tones.fundamental.volts < 1e-3);
    let times: Vec<u32> = tones.harmonics.iter().map(|(times, _)| *times).collect();
    assert_eq!(times, [2, 3]);
}

#[test]
fn the_largest_tones_are_told_first() {
    let spectrum = seen(|at| libm::sin(TAU * 2_000.0 * at) + 3.0 * libm::sin(TAU * 7_100.0 * at));
    let tones = spectrum.strongest();
    assert!(near(tones[0].hertz, 7_100.0, 0.001), "{tones:?}");
    assert!(near(tones[1].hertz, 2_000.0, 0.001), "{tones:?}");
    assert_eq!(seen(|_| 3.3).strongest(), []);
}

#[test]
fn a_glitch_too_short_for_a_sample_still_counts() {
    // A pulse of 10 ns, each millisecond: a sample is 1.5 µs.
    let mut moments = Vec::new();
    for n in 0..100 {
        let at = n * 1_000_000_000;
        let mut up = drawn(1, 10_000, |_| 5.0);
        up[0].before = Some(protobench_contracts::Volt(0.0));
        up[1].after = Some(protobench_contracts::Volt(0.0));
        for moment in &mut up {
            moment.at = protobench_contracts::Time::from_ps(moment.at.as_ps() + at);
        }
        moments.extend(up);
    }
    let spectrum = Spectrum::of(&moments, 0, LONG, 4_096).unwrap();
    // 5 V for a hundred-thousandth of the time.
    assert!(near(spectrum.mean(), 5e-5, 1e-6), "{}", spectrum.mean());
}

#[test]
fn what_does_not_move_or_moved_too_little_has_no_tone() {
    assert_eq!(seen(|_| 3.3).tones(), None);
    // Two turns.
    assert_eq!(seen(|at| libm::sin(TAU * 20.0 * at)).tones(), None);
    assert_eq!(Spectrum::of(&[], 0, LONG, 64), None);
    assert_eq!(Spectrum::of(&drawn(1, 1, |_| 0.0), 5, 5, 64), None);
}
