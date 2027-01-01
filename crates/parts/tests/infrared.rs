//! The receiver of infrared light, by what comes out of it.

use protobench_contracts::{Drive, Engine, Input, Output, PinId, Span, Stop, Time, Volt};
use protobench_parts::{Eye, Remote};

/// A receiver that is fed, and when its output changed, in microseconds, and
/// whether it is high from then on.
struct Table {
    eye: Eye,
    remote: Remote,
    changes: Vec<(f64, bool)>,
}

fn feeds(volts: f64) -> Input {
    let voltage = Some(Volt(volts));
    let pin: PinId = Eye::VCC;
    Input::Pin { pin, voltage }
}

impl Table {
    fn new() -> Self {
        let remote = Remote::default();
        let mut eye = Eye::new(remote.clone());
        eye.apply(Time::ZERO, feeds(5.0)).unwrap();
        let changes = Vec::new();
        let mut table = Self {
            eye,
            remote,
            changes,
        };
        table.run(1);
        assert_eq!(table.changes, [(0.0, true)]);
        table.changes.clear();
        table
    }

    fn run(&mut self, ms: u64) {
        let until = self.eye.now() + Span::from_ms(ms);
        let mut out = Vec::new();
        while self.eye.advance(until, &mut out).unwrap() != Stop::Deadline {
            let at = (self.eye.now() - Time::ZERO).as_secs_f64() * 1e6;
            for output in out.drain(..) {
                let Output::Drive {
                    drive: Drive::Source { voltage, .. },
                    ..
                } = output
                else {
                    continue;
                };
                self.changes.push((at, voltage.0 > 2.5));
            }
        }
    }

    /// How long each level lasted, the light first, until the last flash.
    fn lasted(&self) -> Vec<f64> {
        let ends = self.changes.iter().skip(1);
        let pairs = self.changes.iter().zip(ends);
        pairs.map(|(from, to)| to.0 - from.0).collect()
    }
}

/// The word a sketch gets, as the datasheet of the code tells to read it.
fn word(lasted: &[f64]) -> u32 {
    assert_eq!(lasted[..2], [9_000.0, 4_500.0]);
    let bits = lasted[2..].as_chunks::<2>().0;
    assert_eq!(bits.len(), 32);
    bits.iter().rev().fold(0, |word, [flash, dark]| {
        assert!((flash - 562.5).abs() < 0.1, "{flash}");
        assert!((dark - 562.5).abs() < 0.1 || (dark - 1_687.5).abs() < 0.1);
        word << 1 | u32::from(*dark > 1_000.0)
    })
}

#[test]
fn a_button_is_one_word_and_then_still_while_it_is_held() {
    let mut table = Table::new();
    table.remote.press(0x45);
    assert_eq!(table.remote.held(), Some(0x45));
    table.run(100);
    // Its address and what undoes it, the button and what undoes it.
    assert_eq!(word(&table.lasted()[..66]), 0xba45_ff00);
    let began = table.changes[0].0;
    table.run(150);
    table.remote.release();
    assert_eq!(table.remote.held(), None);
    table.run(500);
    let still = table.changes[68..].iter().map(|(at, _)| at - began);
    let still: Vec<f64> = still.collect();
    let one = [0.0, 9_000.0, 11_250.0, 11_812.5];
    let told: Vec<f64> = [108_000.0, 216_000.0]
        .into_iter()
        .flat_map(|from| one.map(|at| at + from))
        .collect();
    assert_eq!(still.len(), told.len());
    let near = still.iter().zip(&told).all(|(a, b)| (a - b).abs() < 0.1);
    assert!(near, "{still:?}");
}

#[test]
fn one_that_is_only_touched_is_sent_once_and_another_after_it() {
    let mut table = Table::new();
    let [(_, one), (_, two), ..] = Remote::BUTTONS;
    table.remote.press(one);
    table.remote.release();
    table.run(50);
    // In the middle of the first word: it waits for its turn.
    table.remote.press(two);
    table.remote.release();
    table.run(500);
    assert_eq!(table.changes.len(), 2 * 68);
    let lasted = table.lasted();
    assert_eq!(word(&lasted[..66]).to_le_bytes()[2], one);
    assert_eq!(word(&lasted[68..68 + 66]).to_le_bytes()[2], two);
}

#[test]
fn every_button_sends_something_else() {
    let mut sent = Remote::BUTTONS.map(|(_, command)| command);
    sent.sort_unstable();
    assert!(sent.windows(2).all(|two| two[0] != two[1]));
}

#[test]
fn a_state_is_gone_back_to_exactly_in_the_middle_of_a_word() {
    let mut table = Table::new();
    table.remote.press(0x16);
    table.run(30);
    let mut kept = Vec::new();
    table.eye.snapshot(&mut kept).unwrap();
    table.changes.clear();
    table.run(300);
    let once = std::mem::take(&mut table.changes);
    table.remote.release();
    table.eye.rewind(&mut &kept[..]).unwrap();
    assert_eq!(table.remote.held(), Some(0x16));
    table.run(300);
    assert_eq!(table.changes, once);
}

/// What was pressed before the bench began again is not pressed in it.
#[test]
fn a_reset_forgets_what_was_pressed() {
    let mut table = Table::new();
    table.remote.press(0x16);
    table.remote.release();
    table.eye.reset();
    table.eye.apply(Time::ZERO, feeds(5.0)).unwrap();
    table.run(300);
    assert_eq!(table.changes.len(), 1);
}
