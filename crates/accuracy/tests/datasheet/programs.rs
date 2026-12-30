//! A sketch whose pulses simavr does not make: the Fade of the Arduino IDE.

use super::*;
use protobench_engine_avr::{parse_hex, pb, pd};

/// `analogWrite` on pin 9 is timer 1 counting up to 255 and back on a clock
/// over 64, so a duty of `n` is high for `2 n` of its 510 counts (15.7.4). Of
/// 0 and of 255 the core makes a level that does not move.
#[test]
fn a_light_fades_step_by_step() {
    let program = parse_hex(include_str!("../../programs/fade.hex")).unwrap();
    // Two breaths of it, at 30 ms a step.
    let steps = 2 * 2 * 51;
    let trace = follow(&program, Vec::new(), (steps + 1) * 30 * 16_000);
    let marks = flips(&trace, pd(2));
    let pulses = edges(&trace, pb(1));
    let light = line(&trace, pb(1));
    let (mut wide, mut every) = (Case::new("how wide"), Case::new("how often"));

    let duty = |step: u64| {
        let at = step % 102 * 5;
        if at <= 255 { at } else { 510 - at }
    };
    // It turns pin 2 over right after each write, which may cut a pulse short:
    // to 0 and to 255 the core lets go of the timer.
    let write = 500;
    for (step, mark) in (0..steps).zip(marks.windows(2)) {
        // The new duty counts from the next top of the count.
        let from = mark[0] + 2 * 510 * 64;
        let duty = duty(step);
        let until = mark[1] - write;
        let inside: Vec<_> = pulses
            .iter()
            .filter(|(at, _)| (from..until).contains(at))
            .collect();
        if duty == 0 || duty == 255 {
            let is_still = inside.is_empty() && level_at(&light, from) == (duty == 255);
            wide.saw(is_still, 0.0, || format!("step {step} moves"));
            continue;
        }
        let rises = inside.iter().skip_while(|(_, level)| !level);
        let rises: Vec<u64> = rises.map(|(at, _)| *at).collect();
        assert!(rises.len() > 10, "{} edges at step {step}", rises.len());
        for pulse in rises.chunks_exact(2) {
            let what = || format!("step {step}");
            same(&mut wide, Some(pulse[1] - pulse[0]), 2 * duty * 64, what);
        }
        for pulse in rises.windows(3).step_by(2) {
            let what = || format!("step {step}");
            same(&mut every, Some(pulse[2] - pulse[0]), 510 * 64, what);
        }
    }
    assert!(wide.compared > 2_000, "only {} pulses", wide.compared);
    keep("fade", Unit::Cycles, vec![wide, every], &[]);
}
