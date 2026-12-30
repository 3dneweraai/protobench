//! The AVR engine against the contracts, and on a bench with parts.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{
    Ampere, DiodeModel, Element, Hertz, Input, NodeId, Ohm, PinId, Span, Time, Volt,
};
use protobench_core::{Bench, BenchError};
use protobench_engine_avr::{Atmega328p, pb, pc, pd};
use protobench_parts::{Button, Load};

/// sbi DDRB,5 · loop: sbi PINB,5 · ldi r16,100 · wait: dec r16 · brne wait ·
/// rjmp loop. PB5 flips every 2 + 1 + 299 + 2 = 304 cycles.
const BLINK: [u16; 6] = [0x9a25, 0x9a1d, 0xe604, 0x950a, 0xf7f1, 0xcffb];
const HALF_PERIOD: u64 = 304;
const FIRST_FLIP: u64 = 4;

/// sbi DDRB,5 · sbi PORTB,0 (pull-up) · loop: in r16,PINB · out PORTB,r16 ·
/// rjmp loop. Copies the pins to the outputs; PB0 is an input.
const COPY: [u16; 5] = [0x9a25, 0x9a28, 0xb103, 0xb905, 0xcffd];

const PB0: PinId = PinId(0);
const PB5: PinId = PinId(5);

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

