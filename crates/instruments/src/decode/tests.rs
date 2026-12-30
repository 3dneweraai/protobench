use super::*;
use crate::{Edge, Level};

const US: u64 = 1_000_000;

/// A line that is at each level for so long, in microseconds, from high.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn times(lengths: &[f64]) -> Line {
    let (mut at, mut high, mut edges) = (0.0, true, Vec::new());
    for length in lengths {
        at += length;
        high = !high;
        edges.push(Edge {
            at: (at * 1e6) as u64,
            to: Level::of(high),
        });
    }
    let until = edges.last().map_or(0, |edge| edge.at) + 1_000 * US;
    Line::new(0, until, Level::High, edges)
}

/// A line made of levels, one for each step of so long.
fn drawn(levels: &str, step: u64) -> Line {
    let levels: Vec<Level> = levels.chars().map(|c| Level::of(c == '1')).collect();
    let edges = (1..).zip(levels.windows(2));
    let edges = edges.filter(|(_, pair)| pair[0] != pair[1]);
    let edges = edges.map(|(n, pair)| Edge {
        at: n * step,
        to: pair[1],
    });
    let until = levels.len() as u64 * step;
    Line::new(0, until, levels[0], edges.collect())
}

/// The levels of bytes on a serial line, with `more` after each eight bits.
fn sent(bytes: &[u8], more: impl Fn(u8) -> &'static str) -> String {
    let mut levels = "1".repeat(12);
    for byte in bytes {
        let bit = |n: u8| if *byte >> n & 1 == 1 { '1' } else { '0' };
        let bits: String = (0..8).map(bit).collect();
        levels.extend(["0", bits.as_str(), more(*byte)]);
    }
    levels + &"1".repeat(12)
}

fn faults(items: &[Item]) -> Vec<Option<Fault>> {
    items.iter().map(|item| item.fault.clone()).collect()
}

fn whats(items: &[Item]) -> Vec<What> {
    items.iter().map(|item| item.what).collect()
}

fn told(decoder: &Decoder, lines: &[Line]) -> Vec<String> {
    let items = decoder.read(lines, 0).items;
    let rows = rows(&items, &Names::new()).into_iter();
    rows.map(|row| row.text).collect()
}

#[test]
fn text_is_told_as_text_and_a_line_of_it_at_a_time() {
    // 9600 baud as an Uno makes it: 16 MHz by 16 by 104.
    let line = [drawn(&sent(b"Hi, 21!\nok\n", |_| "1"), 104 * US)];
    let decoder = Decoder::uart(0, None);
    assert_eq!(decoder.baud(&line), Some(9_600.0));
    assert_eq!(told(&decoder, &line), ["\"Hi, 21!\\n\"", "\"ok\\n\""]);
    // At the wrong rate it is garbage, and says so.
    let wrong = Decoder::uart(0, Some(19_200.0)).read(&line, 0);
    assert!(wrong.items.iter().any(|item| item.fault.is_some()));
}

#[test]
fn a_rate_is_found_where_no_bit_is_alone() {
    // The shortest there is of 0xF0 is five bits long.
    let line = [drawn(&sent(&[0xF0; 6], |_| "1"), 104 * US)];
    assert_eq!(Decoder::uart(0, None).baud(&line), Some(9_600.0));
    // A rate nobody uses is told as it is.
    let line = [drawn(&sent(b"some text", |_| "1"), 150 * US)];
    let baud = Decoder::uart(0, None).baud(&line).unwrap();
    assert!((baud - 1e6 / 150.0).abs() < 1.0, "{baud}");
    // Of next to nothing no rate is made up.
    assert_eq!(Decoder::uart(0, None).baud(&[drawn("1101", US)]), None);
}

