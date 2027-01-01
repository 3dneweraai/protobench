//! The two clocks, byte by byte, as a master on their bus reads and sets them.

mod wires;

use protobench_contracts::{
    Drive, Engine, EngineError, Input, Output, PinId, Span, State, Stop, Time, Volt,
};
use protobench_parts::{Clock, ClockChip, ClockHand, Device, I2c, Moment};
use wires::Script;

const DS3231: ClockChip = ClockChip::Ds3231;
const DS1307: ClockChip = ClockChip::Ds1307;

/// Ten to midnight of a day that ends a February of 29 days.
const START: Moment = Moment {
    year: 2028,
    month: 2,
    day: 29,
    hour: 23,
    minute: 59,
    second: 50,
};

fn ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

fn powered(chip: ClockChip, start: Option<Moment>) -> Clock {
    let mut clock = Clock::new(chip, start);
    clock.powered(Time::ZERO);
    clock
}

fn write(clock: &mut Clock, at: Time, register: u8, bytes: &[u8]) -> Result<(), EngineError> {
    assert!(clock.answers(Clock::ADDRESS) && !clock.answers(0x57));
    clock.called(at, false).unwrap();
    assert!(clock.take(at, register)?);
    for byte in bytes {
        assert!(clock.take(at, *byte)?);
    }
    clock.released(at).unwrap();
    Ok(())
}

fn read<const N: usize>(clock: &mut Clock, at: Time, register: u8) -> [u8; N] {
    write(clock, at, register, &[]).unwrap();
    clock.called(at, true).unwrap();
    let bytes = [(); N].map(|()| clock.give(at).unwrap());
    clock.released(at).unwrap();
    bytes
}

#[test]
fn it_counts_through_midnight_and_the_end_of_a_leap_february() {
    let mut clock = powered(DS3231, Some(START));
    assert_eq!(START.weekday(), 2);
    let before = read(&mut clock, ms(9_999), 0);
    assert_eq!(before, [0x59, 0x59, 0x23, 2, 0x29, 0x02, 0x28]);
    let after = read(&mut clock, ms(10_000), 0);
    assert_eq!(after, [0x00, 0x00, 0x00, 3, 0x01, 0x03, 0x28]);
    // Looked at from outside it is the same, and looking changes nothing.
    let shown = clock.shows(ms(12_500));
    assert_eq!((shown.month, shown.day, shown.second), (3, 1, 2));
}

#[test]
fn a_day_has_its_day_of_the_week() {
    let day = |year, month, day| Moment {
        year,
        month,
        day,
        ..START
    };
    assert_eq!(day(2000, 1, 1).weekday(), 6);
    assert_eq!(day(2000, 3, 1).weekday(), 3);
    assert_eq!(day(2026, 12, 31).weekday(), 4);
    assert_eq!(day(2099, 12, 31).weekday(), 4);
    assert!(day(2028, 2, 29).is_real());
    assert!(!day(2027, 2, 29).is_real());
    assert!(!day(2027, 13, 1).is_real());
}

#[test]
fn what_is_set_is_what_it_goes_on_from_and_the_second_begins_there() {
    for chip in [DS3231, DS1307] {
        let mut clock = powered(chip, Some(START));
        let to = [0x30, 0x15, 0x08, 5, 0x17, 0x11, 0x26];
        write(&mut clock, ms(1_700), 0, &to).unwrap();
        assert_eq!(read(&mut clock, ms(2_699), 0), to);
        assert_eq!(
            read(&mut clock, ms(2_700), 0),
            [0x31, 0x15, 0x08, 5, 0x17, 0x11, 0x26]
        );
    }
}

/// A second that passes while it is read does not mix two times.
#[test]
fn a_time_is_read_as_it_was_when_the_master_called() {
    let mut clock = powered(DS3231, Some(START));
    write(&mut clock, ms(9_999), 0, &[]).unwrap();
    clock.called(ms(9_999), true).unwrap();
    let seconds = clock.give(ms(9_999)).unwrap();
    let minutes = clock.give(ms(10_001)).unwrap();
    assert_eq!((seconds, minutes), (0x59, 0x59));
}

