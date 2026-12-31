//! What is said on one line, by time alone: a serial port, 1-Wire and the
//! sensors of temperature and humidity.

use super::{Fault, Item, Read, What, wire::Wire};

const US: u64 = 1_000_000;

/// The rates serial ports go at, in bits a second.
const USUAL: [f64; 18] = [
    300.0,
    600.0,
    1_200.0,
    2_400.0,
    4_800.0,
    9_600.0,
    14_400.0,
    19_200.0,
    28_800.0,
    31_250.0,
    38_400.0,
    57_600.0,
    74_880.0,
    115_200.0,
    230_400.0,
    250_000.0,
    500_000.0,
    1_000_000.0,
];

/// The rate a serial port was set to, by the one it goes at: the clock of a
/// chip is rarely a whole number of times the usual ones.
fn usual(found: f64) -> Option<f64> {
    let far = |usual: &f64| (found / usual - 1.0).abs();
    let near = USUAL.into_iter().filter(|usual| far(usual) < 0.03);
    near.min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// How fast a serial line goes, in bits a second, by its shortest pulse.
/// `None` when there is too little to tell.
///
/// That is one bit in nearly any text. In what has no single bit alone it is
/// two or more, and then it goes by the usual rates, and by which of them
/// makes sense of what was said.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(super) fn baud(wire: &Wire, bits: u8, odd: Option<bool>) -> Option<f64> {
    /// How many changes are looked at: a few hundred bytes.
    const LOOKED: usize = 2_000;
    if wire.edges.len() < 4 {
        return None;
    }
    let looked = &wire.edges[..wire.edges.len().min(LOOKED)];
    let pulses = || looked.windows(2).map(|pair| pair[1].0 - pair[0].0);
    let shortest = pulses().min().filter(|pulse| *pulse > 0)?;
    // The rate if the shortest pulse is so many bits: over all that is no
    // longer than a byte, a clock that is a little off evens out.
    let rate = |of: u64| {
        let bit = shortest as f64 / of as f64;
        let (mut sum, mut count) = (0, 0);
        for pulse in pulses().filter(|pulse| *pulse as f64 <= bit * 10.5) {
            sum += pulse;
            count += (pulse as f64 / bit).round() as u64;
        }
        count as f64 * 1e12 / sum as f64
    };
    let part = Wire {
        from: wire.from,
        until: looked[looked.len() - 1].0,
        first: wire.first,
        edges: looked.to_vec(),
    };
    let broken = |baud: f64| {
        let read = uart(&part, 1e12 / baud, bits, odd);
        let broken = read.items.iter().filter(|item| item.fault.is_some());
        broken.count()
    };
    let usual = (1..=9).filter_map(|of| usual(rate(of)));
    let best = usual.min_by_key(|baud| broken(*baud));
    Some(best.unwrap_or_else(|| rate(1)))
}

