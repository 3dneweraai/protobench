//! The motion sensor, register by register, in a hand that tilts it.

use protobench_contracts::{EngineError, Span, Time};
use protobench_parts::{Device, Hand, Mpu6050, Own};

const SAMPLES: u8 = 0x3b;

fn ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

fn write(sensor: &mut Mpu6050, at: Time, bytes: &[u8]) -> Result<(), EngineError> {
    sensor.called(at, false).unwrap();
    for byte in bytes {
        assert!(sensor.take(at, *byte)?);
    }
    sensor.released(at).unwrap();
    Ok(())
}

fn read<const N: usize>(sensor: &mut Mpu6050, at: Time, register: u8) -> [u8; N] {
    write(sensor, at, &[register]).unwrap();
    sensor.called(at, true).unwrap();
    let bytes = [(); N].map(|()| sensor.give(at).unwrap());
    sensor.released(at).unwrap();
    bytes
}

/// The seven numbers: the force, how warm it is, and the turning.
fn samples(sensor: &mut Mpu6050, at: Time) -> [i16; 7] {
    let bytes: [u8; 14] = read(sensor, at, SAMPLES);
    std::array::from_fn(|n| i16::from_be_bytes([bytes[2 * n], bytes[2 * n + 1]]))
}

/// One that a sketch woke, with its filter on: a sample each millisecond.
fn awake(hand: &Hand) -> Mpu6050 {
    let mut sensor = Mpu6050::new(hand.clone());
    sensor.powered(Time::ZERO);
    write(&mut sensor, ms(0), &[0x6b, 0x00]).unwrap();
    write(&mut sensor, ms(0), &[0x1a, 0x03]).unwrap();
    sensor
}

/// What everybody forgets once.
#[test]
fn asleep_as_it_starts_it_says_zeros_until_it_is_woken() {
    let hand = Hand::default();
    hand.celsius.set(25.0);
    let mut sensor = Mpu6050::new(hand);
    sensor.powered(Time::ZERO);
    assert_eq!(read(&mut sensor, ms(50), 0x75), [0x68]);
    assert_eq!(read(&mut sensor, ms(50), 0x6b), [0x40]);
    assert_eq!(samples(&mut sensor, ms(50)), [0; 7]);
    assert_eq!(sensor.next(), None);
    write(&mut sensor, ms(50), &[0x6b, 0x00]).unwrap();
    assert_eq!(
        samples(&mut sensor, ms(60)),
        [0, 0, 16_384, -3_920, 0, 0, 0]
    );
    // Told to begin again, it sleeps again.
    write(&mut sensor, ms(60), &[0x6b, 0x80]).unwrap();
    assert_eq!(samples(&mut sensor, ms(70)), [0; 7]);
}

/// The two sums of every tutorial give the angle it is held at.
#[test]
fn it_feels_its_weight_where_it_is_tilted() {
    for [roll, pitch] in [[30.0, 0.0], [0.0, -20.0], [60.0, 45.0]] {
        let hand = Hand::default();
        hand.turns[0].set(roll);
        hand.turns[1].set(pitch);
        let mut sensor = awake(&hand);
        let [x, y, z, ..] = samples(&mut sensor, ms(5)).map(f64::from);
        let told = [libm::atan2(y, z), libm::atan2(-x, libm::hypot(y, z))].map(f64::to_degrees);
        assert!((told[0] - roll).abs() < 0.02, "{told:?}");
        assert!((told[1] - pitch).abs() < 0.02, "{told:?}");
    }
}

/// What a sketch adds up from the turning is the angle it ends at.
#[test]
fn it_turns_as_fast_as_a_hand_and_says_so_meanwhile() {
    let hand = Hand::default();
    let mut sensor = awake(&hand);
    assert_eq!(samples(&mut sensor, ms(10))[4..], [0; 3]);
    hand.turns[0].set(90.0);
    let mut angle = 0.0;
    for at in 11..=600 {
        let [.., x, y, z] = samples(&mut sensor, ms(at));
        assert_eq!((y, z), (0, 0));
        angle += f64::from(x) / 131.072 * 0.001;
        // Half way.
        if at == 260 {
            assert!((sensor.pose()[0] - 45.0).abs() < 0.2);
            assert!((f64::from(x) / 131.072 - Mpu6050::HAND).abs() < 0.1);
        }
    }
    assert!((angle - 90.0).abs() < 0.1, "{angle}");
    assert_eq!(samples(&mut sensor, ms(601))[4..], [0; 3]);
    // Turned on a table while it is on its side, it is another axis that
    // feels it.
    hand.turns[2].set(90.0);
    let [.., x, y, z] = samples(&mut sensor, ms(700));
    assert_eq!((x, z), (0, 0));
    assert!((f64::from(y) / 131.072 - Mpu6050::HAND).abs() < 0.1);
}

