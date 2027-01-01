//! What the chip has besides its timers and its buses, on the Rust engine
//! and on simavr: the EEPROM, the watchdog, the converter, the sleeps, the
//! comparator, and a timer counting the edges of its pin.
//!
//! simavr 1.6 does not have all of it, and has some of it wrong. Each test
//! says what it leaves out, and that is checked against the datasheet alone,
//! in the tests of the Rust engine, counted by hand. Nothing here compares:
//!
//! - the modes of an EEPROM write other than erasing and writing, the time
//!   `EEPE` stays up for, and the cycles the processor stops for: simavr
//!   copies the byte at once, whatever `EEPM` says;
//! - a flag of a timer starting the converter: simavr has the converter
//!   running free and nothing else;
//! - `AREF` with nothing on it: simavr then measures against 3.3 V;
//! - what does not wake a sleep, and how long the crystal takes to start:
//!   to simavr every sleep is the idle one;
//! - a match of a timer that counts its pin: simavr tells of it a count late;
//! - BREAK: simavr goes over it as over a NOP.

use protobench_conformance::{Scenario, Trace};
use protobench_contracts::{Drive, Input, Output, PinId, Span, Time, Volt};
use protobench_engine_avr::{ADC6, ADC7, Atmega2560, pc, pd};

use super::asm::serial::{add, andi};
use super::asm::{
    ACSR, ADCH, ADCL, ADCSRA, ADCSRB, ADMUX, DDRB, DDRC, DDRD, EEARH, EEARL, EECR, EEDR, MCUSR,
    NOP, PCICR, PCMSK2, PORTB, PORTD, SEI, SLEEP, SMCR, WDR, WDTCSR, brne, cbi, inc, inp, ldi, lds,
    out, rjmp, sbi, sbic, sbiw, sbrc, sts, words,
};
use super::rig::{B, D, Rig, Timer, UNO};
use super::{PCIFR, Random, agreed, handled, on_both, on_each};

/// A cycle of the clock, in picoseconds.
const CYCLE: u64 = 62_500;
/// The pins of the first group that may interrupt when they change.
const PCMSK0: u16 = 0x6b;

fn cycles(n: u64) -> Span {
    Span::from_ps(n * CYCLE)
}

fn volts(cycle: u64, pin: PinId, millivolts: u16) -> (Time, Input) {
    let voltage = Some(Volt(f64::from(millivolts) / 1_000.0));
    (Time::from_ps(cycle * CYCLE), Input::Pin { pin, voltage })
}

/// Ports B, C and D as the pins tell them, after each change of any, with
/// the cycle it came in. A pin the chip pulls up counts as high.
fn states(rig: Rig, trace: &Trace) -> Vec<(u64, [u8; 3])> {
    let mut now = [0_u8; 3];
    let mut all = vec![(0, now)];
    let pins = rig.pins();
    for (at, outputs) in trace {
        for output in outputs {
            let Output::Drive { pin, drive } = *output else {
                continue;
            };
            let high = matches!(drive, Drive::Source { voltage, .. } if voltage.0 > 2.5);
            let (port @ B..=D, bit) = pins[usize::from(pin.0)] else {
                continue;
            };
            let port = port - B;
            now[port] = now[port] & !(1 << bit) | u8::from(high) << bit;
        }
        if all.last().map(|last| last.1) != Some(now) {
            all.push(((*at - Time::ZERO).as_ps() / CYCLE, now));
        }
    }
    all
}

/// The same without the cycles: what happened, and in which order.
fn story(rig: Rig, trace: &Trace) -> Vec<[u8; 3]> {
    states(rig, trace)
        .into_iter()
        .map(|(_, ports)| ports)
        .collect()
}

/// The ports as they were at each of these cycles.
fn seen_at(rig: Rig, trace: &Trace, cycles: &[u64]) -> Vec<[u8; 3]> {
    let states = states(rig, trace);
    cycles
        .iter()
        .map(|cycle| {
            let before = states.partition_point(|(at, _)| at <= cycle);
            states[before.saturating_sub(1)].1
        })
        .collect()
}

/// Checks that two engines did the same to the pins, one change after the
/// other, and each as long after the one before it, give or take the cycles
/// `slack` gives for it. Not each at the same cycle: where simavr is a few
/// cycles off at every interrupt, that adds up. Answers the most cycles one
/// of them was off.
fn paced(ours: &Trace, theirs: &Trace, slack: impl Fn(usize) -> u64, what: &str) -> u64 {
    assert_eq!(ours.len(), theirs.len(), "{what}");
    let cycle = |at: Time| (at - Time::ZERO).as_ps() / CYCLE;
    let (mut last, mut most) = ((0, 0), 0);
    for (n, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        let now = (cycle(ours.0), cycle(theirs.0));
        let apart = (now.0 - last.0).abs_diff(now.1 - last.1);
        assert!(
            ours.1 == theirs.1 && apart <= slack(n),
            "change {n}: {ours:?} and {theirs:?}, {what}"
        );
        (last, most) = (now, most.max(apart));
    }
    most
}