fn cycles(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

#[test]
fn the_avr_conforms() {
    let press = |us, volts| {
        let input = Input::Pin {
            pin: PB0,
            voltage: Some(Volt(volts)),
        };
        (Time::ZERO + Span::from_us(us), input)
    };
    for program in [&BLINK[..], &COPY[..]] {
        let scenario = Scenario {
            length: Span::from_us(500),
            inputs: vec![press(50, 5.0), press(100, 0.0), press(333, 5.0)],
        };
        check(|| Box::new(uno(program)), &scenario).unwrap();
    }
}

#[test]
fn blink_is_exact_to_the_cycle() {
    let mut bench = Bench::new();
    let chip = bench.add(uno(&BLINK));
    let load = bench.add(Load::new(Volt(0.0), Ohm(220.0)));
    let led = bench.net("led");
    bench.connect(led, chip, PB5).unwrap();
    bench.connect(led, load, Load::PIN).unwrap();

    let high = 5.0 * 220.0 / 245.0;
    for flip in 0..200 {
        let at = FIRST_FLIP + flip * HALF_PERIOD;
        let lit = |v: Option<Volt>| (v.unwrap().0 - high).abs() < 1e-9;
        bench.run_until(cycles(at - 1)).unwrap();
        assert_eq!(lit(bench.voltage(led)), flip % 2 == 1, "before flip {flip}");
        bench.run_until(cycles(at)).unwrap();
        assert_eq!(lit(bench.voltage(led)), flip % 2 == 0, "at flip {flip}");
    }
}

#[test]
fn energy_matches_the_formula_and_is_conserved() {
    let mut bench = Bench::new();
    let chip = bench.add(uno(&BLINK));
    let load = bench.add(Load::new(Volt(0.0), Ohm(220.0)));
    let led = bench.net("led");
    bench.connect(led, chip, PB5).unwrap();
    bench.connect(led, load, Load::PIN).unwrap();
    // Exactly 50 half periods high.
    bench
        .run_until(cycles(FIRST_FLIP + 100 * HALF_PERIOD))
        .unwrap();

    let current = 5.0 / 245.0;
    let on = Span::from_ps(50 * HALF_PERIOD * 62_500).as_secs_f64();
    let expected = current * current * 220.0 * on;
    let given = bench.energy(chip, PB5).unwrap();
    let taken = bench.energy(load, Load::PIN).unwrap();
    assert!((given.delivered.0 / expected - 1.0).abs() < 1e-9);
    assert!((given.delivered.0 + taken.delivered.0).abs() < expected * 1e-9);
    assert!((taken.dissipated.0 / expected - 1.0).abs() < 1e-9);
}

#[test]
fn a_button_reaches_the_program_through_the_pull_up() {
    let press = Time::ZERO + Span::from_us(100);
    let release = Time::ZERO + Span::from_us(200);
    let mut bench = Bench::new();
    let chip = bench.add(uno(&COPY));
    let button = bench.add(Button::new(vec![press, release]));
    let net = bench.net("button");
    bench.connect(net, chip, PB0).unwrap();
    bench.connect(net, button, Button::PIN).unwrap();

    bench.run_until(Time::ZERO + Span::from_us(99)).unwrap();
    assert_eq!(bench.voltage(net), Some(Volt(5.0)));
    bench.run_until(press).unwrap();
    assert!(bench.voltage(net).unwrap().0 < 0.001);
    // The program copies the low back to PORTB, which turns the pull-up off:
    // once released, nothing holds the net.
    bench.run_until(release + Span::from_us(10)).unwrap();
    assert_eq!(bench.voltage(net), None);
}

#[test]
fn an_unknown_instruction_stops_the_run() {
    let mut bench = Bench::new();
    bench.add(uno(&[0x95f8])); // spm Z+, which this chip has not
    let error = bench.run_until(cycles(10)).unwrap_err();
    assert!(matches!(error, BenchError::Engine { .. }));
    assert_eq!(
        error.to_string(),
        "atmega328p: not simulated: instruction 0x95f8 at 0x0000"
    );
}

#[test]
fn break_stops_the_run_and_says_what_it_is() {
    let mut bench = Bench::new();
    bench.add(uno(&[0x0000, 0x9598])); // nop, break
    let error = bench.run_until(cycles(10)).unwrap_err();
    assert!(matches!(error, BenchError::Engine { .. }));
    assert_eq!(
        error.to_string(),
        "atmega328p: not simulated: the BREAK instruction at 0x0002, where the program stops \
         itself for a debugger: none is connected, and a chip on its own would go on"
    );
}

#[test]
fn an_led_lights_at_the_rate_it_blinks() {
    let mut bench = Bench::new();
    let chip = bench.add(uno(&BLINK));
    let supply = bench.add(Load::new(Volt(0.0), Ohm(0.01)));
    let (pin, anode, ground) = (bench.net("PB5"), bench.net("anode"), bench.net("ground"));
    bench.connect(pin, chip, PB5).unwrap();
    bench.connect(ground, supply, Load::PIN).unwrap();
    let nowhere = NodeId(0);
    let resistor = Element::Resistor {
        a: nowhere,
        b: nowhere,
        resistance: Ohm(220.0),
    };
    let diode = Element::Diode {
        anode: nowhere,
        cathode: nowhere,
        model: DiodeModel {
            saturation: Ampere(1.5e-17),
            emission: 2.0,
            series: Ohm(5.0),
        },
    };
    let resistor = bench.part(resistor, pin, anode).unwrap();
    let led = bench.part(diode, anode, ground).unwrap();

    bench.run_until(cycles(FIRST_FLIP)).unwrap();
    let lit = bench.part_current(led).unwrap().0;
    assert!((0.012..0.014).contains(&lit), "{lit} A");
    bench
        .run_until(cycles(FIRST_FLIP + 100 * HALF_PERIOD))
        .unwrap();
    let time = (bench.now() - cycles(FIRST_FLIP)).as_secs_f64();
    let average = bench.usage(led).unwrap().charge.0 / time;
    assert!((average / (lit / 2.0) - 1.0).abs() < 1e-6, "{average} A");

    // What the pin and the ground gave is what the parts took.
    let taken = bench.usage(led).unwrap().energy.0 + bench.usage(resistor).unwrap().energy.0;
    let given = bench.energy(chip, PB5).unwrap().delivered.0
        + bench.energy(supply, Load::PIN).unwrap().delivered.0;
    assert!((taken / given - 1.0).abs() < 1e-6, "{taken} J of {given} J");
}

/// Reads A2 again and again with `ADC` and shows the number on ports D, the low
/// byte, and B, the two bits above it: avr-gcc's output for
///
/// ```c
/// ADMUX = 1 << REFS0 | 2; ADCSRA = 1 << ADEN | 7;
/// for (;;) {
///     ADCSRA |= 1 << ADSC; while (ADCSRA & 1 << ADSC);
///     uint16_t v = ADC; PORTD = v; PORTB = v >> 8 | 0x20; PORTB &= ~0x20;
/// }
/// ```
#[rustfmt::skip]
const ANALOG: &[u16] = &[
    0x940c, 0x0034, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e,
    0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e,
    0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e,
    0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e,
    0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e, 0x940c, 0x003e,
    0x940c, 0x003e, 0x2411, 0xbe1f, 0xefcf, 0xe0d8, 0xbfde, 0xbfcd, 0x940e, 0x0040,
    0x940c, 0x005c, 0x940c, 0x0000, 0xef8f, 0xb984, 0xb98a, 0xe482, 0x9380, 0x007c,
    0xe887, 0x9380, 0x007a, 0x9180, 0x007a, 0x6480, 0x9380, 0x007a, 0x9180, 0x007a,
    0xfd86, 0xcffc, 0x9180, 0x0078, 0x9190, 0x0079, 0xb98b, 0x2f89, 0x6280, 0xb985,
    0x982d, 0xcfed, 0x94f8, 0xcfff,
];

#[test]
fn a_voltage_reads_as_a_number() {
    for (volts, number) in [(0.0, 0), (1.0, 204), (2.5, 512), (3.3, 675), (5.0, 1_023)] {
        let mut bench = Bench::new();
        let chip = bench.add(uno(ANALOG));
        let source = bench.add(Load::new(Volt(volts), Ohm(100.0)));
        let net = bench.net("A2");
        bench.connect(net, chip, pc(2)).unwrap();
        bench.connect(net, source, Load::PIN).unwrap();
        let bits: Vec<_> = (0..8).map(pd).chain((0..2).map(pb)).collect();
        let nets: Vec<_> = bits
            .iter()
            .map(|pin| {
                let net = bench.net("bit");
                bench.connect(net, chip, *pin).unwrap();
                net
            })
            .collect();
        bench.run_until(Time::ZERO + Span::from_ms(2)).unwrap();
        let read: u32 = (0..)
            .zip(nets)
            .map(|(n, net)| u32::from(bench.voltage(net).unwrap().0 > 2.5) << n)
            .sum();
        assert!(read.abs_diff(number) <= 1, "{volts} V reads {read}");
    }
}
