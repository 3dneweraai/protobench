//! The colour display, byte by byte, as the libraries talk to it.

use protobench_contracts::{Engine, EngineError, Input, PinId, Span, Time, Volt};
use protobench_parts::{Glass, Slave, Spi, Tft, TftChip};

const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [0xff; 3];
const RED: [u8; 3] = [0xff, 0, 0];
const BLUE: [u8; 3] = [0, 0, 0xff];

/// A display and the time on it.
struct Table {
    tft: Tft,
    glass: Glass,
    at: Time,
}

impl Table {
    /// One with power, out of its reset, and nothing else.
    fn new() -> Self {
        Self::of(TftChip::St7735)
    }

    fn of(chip: TftChip) -> Self {
        let glass = Glass::new(chip);
        let tft = Tft::new(glass.clone());
        let at = Time::ZERO;
        let mut table = Self { tft, glass, at };
        table.wait(1);
        table.tft.heard(table.at, Tft::RESET, true);
        table.wait(150);
        table
    }

    /// One a library woke, for colours of 16 bits, the right way up, black.
    fn awake() -> Self {
        let mut table = Self::new();
        table.send(0x11, &[]);
        table.wait(120);
        table.send(0x3a, &[0x05]);
        table.send(0x36, &[0xc0]);
        table.window([0, 127], [0, 159]);
        table.send(0x2c, &vec![0; 2 * 128 * 160]);
        table.send(0x29, &[]);
        table
    }

    fn wait(&mut self, ms: u64) {
        self.at = self.at + Span::from_ms(ms);
    }

    fn try_send(&mut self, command: u8, data: &[u8]) -> Result<(), EngineError> {
        self.tft.heard(self.at, Tft::A0, false);
        self.tft.swap(self.at, command)?;
        self.tft.heard(self.at, Tft::A0, true);
        for byte in data {
            self.tft.swap(self.at, *byte)?;
        }
        Ok(())
    }

    fn send(&mut self, command: u8, data: &[u8]) {
        self.try_send(command, data).unwrap();
    }

    fn window(&mut self, across: [u8; 2], down: [u8; 2]) {
        self.send(0x2a, &[0, across[0], 0, across[1]]);
        self.send(0x2b, &[0, down[0], 0, down[1]]);
    }

    /// The dots that are not black, by where they are, and their colour.
    fn lit(&self) -> Vec<(usize, usize, [u8; 3])> {
        let dots = self.glass.dots().enumerate();
        dots.filter(|(_, color)| *color != BLACK)
            .map(|(n, color)| (n % self.glass.across(), n / self.glass.across(), color))
            .collect()
    }
}

/// What everybody sees who forgot to start it.
#[test]
fn it_is_white_until_it_is_woken_and_told_to_show() {
    let mut table = Table::new();
    let all_white = |table: &Table| table.glass.dots().all(|dot| dot == WHITE);
    assert!(all_white(&table) && !table.glass.is_on());
    table.send(0x29, &[]);
    assert!(all_white(&table));
    table.send(0x11, &[]);
    // Awake, it shows what its memory came with.
    assert!(table.glass.is_on() && !all_white(&table));
    let mut seen: Vec<_> = table.glass.dots().take(100).collect();
    seen.dedup();
    assert!(seen.len() > 90);
    table.wait(120);
    table.send(0x28, &[]);
    assert!(all_white(&table));
}

#[test]
fn a_window_is_filled_dot_after_dot_and_begins_again() {
    let mut table = Table::awake();
    assert_eq!(table.lit(), []);
    table.window([10, 11], [20, 21]);
    table.send(0x2c, &[0xf8, 0x00, 0x00, 0x1f, 0xff, 0xff]);
    let told = [(10, 20, RED), (11, 20, BLUE), (10, 21, WHITE)];
    assert_eq!(table.lit(), told);
    // The fourth, and the first again.
    table.send(
        0x2c,
        &[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xf8, 0x00],
    );
    assert_eq!(table.lit(), [(10, 20, RED), (11, 21, WHITE)]);
    // Past its edge there is nothing to fill.
    table.window([127, 128], [159, 159]);
    table.send(0x2c, &[0x00, 0x1f, 0xf8, 0x00]);
    assert_eq!(table.lit()[2..], [(127, 159, BLUE)]);
}