#[test]
fn it_tells_the_hours_up_to_12_when_it_is_set_so() {
    let mut clock = powered(DS1307, Some(START));
    // 11 at night, and a second to midnight; then 12 of the morning is 0.
    write(&mut clock, ms(0), 0, &[0x59, 0x59, 0x40 | 0x20 | 0x11]).unwrap();
    let [.., hour] = read::<3>(&mut clock, ms(1_000), 0);
    assert_eq!(hour, 0x40 | 0x12);
    write(&mut clock, ms(1_000), 0, &[0x59, 0x59, 0x40 | 0x11]).unwrap();
    let [.., hour] = read::<3>(&mut clock, ms(2_000), 0);
    assert_eq!(hour, 0x40 | 0x20 | 0x12);
}

#[test]
fn with_its_battery_it_goes_on_and_without_it_forgets_and_says_so() {
    let mut clock = powered(DS3231, Some(START));
    let stopped = |clock: &mut Clock, at| read::<1>(clock, at, 0x0f)[0] & 0x80 != 0;
    assert!(!stopped(&mut clock, ms(0)));
    clock.unpowered(ms(1_000));
    clock.powered(ms(5_000));
    assert!(!stopped(&mut clock, ms(5_000)));
    assert_eq!(read(&mut clock, ms(5_000), 0), [0x55_u8]);

    clock.set_battery(false);
    clock.unpowered(ms(6_000));
    clock.powered(ms(9_000));
    assert!(stopped(&mut clock, ms(9_000)));
    // It counts from the first of January of 2000.
    assert_eq!(read(&mut clock, ms(11_000), 0), [2, 0, 0, 1, 1, 1, 0]);
    // Until a program says otherwise: it cannot raise the flag, only put it out.
    write(&mut clock, ms(11_000), 0x0f, &[0x00]).unwrap();
    assert!(!stopped(&mut clock, ms(11_000)));
    write(&mut clock, ms(11_000), 0x0f, &[0x80]).unwrap();
    assert!(!stopped(&mut clock, ms(11_000)));
}

#[test]
fn a_ds1307_never_set_stands_still_until_it_is_told_to_go() {
    let mut clock = powered(DS1307, None);
    assert_eq!(read(&mut clock, ms(5_000), 0), [0x80_u8]);
    assert!(!clock.is_running());
    write(&mut clock, ms(5_000), 0, &[0x00]).unwrap();
    assert_eq!(read(&mut clock, ms(8_000), 0), [0x03_u8]);
    // And its memory keeps what is written, around from its end.
    write(&mut clock, ms(8_000), 0x08, &[0xde, 0xad]).unwrap();
    assert_eq!(read(&mut clock, ms(8_000), 0x08), [0xde, 0xad]);
    let [_, seconds] = read(&mut clock, ms(8_000), 0x3f);
    assert_eq!(seconds, 0x03);
}