#[test]
fn parity_is_checked_when_there_is_one() {
    let even = |byte: u8| ["01", "11"][byte.count_ones() as usize % 2];
    let line = [drawn(&sent(&[0x41, 0x07], even), US)];
    let on = |odd| {
        let decoder = Decoder::Uart {
            line: 0,
            baud: Some(1e6),
            bits: 8,
            odd: Some(odd),
        };
        faults(&decoder.read(&line, 0).items)
    };
    assert_eq!(on(false), [None, None]);
    assert_eq!(on(true), [Some(Fault::Parity), Some(Fault::Parity)]);
}

#[test]
fn a_line_held_low_is_a_break_and_what_comes_after_is_read() {
    let mut levels = "1".repeat(5) + &"0".repeat(30);
    levels += &sent(b"A", |_| "1");
    let read = Decoder::uart(0, Some(1e6)).read(&[drawn(&levels, US)], 0);
    let expected = [What::Frame { value: 0 }, What::Frame { value: 0x41 }];
    assert_eq!(whats(&read.items), expected);
    assert_eq!(faults(&read.items), [Some(Fault::Break), None]);
}

/// The two wires of I²C with these bytes, each answered or not.
fn i2c(talks: &[&[(u8, bool)]]) -> [Line; 2] {
    let (mut sda, mut scl) = ("1".to_owned(), "1".to_owned());
    for (n, talk) in talks.iter().enumerate() {
        // The first takes the bus, and the others keep it.
        sda += if n == 0 { "110" } else { "0110" };
        scl += if n == 0 { "111" } else { "0111" };
        for &(byte, ack) in *talk {
            for bit in (0..9).rev() {
                let is_one = if bit == 0 {
                    !ack
                } else {
                    byte >> (bit - 1) & 1 == 1
                };
                sda += if is_one { "1111" } else { "0000" };
                scl += "0110";
            }
        }
    }
    sda += "000111";
    scl += "011111";
    [drawn(&sda, US), drawn(&scl, US)]
}

#[test]
fn i2c_tells_who_is_talked_to_and_what_was_not_taken() {
    let lines = i2c(&[
        &[(0x4E, true), (0xA5, false)],
        &[(0x4F, true), (0x3C, false)],
    ]);
    let decoder = Decoder::I2c { sda: 0, scl: 1 };
    let read = decoder.read(&lines, 0);
    let names = Names::from([(0x27, "Display".to_owned())]);
    let rows = rows(&read.items, &names);
    let expected = "S 0x27 Display W A5 NAK Sr 0x27 Display R 3C NAK P";
    assert_eq!(rows[0].text, expected);
    // The last byte that is read is always refused: that is how it ends.
    assert_eq!(rows[0].faults, [Fault::Refused(0xA5)]);
    assert_eq!(rows.len(), 1);
    // Who is there and does not answer is another matter than nobody.
    let mute = Fault::NoAnswer(0x27);
    assert!(mute.said(&names).en.contains("Display is on the bus"));
    assert!(mute.said(&Names::new()).en.contains("nothing on the bus"));
}

#[test]
fn a_byte_nobody_finished_is_told_as_that() {
    let lines = i2c(&[&[(0x4E, true)]]);
    // Let go of in the middle of the address.
    let cut = |line: &Line, end: &str| {
        let step = |n: u64| {
            if line.level(n * US) == Level::High {
                '1'
            } else {
                '0'
            }
        };
        let levels: String = (0..18).map(step).collect();
        drawn(&(levels + end), US)
    };
    let lines = [cut(&lines[0], "00001111"), cut(&lines[1], "00111111")];
    let read = Decoder::I2c { sda: 0, scl: 1 }.read(&lines, 0);
    let last = &read.items[read.items.len() - 2];
    assert!(matches!(last.fault, Some(Fault::Cut(2..=5))), "{read:?}");
    assert_eq!(read.items.last().map(|item| item.what), Some(What::Stop));
}

