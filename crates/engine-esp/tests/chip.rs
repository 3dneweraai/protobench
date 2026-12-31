//! The chip as a whole: it starts from its ROM, and how a run is cut, put away
//! and taken up again changes nothing in it.

use protobench_contracts::{Drive, Engine, Input, Output, PinId, Span, Time, Volt};
use protobench_engine_esp::Esp32c3;

/// The serial port of the ROM, and its speed.
const SENDS: PinId = PinId(21);
const BIT: u64 = 1_000_000_000_000 / 115_200;

fn ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

type Moves = Vec<(Time, PinId, Drive)>;

/// Runs to `end` in steps of `step`, on a board where each pin is on nothing
/// but itself.
fn run(chip: &mut Esp32c3, end: Time, step: Span) -> Moves {
    let (mut moves, mut out) = (Vec::new(), Vec::new());
    while chip.now() < end {
        let deadline = end.min(chip.now() + step);
        chip.advance(deadline, &mut out).unwrap();
        for output in out.drain(..) {
            let Output::Drive { pin, drive } = output else {
                panic!("it only drives pins");
            };
            moves.push((chip.now(), pin, drive));
            let voltage = match drive {
                Drive::Source { voltage, .. } => Some(voltage),
                Drive::HighZ => None,
            };
            let now = chip.now();
            chip.apply(now, Input::Pin { pin, voltage }).unwrap();
        }
    }
    moves
}

/// What a computer reads on the serial port.
fn text(moves: &Moves) -> String {
    let edges: Vec<(u64, bool)> = moves
        .iter()
        .filter(|(_, pin, _)| *pin == SENDS)
        .map(|(at, _, drive)| {
            let is_up = !matches!(drive, Drive::Source { voltage, .. } if voltage.0 < 1.6);
            (at.as_ps(), is_up)
        })
        .collect();
    let level = |at: u64| {
        let next = edges.partition_point(|edge| edge.0 <= at);
        next == 0 || edges[next - 1].1
    };
    let (mut bytes, mut free) = (Vec::new(), 0);
    for (at, is_up) in &edges {
        if *is_up || *at < free {
            continue;
        }
        bytes.push((0..8).fold(0, |byte, n| {
            byte | u8::from(level(at + BIT * (3 + 2 * n) / 2)) << n
        }));
        free = at + BIT * 19 / 2;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn chip(flash: &[u8]) -> Esp32c3 {
    Esp32c3::new(Esp32c3::ROM, flash, Volt(3.3)).unwrap()
}

#[test]
fn with_nothing_in_its_flash_the_rom_says_so() {
    let mut chip = chip(&[]);
    let text = text(&run(&mut chip, ms(100), Span::from_ms(100)));
    assert!(
        text.starts_with("ESP-ROM:esp32c3-api1-20210207\r\n"),
        "{text}"
    );
    assert!(text.contains("rst:0x1 (POWERON),boot:0x8"), "{text}");
    assert!(text.contains("invalid header: 0xffffffff"), "{text}");
}

#[test]
fn how_a_run_is_cut_changes_nothing() {
    let whole = run(&mut chip(&[]), ms(30), Span::from_ms(30));
    assert!(whole.len() > 100);
    for step in [Span::from_ns(12_345), Span::from_us(777)] {
        assert_eq!(run(&mut chip(&[]), ms(30), step), whole);
    }
}

#[test]
fn it_goes_back_to_where_it_was_and_starts_again_as_the_first_time() {
    let mut chip = chip(&[]);
    let before = run(&mut chip, ms(20), Span::from_ms(1));
    let mut kept = Vec::new();
    chip.snapshot(&mut kept).unwrap();
    let after = run(&mut chip, ms(40), Span::from_ms(1));
    chip.rewind(&mut &kept[..]).unwrap();
    assert_eq!(chip.now(), ms(20));
    assert_eq!(run(&mut chip, ms(40), Span::from_ms(1)), after);
    chip.reset();
    assert_eq!(run(&mut chip, ms(20), Span::from_ms(1)), before);
}