/// Points `EEAR` at a byte.
fn at(address: u16) -> Vec<u16> {
    words![
        ldi(16, address & 0xff),
        out(EEARL, 16),
        ldi(16, address >> 8),
        out(EEARH, 16),
    ]
}

/// A few bytes written to the EEPROM, some too long after `EEMPE` to be
/// written at all, then read back with one never written, each shown on
/// port D.
fn remembered(random: &mut Random) -> (Vec<u16>, u64, String) {
    let mut main = words![
        ldi(16, 0xff),
        out(DDRB, 16),
        out(DDRD, 16),
        ldi(17, 0x04), // EEMPE
        ldi(18, 0x02), // EEPE
    ];
    let count = 2 + random.below(4);
    let mut cells = Vec::new();
    let mut what = Vec::new();
    for _ in 0..count {
        let (address, value) = (random.below(random.rig.eeprom), random.below(256));
        // `EEMPE` stays up for four cycles. Whether the fourth is in time is
        // where simavr and the chip part, simavr writing a register as its
        // instruction begins: that one is counted by hand.
        let apart = [0, 1, 2, 5, 6, 9][usize::from(random.below(6))];
        main.extend(words![at(address), ldi(16, value), out(EEDR, 16)]);
        main.push(out(EECR, 17));
        main.extend(vec![NOP; apart]);
        main.extend([out(EECR, 18), sbic(EECR, 1), rjmp(-2)]);
        what.push(format!(
            "{value:#04x} at {address} {apart} cycles after EEMPE"
        ));
        cells.push(address);
    }
    cells.push(random.below(random.rig.eeprom));
    for (n, address) in cells.iter().rev().enumerate() {
        main.extend(words![
            at(*address),
            sbi(EECR, 0),
            inp(16, EEDR),
            out(PORTD, 16),
            ldi(16, u16::try_from(n + 1).unwrap()),
            out(PORTB, 16),
        ]);
    }
    main.push(rjmp(-1));
    // A write is 54 400 cycles on the chip, and none in simavr.
    (main, 2_000 + 60_000 * u64::from(count), what.join(", "))
}

/// The EEPROM against simavr: a byte written is the byte read, at any
/// address; one written too late after `EEMPE` is not written; and what was
/// never written reads 0xFF.
///
/// No times: simavr 1.6 copies the byte at once and never has `EEPE` up,
/// where the chip takes 3.4 ms and stops the processor for two cycles, and
/// for four at a read.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_eeprom_keeps_what_it_keeps_in_simavr() {
    on_each(eeprom_keeps);
}

fn eeprom_keeps(rig: Rig) {
    let mut compared = 0;
    for seed in 1..=150 {
        let mut random = rig.random(0x3c6e_f372_fe94_f82b ^ seed);
        let (program, length, what) = remembered(&mut random);
        let scenario = Scenario {
            length: cycles(length),
            inputs: Vec::new(),
        };
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        let (ours, theirs) = (story(rig, &ours), story(rig, &theirs));
        assert_eq!(ours, theirs, "{what}");
        compared += ours.len();
    }
    assert!(compared > 150 * 6, "only {compared} changes compared");
    let name = "what the EEPROM keeps, not the time";
    agreed(rig, "eeprom", name, 150, compared, 0);
}

/// Three bytes written one after the other, the program asleep until the
/// EEPROM says it is ready for the next.
fn written(random: &mut Random) -> (Vec<u16>, u64, String) {
    let mut main = words![
        ldi(16, 0xff),
        out(DDRB, 16),
        out(DDRC, 16),
        out(DDRD, 16),
        ldi(17, 0x04),
        ldi(18, 0x02),
        ldi(16, 0x01),
        out(SMCR, 16),
        SEI,
    ];
    let mut what = Vec::new();
    for n in 1..=3 {
        let (address, value) = (random.below(random.rig.eeprom), random.below(256));
        let awake = usize::from(random.below(40));
        main.extend(vec![NOP; awake]);
        main.extend(words![at(address), ldi(16, value), out(EEDR, 16)]);
        // Port B says a write begins.
        main.extend([ldi(16, n), out(PORTB, 16)]);
        // EERIE once the write is under way: before it, the chip would ask
        // at once and for as long as it is let, and simavr only once, at
        // the end of a write.
        main.extend([out(EECR, 17), out(EECR, 18), sbi(EECR, 3), SLEEP]);
        what.push(format!("{value:#04x} at {address} after {awake} cycles"));
    }
    main.push(rjmp(-1));
    let program = handled(random.rig, main, PORTD, &[cbi(EECR, 3)]);
    (program, 3 * 54_400 + 1_000, what.join(", "))
}