/// Of a DS3231: every minute, and at one time of one day.
#[test]
fn an_alarm_pulls_its_pin_until_its_flag_is_put_out() {
    let mut clock = powered(DS3231, Some(START));
    // The first at the fifth second, whatever the rest; its pin allowed.
    write(&mut clock, ms(0), 0x07, &[0x05, 0x80, 0x80, 0x80]).unwrap();
    write(&mut clock, ms(0), 0x0e, &[0b101]).unwrap();
    assert!(!clock.pulls(ms(0)));
    // It asks to be woken as each second begins.
    while let Some(at) = clock.next().filter(|at| *at <= ms(15_000)) {
        assert_eq!(clock.pulls(at), at > ms(15_000));
        clock.wake(at);
        assert_eq!(clock.pulls(at), at == ms(15_000), "{at:?}");
    }
    write(&mut clock, ms(15_100), 0x0f, &[0x00]).unwrap();
    assert!(!clock.pulls(ms(15_100)));
    assert_eq!(read::<1>(&mut clock, ms(16_000), 0x0f)[0] & 0b11, 0);

    // The second one goes by the minute: at 00:01 of a Wednesday, the third.
    write(&mut clock, ms(16_000), 0x0b, &[0x01, 0x00, 0x40 | 3]).unwrap();
    assert_eq!(read::<1>(&mut clock, ms(69_999), 0x0f)[0] & 0b10, 0);
    assert_eq!(read::<1>(&mut clock, ms(70_000), 0x0f)[0] & 0b10, 0b10);
}

#[test]
fn it_makes_a_square_wave_when_it_is_asked_for_one() {
    let mut clock = powered(DS3231, Some(START));
    let pulls = |clock: &Clock, us| clock.pulls(Time::ZERO + Span::from_us(us));
    write(&mut clock, ms(0), 0x0e, &[0x00]).unwrap();
    assert!(pulls(&clock, 499_999) && !pulls(&clock, 500_001) && pulls(&clock, 1_000_001));
    // 1,024 a second.
    write(&mut clock, ms(0), 0x0e, &[0x08]).unwrap();
    assert!(pulls(&clock, 480) && !pulls(&clock, 490) && pulls(&clock, 980));
    // A DS1307 holds its pin where it is told while it makes none.
    let mut clock = powered(DS1307, Some(START));
    for (control, low) in [(0x00, true), (0x80, false)] {
        write(&mut clock, ms(0), 0x07, &[control]).unwrap();
        assert_eq!(clock.pulls(ms(700)), low);
    }
}

/// When SQW moves, on a chip that is fed and told what a script says, and
/// whether it is pulled low.
fn moves(chip: ClockChip, script: &Script, until: Time) -> Vec<(Time, bool)> {
    type Bus = I2c<Clock>;
    let mut clock = Bus::new("clock", Clock::new(chip, Some(START)));
    let fed = |pin: PinId, volts| {
        let voltage = Some(Volt(volts));
        (Time::ZERO, Input::Pin { pin, voltage })
    };
    let mut inputs = vec![fed(Bus::VCC, 5.0), fed(Bus::SDA, 5.0), fed(Bus::SCL, 5.0)];
    inputs.extend(script.inputs(Bus::SDA, Bus::SCL));
    let inputs = inputs.into_iter().map(|(at, input)| (at, Some(input)));
    let mut moved = Vec::new();
    for (at, input) in inputs.chain([(until, None)]) {
        let mut out = Vec::new();
        while clock.advance(at, &mut out).unwrap() != Stop::Deadline {
            for output in out.drain(..) {
                match output {
                    Output::Drive { pin, drive } if pin == Bus::OWN => {
                        moved.push((clock.now(), drive != Drive::HighZ));
                    }
                    _ => {}
                }
            }
        }
        if let Some(input) = input {
            clock.apply(at, input).unwrap();
        }
    }
    moved
}

/// What a sketch counts with an interrupt.
#[test]
fn its_pin_moves_with_the_square_wave_and_with_the_alarm() {
    let mut script = Script::default();
    script.wait(Span::from_ms(10));
    script.write(Clock::ADDRESS, &[0x0e, 0x00]);
    let told = script.at;
    let moved = moves(DS3231, &script, ms(3_100));
    assert!(moved[0].1 && moved[0].0 < told, "{moved:?}");
    let sides = [(500, false), (1_000, true), (1_500, false), (2_000, true)];
    let sides = sides.map(|(at, low)| (ms(at), low));
    assert_eq!(moved[1..5], sides);
    assert_eq!(moved.len(), 7);

    // The flag of an alarm at 23:59:52, two seconds from the start.
    let mut script = Script::default();
    script.wait(Span::from_ms(10));
    script.write(Clock::ADDRESS, &[0x07, 0x52, 0x59, 0x23, 0x80]);
    script.write(Clock::ADDRESS, &[0x0e, 0x05]);
    script.wait(Span::from_ms(2_500));
    let before = script.at;
    script.write(Clock::ADDRESS, &[0x0f, 0x00]);
    let moved = moves(DS3231, &script, ms(4_000));
    assert_eq!(moved.len(), 2, "{moved:?}");
    assert_eq!(moved[0], (ms(2_000), true));
    assert!(!moved[1].1 && moved[1].0 > before);
}

