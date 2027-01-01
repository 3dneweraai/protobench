//! The program goes through the bootloaders Arduino puts in an Uno, in a Nano
//! and in a Mega 2560, the real ones, running in the simulated chip.
//!
//! What is said to it is put on the pin `RXD` bit by bit, as the chip on the
//! USB side of the board puts it, and what it answers is read off `TXD` in the
//! middle of each bit, at 115200 baud and not at the 117647 optiboot makes of
//! that. The flash is written by its own SPM instructions, and it is its
//! watchdog that starts the program.
//!
//! The bootloader Nanos had before 2018 speaks at 57600, and starts the program
//! by a jump. optiboot is what they have had since, in a chip that starts 1.5 KB
//! before it.
//!
//! The one of a Mega, `stk500boot`, speaks the second version of the protocol.
//!
//! All are GPL-2.0-or-later, so they are not in this repository. These tests
//! read them from the files `PROTOBENCH_OPTIBOOT`, `PROTOBENCH_ATMEGABOOT` and
//! `PROTOBENCH_STK500BOOT` name, which are of the Arduino core for AVR:
//!
//! ```sh
//! from=https://raw.githubusercontent.com/arduino/ArduinoCore-avr/1.8.8/bootloaders
//! curl -fsSLo optiboot.hex $from/optiboot/optiboot_atmega328.hex
//! curl -fsSLo atmegaboot.hex $from/atmega/ATmegaBOOT_168_atmega328.hex
//! curl -fsSLo stk500boot.hex $from/stk500v2/stk500boot_v2_mega2560.hex
//! PROTOBENCH_OPTIBOOT=$PWD/optiboot.hex PROTOBENCH_ATMEGABOOT=$PWD/atmegaboot.hex \
//!     PROTOBENCH_STK500BOOT=$PWD/stk500boot.hex \
//!     cargo test -p protobench-flash -- --ignored
//! ```

use std::{collections::VecDeque, time::Duration};

use pollster::block_on;
use protobench_contracts::{Drive, Engine, Hertz, Input, Output, PinId, Time, Volt};
use protobench_engine_avr::{Atmega328p, Atmega2560, parse_hex, pb, pd};
use protobench_flash::{BAUD, Board, Chip, Image, Lost, Transport, Way, identify, send};

/// A second and a millisecond, in picoseconds.
const SECOND: u64 = 1_000_000_000_000;
const MS: u64 = 1_000_000_000;
/// How long the chip waits after a reset, as an Uno is fused.
const STARTS: u64 = 65 * MS;

const BLINK: &str = include_str!("../../../examples/blink/blink.hex");

/// What is asked of either chip.
trait Simulated: Engine {
    /// How many bytes of flash it has.
    const FLASH: u32;
    /// The pins of its serial port on the cable: what it hears by, and what it
    /// answers by.
    fn serial() -> [PinId; 2];
    /// Pulls its reset pin low and lets it go.
    fn start(&mut self);
    fn byte(&self, at: u32) -> u8;
}

impl Simulated for Atmega328p {
    const FLASH: u32 = 0x8000;

    fn serial() -> [PinId; 2] {
        [pd(0), pd(1)]
    }

    fn start(&mut self) {
        self.pull_reset();
    }

    fn byte(&self, at: u32) -> u8 {
        self.flash(u16::try_from(at).unwrap())
    }
}

impl Simulated for Atmega2560 {
    const FLASH: u32 = 0x4_0000;

    fn serial() -> [PinId; 2] {
        [0, 1].map(|bit| Self::pin('E', bit).unwrap())
    }

    fn start(&mut self) {
        self.pull_reset();
    }

    fn byte(&self, at: u32) -> u8 {
        self.flash(at)
    }
}