/// The EEPROM says it is ready 3.4 ms after a write begins, on both, and
/// from the same vector.
///
/// Each write and each interrupt as long after the change before it, within
/// ten cycles, and two more on the larger chip, as [`Rig::later`] says:
/// simavr 1.6 is not exact about when an interrupt comes, as
/// [`timers_interrupt_as_often_as_in_simavr`] says.
///
/// [`timers_interrupt_as_often_as_in_simavr`]: super::timers_interrupt_as_often_as_in_simavr
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_eeprom_is_ready_when_simavr_says() {
    on_each(eeprom_is_ready);
}

fn eeprom_is_ready(rig: Rig) {
    let mut compared = 0;
    for seed in 1..=100 {
        let mut random = rig.random(0x5be0_cd19_137e_2179 ^ seed);
        let (program, length, what) = written(&mut random);
        let scenario = Scenario {
            length: cycles(length),
            inputs: Vec::new(),
        };
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        // The three ports made outputs; then a write begins and its
        // interrupt counts, three times, the first showing its vector.
        assert_eq!(ours.len(), 3 + 3 * 2 + 1, "{what}");
        paced(&ours, &theirs, |_| 10 + rig.later(), &what);
        // And it is 3.4 ms: 54 400 cycles, and those of getting to the
        // handler and through it.
        let states = states(rig, &ours);
        let took = states[2].0 - states[1].0;
        assert!((54_400..54_440).contains(&took), "{took} cycles, {what}");
        compared += ours.len();
    }
    assert_eq!(compared, 100 * 10);
}

/// A program that shows why it started, sets the watchdog to interrupt, to
/// reset or to do one and then the other, starts it over a few times, and
/// goes to sleep.
fn watched(random: &mut Random) -> (Vec<u16>, u64, String) {
    let rate = random.below(3);
    let mode = [0x40, 0x08, 0x48][usize::from(random.below(3))];
    let period = 256_000_u64 << rate;
    let mut main = words![
        ldi(16, 0xff),
        out(DDRB, 16),
        out(DDRC, 16),
        out(DDRD, 16),
        // 1 after power came on, 9 after the watchdog.
        inp(17, MCUSR),
        andi(17, 0x08),
        inc(17),
        out(PORTB, 17),
        ldi(16, 0x18),
        sts(WDTCSR, 16),
        ldi(16, mode | rate),
        sts(WDTCSR, 16),
        // As the datasheet asks after a change of rate. Without it simavr
        // 1.6 goes on with the time-out it had, where the counter of the
        // chip just has further to go.
        WDR,
    ];
    let feeds = random.below(4);
    let mut fed = 0;
    for _ in 0..feeds {
        // Four cycles a round, and never as long as the watchdog takes.
        let most = (period / 8).min(60_000);
        let rounds = 250 + u64::from(random.below(0x8000)) * most / 0x8000;
        let rounds = u16::try_from(rounds).unwrap();
        main.extend([
            ldi(24, rounds & 0xff),
            ldi(25, rounds >> 8),
            sbiw(24, 1),
            brne(-2),
            WDR,
        ]);
        fed += 4 * u64::from(rounds);
    }
    main.extend(words![ldi(16, 0x01), out(SMCR, 16), SEI, SLEEP, rjmp(-2)]);
    let what = format!(
        "WDTCSR {:#04x}, started over {feeds} times in {fed} cycles",
        mode | rate
    );
    // simavr 1.6 takes WDIE down after every interrupt, where the chip only
    // does with WDE up, as its one warning. So without WDE the handler puts
    // it back, and starts the watchdog over, which simavr does then.
    let again = words![ldi(17, 0x40), sts(WDTCSR, 17), WDR];
    let body = if mode == 0x40 { &again[..] } else { &[] };
    (
        handled(random.rig, main, PORTD, body),
        fed + period * 7 / 2,
        what,
    )
}