#[test]
fn a_ds3231_tells_how_warm_it_is_when_it_looks() {
    let mut clock = powered(DS3231, Some(START));
    assert_eq!(read(&mut clock, ms(0), 0x11), [25, 0]);
    clock.set_celsius(-3.25);
    assert_eq!(read(&mut clock, ms(1_000), 0x11), [25, 0]);
    let cold = (-13_i16 << 6).to_be_bytes();
    assert_eq!(read(&mut clock, ms(64_000), 0x11), cold);
    // Told to, it looks at once, and says it is done.
    clock.set_celsius(31.5);
    write(&mut clock, ms(64_500), 0x0e, &[0x20 | 0x1c]).unwrap();
    assert_eq!(read(&mut clock, ms(64_500), 0x11), [31, 0x80]);
    assert_eq!(read(&mut clock, ms(64_500), 0x0e), [0x1c]);
}

/// The datasheet does not say what it does then, so nothing is made up.
#[test]
fn a_time_that_is_none_stops_the_run() {
    let mut clock = powered(DS3231, Some(START));
    for (register, byte) in [(0, 0x60), (1, 0x7a), (2, 0x24), (4, 0x00), (5, 0x13)] {
        let refused = write(&mut clock, ms(0), register, &[byte]);
        assert!(
            matches!(refused, Err(EngineError::Unsupported(_))),
            "{register}"
        );
    }
}

/// As `RTClib` does with a `DS1307`: none of the seven, and the next is the first.
#[test]
fn a_day_of_the_week_left_at_zero_is_counted_on_from_there() {
    let mut clock = powered(DS1307, Some(START));
    write(&mut clock, ms(0), 0, &[0x59, 0x59, 0x23, 0x00]).unwrap();
    assert_eq!(read::<4>(&mut clock, ms(500), 0), [0x59, 0x59, 0x23, 0x00]);
    assert_eq!(
        read::<4>(&mut clock, ms(1_500), 0),
        [0x00, 0x00, 0x00, 0x01]
    );
}

#[test]
fn a_state_is_gone_back_to_exactly() {
    let mut clock = powered(DS3231, Some(START));
    write(&mut clock, ms(700), 0x07, &[0x05, 0x80, 0x80, 0x80]).unwrap();
    let mut kept = Vec::new();
    clock.snapshot(&mut kept).unwrap();
    let once = read::<19>(&mut clock, ms(20_000), 0);
    let mut other = Clock::new(DS3231, None);
    other.rewind(&mut &kept[..]).unwrap();
    assert_eq!(read::<19>(&mut other, ms(20_000), 0), once);
    clock.reset();
    assert_eq!(clock.shows(ms(0)), START);
}

/// The time a hand sees on it, to the second.
fn shown(hand: &ClockHand) -> Option<Moment> {
    hand.shown().map(Moment::after)
}

#[test]
fn a_moment_is_its_seconds_since_2000_and_back() {
    for at in [0.0, 86_399.0, 852_107_400.0, 3_155_759_999.0] {
        let moment = Moment::after(at);
        assert!(moment.is_real());
        assert_eq!(moment.seconds().to_bits(), at.to_bits());
    }
    assert_eq!(Moment::after(START.seconds()), START);
    // Past its ends it is the nearest there is.
    assert_eq!(Moment::after(-5.0), Moment::after(0.0));
    assert_eq!(Moment::after(1e12).year, 2099);
}