/// The simulated chip, and the cable to it.
struct Cable<C> {
    chip: C,
    /// How long a bit lasts at the speed the port is at.
    bit: u64,
    /// The levels on `TXD` that were not read yet, and the one before them.
    levels: VecDeque<(u64, bool)>,
    level: bool,
    /// Where the last frame that was read ended.
    read: u64,
    answers: VecDeque<u8>,
    /// Each time pin 8 went up or down as an output, and the pin of the LED on
    /// the board.
    pin8: Vec<(u64, bool)>,
    led: bool,
    is_on: bool,
}

fn high(drive: Drive) -> Option<bool> {
    match drive {
        // An output, and not a pull-up.
        Drive::Source {
            voltage,
            resistance,
        } if resistance.0 < 1_000.0 => Some(voltage.0 > 2.5),
        _ => None,
    }
}

type Uno = Cable<Atmega328p>;
type Mega = Cable<Atmega2560>;

/// What is in the file a variable names.
fn bootloader(named: &str) -> Vec<u16> {
    let path = std::env::var(named)
        .unwrap_or_else(|_| panic!("{named} names no file: see the top of this one"));
    parse_hex(&std::fs::read_to_string(path).unwrap()).unwrap()
}

impl Uno {
    /// With `program` in it, and optiboot, some time after it was plugged in.
    fn new(program: &[u16]) -> Self {
        Self::with("PROTOBENCH_OPTIBOOT", 0x200, program)
    }

    /// With the bootloader in the file this names, in a chip that starts so many
    /// bytes from its end.
    fn with(named: &str, bytes: usize, program: &[u16]) -> Self {
        let mut flash = bootloader(named);
        flash[..program.len()].copy_from_slice(program);
        let chip = Atmega328p::new(&flash, Hertz::new(16_000_000).unwrap(), Volt(5.0))
            .unwrap()
            .with_bootloader_of(bytes);
        let mut uno = Self::to(chip);
        // Pin 2 rests high, with its button up.
        uno.put(pd(2), true);
        uno.run(10 * MS);
        uno
    }
}

impl Mega {
    /// With this in its flash, its bootloader with it or not.
    fn new(flash: &[u16], has_bootloader: bool) -> Self {
        let chip = Atmega2560::new(flash, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap();
        let chip = if has_bootloader {
            chip.with_bootloader()
        } else {
            chip
        };
        let mut mega = Self::to(chip);
        mega.run(10 * MS);
        mega
    }
}

impl<C: Simulated> Cable<C> {
    fn to(chip: C) -> Self {
        let mut cable = Self {
            chip,
            bit: SECOND / u64::from(BAUD),
            levels: VecDeque::new(),
            level: true,
            read: 0,
            answers: VecDeque::new(),
            pin8: Vec::new(),
            led: false,
            is_on: false,
        };
        // The line rests high.
        cable.put(C::serial()[0], true);
        cable
    }

    fn now(&self) -> u64 {
        self.chip.now().as_ps()
    }

    /// Runs the chip for `time`, in picoseconds.
    fn run(&mut self, time: u64) {
        let end = Time::from_ps(self.now() + time);
        let [_, txd] = C::serial();
        let mut out = Vec::new();
        while self.chip.now() < end {
            self.chip.advance(end, &mut out).unwrap();
            let now = self.now();
            for output in out.drain(..) {
                let Output::Drive { pin, drive } = output else {
                    continue;
                };
                let level = high(drive);
                if pin == txd {
                    // With nothing holding it, the board's resistor does.
                    self.levels.push_back((now, level.unwrap_or(true)));
                } else if pin == pb(0) {
                    self.pin8.extend(level.map(|level| (now, level)));
                } else if pin == pb(5) {
                    self.led = level == Some(true);
                }
            }
        }
        self.listen();
    }

    fn put(&mut self, pin: PinId, level: bool) {
        let voltage = Some(Volt(if level { 5.0 } else { 0.0 }));
        let at = self.chip.now();
        self.chip.apply(at, Input::Pin { pin, voltage }).unwrap();
    }