#[test]
fn spi_that_is_cut_short_says_after_how_many_bits() {
    // Three ticks, a long rest, and a whole byte of ones.
    let mut lengths = vec![0.0, 100.0];
    lengths.extend([1.0; 5]);
    lengths.push(500.0);
    lengths.extend([1.0; 15]);
    let clock = times(&lengths);
    let data = Line::new(0, clock.until(), Level::High, Vec::new());
    let spi = |select| Decoder::Spi {
        clock: 0,
        data: [Some(1), None],
        select,
        mode: 0,
        lowest_first: false,
    };
    let lines = [clock.clone(), data.clone(), data];
    let read = spi(None).read(&lines, 0);
    assert_eq!(whats(&read.items), [What::Bits(3), What::Byte(0xFF)]);
    assert_eq!(read.items[0].fault, Some(Fault::Cut(3)));
    // With nobody selected nothing is said to anybody.
    assert_eq!(spi(Some(2)).read(&lines, 0).items, []);
}

/// A 1-Wire line: how long it is high, and then low, from the start.
fn slots(bytes: &[u8]) -> Vec<f64> {
    let bit = |byte: u8, n: u8| {
        if byte >> n & 1 == 1 {
            [5.0, 65.0]
        } else {
            [60.0, 10.0]
        }
    };
    let bits = bytes
        .iter()
        .flat_map(|byte| (0..8).map(move |n| bit(*byte, n)));
    bits.flatten().collect()
}

#[test]
fn one_wire_is_read_from_a_reset_on() {
    // Held low, let go, and held low again by what answers.
    let mut lengths = vec![100.0, 500.0, 30.0, 120.0, 400.0];
    lengths.extend(slots(&[0xCC, 0xBE]));
    let line = [times(&lengths)];
    let decoder = Decoder::OneWire { line: 0 };
    assert_eq!(told(&decoder, &line), ["RESET CC SKIP ROM BE"]);
    assert!(
        decoder
            .read(&line, 0)
            .items
            .iter()
            .all(|i| i.fault.is_none())
    );

    // Too long for a bit, and too short for a reset.
    lengths.extend([200.0, 70.0]);
    let read = decoder.read(&[times(&lengths)], 0);
    let last = read.items.last().unwrap();
    assert_eq!(last.fault, Some(Fault::OddSlot(200 * US)));
    // A search has no bytes in it.
    let mut lengths = vec![100.0, 500.0, 30.0, 120.0, 400.0];
    lengths.extend(slots(&[0xF0, 0x12, 0x34]));
    let read = decoder.read(&[times(&lengths)], 0);
    assert_eq!(read.items.len(), 2);
}

/// What a DHT that was asked answers with these bytes.
fn answer(bytes: &[u8]) -> Line {
    let mut lengths = vec![100.0, 1_000.0, 30.0, 80.0, 80.0];
    for byte in bytes {
        for n in (0..8).rev() {
            lengths.extend([50.0, if *byte >> n & 1 == 1 { 70.0 } else { 27.0 }]);
        }
    }
    lengths.push(50.0);
    times(&lengths)
}

#[test]
fn the_two_sensors_are_told_apart_by_what_they_say() {
    let read = |bytes: &[u8]| Decoder::Dht { line: 0 }.read(&[answer(bytes)], 0).items;
    let climate = |percent, celsius| What::Climate { percent, celsius };
    // 65.2% and -10.1 °C from a DHT22; 55% and 24 °C from a DHT11.
    let fine = read(&[0x02, 0x8C, 0x80, 0x65, 0x73]);
    assert_eq!((fine[1].what, &fine[1].fault), (climate(652, -101), &None));
    let coarse = read(&[55, 0, 24, 0, 79]);
    assert_eq!(
        (coarse[1].what, &coarse[1].fault),
        (climate(550, 240), &None)
    );
    assert_eq!(fine[1].what.label(), "65.2% -10.1°C");
    // A bit that changed on the way.
    let wrong = read(&[55, 0, 25, 0, 79]);
    let sum = Fault::Sum { told: 79, is: 80 };
    assert_eq!(wrong[1].fault, Some(sum));
    // An answer that stops.
    let short = read(&[55, 0]);
    assert_eq!(short[1].fault, Some(Fault::Short { bits: 16, of: 40 }));
    // And none at all, asked for long enough for one of the two alone.
    let none = Decoder::Dht { line: 0 }.read(&[times(&[100.0, 1_000.0])], 0);
    assert_eq!(faults(&none.items), [Some(Fault::Silent(1_000 * US))]);
    let said = Fault::Silent(1_000 * US).said(&Names::new());
    assert!(said.en.contains("DHT11, which wants 18 ms"), "{}", said.en);
}