/// The watchdog against simavr: it takes as long, `wdr` starts it over, it
/// interrupts from the same vector, it warns once and then resets, the
/// program starts again from the top with every pin let go, and `MCUSR`
/// says the watchdog did it.
///
/// Each change as long after the one before it, within twelve cycles: the
/// ten of an interrupt, as in [`pins_interrupt_as_in_simavr`], and the two
/// simavr 1.6 takes to reset, at the end of the instruction after the one
/// the time ran out in.
///
/// Left out, and so checked against the datasheet alone: `WDIE` staying up
/// after an interrupt with `WDE` down, where simavr takes it down always;
/// the rate changed under a running watchdog with no `wdr` after it, where
/// simavr goes on with the time-out it had; `WDIF` taken down by writing a
/// one to it, which simavr does not do; and `WDCE` going down four cycles
/// later, which this never waits for.
///
/// [`pins_interrupt_as_in_simavr`]: super::pins_interrupt_as_in_simavr
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_watchdog_bites_when_it_does_in_simavr() {
    on_each(watchdog_bites);
}

fn watchdog_bites(rig: Rig) {
    let (mut compared, mut worst) = (0, 0);
    for seed in 1..=90 {
        let mut random = rig.random(0x1f83_d9ab_fb41_bd6b ^ seed);
        let (program, length, what) = watched(&mut random);
        let scenario = Scenario {
            length: cycles(length),
            inputs: Vec::new(),
        };
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        assert_eq!(story(rig, &ours), story(rig, &theirs), "{what}");
        worst = worst.max(paced(&ours, &theirs, |_| 12, &what));
        compared += ours.len();
    }
    assert!(compared > 90 * 8, "only {compared} changes compared");
    agreed(rig, "watchdog", "the watchdog", 90, compared, worst);
}

/// What the converter of a chip measures, as `MUX` has it.
struct Analog {
    /// Each input that has a pin, by the number that picks it, `MUX5` the
    /// highest of its bits.
    pins: Vec<(u16, PinId)>,
    /// The 1.1 V and the ground.
    own: [u16; 2],
    /// The references but for `AREF`, as `REFS` has them.
    scales: &'static [u16],
}

impl Analog {
    fn of(rig: Rig) -> Self {
        if !rig.is_mega() {
            return Self {
                pins: (0..6)
                    .map(|n| (n, pc(n)))
                    .chain([(6, ADC6), (7, ADC7)])
                    .collect(),
                own: [14, 15],
                scales: &[1, 3],
            };
        }
        let input = |n: u16| {
            let port = if n < 8 { 'F' } else { 'K' };
            let pin = Atmega2560::pin(port, n % 8).unwrap();
            ((n % 8) | ((n / 8) << 5), pin)
        };
        Self {
            pins: (0..16).map(input).collect(),
            own: [30, 31],
            scales: &[1, 2, 3],
        }
    }
}

/// Voltages on every analog input, half of them below the 1.1 V of the chip, and a
/// program that measures one input after the other, against the supply or
/// against a voltage of the chip, at any rate.
fn measured(random: &mut Random) -> (Vec<u16>, Scenario, String) {
    let analog = Analog::of(random.rig);
    // The odd ones under the 1.1 V, or the 2.56 V.
    let on_pins: Vec<u16> = (0..analog.pins.len())
        .map(|n| random.below([5_001, 1_101, 5_001, 2_561][n % 4]))
        .collect();
    let inputs = analog.pins.iter().zip(&on_pins);
    let inputs = inputs.map(|((_, pin), on_pin)| volts(0, *pin, *on_pin));
    let mut main = words![ldi(16, 0xff), out(DDRB, 16), out(DDRD, 16), ldi(19, 0x80)];
    let mut what = vec![format!("{on_pins:?} mV on the inputs")];
    let mut length = 500;
    for _ in 0..8 {
        // The pins, the 1.1 V, and the ground.
        let numbers = analog.pins.iter().map(|(number, _)| *number);
        let numbers: Vec<u16> = numbers.chain(analog.own).collect();
        let input = numbers[usize::from(random.below(numbers.len().try_into().unwrap()))];
        let reference =
            analog.scales[usize::from(random.below(analog.scales.len().try_into().unwrap()))];
        let rate = random.below(8);
        main.extend(words![
            // Between two numbers, so that each is a change on the pins.
            out(PORTB, 19),
            ldi(16, input >> 5 << 3),
            sts(ADCSRB, 16),
            ldi(16, reference << 6 | input & 0x1f),
            sts(ADMUX, 16),
            ldi(16, 0xc0 | rate),
            sts(ADCSRA, 16),
            lds(17, ADCSRA),
            sbrc(17, 6),
            rjmp(-4),
            lds(17, ADCL),
            lds(18, ADCH),
            out(PORTD, 17),
            out(PORTB, 18),
        ]);
        let over = 1 << rate.max(1);
        what.push(format!("input {input} against {reference} over {over}"));
        length += 26 * over + 50;
    }
    main.push(rjmp(-1));
    let scenario = Scenario {
        length: cycles(length),
        inputs: inputs.collect(),
    };
    (main, scenario, what.join(", "))
}