    /// Takes the frames off `TXD` that are over by now.
    fn listen(&mut self) {
        while let Some(&(at, level)) = self.levels.front() {
            if level || at < self.read {
                self.level = level;
                self.levels.pop_front();
                continue;
            }
            // To the middle of the stop bit.
            let end = at + self.bit * 19 / 2;
            if end > self.now() {
                return;
            }
            let level_at = |time: u64| {
                let before = self.levels.iter().take_while(|(at, _)| *at <= time);
                before.last().map_or(self.level, |(_, level)| *level)
            };
            // One with no stop bit is of another speed: noise, as a chip on USB
            // takes it too.
            let byte = (0..8)
                .map(|n| u8::from(level_at(at + self.bit * (2 * n + 3) / 2)) << n)
                .sum();
            self.answers.push_back(byte);
            self.read = end;
        }
    }
}

// It never waits: its time is counted.
#[allow(clippy::unused_async_trait_impl)]
impl<C: Simulated> Transport for Cable<C> {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        for byte in bytes {
            let bits = (0..8).map(|n| (byte >> n) & 1 == 1);
            for level in [false].into_iter().chain(bits).chain([true]) {
                self.put(C::serial()[0], level);
                self.run(self.bit);
            }
        }
        Ok(())
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        let end = self.clock() + wait;
        while self.answers.is_empty() && self.clock() < end {
            self.run(MS / 10);
        }
        let count = into.len().min(self.answers.len());
        for (cell, byte) in into.iter_mut().zip(self.answers.drain(..count)) {
            *cell = byte;
        }
        Ok(count)
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        if on && !self.is_on {
            // The pins are let go at once. The chip then waits for its
            // crystal and hears nothing: whatever it did meanwhile is undone
            // by starting it again.
            self.chip.start();
            self.run(STARTS);
            self.chip.start();
            self.answers.clear();
        }
        self.is_on = on;
        Ok(())
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        self.bit = SECOND / u64::from(baud);
        Ok(())
    }

    fn clock(&self) -> Duration {
        Duration::from_nanos(self.now() / 1_000)
    }

    async fn pause(&mut self, time: Duration) {
        self.run(u64::try_from(time.as_nanos()).unwrap() * 1_000);
    }
}

fn flash<C: Simulated>(board: &Cable<C>) -> Vec<u8> {
    (0..C::FLASH).map(|at| board.chip.byte(at)).collect()
}

/// Where a program ends at most.
const LARGEST: usize = Way::UNO.largest;

/// A program that jumps to itself.
const STAYS: [u16; 1] = [0xcfff];

/// optiboot 4.4, on the chip of an Uno.
const UNO: Board = Board {
    chip: Chip::UNO,
    bootloader: (4, 4),
    baud: BAUD,
};

#[test]
#[ignore = "needs optiboot, named by PROTOBENCH_OPTIBOOT"]
fn the_blink_goes_through_the_real_bootloader_and_runs() {
    let mut uno = Uno::new(&STAYS);
    // Power came on: optiboot started the program at once.
    assert!(uno.chip.program_counter() < 0x7e00);
    let bootloader = flash(&uno)[LARGEST..].to_vec();
    let image = Image::from_hex(Way::UNO, BLINK).unwrap();

    let sent = block_on(send(&mut uno, &image, |_| {})).unwrap();
    assert_eq!((sent.board, sent.bytes), (UNO, image.size()));
    let there = flash(&uno);
    assert_eq!(&there[..image.size()], image.bytes());
    assert_eq!(there[LARGEST..], bootloader);

    // It blinks: pin 8 changes every quarter of a second.
    uno.pin8.clear();
    uno.run(1_600 * MS);
    assert!(uno.chip.program_counter() < 0x7e00);
    let times: Vec<_> = uno.pin8.iter().map(|(at, _)| at / MS).collect();
    assert!(times.len() >= 6, "{times:?}");
    for pair in times.windows(2).skip(1) {
        assert!((245..260).contains(&(pair[1] - pair[0])), "{times:?}");
    }
    assert!(!uno.led);
    // And the button lights the LED of the board.
    uno.put(pd(2), false);
    uno.run(5 * MS);
    assert!(uno.led);
}