#[test]
fn a_strip_says_which_pulse_is_not_by_the_datasheet() {
    let light = |color: u32, one: f64| {
        let pulse = move |n: u32| {
            if color >> n & 1 == 1 {
                [one, 0.45]
            } else {
                [0.4, 0.85]
            }
        };
        (0..24).rev().flat_map(pulse)
    };
    // It rests low, so it begins high for nothing.
    let mut lengths = vec![0.0, 100.0];
    lengths.extend(light(0x00_FF_80, 0.8));
    lengths.extend(light(0x10_00_00, 1.9));
    lengths.extend([0.8, 0.45, 0.4]);
    let read = Decoder::Ws2812 { line: 0 }.read(&[times(&lengths)], 0);
    let expected = [
        // Green goes first.
        What::Color([0xFF, 0x00, 0x80]),
        What::Color([0x00, 0x10, 0x00]),
        What::Bits(2),
    ];
    assert_eq!(whats(&read.items), expected);
    let stray = read.items[1].fault.clone();
    assert!(
        matches!(stray, Some(Fault::Stray(1_899_000..=1_901_000))),
        "{stray:?}"
    );
    assert_eq!(read.items[2].fault, Some(Fault::Short { bits: 2, of: 24 }));
}

#[test]
fn a_pulse_too_long_for_a_servo_sends_it_nowhere() {
    let read = Decoder::Servo { line: 0 }.read(&[times(&[0.0, 100.0, 5_000.0])], 0);
    assert_eq!(faults(&read.items), [Some(Fault::NoAngle(5_000 * US))]);
    assert_eq!(read.items[0].what.label(), "5 ms");
}

#[test]
fn a_duty_that_changes_is_told_again() {
    let mut lengths = vec![0.0, 10.0];
    for high in [25.0, 25.1, 25.0, 60.0, 60.0] {
        lengths.extend([high, 100.0 - high]);
    }
    lengths.extend([5.0]);
    let read = Decoder::Pwm { line: 0 }.read(&[times(&lengths)], 0);
    let labels: Vec<String> = read.items.iter().map(|i| i.what.label()).collect();
    assert_eq!(labels, ["25% 10 kHz", "60% 10 kHz"]);
    assert!(matches!(read.items[0].what, What::Turns { count: 3, .. }));
}

#[test]
fn a_line_that_is_not_there_says_nothing() {
    for decoder in [
        Decoder::uart(3, None),
        Decoder::uart(3, Some(9_600.0)),
        Decoder::I2c { sda: 0, scl: 3 },
        Decoder::OneWire { line: 3 },
    ] {
        let read = decoder.read(&[Line::default()], 7);
        assert_eq!((read.items.len(), read.next), (0, 7));
    }
    // A rate that makes no sense is refused, and does not go around for ever.
    for baud in [0.0, -1.0, 1e-9, f64::NAN, f64::INFINITY, 1e15] {
        let line = drawn(&sent(b"A", |_| "1"), US);
        assert_eq!(Decoder::uart(0, Some(baud)).read(&[line], 0).items, []);
    }
}

#[test]
fn times_and_rates_are_told_in_the_unit_they_are_near() {
    let told = [0, 750, 62_500, 1_940_000, 999_600_000, 20_480_000_000].map(time);
    let expected = ["0 ps", "750 ps", "62.5 ns", "1.94 µs", "1 ms", "20.5 ms"];
    assert_eq!(told, expected);
    let told = [50.0, 490.196, 9_600.0, 4e6].map(hertz);
    assert_eq!(told, ["50 Hz", "490.2 Hz", "9.6 kHz", "4 MHz"]);
}
