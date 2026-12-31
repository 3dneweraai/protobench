//! What is said on a bus with a clock: I²C and SPI.

use super::{Fault, Item, Read, What, wire::Wire};

/// What is said on the two wires of I²C.
pub(super) fn i2c(sda: &Wire, scl: &Wire) -> Read {
    // At the same instant the clock comes down first, then the data moves,
    // then the clock goes up: that is how a device tells a bit from a start.
    let clock = scl.edges.iter().map(|&(at, up)| (at, u8::from(up) * 2, up));
    let data = sda.edges.iter().map(|&(at, up)| (at, 1, up));
    let mut edges: Vec<(u64, u8, bool)> = clock.chain(data).collect();
    edges.sort_unstable();
    let (mut high, mut level) = (scl.first, sda.first);
    let mut items: Vec<Item> = Vec::new();
    // The bits since the last whole byte; `None` while nobody has the bus.
    let mut bits: Option<(u16, u8)> = None;
    // When the first of them began, and what the byte they make will be.
    let (mut began, mut is_address, mut reads) = (0, false, false);
    // Where the talk that is going on begins, among the items and in time.
    let mut talk = (0, 0);
    for (at, line, up) in edges {
        if line != 1 {
            high = up;
            let Some((value, count)) = bits.as_mut().filter(|_| up) else {
                continue;
            };
            if *count == 0 {
                began = at;
            }
            *value = *value << 1 | u16::from(level);
            *count += 1;
            if *count < 9 {
                continue;
            }
            let ack = *value & 1 == 0;
            let [_, byte] = (*value >> 1).to_be_bytes();
            // Up to where the clock of the answer comes down again.
            let to = scl.next(false, at).unwrap_or(at);
            let item = if is_address {
                reads = byte & 1 == 1;
                let address = byte >> 1;
                let what = What::Address {
                    address,
                    read: reads,
                    ack,
                };
                let fault = (!ack).then_some(Fault::NoAnswer(address));
                Item {
                    fault,
                    ..Item::new(began, to, what)
                }
            } else {
                // Who reads says no to the last byte: that is how it ends.
                let fault = (!ack && !reads).then_some(Fault::Refused(byte));
                Item {
                    fault,
                    ..Item::new(began, to, What::Data { value: byte, ack })
                }
            };
            items.push(item);
            is_address = false;
            bits = Some((0, 0));
            continue;
        }
        level = up;
        if !high {
            continue;
        }
        // The data moved with the clock up: a start, or a stop.
        if let Some((_, count @ 2..)) = bits {
            // One bit is what the clock going up for this looked like.
            items.push(Item {
                fault: Some(Fault::Cut(count - 1)),
                ..Item::new(began, at, What::Bits(count - 1))
            });
        }
        let again = bits.is_some();
        if up {
            // The end of a talk that began before this was looked at is not
            // told.
            if again {
                items.push(Item::new(at, at, What::Stop));
            }
            bits = None;
            continue;
        }
        if !again {
            talk = (items.len(), at);
        }
        items.push(Item::new(at, at, What::Start { again }));
        (bits, is_address) = (Some((0, 0)), true);
    }
    if bits.is_some() {
        let (done, began) = talk;
        return Read::open(items, done, began);
    }
    Read::whole(items, sda.until)
}

/// The lines of an SPI bus.
#[derive(Debug, Clone, Copy)]
pub(super) struct Spi<'a> {
    pub(super) clock: &'a Wire,
    pub(super) data: [Option<&'a Wire>; 2],
    pub(super) select: Option<&'a Wire>,
    pub(super) mode: u8,
    pub(super) lowest_first: bool,
}

/// What is said on SPI, the two ways apart. With no line to select, a byte
/// begins after the clock rested for longer than a few bits.
pub(super) fn spi(bus: &Spi) -> Read {
    let rests_high = bus.mode & 2 != 0;
    let second = bus.mode & 1 != 0;
    let reads_up = rests_high == second;
    let ticks = bus.clock.edges.iter().filter(|(_, up)| *up == reads_up);
    let ticks: Vec<u64> = ticks.map(|(at, _)| *at).collect();
    let gap = |n: usize| Some(ticks.get(n)? - ticks.get(n.checked_sub(1)?)?);
    // Whether the clock rested before a tick: for much longer than before the
    // one on either side of it.
    let rested = |n: usize| {
        let around = [n.checked_sub(1).and_then(gap), gap(n + 1)];
        let near = around.into_iter().flatten().min();
        gap(n).is_some_and(|gap| near.is_some_and(|near| gap > near.saturating_mul(4)))
    };
    let mut items = Vec::new();
    let mut values = [0_u8; 2];
    let (mut count, mut began, mut last) = (0_u8, 0, 0);
    let cut = |items: &mut Vec<Item>, count: u8, from, to| {
        if count > 0 {
            items.push(Item {
                fault: Some(Fault::Cut(count)),
                ..Item::new(from, to, What::Bits(count))
            });
        }
    };
    for (n, &tick) in ticks.iter().enumerate() {
        let is_new = match bus.select {
            Some(select) => select.moved(last, tick),
            None => rested(n),
        };
        if is_new {
            cut(&mut items, std::mem::take(&mut count), began, last);
        }
        last = tick;
        if bus.select.is_some_and(|select| select.was_high(tick)) {
            continue;
        }
        if count == 0 {
            (began, values) = (tick, [0; 2]);
        }
        for (value, line) in values.iter_mut().zip(bus.data) {
            // What it was up to then: what moves at that instant is late.
            let bit = u8::from(line.is_some_and(|line| line.was_high(tick)));
            *value |= if bus.lowest_first {
                bit << count
            } else {
                bit << (7 - count)
            };
        }
        count += 1;
        if count < 8 {
            continue;
        }
        count = 0;
        let to = bus.clock.next(!reads_up, tick).unwrap_or(tick);
        for (lane, value) in values.into_iter().enumerate() {
            if bus.data[lane].is_some() {
                items.push(Item {
                    lane,
                    ..Item::new(began, to, What::Byte(value))
                });
            }
        }
    }
    let until = bus.clock.until;
    if count > 0 {
        let done = items.len();
        // Nobody talked to any more: what there is of it is all there will be.
        let is_over = bus.select.is_some_and(|select| select.moved(last, until));
        if !is_over {
            return Read::open(items, done, began);
        }
        cut(&mut items, count, began, last);
    }
    Read::whole(items, until)
}