#[test]
#[ignore = "needs optiboot, named by PROTOBENCH_OPTIBOOT"]
fn another_program_takes_the_place_of_one_that_is_running() {
    let blink = parse_hex(BLINK).unwrap();
    let mut uno = Uno::new(&blink);
    uno.run(300 * MS);
    assert_ne!(uno.pin8, []);
    // Turns the LED of the board on, and stays there.
    let lit = Image::from_words(Way::UNO, &[0x9a25, 0x9a2d, 0xcfff]).unwrap();
    block_on(send(&mut uno, &lit, |_| {})).unwrap();
    uno.pin8.clear();
    uno.run(1_100 * MS);
    assert!(uno.led && uno.pin8.is_empty());
}

#[test]
#[ignore = "needs optiboot, named by PROTOBENCH_OPTIBOOT"]
fn a_board_says_what_it_is_and_goes_on_with_its_program() {
    let blink = parse_hex(BLINK).unwrap();
    let mut uno = Uno::new(&blink);
    let before = flash(&uno);
    assert_eq!(block_on(identify(&mut uno, Way::UNO)), Ok(UNO));
    assert_eq!(flash(&uno), before);
    uno.pin8.clear();
    uno.run(600 * MS);
    assert!(uno.pin8.len() >= 2);
}

/// Its last pages are where the bootloader itself runs from while it writes,
/// and there the processor stops for each.
#[test]
#[ignore = "needs optiboot, named by PROTOBENCH_OPTIBOOT"]
fn the_largest_program_there_can_be_gets_there_whole() {
    let mut uno = Uno::new(&STAYS);
    let bootloader = flash(&uno)[LARGEST..].to_vec();
    let mut words: Vec<u16> = (0..LARGEST / 2)
        .map(|n| u16::try_from(n * 7919 % 0xfff1).unwrap())
        .collect();
    words[0] = STAYS[0];
    let image = Image::from_words(Way::UNO, &words).unwrap();
    let sent = block_on(send(&mut uno, &image, |_| {})).unwrap();
    assert_eq!(sent.bytes, LARGEST);
    let there = flash(&uno);
    assert!(there[..LARGEST] == *image.bytes());
    assert_eq!(there[LARGEST..], bootloader);
}

/// The two a Nano may have, and what each says it is.
const NANOS: [(&str, Board); 2] = [
    ("PROTOBENCH_OPTIBOOT", UNO),
    (
        "PROTOBENCH_ATMEGABOOT",
        Board {
            chip: Chip::UNO,
            bootloader: (1, 16),
            baud: 57_600,
        },
    ),
];

#[test]
#[ignore = "needs both bootloaders, named by PROTOBENCH_OPTIBOOT and PROTOBENCH_ATMEGABOOT"]
fn the_blink_goes_to_a_nano_with_either_of_its_bootloaders() {
    let last = Way::NANO.largest;
    for (bootloader, is) in NANOS {
        let mut nano = Uno::with(bootloader, 0x800, &STAYS);
        let kept = flash(&nano)[last..].to_vec();
        let image = Image::from_hex(Way::NANO, BLINK).unwrap();
        let sent = block_on(send(&mut nano, &image, |_| {}));
        let sent = sent.unwrap_or_else(|failure| panic!("{bootloader}: {failure}"));
        assert_eq!((sent.board, sent.bytes), (is, image.size()), "{bootloader}");
        let there = flash(&nano);
        assert_eq!(&there[..image.size()], image.bytes());
        assert!(there[last..] == kept, "{bootloader} was written over");
        // What the program says is heard at the speed it was heard at before.
        assert_eq!(nano.bit, SECOND / u64::from(BAUD));

        // It starts by itself, however long the bootloader waits for more.
        nano.run(2_500 * MS);
        nano.pin8.clear();
        nano.run(1_600 * MS);
        let times: Vec<_> = nano.pin8.iter().map(|(at, _)| at / MS).collect();
        assert!(times.len() >= 6, "{bootloader}: {times:?}");
        for pair in times.windows(2).skip(1) {
            assert!((245..260).contains(&(pair[1] - pair[0])), "{times:?}");
        }

        // And another takes its place, as large as there can be.
        let mut words: Vec<u16> = (0..last / 2)
            .map(|n| u16::try_from(n * 7919 % 0xfff1).unwrap())
            .collect();
        words[0] = STAYS[0];
        let image = Image::from_words(Way::NANO, &words).unwrap();
        assert_eq!(
            block_on(send(&mut nano, &image, |_| {})).unwrap().bytes,
            last
        );
        let there = flash(&nano);
        assert!(there[..last] == *image.bytes() && there[last..] == kept);
        assert_eq!(block_on(identify(&mut nano, Way::NANO)), Ok(is));
        assert!(flash(&nano) == there);
    }
}

