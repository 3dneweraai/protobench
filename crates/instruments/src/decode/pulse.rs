//! What is said by how long a line is high: the bits of a strip of lights, a
//! duty, and where a servo goes.

use super::{Fault, Item, Read, What, wire::Wire};

const NS: u64 = 1_000;

/// The line low for this long shows what a strip was sent.
const SHOWS: u64 = 50_000 * NS;
/// Between a 0, of 0.4 µs, and a 1, of 0.8 µs.
const HALF: u64 = 600 * NS;
/// How far from those a pulse may be, by the datasheet.
const SLACK: u64 = 150 * NS;

/// The color each light of a strip was sent.
pub(super) fn ws2812(wire: &Wire) -> Read {
    let mut items: Vec<Item> = Vec::new();
    // Where what is being sent begins, among the items and in time.
    let mut sent: Option<(usize, u64)> = None;
    let (mut word, mut count, mut began, mut last) = (0_u32, 0_u8, 0, 0);
    let mut stray = None;
    // What is left when the line rests is short of a light.
    let short = |count: u8, began, last| {
        let mut item = Item::new(began, last, What::Bits(count));
        item.fault = Some(Fault::Short {
            bits: count,
            of: 24,
        });
        (count > 0).then_some(item)
    };
    for (rose, fell) in wire.pulses(true) {
        if sent.is_some() && rose - last >= SHOWS {
            items.extend(short(std::mem::take(&mut count), began, last));
            sent = None;
        }
        let (_, start) = *sent.get_or_insert((items.len(), rose));
        let Some(fell) = fell else {
            let done = sent.map_or(items.len(), |(done, _)| done);
            return Read::open(items, done, start);
        };
        if count == 0 {
            (word, began, stray) = (0, rose, None);
        }
        let high = fell - rose;
        let near = |bit: u64| high.abs_diff(bit) <= SLACK;
        if stray.is_none() && !near(400 * NS) && !near(800 * NS) {
            stray = Some(Fault::Stray(high));
        }
        // The chip itself only tells a short pulse from a long one.
        word = word << 1 | u32::from(high > HALF);
        last = fell;
        count += 1;
        if count < 24 {
            continue;
        }
        count = 0;
        // Green comes first, then red, then blue.
        let [_, green, red, blue] = word.to_be_bytes();
        let mut item = Item::new(began, fell, What::Color([red, green, blue]));
        item.fault = stray.take();
        items.push(item);
    }
    if let Some((done, start)) = sent {
        if wire.until - last < SHOWS {
            return Read::open(items, done, start);
        }
        items.extend(short(count, began, last));
    }
    Read::whole(items, wire.until)
}

/// Each turn of a line that goes up and down, those alike as one.
pub(super) fn pwm(wire: &Wire) -> Read {
    let mut items = Vec::new();
    let mut before: Option<(u64, u64)> = None;
    for (rose, fell) in wire.pulses(true) {
        if let Some((from, down)) = before {
            let turns = What::Turns {
                count: 1,
                span: rose - from,
                high: down - from,
            };
            put(&mut items, Item::new(from, rose, turns));
        }
        let Some(fell) = fell else {
            return Read::whole(items, rose.saturating_sub(1));
        };
        before = Some((rose, fell));
    }
    // The last one goes on until it goes up again.
    let next = before.map_or(wire.until, |(rose, _)| rose);
    Read::whole(items, next.saturating_sub(1))
}

/// Each pulse for a servo, those alike as one.
pub(super) fn servo(wire: &Wire) -> Read {
    let mut items = Vec::new();
    for (rose, fell) in wire.pulses(true) {
        let Some(fell) = fell else {
            return Read::whole(items, rose.saturating_sub(1));
        };
        let high = fell - rose;
        let mut item = Item::new(rose, fell, What::Servo { count: 1, high });
        item.fault = What::angle(high).is_none().then_some(Fault::NoAngle(high));
        put(&mut items, item);
    }
    Read::whole(items, wire.until)
}

/// Puts one after the others, as more of the last when it is alike.
pub(super) fn put(items: &mut Vec<Item>, item: Item) {
    if !items.last_mut().is_some_and(|last| join(last, &item)) {
        items.push(item);
    }
}

/// Makes one of two that are alike, and says whether they were.
fn join(last: &mut Item, next: &Item) -> bool {
    // Within a hundredth: a program that times its own pulses is never the
    // same to the cycle.
    let near = |a: u64, b: u64| u128::from(a.abs_diff(b)) * 100 <= u128::from(a.max(b));
    match (&mut last.what, next.what) {
        (
            What::Turns { count, span, high },
            What::Turns {
                count: more,
                span: longer,
                high: higher,
            },
        ) => {
            let turn = |span: u64, count: u64| span / count.max(1);
            let (one, other) = (turn(*span, *count), turn(longer, more));
            let (up, over) = (turn(*high, *count), turn(higher, more));
            // How much it is high is told as a part of the turn.
            let is_alike = near(one, other) && up.abs_diff(over) <= one / 200;
            if !is_alike || next.from != last.to {
                return false;
            }
            *count += more;
            *span += longer;
            *high += higher;
        }
        (
            What::Servo { count, high },
            What::Servo {
                count: more,
                high: other,
            },
        ) => {
            // A quarter of a degree.
            if high.abs_diff(other) > 2_800 * NS || last.fault.is_some() != next.fault.is_some() {
                return false;
            }
            *count += more;
        }
        _ => return false,
    }
    last.to = next.to;
    true
}