/// The four ways up of the library, by the first dot of a line and its next.
#[test]
fn it_is_turned_by_the_way_it_goes_through_its_memory() {
    for (turns, first, next) in [
        (0xc0, (0, 0), (1, 0)),
        (0xa0, (127, 0), (127, 1)),
        (0x00, (127, 159), (126, 159)),
        (0x60, (0, 159), (0, 158)),
    ] {
        let mut table = Table::awake();
        table.send(0x36, &[turns]);
        table.window([0, 1], [0, 0]);
        table.send(0x2c, &[0xf8, 0x00, 0x00, 0x1f]);
        let mut told = [(first.0, first.1, RED), (next.0, next.1, BLUE)];
        told.sort_by_key(|(x, y, _)| (*y, *x));
        assert_eq!(table.lit(), told, "{turns:#x}");
    }
}

#[test]
fn a_colour_has_as_many_bits_as_it_is_told() {
    for (depth, sent, middle) in [
        // Of 16 bits the green has one more than the others.
        (0x05, &[0xfc, 0x10, 0x04, 0x1f][..], [0x82, 0x84]),
        (0x03, &[0xf8, 0x80, 0x8f], [0x88, 0x88]),
        (0x06, &[0xff, 0x82, 0x83, 0x03, 0x82, 0xfc], [0x82, 0x82]),
    ] {
        let mut table = Table::awake();
        table.send(0x3a, &[depth]);
        table.window([0, 1], [0, 0]);
        table.send(0x2c, sent);
        let told = [
            (0, 0, [0xff, middle[0], middle[1]]),
            (1, 0, [0, middle[0], 0xff]),
        ];
        assert_eq!(table.lit(), told, "{depth}");
    }
}

#[test]
fn colours_are_turned_over_and_swapped_without_being_sent_again() {
    let mut table = Table::awake();
    table.window([0, 0], [0, 0]);
    table.send(0x2c, &[0xf8, 0x00]);
    table.send(0x36, &[0xc8]);
    assert_eq!(table.lit(), [(0, 0, BLUE)]);
    table.send(0x36, &[0xc0]);
    table.send(0x21, &[]);
    assert_eq!(table.glass.dot(0, 0), [0, 0xff, 0xff]);
    assert_eq!(table.glass.dot(1, 0), WHITE);
    table.send(0x20, &[]);
    table.send(0x2c, &[0x7b, 0xf0]);
    table.send(0x39, &[]);
    assert_eq!(table.glass.dot(0, 0), [0, 0, 0xff]);
}

/// A sketch that does not wait for it talks to nobody.
#[test]
fn after_a_reset_it_hears_nothing_for_a_while_and_keeps_its_memory() {
    let mut table = Table::awake();
    table.window([5, 5], [6, 6]);
    table.send(0x2c, &[0xff, 0xff]);
    table.send(0x01, &[]);
    assert!(!table.glass.is_on());
    table.wait(119);
    table.send(0x11, &[]);
    table.send(0x29, &[]);
    assert!(!table.glass.is_on());
    table.wait(1);
    table.send(0x11, &[]);
    table.wait(5);
    table.send(0x29, &[]);
    assert_eq!(table.lit().len(), 1);

    // By its pin too, if it is long enough.
    let us = |table: &Table, us| table.at + Span::from_us(us);
    let end = us(&table, 9);
    table.tft.heard(table.at, Tft::RESET, false);
    table.tft.heard(end, Tft::RESET, true);
    assert!(table.glass.is_on());
    table.wait(1);
    let end = us(&table, 10);
    table.tft.heard(table.at, Tft::RESET, false);
    table.tft.heard(end, Tft::RESET, true);
    assert!(!table.glass.is_on());
}

#[test]
fn held_in_reset_it_hears_nothing() {
    let glass = Glass::new(TftChip::St7735);
    let tft = Tft::new(glass.clone());
    let at = Time::ZERO;
    let mut table = Table { tft, glass, at };
    table.wait(500);
    table.send(0x11, &[]);
    table.wait(120);
    table.send(0x29, &[]);
    assert!(!table.glass.is_on());
}

#[test]
fn what_it_does_not_do_stops_the_bench_and_says_what() {
    for (command, data) in [(0x12, &[][..]), (0x37, &[0, 1])] {
        let refused = Table::awake().try_send(command, data);
        assert!(matches!(refused, Err(EngineError::Unsupported(_))));
    }
    // Scrolled to where it is, as a library does when it starts it.
    Table::awake().send(0x37, &[0]);
}