/// The numbers a program was shown, each with the cycle it was shown in:
/// port B goes from the mark between two of them to the high bits of one.
fn numbers(rig: Rig, trace: &Trace) -> Vec<(u64, u16)> {
    let states = states(rig, trace);
    let shown = states.windows(2).filter(|pair| {
        let (before, after) = (pair[0].1, pair[1].1);
        before[0] == 0x80 && after[0] != 0x80
    });
    shown
        .map(|pair| {
            let (at, [high, _, low]) = pair[1];
            (at, u16::from(high) << 8 | u16::from(low))
        })
        .collect()
}

/// One conversion after the other against simavr, each started by the
/// program: the same number, give or take one, from any input, against the
/// supply and against those of the chip, and ready as long after the one before it,
/// give or take five cycles, which is one round of the loop that waits, and a
/// clock of the converter, up to 128 cycles: on the chip a conversion waits for
/// an edge of that clock, and in simavr 1.6 it does not (23.4).
///
/// Give or take one, because simavr 1.6 has the supply at 1023 where the
/// chip has it at 1024 (datasheet, "ADC Conversion Result").
///
/// Left out, and so checked against the datasheet alone: `AREF` with nothing
/// on it, which simavr takes for 3.3 V; and when the voltage is taken, simavr
/// looking at the pin only when the number is read.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_converter_measures_what_simavr_measures() {
    on_each(measures);
}