/// 139 KB, with a table at the end and functions on both sides of 128 KB, all
/// of which goes into the number it says again and again.
const FAR: &str = include_str!("../../engine-simavr/tests/mega/far.hex");

/// `stk500boot` 2.10, on the chip of a Mega.
const MEGA: Board = Board {
    chip: Chip::MEGA,
    bootloader: (2, 10),
    baud: BAUD,
};

#[test]
#[ignore = "needs the bootloader of a Mega, named by PROTOBENCH_STK500BOOT"]
fn a_program_past_128_kb_goes_through_the_real_bootloader_of_a_mega_and_runs() {
    let last = Way::MEGA.largest;
    let mut words = bootloader("PROTOBENCH_STK500BOOT");
    words[0] = STAYS[0];
    let mut mega = Mega::new(&words, true);
    let kept = flash(&mega)[last..].to_vec();
    assert_eq!(block_on(identify(&mut mega, Way::MEGA)), Ok(MEGA));

    let image = Image::from_hex(Way::MEGA, FAR).unwrap();
    assert!(image.size() > 0x2_0000);
    let sent = block_on(send(&mut mega, &image, |_| {}));
    let sent = sent.unwrap_or_else(|failure| panic!("{failure}"));
    assert_eq!((sent.board, sent.bytes), (MEGA, image.size()));
    let there = flash(&mega);
    assert!(there[..image.size()] == *image.bytes());
    assert!(there[last..] == kept, "the bootloader was written over");

    // It says what it says in a chip it was put in whole.
    let mut whole = Mega::new(&parse_hex(FAR).unwrap(), false);
    whole.run(300 * MS);
    let lines = |said: &VecDeque<u8>| {
        let text: String = said.iter().map(|byte| char::from(*byte)).collect();
        text.lines().take(4).map(str::to_owned).collect::<Vec<_>>()
    };
    let is = lines(&whole.answers);
    assert_eq!(is.len(), 4);
    mega.run(1_500 * MS);
    assert_eq!(lines(&mega.answers), is);
}

/// The last pages are past 192 KB, and right before the bootloader.
#[test]
#[ignore = "needs the bootloader of a Mega, named by PROTOBENCH_STK500BOOT"]
fn the_largest_program_a_mega_takes_gets_there_whole() {
    let last = Way::MEGA.largest;
    let mut words = bootloader("PROTOBENCH_STK500BOOT");
    words[0] = STAYS[0];
    let mut mega = Mega::new(&words, true);
    let kept = flash(&mega)[last..].to_vec();
    let mut words: Vec<u16> = (0..last / 2)
        .map(|n| u16::try_from(n * 7919 % 0xfff1).unwrap())
        .collect();
    words[0] = STAYS[0];
    let image = Image::from_words(Way::MEGA, &words).unwrap();
    let sent = block_on(send(&mut mega, &image, |_| {})).unwrap();
    assert_eq!(sent.bytes, last);
    let there = flash(&mega);
    assert!(there[..last] == *image.bytes() && there[last..] == kept);
}