#[test]
fn a_state_is_gone_back_to_exactly_in_the_middle_of_a_dot() {
    let mut table = Table::awake();
    table.window([3, 4], [7, 7]);
    table.send(0x2c, &[0xf8, 0x00, 0x00]);
    let mut kept = Vec::new();
    table.tft.snapshot(&mut kept).unwrap();
    table.tft.swap(table.at, 0x1f).unwrap();
    let once = table.lit();
    assert_eq!(once.len(), 2);
    table.send(0x01, &[]);
    table.tft.rewind(&mut &kept[..]).unwrap();
    assert_eq!(table.lit(), [(3, 7, RED)]);
    table.tft.swap(table.at, 0x1f).unwrap();
    assert_eq!(table.lit(), once);
}

/// An ILI9341, which has its rows from the top and its blue first, by the
/// four ways up of its library.
#[test]
fn the_larger_one_is_told_the_same_and_turned_its_own_way() {
    for (turns, first, next) in [
        (0x48, (0, 0), (1, 0)),
        (0x28, (239, 0), (239, 1)),
        (0x88, (239, 319), (238, 319)),
        (0xe8, (0, 319), (0, 318)),
    ] {
        let mut table = Table::of(TftChip::Ili9341);
        table.send(0x11, &[]);
        table.wait(120);
        // Colours of 12 bits it does not have: nothing is drawn.
        table.send(0x3a, &[0x53]);
        table.send(0x29, &[]);
        let noise = table.lit();
        table.send(0x2c, &[0; 30]);
        assert_eq!(table.lit(), noise);
        // The whole glass, as wide as it is, in black.
        table.send(0x3a, &[0x55]);
        table.send(0x2c, &vec![0; 2 * 240 * 320]);
        assert_eq!(table.lit(), []);
        table.send(0x36, &[turns]);
        table.window([0, 1], [0, 0]);
        table.send(0x2c, &[0xf8, 0x00, 0x00, 0x1f]);
        let mut told = [(first.0, first.1, RED), (next.0, next.1, BLUE)];
        told.sort_by_key(|(x, y, _)| (*y, *x));
        assert_eq!(table.lit(), told, "{turns:#x}");
    }
}

/// The same by its wires, bit by bit, from a chip of 3.3 V.
struct Wires {
    tft: Spi<Tft>,
    at: Time,
}

impl Wires {
    fn set(&mut self, pin: PinId, volts: f64) {
        let voltage = Some(Volt(volts));
        let input = Input::Pin { pin, voltage };
        self.tft.apply(self.at, input).unwrap();
        // It has nothing to say to anyone.
        assert_eq!(self.tft.next_event(), None);
    }

    fn send(&mut self, is_data: bool, byte: u8) {
        type Bus = Spi<Tft>;
        let volts = |is_high: bool| if is_high { 3.3 } else { 0.0 };
        self.at = self.at + Span::from_ms(6);
        self.set(Bus::MORE, volts(is_data));
        self.set(Bus::CS, 0.0);
        for bit in (0..8).rev() {
            self.set(Bus::MOSI, volts(byte >> bit & 1 == 1));
            self.set(Bus::SCK, 3.3);
            self.at = self.at + Span::from_us(1);
            self.set(Bus::SCK, 0.0);
        }
        self.set(Bus::CS, 3.3);
    }
}

#[test]
fn it_is_talked_to_by_its_wires() {
    type Bus = Spi<Tft>;
    let glass = Glass::new(TftChip::St7735);
    let tft = Bus::new("tft", Tft::new(glass.clone()));
    let at = Time::ZERO;
    let mut wires = Wires { tft, at };
    wires.set(Bus::CS, 3.3);
    let wake = |wires: &mut Wires| {
        wires.send(false, 0x11);
        wires.send(false, 0x29);
    };
    // With no power it is not there, and with it, it is held in its reset
    // until that goes up.
    wake(&mut wires);
    wires.set(Bus::VCC, 5.0);
    wake(&mut wires);
    assert!(!glass.is_on());
    wires.set(PinId(Bus::MORE.0 + 1), 3.3);
    wake(&mut wires);
    assert!(glass.is_on());
    for (is_data, byte) in [
        (false, 0x3a),
        (true, 0x05),
        (false, 0x2c),
        (true, 0xf8),
        (true, 0x00),
        (true, 0x00),
        (true, 0x1f),
    ] {
        wires.send(is_data, byte);
    }
    assert_eq!(glass.dot(127, 159), RED);
    assert_eq!(glass.dot(126, 159), BLUE);
    // And with no power again it is as it came.
    wires.set(Bus::VCC, 0.0);
    assert!(!glass.is_on());
    wires.set(Bus::VCC, 5.0);
    wake(&mut wires);
    assert!(glass.is_on() && glass.dot(127, 159) != RED);
}