fn measures(rig: Rig) {
    let (mut compared, mut worst) = (0, 0);
    for seed in 1..=200 {
        let mut random = rig.random(0x6a09_e667_f3bc_c908 ^ seed);
        let (program, scenario, what) = measured(&mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        let (ours, theirs) = (numbers(rig, &ours), numbers(rig, &theirs));
        assert_eq!(ours.len(), 8, "{ours:?}, {what}");
        assert_eq!(theirs.len(), 8, "{theirs:?}, {what}");
        let mut last = (0, 0);
        for (ours, theirs) in ours.iter().zip(&theirs) {
            let apart = (ours.0 - last.0).abs_diff(theirs.0 - last.1);
            assert!(
                ours.1.abs_diff(theirs.1) <= 1 && apart <= 5 + 128,
                "{ours:?} and {theirs:?}, {what}"
            );
            (last, worst) = ((ours.0, theirs.0), worst.max(apart));
        }
        compared += ours.len();
    }
    assert_eq!(compared, 200 * 8);
    let name = "the numbers of the converter, to one step";
    agreed(rig, "converter", name, 200, compared, worst);
}

/// The converter running free on one input, the program asleep but for an
/// interrupt at the end of each conversion, which shows the number.
fn running_free(random: &mut Random) -> (Vec<u16>, Scenario, String) {
    let analog = Analog::of(random.rig);
    let count = analog.pins.len().try_into().unwrap();
    let (input, pin) = analog.pins[usize::from(random.below(count))];
    let rate = 3 + random.below(5);
    // A voltage both make the same eight bits of: simavr 1.6 has the supply
    // at 1023, where the chip has it at 1024.
    let on_pin = loop {
        let on_pin = random.below(5_001);
        let exact = u32::from(on_pin) * 1_024 / 5_000;
        if exact.min(1_023) >> 2 == (u32::from(on_pin) * 1_023 / 5_000) >> 2 {
            break on_pin;
        }
    };
    let main = words![
        ldi(16, 0xff),
        out(DDRB, 16),
        out(DDRD, 16),
        ldi(16, 0x60 | input & 0x1f),
        sts(ADMUX, 16),
        ldi(16, input >> 5 << 3),
        sts(ADCSRB, 16),
        ldi(16, 0x01),
        out(SMCR, 16),
        SEI,
        ldi(16, 0xe8 | rate),
        sts(ADCSRA, 16),
        SLEEP,
        rjmp(-2),
    ];
    let scenario = Scenario {
        length: cycles((25 + 30 * 13) * (1 << rate) + 300),
        inputs: vec![volts(0, pin, on_pin)],
    };
    let what = format!("{on_pin} mV on input {input}, the clock over {}", 1 << rate);
    let shows = words![lds(17, ADCH), out(PORTD, 17)];
    (handled(random.rig, main, PORTB, &shows), scenario, what)
}

/// The converter running free against simavr: the first conversion takes 25
/// cycles of its clock and each of the others 13, one after the other with
/// no one starting them, each interrupts from the same vector, and the
/// number is the same.
///
/// The first interrupt within ten cycles, as [`pins_interrupt_as_in_simavr`]
/// says, and each of the others as long after the one before it, give or
/// take two cycles: simavr 1.6 starts the next conversion a cycle late,
/// from where it woke.
///
/// Left out: a flag of a timer starting each conversion, which simavr 1.6
/// does not have.
///
/// [`pins_interrupt_as_in_simavr`]: super::pins_interrupt_as_in_simavr
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_converter_runs_free_at_the_pace_of_simavr() {
    on_each(runs_free);
}

fn runs_free(rig: Rig) {
    let (mut compared, mut worst) = (0, 0);
    for seed in 1..=120 {
        let mut random = rig.random(0xbb67_ae85_84ca_a73b ^ seed);
        let (program, scenario, what) = running_free(&mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        assert_eq!(story(rig, &ours), story(rig, &theirs), "{what}");
        // Two ports made outputs, then the first interrupt.
        let slack = |n| if n == 2 { 10 } else { 2 };
        worst = worst.max(paced(&ours, &theirs, slack, &what));
        compared += ours.len();
    }
    assert!(compared > 120 * 30, "only {compared} changes compared");
    let name = "the converter one number after the other";
    agreed(rig, "converter-free", name, 120, compared, worst);
}

/// A program asleep in any of the six ways, woken by the watchdog or not,
/// and then by the pins of port D it was told to mind.
///
/// On the larger chip, of port B: of its three groups of pins simavr 1.6 has
/// the first alone.
fn slept(random: &mut Random) -> (Vec<u16>, Scenario, String) {
    let (group, minds, port, shows) = if random.rig.is_mega() {
        (1, PCMSK0, B, D)
    } else {
        (4, PCMSK2, D, B)
    };
    let mode = [0, 1, 2, 3, 6, 7][usize::from(random.below(6))];
    let minded = 1 + random.below(255);
    let barks = random.below(2) == 1;
    let mut main = words![ldi(16, 0xff), out(Rig::ddr(shows), 16), out(DDRC, 16)];
    if barks {
        main.extend(words![
            ldi(16, 0x18),
            sts(WDTCSR, 16),
            ldi(16, 0x40),
            sts(WDTCSR, 16),
        ]);
    }
    main.extend(words![
        ldi(16, minded),
        sts(minds, 16),
        ldi(16, group),
        sts(PCICR, 16),
        // Whatever the pins did up to here does not count.
        ldi(16, 7),
        out(PCIFR, 16),
        ldi(16, mode << 1 | 1),
        out(SMCR, 16),
        SEI,
        SLEEP,
        rjmp(-2),
    ]);
    let mut levels: Vec<bool> = (0..8).map(|_| random.below(2) == 1).collect();
    let rig = random.rig;
    let on_port = |bit| rig.pin(port, bit).unwrap();
    let level = |pin: u16, high: bool| volts(0, on_port(pin), if high { 5_000 } else { 0 }).1;
    let mut inputs: Vec<(Time, Input)> = (0..8)
        .map(|pin| (Time::ZERO, level(pin, levels[usize::from(pin)])))
        .collect();
    // The crystal takes 16 384 cycles to start, where it stops. So a pin
    // moves when the one before has been served, and none before the
    // watchdog has asked, 256 000 cycles in.
    let mut cycle = if barks { 280_000 } else { 0 };
    for _ in 0..30 {
        cycle += 20_000 + u64::from(random.below(20_000));
        let pin = random.below(8);
        let high = &mut levels[usize::from(pin)];
        *high = !*high;
        let at = Time::from_ps(cycle * CYCLE + u64::from(random.below(62_500)));
        inputs.push((at, level(pin, *high)));
    }
    let scenario = Scenario {
        length: cycles(cycle + 20_000),
        inputs,
    };
    let what = format!(
        "SM {mode}, the pins {minded:#010b} minded, the watchdog {}",
        if barks { "asking" } else { "off" }
    );
    // The watchdog asks once: simavr 1.6 takes WDIE down after an interrupt,
    // and here the handler does.
    let once = words![ldi(17, 0x00), sts(WDTCSR, 17)];
    let program = handled(random.rig, main, Rig::ddr(shows) + 1, &once);
    (program, scenario, what)
}

/// Every sleep against simavr, woken by what wakes them all: a pin that
/// changes, and the watchdog. The same interrupts, from the same vectors,
/// in the same order.
///
/// No times, and nothing of what does not wake a sleep: simavr 1.6 does not
/// read `SMCR`, and to it every sleep is the idle one. That an edge of INT0
/// or a timer leaves the deep ones asleep, and that the crystal takes 16 384
/// cycles to start, is checked against the datasheet alone.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn what_wakes_every_sleep_wakes_it_in_simavr() {
    on_each(wakes);
}

fn wakes(rig: Rig) {
    let mut compared = 0;
    for seed in 1..=120 {
        let mut random = rig.random(0xa54f_f53a_5f1d_36f1 ^ seed);
        let (program, scenario, what) = slept(&mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        let (ours, theirs) = (story(rig, &ours), story(rig, &theirs));
        assert_eq!(ours, theirs, "{what}");
        compared += ours.len();
    }
    assert!(compared > 120 * 10, "only {compared} changes compared");
    let name = "what wakes each sleep, not the time";
    agreed(rig, "sleeps", name, 120, compared, 0);
}

/// The comparator told to interrupt at a rise, a fall or any change of its
/// output, with the 1.1 V of the chip in the place of AIN0 or not, and an
/// input of the converter in the place of AIN1 or not, while the voltages
/// move. And the cycles to look at the pins in: just before each move.
fn compared(random: &mut Random) -> (Vec<u16>, Scenario, Vec<u64>, String) {
    let sense = [0, 2, 3][usize::from(random.below(3))];
    let bandgap = random.below(2);
    let lent = (random.below(2) == 1).then(|| random.below(6));
    let mut main = words![ldi(16, 0xff), out(DDRB, 16), ldi(16, 0x20), out(DDRD, 16)];
    if let Some(input) = lent {
        main.extend(words![
            ldi(16, input),
            sts(ADMUX, 16),
            ldi(16, 0x40),
            sts(ADCSRB, 16),
        ]);
    }
    main.extend(words![
        ldi(16, bandgap << 6 | sense),
        out(ACSR, 16),
        vec![NOP; 8],
        // What it made of the first voltages does not count. And ACO is
        // written back as it was read: the chip does not mind, and simavr
        // 1.6 would take the bit written for the output, and then tell of
        // a change that never was.
        inp(17, ACSR),
        andi(17, 0x20),
        ldi(16, bandgap << 6 | 0x18 | sense),
        add(16, 17),
        out(ACSR, 16),
        ldi(16, 0x01),
        out(SMCR, 16),
        SEI,
        SLEEP,
        rjmp(-2),
    ]);
    let negative = lent.map_or(pd(7), pc);
    // Never the 1.1 V itself, nor twice the same: which is the higher of
    // two that are equal, no one says.
    let some = |random: &mut Random| 1 + 2 * random.below(2_500);
    let mut on_pins = [some(random) - 1, some(random)];
    let mut inputs = vec![volts(0, pd(6), on_pins[0]), volts(0, negative, on_pins[1])];
    let (mut cycle, mut looks) = (200, Vec::new());
    for _ in 0..40 {
        cycle += 200 + u64::from(random.below(800));
        looks.push(cycle - 2);
        let side = usize::from(random.below(2));
        on_pins[side] = some(random) - 1 + u16::try_from(side).unwrap();
        let pin = [pd(6), negative][side];
        inputs.push(volts(cycle, pin, on_pins[side]));
    }
    looks.push(cycle + 198);
    let scenario = Scenario {
        length: cycles(cycle + 200),
        inputs,
    };
    let what = format!("ACIS {sense}, ACBG {bandgap}, in the place of AIN1 {lent:?}");
    let shows = words![inp(17, ACSR), andi(17, 0x20), out(PORTD, 17)];
    (
        handled(random.rig, main, PORTB, &shows),
        scenario,
        looks,
        what,
    )
}

/// The comparator against simavr: its output follows the two voltages, it
/// interrupts at the changes it was asked for and at no other, as often,
/// with the 1.1 V in the place of AIN0 and an input of the converter in the
/// place of AIN1.
///
/// On the smaller chip alone: simavr 1.6 has none on the other.
///
/// Looked at before each move of a voltage, not cycle by cycle: the output
/// of the chip follows two cycles later, and simavr 1.6 has it one.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_comparator_compares_as_in_simavr() {
    let rig = UNO;
    let mut interrupts = 0;
    for seed in 1..=200 {
        let mut random = rig.random(0x510e_527f_ade6_82d1 ^ seed);
        let (program, scenario, looks, what) = compared(&mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        let (ours, theirs) = (seen_at(rig, &ours, &looks), seen_at(rig, &theirs, &looks));
        assert_eq!(ours, theirs, "{what}");
        interrupts += u32::from(ours.last().unwrap()[0]);
    }
    assert!(
        interrupts > 200 * 4,
        "only {interrupts} interrupts compared"
    );
    let name = "the interrupts of the comparator, not the time";
    agreed(
        rig,
        "comparator",
        name,
        200,
        interrupts.try_into().unwrap(),
        0,
    );
}

/// A timer counting the rises or the falls of its pin, from a few counts short
/// of going around, with a program that shows the count all the time and is
/// interrupted when it goes around. And the cycles to look at the pins in: just
/// before each edge.
fn counted(random: &mut Random) -> (Vec<u16>, Scenario, Vec<u64>, String) {
    let (timers, is_mega) = (random.rig.timers(), random.rig.is_mega());
    // simavr 1.6 gives timer 1 of the larger chip no pin to count.
    let has_pin = |timer: &&Timer| timer.clock.is_some() && !(is_mega && timer.n == 1);
    let timers: Vec<_> = timers.iter().filter(has_pin).collect();
    let timer = timers[usize::from(random.below(timers.len().try_into().unwrap()))];
    let (control, count) = (timer.at + 1, timer.count());
    let select = 6 + random.below(2);
    // Never the top itself, which simavr 1.6 takes for zero.
    let short = 1 + random.below(8);
    let mut main = words![
        ldi(16, 0xff),
        out(DDRB, 16),
        out(DDRC, 16),
        ldi(16, 0x0f),
        out(DDRD, 16),
        ldi(16, 0xff - short),
    ];
    main.extend(if timer.wide {
        words![
            ldi(17, select),
            sts(control, 17),
            ldi(17, 0xff),
            sts(count + 1, 17),
            sts(count, 16),
            ldi(16, 0x01),
            sts(timer.mask(), 16),
            SEI,
            lds(17, count),
            lds(18, count + 1),
            out(PORTB, 17),
            rjmp(-6),
        ]
    } else {
        // The count after the clock: simavr 1.6 starts a timer from zero,
        // whatever was written to it while it stood.
        words![
            ldi(17, select),
            sts(control, 17),
            sts(count, 16),
            ldi(16, 0x01),
            sts(timer.mask(), 16),
            SEI,
            lds(17, count),
            out(PORTB, 17),
            rjmp(-4),
        ]
    });
    let (port, bit) = timer.clock.unwrap();
    let pin = random.rig.pin(port, bit).unwrap();
    let mut high = random.below(2) == 1;
    let mut inputs = vec![volts(0, pin, if high { 5_000 } else { 0 })];
    let (mut cycle, mut looks) = (300, Vec::new());
    for _ in 0..40 {
        cycle += 100 + u64::from(random.below(400));
        looks.push(cycle - 2);
        high = !high;
        let at = Time::from_ps(cycle * CYCLE + u64::from(random.below(62_500)));
        inputs.push((at, volts(0, pin, if high { 5_000 } else { 0 }).1));
    }
    looks.push(cycle + 98);
    let scenario = Scenario {
        length: cycles(cycle + 100),
        inputs,
    };
    let what = format!(
        "timer {} counting the {} of its pin, {short} short of going around",
        timer.n,
        if select == 7 { "rises" } else { "falls" }
    );
    (handled(random.rig, main, PORTD, &[]), scenario, looks, what)
}

/// A timer counting its pin against simavr: one count for each rise, or for
/// each fall, and an interrupt when it goes around, from the same vector.
///
/// Looked at before each edge, not cycle by cycle: the chip counts an edge
/// three cycles after it, and simavr 1.6 at once.
///
/// Left out, and so checked against the datasheet alone: a match of such a
/// timer, which simavr tells of a count late, and with it the count going
/// back to zero at a match, and the pins a match turns over; and timer 1 of the
/// larger chip.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn a_timer_counts_its_pin_as_in_simavr() {
    on_each(counts);
}

fn counts(rig: Rig) {
    let mut interrupts = 0;
    for seed in 1..=200 {
        let mut random = rig.random(0x9b05_688c_2b3e_6c1f ^ seed);
        let (program, scenario, looks, what) = counted(&mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        let (ours, theirs) = (seen_at(rig, &ours, &looks), seen_at(rig, &theirs, &looks));
        assert_eq!(ours, theirs, "{what}");
        interrupts += u32::from(ours.last().unwrap()[2] & 0x0f);
    }
    assert!(interrupts > 150, "only {interrupts} interrupts compared");
    let name = "the interrupts of a timer counting its pin, not the time";
    agreed(rig, "counted", name, 200, interrupts.try_into().unwrap(), 0);
}