#[test]
fn a_hand_sets_it_and_the_program_reads_that() {
    let hand = ClockHand::new(START.seconds(), true, 20.5);
    let mut clock = Clock::held(DS3231, hand.clone());
    clock.powered(Time::ZERO);
    assert_eq!(read(&mut clock, ms(100), 0x11), [20, 0x80]);
    assert_eq!(hand.asked().answered(), 1);
    // It shows the time by itself, with nobody asking.
    assert_eq!(clock.next(), Some(ms(1_000)));
    clock.wake(ms(1_000));
    assert_eq!(shown(&hand).unwrap().second, 51);

    let other = Moment { hour: 7, ..START };
    hand.set(other.seconds());
    assert_eq!(read(&mut clock, ms(1_300), 0), [0x50, 0x59, 0x07]);
    // The second begins as it is set.
    assert_eq!(read(&mut clock, ms(2_299), 0), [0x50]);
    assert_eq!(read(&mut clock, ms(2_300), 0), [0x51]);
    // To be told the same once more sets nothing.
    hand.set(other.seconds());
    assert_eq!(read(&mut clock, ms(2_400), 0), [0x51]);
}

/// With the board off it goes on by its battery, and with none it forgets.
#[test]
fn without_its_battery_it_forgets_as_the_power_goes() {
    let status = |clock: &mut Clock, at| read::<1>(clock, at, 0x0f)[0] & 0x80;
    for (out, forgot) in [(None, false), (Some(500), true), (Some(1_500), true)] {
        let hand = ClockHand::new(START.seconds(), true, 25.0);
        let mut clock = Clock::held(DS3231, hand.clone());
        clock.powered(Time::ZERO);
        assert_eq!(status(&mut clock, ms(10)), 0);
        if out == Some(500) {
            hand.set_battery(false);
            // For as long as the board feeds it, it goes on.
            assert_eq!(read(&mut clock, ms(900), 0), [0x50]);
        }
        clock.unpowered(ms(1_000));
        if out == Some(1_500) {
            // Out for no more than a moment, and in again.
            hand.set_battery(false);
            hand.set_battery(true);
        }
        clock.powered(ms(3_000));
        let second = read::<1>(&mut clock, ms(3_010), 0)[0];
        assert_eq!(second, if forgot { 0x00 } else { 0x53 });
        assert_eq!(status(&mut clock, ms(3_020)) != 0, forgot, "{out:?}");
    }
    // One that never had any was never set.
    let none = ClockHand::new(START.seconds(), false, 25.0);
    let mut clock = Clock::held(DS3231, none.clone());
    assert_eq!(shown(&none), None);
    clock.powered(Time::ZERO);
    assert_ne!(status(&mut clock, ms(10)), 0);
    // Set by a hand, it no longer says that it stopped.
    none.set(START.seconds() + 60.0);
    assert_eq!(status(&mut clock, ms(20)), 0);
}

#[test]
fn a_clock_goes_back_to_a_state_with_what_a_hand_did() {
    let hand = ClockHand::new(START.seconds(), true, 25.0);
    let mut clock = Clock::held(DS3231, hand.clone());
    clock.powered(Time::ZERO);
    clock.wake(ms(1_000));
    let mut of_hand = Vec::new();
    hand.save(&mut of_hand);
    let mut of_clock = Vec::new();
    clock.snapshot(&mut of_clock).unwrap();
    hand.set(0.0);
    assert_eq!(read(&mut clock, ms(1_200), 6), [0x00]);
    hand.clone().restore(&mut &of_hand[..]).unwrap();
    clock.rewind(&mut &of_clock[..]).unwrap();
    assert_eq!(read(&mut clock, ms(1_200), 6), [0x28]);
}