#[test]
fn its_scales_are_what_it_is_told_and_have_an_end() {
    let hand = Hand::default();
    hand.pushes[0].set(3.0);
    let mut sensor = awake(&hand);
    assert_eq!(samples(&mut sensor, ms(5))[..3], [i16::MAX, 0, 16_384]);
    write(&mut sensor, ms(5), &[0x1c, 0x10]).unwrap();
    assert_eq!(samples(&mut sensor, ms(10))[..3], [12_288, 0, 4_096]);
    // What a sketch found it to be out by is added: here a tenth of a g.
    write(&mut sensor, ms(10), &[0x06, 0x01, 0x9a]).unwrap();
    assert_eq!(samples(&mut sensor, ms(15))[0], 12_698);
    // One that rests keeps the last it felt.
    write(&mut sensor, ms(15), &[0x6c, 0x20]).unwrap();
    hand.pushes[0].set(0.0);
    hand.pushes[1].set(1.0);
    assert_eq!(samples(&mut sensor, ms(20))[..2], [12_698, 4_096]);
}

/// As the example of its library that waits for a movement sets it up.
#[test]
fn it_tells_of_a_movement_until_it_is_read() {
    let hand = Hand::default();
    let mut sensor = awake(&hand);
    for told in [
        [0x1c, 0x04],
        [0x1f, 10],
        [0x20, 20],
        [0x37, 0x20],
        [0x38, 0x40],
    ] {
        write(&mut sensor, ms(0), &told).unwrap();
    }
    // It has to get used to its weight first.
    let run = |sensor: &mut Mpu6050, to: Time| {
        let mut rang = None;
        while let Some(at) = sensor.next().filter(|at| *at <= to) {
            sensor.wake(at);
            if sensor.own(at) == Own::High {
                rang.get_or_insert(at);
            }
        }
        rang
    };
    run(&mut sensor, ms(3_000));
    read::<1>(&mut sensor, ms(3_000), 0x3a);
    assert_eq!(run(&mut sensor, ms(4_000)), None);
    hand.pushes[2].set(0.1);
    // Twenty milliseconds of it.
    assert_eq!(run(&mut sensor, ms(4_100)), Some(ms(4_020)));
    hand.pushes[2].set(0.0);
    run(&mut sensor, ms(6_000));
    assert_eq!(sensor.own(ms(6_000)), Own::High);
    assert_ne!(read::<1>(&mut sensor, ms(6_000), 0x3a)[0] & 0x40, 0);
    assert_eq!(sensor.own(ms(6_000)), Own::Low);
}

#[test]
fn it_tells_of_each_sample_with_a_pulse() {
    let mut sensor = awake(&Hand::default());
    write(&mut sensor, ms(0), &[0x19, 9]).unwrap();
    write(&mut sensor, ms(0), &[0x38, 0x01]).unwrap();
    let mut moves = Vec::new();
    let mut before = sensor.own(ms(0));
    while let Some(at) = sensor.next().filter(|at| *at <= ms(35)) {
        sensor.wake(at);
        let own = sensor.own(at);
        if std::mem::replace(&mut before, own) != own {
            moves.push(((at - Time::ZERO).as_ps() / 1_000_000, own));
        }
    }
    let (up, down) = (Own::High, Own::Low);
    let told = [(10_000, up), (10_050, down), (20_000, up), (20_050, down)];
    assert_eq!(moves[..4], told);
    assert_eq!(moves.len(), 6);
}

#[test]
fn ad0_is_its_other_address() {
    let mut sensor = awake(&Hand::default());
    assert!(sensor.answers(0x68) && !sensor.answers(0x69));
    sensor.strapped(true);
    assert!(sensor.answers(0x69) && !sensor.answers(0x68));
    // It says the same of who it is.
    assert_eq!(read(&mut sensor, ms(1), 0x75), [0x68]);
}

#[test]
fn what_it_does_not_do_stops_the_bench_and_says_what() {
    for (told, what) in [
        ([0x6d, 0x10], "motion processor"),
        ([0x23, 0x78], "queue"),
        ([0x6a, 0x40], "queue"),
        ([0x1b, 0xe0], "test itself"),
        ([0x25, 0x1e], "master of a bus"),
    ] {
        let refused = write(&mut awake(&Hand::default()), ms(0), &told);
        assert!(
            matches!(&refused, Err(EngineError::Unsupported(why)) if why.contains(what)),
            "{refused:?}"
        );
    }
}

#[test]
fn a_state_is_gone_back_to_exactly() {
    let hand = Hand::default();
    hand.turns[1].set(40.0);
    let mut sensor = awake(&hand);
    hand.turns[1].set(-40.0);
    sensor.wake(ms(100));
    let mut kept = Vec::new();
    sensor.snapshot(&mut kept).unwrap();
    let once = samples(&mut sensor, ms(200));
    hand.turns[1].set(10.0);
    samples(&mut sensor, ms(900));
    sensor.rewind(&mut &kept[..]).unwrap();
    assert_eq!(samples(&mut sensor, ms(200)), once);
}
