//! A debugger's way into the chip: where it stops, and what it finds there.

use protobench_contracts::{Hertz, Ohm, Span, Time, Volt};
use protobench_core::{Bench, BenchError, EngineId};
use protobench_engine_avr::{Atmega328p, Counts, Wave, pb, register_name};
use protobench_parts::Load;

const FOUR_CYCLES: Span = Span::from_ps(4 * 62_500);

fn bench(program: &[u16]) -> (Bench, EngineId) {
    let clock = Hertz::new(16_000_000).unwrap();
    let mut bench = Bench::new();
    let chip = bench.add(Atmega328p::new(program, clock, Volt(5.0)).unwrap());
    let load = bench.add(Load::new(Volt(0.0), Ohm(220.0)));
    let net = bench.net("led");
    bench.connect(net, chip, pb(5)).unwrap();
    bench.connect(net, load, Load::PIN).unwrap();
    (bench, chip)
}

fn chip(bench: &Bench, id: EngineId) -> &Atmega328p {
    bench.engine(id).unwrap()
}

/// sbi DDRB,5; then for ever: sbi PINB,5; ldi r16,100; dec r16; brne; rjmp
const BLINK: [u16; 6] = [0x9a25, 0x9a1d, 0xe604, 0x950a, 0xf7f1, 0xcffb];

#[test]
fn a_program_stops_before_the_instruction_it_was_asked_to_and_goes_on_from_it() {
    let (mut bench, id) = bench(&BLINK);
    let far = Time::ZERO + Span::from_ms(1);
    bench.engine_mut::<Atmega328p>(id).unwrap().stop_at(&[4]);
    // sbi takes two cycles, and there are two of them before.
    assert_eq!(bench.run_until(far), Err(BenchError::Paused));
    assert_eq!(bench.now(), Time::ZERO + FOUR_CYCLES);
    let at = chip(&bench, id);
    assert_eq!((at.program_counter(), at.cycles()), (4, 4));
    assert_eq!(at.data(16), Some(0), "the ldi there was not done");
    // Around the loop: ldi, a hundred times dec and brne, rjmp and sbi.
    assert_eq!(bench.run_until(far), Err(BenchError::Paused));
    assert_eq!(chip(&bench, id).cycles(), 4 + 1 + 300 - 1 + 2 + 2);
    // With nowhere to stop it goes to the end.
    bench.engine_mut::<Atmega328p>(id).unwrap().stop_at(&[]);
    assert_eq!(bench.run_until(far), Ok(()));
    assert_eq!(bench.now(), far);
}

#[test]
fn stopping_and_looking_changes_nothing_of_a_run() {
    let far = Time::ZERO + Span::from_ms(2);
    let (mut plain, id) = bench(&BLINK);
    plain.run_until(far).unwrap();
    let (mut watched, same) = bench(&BLINK);
    let stops = watched.engine_mut::<Atmega328p>(same).unwrap();
    stops.stop_at(&[2, 6, 10]);
    let mut times = 0;
    while watched.run_until(far) == Err(BenchError::Paused) {
        times += 1;
        for at in 0..0x900 {
            let _ = chip(&watched, same).data(at);
        }
    }
    assert!(times > 1_000);
    let (a, b) = (chip(&plain, id), chip(&watched, same));
    assert_eq!(a.cycles(), b.cycles());
    assert_eq!(a.program_counter(), b.program_counter());
    let all = |chip: &Atmega328p| (0..0x900).map(|at| chip.data(at)).collect::<Vec<_>>();
    assert_eq!(all(a), all(b));
    let energy = |bench: &Bench, id| bench.energy(id, pb(5)).unwrap().delivered.0;
    let (a, b) = (energy(&plain, id), energy(&watched, same));
    assert!((a - b).abs() < 1e-9 * a.abs(), "{a} and {b}");
}

#[test]
fn a_stop_where_the_program_already_is_can_be_passed() {
    let (mut bench, id) = bench(&BLINK);
    let avr = bench.engine_mut::<Atmega328p>(id).unwrap();
    avr.stop_at(&[0]);
    avr.pass_stop();
    assert_eq!(bench.run_until(Time::ZERO + Span::from_ms(1)), Ok(()));
}

#[test]
fn a_timer_tells_the_pulses_it_makes_and_the_stack_how_deep_it_went() {
    // ldi r24,0x23; out TCCR0A; ldi r24,3; out TCCR0B; ldi r24,63;
    // out OCR0B; ldi r24,0x20; out DDRD; rcall .+0; rjmp .-2
    let (mut bench, id) = bench(&[
        0xe283, 0xbd84, 0xe083, 0xbd85, 0xe38f, 0xbd88, 0xe280, 0xb98a, 0xd000, 0xcfff,
    ]);
    bench.run_until(Time::ZERO + Span::from_ms(3)).unwrap();
    let chip = chip(&bench, id);
    let [timer, other, _] = chip.timers();
    assert_eq!((timer.wave, timer.top), (Wave::FastPwm, 255));
    assert_eq!(timer.counts, Counts::Cycles(64));
    let (hertz, high) = timer.outputs[1].pulses.unwrap();
    assert!((hertz - 976.5625).abs() < 1e-6 && (high - 0.25).abs() < 1e-9);
    assert_eq!(timer.outputs[0].pulses, None);
    assert_eq!((other.counts, other.wave), (Counts::Nothing, Wave::Normal));
    // 3 ms less the cycles before it was turned on, in clocks of 64.
    assert_eq!(chip.data(0x46), Some(timer.count.to_le_bytes()[0]));
    assert_eq!(chip.stack_pointer(), 0x8fd);
    assert_eq!(chip.deepest_stack(), 0x8fd);
    assert_eq!(chip.data(0x2a), Some(0x20));
    assert_eq!(register_name(0x2a), Some("DDRD"));
    // Nothing is there, and the serial port is read with nothing taken.
    assert_eq!(chip.data(0x83), None);
    assert_eq!(chip.data(0xc0), Some(0x20));
    assert_eq!(chip.data(0x900), None);
    assert_eq!(chip.eeprom()[0], 0xff);
}

#[test]
fn a_stop_in_a_loop_that_only_counts_down_is_met_at_every_turn() {
    // ldi r24,5; dec r24; brne .-4; rjmp .-2
    let (mut bench, id) = bench(&[0xe085, 0x958a, 0xf7f1, 0xcfff]);
    bench.engine_mut::<Atmega328p>(id).unwrap().stop_at(&[2]);
    let end = Time::ZERO + Span::from_ms(1);
    for left in (1..=5).rev() {
        assert_eq!(bench.run_until(end), Err(BenchError::Paused));
        let chip = chip(&bench, id);
        assert_eq!((chip.program_counter(), chip.data(24)), (2, Some(left)));
    }
    assert_eq!(bench.run_until(end), Ok(()));
    assert_eq!(chip(&bench, id).data(24), Some(0));
}