/// What a serial line says, with bits this long. Only what ended is told.
pub(super) fn uart(wire: &Wire, bit: f64, bits: u8, odd: Option<bool>) -> Read {
    let bits = bits.clamp(5, 9);
    let mut items = Vec::new();
    if !bit.is_finite() || bit < 1.0 {
        return Read::whole(items, wire.from);
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let after = |start: u64, bits: f64| start.saturating_add((bits * bit) as u64);
    let length = 1.0 + f64::from(bits) + f64::from(u8::from(odd.is_some()));
    let mut from = wire.from;
    while let Some(start) = wire.next(false, from) {
        // Each bit is looked at in its middle, as a receiver does.
        let stop = after(start, length + 0.5);
        if stop > wire.until {
            let done = items.len();
            return Read::open(items, done, start);
        }
        if wire.is_high(after(start, 0.5)) {
            // Too short to be a start.
            from = start + 1;
            continue;
        }
        let at = |n: u8| wire.is_high(after(start, 1.5 + f64::from(n)));
        let value = (0..bits).fold(0, |all, n| all | u16::from(at(n)) << n);
        let ones = value.count_ones() + u32::from(odd.is_some() && at(bits));
        let mut item = Item::new(start, after(start, length + 1.0), What::Frame { value });
        item.fault = if !wire.moved(start, stop) {
            Some(Fault::Break)
        } else if !wire.is_high(stop) {
            Some(Fault::NoStop)
        } else if odd.is_some_and(|odd| odd != (ones % 2 == 1)) {
            Some(Fault::Parity)
        } else {
            None
        };
        items.push(item);
        // With no stop bit it is lost, and waits for the line to come up: the
        // next that goes down is after that.
        from = stop;
    }
    Read::whole(items, wire.until)
}

/// How long a master holds a 1-Wire line low to wake what is on it.
const RESET: u64 = 480 * US;
/// How long after that a device waits at most to say it is there.
const PRESENCE: u64 = 75 * US;
/// Held low for less than this a bit is a 1, and for more it is a 0.
const ONE: u64 = 15 * US;
/// Held low for more than this it is no bit.
const SLOT: u64 = 125 * US;

/// The two commands that look for who is there.
const SEARCHES: [u8; 2] = [0xF0, 0xEC];

/// What is said on a 1-Wire bus, from the first reset on.
pub(super) fn one_wire(wire: &Wire) -> Read {
    let mut items: Vec<Item> = Vec::new();
    let lows: Vec<(u64, Option<u64>)> = wire.pulses(false).collect();
    let mut lows = lows.into_iter().peekable();
    // Where the talk that is going on begins, among the items and in time.
    let mut talk: Option<(usize, u64)> = None;
    let mut byte = Bits::default();
    // How many bytes came since the reset; `None` while what comes is not
    // told in bytes.
    let mut place = None;
    let open = |items: Vec<Item>, talk: Option<(usize, u64)>, at: u64| {
        let (done, began) = talk.unwrap_or((items.len(), at));
        Read::open(items, done, began)
    };
    while let Some((fell, rose)) = lows.next() {
        let Some(rose) = rose else {
            return open(items, talk, fell);
        };
        let low = rose - fell;
        if low < RESET {
            let Some(nth) = place else { continue };
            if low > SLOT {
                let mut item = Item::new(fell, rose, What::Slot(low));
                item.fault = Some(Fault::OddSlot(low));
                items.push(item);
                continue;
            }
            let Some((from, value)) = byte.take(fell, low < ONE) else {
                continue;
            };
            items.push(Item::new(from, rose, What::Slots { value, place: nth }));
            // A search goes bit by bit, with two answers to each: there are
            // no bytes in what follows.
            let is_search = nth == 0 && SEARCHES.contains(&value);
            place = (!is_search).then_some(nth + 1);
            continue;
        }
        items.extend(byte.cut(fell));
        talk = Some((items.len(), fell));
        place = Some(0);
        // What answers holds it low by itself, right after.
        let answer = lows.next_if(|(at, _)| at - rose <= PRESENCE);
        let to = match answer {
            Some((_, end)) => end,
            None => Some(rose + PRESENCE).filter(|to| *to <= wire.until),
        };
        let Some(to) = to else {
            return open(items, talk, fell);
        };
        let present = answer.is_some();
        let mut item = Item::new(fell, to, What::Reset { present });
        item.fault = (!present).then_some(Fault::Nobody);
        items.push(item);
    }
    match talk {
        Some(talk) => open(items, Some(talk), wire.until),
        None => Read::whole(items, wire.until),
    }
}

/// Bits on their way to be a byte, the lowest first.
#[derive(Debug, Default)]
struct Bits {
    value: u8,
    count: u8,
    from: u64,
}

impl Bits {
    /// Takes one that began at an instant, and gives the byte it ends.
    fn take(&mut self, at: u64, is_one: bool) -> Option<(u64, u8)> {
        if self.count == 0 {
            (self.from, self.value) = (at, 0);
        }
        self.value |= u8::from(is_one) << self.count;
        self.count = (self.count + 1) % 8;
        (self.count == 0).then_some((self.from, self.value))
    }

    /// What is left of one that never ended.
    fn cut(&mut self, at: u64) -> Option<Item> {
        let count = std::mem::take(&mut self.count);
        (count > 0).then(|| {
            let mut item = Item::new(self.from, at, What::Bits(count));
            item.fault = Some(Fault::Cut(count));
            item
        })
    }
}

/// Held low for this long, a DHT was asked: 0.8 ms is the least the DHT22
/// takes, and some programs are a little under.
const ASKED: u64 = 700 * US;
/// It answers sooner than this, and no pulse of its answer is longer.
const PATIENCE: u64 = 200 * US;
/// High for longer than this a bit is a 1.
const LONG: u64 = 48 * US;
const DHT_BITS: usize = 40;

/// Each time a DHT was asked, and what it answered.
pub(super) fn dht(wire: &Wire) -> Read {
    let mut items: Vec<Item> = Vec::new();
    let edges = &wire.edges;
    let mut n = 0;
    while let Some(&(fell, up)) = edges.get(n) {
        n += 1;
        if up {
            continue;
        }
        let Some(&(rose, _)) = edges.get(n) else {
            let done = items.len();
            return Read::open(items, done, fell);
        };
        let held = rose - fell;
        if held < ASKED {
            continue;
        }
        let done = items.len();
        let mut asked = Item::new(fell, rose, What::Asked(held));
        // All that comes close behind: the answer. It begins with the line
        // held low and let go, and each bit is as long as it is then high.
        let mut last = rose;
        let answer = edges[n + 1..].iter().take_while(|(at, _)| {
            let is_near = at - last <= PATIENCE;
            last = *at;
            is_near
        });
        let answer: Vec<u64> = answer.map(|(at, _)| *at).take(DHT_BITS * 2 + 4).collect();
        let is_whole = answer.len() == DHT_BITS * 2 + 4;
        let end = answer.last().copied().unwrap_or(rose);
        if !is_whole && wire.until - end < PATIENCE {
            items.push(asked);
            return Read::open(items, done, fell);
        }
        if answer.is_empty() {
            asked.fault = Some(Fault::Silent(held));
            items.push(asked);
            continue;
        }
        items.push(asked);
        items.push(climate(&answer, end));
        n += 1 + answer.len();
    }
    Read::whole(items, wire.until)
}

/// What an answer says, by the instants at which the line changed in it: down,
/// up, and then down and up for each bit.
fn climate(answer: &[u64], end: u64) -> Item {
    let (highs, _) = answer.get(3..).unwrap_or(&[]).as_chunks::<2>();
    let bits = highs.iter().map(|[rose, fell]| fell - rose > LONG);
    let bits: Vec<bool> = bits.collect();
    let told = |what, fault| {
        let mut item = Item::new(answer[0], end, what);
        item.fault = fault;
        item
    };
    let count = u8::try_from(bits.len()).unwrap_or(u8::MAX);
    if bits.len() < DHT_BITS {
        let of = 40;
        return told(What::Bits(count), Some(Fault::Short { bits: count, of }));
    }
    let byte = |n: usize| {
        let bits = bits[n * 8..(n + 1) * 8].iter();
        bits.fold(0_u8, |byte, bit| byte << 1 | u8::from(*bit))
    };
    let [a, b, c, d, sum] = [0, 1, 2, 3, 4].map(byte);
    // The DHT11 tells whole numbers, from 20 percent up; the DHT22 tenths, in
    // two bytes of which the first is never above 3.
    let (percent, celsius) = if a > 3 {
        (
            i32::from(a) * 10 + i32::from(b),
            i32::from(c) * 10 + i32::from(d),
        )
    } else {
        let warm = i32::from(u16::from_be_bytes([c & 0x7F, d]));
        let sign = if c & 0x80 == 0 { 1 } else { -1 };
        (i32::from(u16::from_be_bytes([a, b])), warm * sign)
    };
    let is = [a, b, c, d]
        .iter()
        .fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
    let fault = (is != sum).then_some(Fault::Sum { told: sum, is });
    told(What::Climate { percent, celsius }, fault)
}
