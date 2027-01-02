//! The ESP32-C3: what is where, and the engine.

use protobench_air::Air;
use protobench_contracts::{
    Capability, Descriptor, Drive, Engine, EngineError, Fidelity, Input, Output, PinId, PinInfo,
    PinUse, State, Stop, Time, Volt, state,
};

use crate::{
    blocks::{
        self, Adc, Aes, Analog, Bite, Block, Cause, Clocks, Dma, Each, Efuse, Flash, Front, I2c,
        Interrupts, Kept, Ledc, MOST, Map, Pins, Rmt, Rtc, Sha, Signals, Spi, Systimer, Timers,
        Uart, Usb, Wifi, i2c, ledc, spi, wifi,
    },
    chip::{self, Chip, ChipError},
    memory::Memory,
    pace::{self, CRYSTAL, NEVER, Pace},
    radio::Radio,
    riscv::{Bus, Cpu, Left, Pieces, Refused},
    rom,
};

/// How many pins it has, with those its flash is on.
const PINS: usize = 22;

/// Where the ROM is, and the memory it starts with values of its own.
const ROM: rom::Layout = rom::Layout {
    code: 0x4000_0000,
    len: 0x6_0000,
    data: 0x3ff0_0000,
    apart: 0x4_0000,
    memory: (0x3fcc_ae00, 0x3fce_0000),
};

/// Bytes of memory: 400 KB, of which the first 16 are of the cache.
const MEMORY: usize = 0x6_4000;
/// The 8 KB that are always on, and where they are; and all that is written,
/// in whole pages.
const LASTING: u32 = 0x2000;
const LASTS: u32 = 0x5000_0000;
const WRITTEN: usize = MEMORY + 0x4000;

/// Settings of a pin: its input is on, it is pulled up.
const LISTENS: u32 = 1 << 9;
const UP: u32 = 1 << 8;
const MIDDLE: u32 = 2 << 10;

static MAP: Map = Map {
    count: PINS,
    reset: &[
        (2, LISTENS | MIDDLE),
        (3, LISTENS | MIDDLE),
        (4, LISTENS | MIDDLE),
        (5, LISTENS | MIDDLE),
        (6, LISTENS | MIDDLE),
        (8, LISTENS | MIDDLE),
        (9, LISTENS | UP | MIDDLE),
        (10, LISTENS | MIDDLE),
        (11, LISTENS | MIDDLE),
        (20, LISTENS | UP | MIDDLE),
        (21, UP | MIDDLE),
    ],
    direct: &[
        (20, 0, 6, false),
        (21, 0, 6, true),
        (2, 2, 64, true),
        (4, 2, 66, true),
        (5, 2, 67, true),
        (6, 2, 63, true),
        (7, 2, 65, true),
        (10, 2, 68, true),
    ],
    taken: 0x3f << 12,
    buses: &[6..=11, 53..=54, 63..=73],
};

/// Who asks for an interrupt, by its place in the matrix.
mod source {
    pub(super) const WIFI: u32 = 0;
    pub(super) const PINS: u32 = 16;
    pub(super) const SPI: u32 = 19;
    pub(super) const UART: [u32; 2] = [21, 22];
    pub(super) const LEDC: u32 = 23;
    pub(super) const RTC: u32 = 27;
    pub(super) const RMT: u32 = 28;
    pub(super) const I2C: u32 = 29;
    pub(super) const USB: u32 = 26;
    /// Of each group, its timer and then its watchdog.
    pub(super) const TIMERS: [u32; 2] = [32, 34];
    pub(super) const SYSTIMER: u32 = 37;
    pub(super) const ADC: u32 = 43;
    pub(super) const DMA: u32 = 44;
    pub(super) const AES: u32 = 48;
    pub(super) const SHA: u32 = 49;
    pub(super) const CALLS: u32 = 50;
}

/// What does something by itself, by its place in `Soc::when`.
#[derive(Clone, Copy)]
enum Who {
    Systimer,
    Timers0,
    Timers1,
    Rtc,
    Uart0,
    Uart1,
    Usb,
    Ledc,
    Adc,
    I2c,
    Rmt,
    Spi,
    Wifi,
}

const WHO: [Who; 13] = [
    Who::Systimer,
    Who::Timers0,
    Who::Timers1,
    Who::Rtc,
    Who::Uart0,
    Who::Uart1,
    Who::Usb,
    Who::Ledc,
    Who::Adc,
    Who::I2c,
    Who::Rmt,
    Who::Spi,
    Who::Wifi,
];

/// Where the Wi-Fi of this chip has its things.
static WIFI: wifi::Shape = wifi::Shape {
    queues: 11,
    first: 0xd08,
    result: (0x2320, 76),
    events: (0xc3c, 0xc40),
    let_through: None,
    errors: (0xca8, 0xca4),
    done: (0xcb0, 0xcac),
    power: Some((0x2118, 0x211c)),
    ready: 0xd14,
    now: None,
    clock: 0x200c,
    clocks: &[wifi::Clock {
        tells: 3,
        sets: 1 << 4,
        told: 0x2018,
        from: 0x2010,
    }],
    received: 1 << 14 | 1 << 24,
    is_told: false,
    memory: 0x3fc0_0000,
    header,
};

static FRONT: wifi::FrontShape = wifi::FrontShape {
    measure: 0x144,
    measured: 0x174,
    over: 16,
};

/// It is for the station; the signal is -40 dBm and the noise -90; the channel,
/// twice; when it came; how long it is.
fn header(channel: u32, now: u32, len: u32) -> Vec<u32> {
    let mut words = vec![0; 12];
    words[0] = 1 << 28 | u32::from((-40_i8).cast_unsigned());
    words[2] = channel << 16 | channel << 20;
    words[3] = now;
    words[5] = 0xa6;
    words[11] = len;
    words
}

/// What the PWM, the I²C and the SPI of this chip have that those of others
/// do not.
static LEDC: ledc::Shape = ledc::Shape {
    signal: 45,
    limit: 4,
    most: 14,
};

static I2C: i2c::Shape = i2c::Shape {
    clock: 53,
    data: 54,
    commands: 8,
    calls: [6, 1, 3, 2, 4],
};

static SPI: spi::Shape = spi::Shape {
    clock: 63,
    comes: 64,
    goes: 65,
    chooses: &[68, 69, 70, 71, 72, 73],
};

/// All that is on the bus of the processor.
#[derive(Debug)]
struct Soc {
    memory: Memory,
    pace: Pace,
    clocks: Clocks,
    interrupts: Interrupts,
    systimer: Systimer,
    timers: Each<Timers, 2>,
    rtc: Rtc,
    efuse: Efuse,
    flash: Flash,
    cache_flash: Kept,
    pins: Pins,
    uarts: Each<Uart, 2>,
    usb: Usb,
    ledc: Ledc<6>,
    adc: Adc,
    i2c: I2c,
    rmt: Rmt,
    spi: Spi,
    wifi: Wifi,
    radio: Radio,
    fronts: Each<Front, 2>,
    /// The base band of the radio, of which nothing is known here.
    base: Kept,
    /// Two settings of the Bluetooth, which the library of the Wi-Fi makes.
    blue: Kept,
    sha: Sha,
    aes: Aes,
    dma: Dma,
    analog: Analog,
    cache: Kept,
    leads: Vec<u32>,
    system: Kept,
    guard: Kept,
    debug: Kept,
    world: Kept,
    /// Where the generator of random numbers is.
    random: u64,
    /// The tick each does something next, and the first of them.
    when: [u64; WHO.len() + 1],
    event: u64,
    sources: u64,
    line: Option<u8>,
    is_turned: bool,
    /// A pin may be driven in another way.
    is_moved: bool,
    signals: Signals,
}

state!(struct Soc {
    memory, pace, clocks, interrupts, systimer, timers, rtc, flash, cache_flash, pins, uarts, usb,
    ledc, adc, i2c, rmt, spi, wifi, radio, fronts, base, blue, sha, aes, dma, analog, cache, leads,
    system, guard, debug, world, random, when, event, sources, line, is_turned, is_moved, signals,
} leaves { efuse });

/// Where the flash is told to do something.
const FLASH_COMMAND: u32 = 0x6000_2000;

/// Where the chip is told to sleep.
const TO_SLEEP: u32 = 0x6000_8018;

/// Any but 0.
const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

/// Not in the table of what the flash is shown as.
const NOWHERE: u32 = 1 << 8;

impl Soc {
    fn new(rom: &[u8], flash: &[u8], supply: Volt) -> Self {
        let mut memory = Memory::new(rom, WRITTEN, flash);
        let written = memory.written();
        memory.map(ROM.code, ROM.len, 0);
        memory.map(ROM.data, ROM.len - ROM.apart, ROM.apart as usize);
        memory.map(0x4037_c000, MEMORY as u32, written);
        memory.map(0x3fc8_0000, MEMORY as u32 - 0x4000, written + 0x4000);
        memory.map(LASTS, 0x4000, written + MEMORY);
        let mut soc = Self {
            memory,
            pace: Pace::new(2 * CRYSTAL),
            clocks: Clocks::new(),
            interrupts: Interrupts::new(),
            systimer: Systimer::new(),
            timers: Each([0, 1].map(|n| Timers::new(0, 2 * CRYSTAL, n == 0))),
            rtc: Rtc::new(),
            efuse: Efuse::new([0x02, 0x00, 0x00, 0x00, 0x00, 0x01]),
            flash: Flash::new(),
            cache_flash: Kept::new(&[(0, 0xe0), (0x3fc, 0x3fc)], &[]),
            // Its button is up: it starts from its flash.
            pins: Pins::new(&MAP, supply, 0x08),
            uarts: Each([0, 1].map(|_| Uart::new(2 * CRYSTAL))),
            usb: Usb::new(true),
            ledc: Ledc::new(2 * CRYSTAL, &LEDC),
            adc: Adc::new(),
            i2c: I2c::new(&I2C),
            rmt: Rmt::new(2 * CRYSTAL),
            spi: Spi::new(2 * CRYSTAL, &SPI),
            wifi: Wifi::new(&WIFI),
            radio: Radio::default(),
            fronts: Each([0, 1].map(|_| Front::new(&FRONT))),
            base: Kept::new(&[(0, 0x1ffc)], &[]),
            blue: Kept::new(&[(0x4c, 0x4c), (0x848, 0x848)], &[]),
            sha: Sha::default(),
            aes: Aes::default(),
            dma: Dma::default(),
            analog: Analog::default(),
            cache: Kept::new(&[(0, 0x100), (0x3fc, 0x3fc)], CACHE),
            leads: vec![NOWHERE; 128],
            system: Kept::new(&[(0, 0xe0), (0x3f8, 0x3fc)], &[]),
            guard: Kept::new(&[(0, 0x13c), (0xffc, 0xffc)], &[]),
            debug: Kept::new(&[(0, 0x98), (0x1fc, 0x1fc)], &[]),
            world: Kept::new(&[(0, 0x60)], &[]),
            random: SEED,
            when: [NEVER; WHO.len() + 1],
            event: NEVER,
            sources: 0,
            line: None,
            is_turned: false,
            is_moved: true,
            signals: Signals::default(),
        };
        soc.look_at_all(0);
        soc
    }

    /// All but what is always on, as after a reset at `now`.
    fn reset(&mut self, cycle: u64) {
        let now = self.pace.tick(cycle);
        self.pace.change(cycle, 2 * CRYSTAL);
        self.clocks.reset();
        self.interrupts = Interrupts::new();
        self.systimer.reset(now);
        self.timers = Each([0, 1].map(|n| Timers::new(now, 2 * CRYSTAL, n == 0)));
        self.flash.reset();
        self.cache_flash.reset();
        self.pins.reset();
        self.uarts = Each([0, 1].map(|_| Uart::new(2 * CRYSTAL)));
        self.usb.reset(now);
        self.ledc = Ledc::new(2 * CRYSTAL, &LEDC);
        self.adc.reset();
        self.i2c = I2c::new(&I2C);
        self.rmt = Rmt::new(2 * CRYSTAL);
        self.spi = Spi::new(2 * CRYSTAL, &SPI);
        self.wifi = Wifi::new(&WIFI);
        self.radio.restart();
        self.fronts = Each([0, 1].map(|_| Front::new(&FRONT)));
        self.base.reset();
        self.blue.reset();
        self.signals = Signals::default();
        self.sha = Sha::default();
        self.aes = Aes::default();
        self.dma = Dma::default();
        self.analog = Analog::default();
        self.cache.reset();
        self.system.reset();
        self.guard.reset();
        self.debug.reset();
        self.world.reset();
        self.sources = 0;
        self.look_at_all(now);
        self.is_moved = true;
    }

    /// As when power comes, at the first tick.
    fn power(&mut self) {
        self.memory.clear(0);
        self.memory.first_flash();
        self.pace = Pace::new(2 * CRYSTAL);
        self.rtc = Rtc::new();
        self.flash = Flash::new();
        self.random = SEED;
        self.leads.fill(NOWHERE);
        self.show_all();
        self.pins.power();
        self.adc = Adc::new();
        self.usb.told.clear();
        self.usb.forget();
        self.radio.power();
        self.reset(0);
        self.is_turned = false;
    }

    fn show_all(&mut self) {
        for page in 0..self.leads.len() {
            self.show(page);
        }
    }

    fn who(&self, who: Who) -> &dyn Block {
        match who {
            Who::Systimer => &self.systimer,
            Who::Timers0 => &self.timers[0],
            Who::Timers1 => &self.timers[1],
            Who::Rtc => &self.rtc,
            Who::Uart0 => &self.uarts[0],
            Who::Uart1 => &self.uarts[1],
            Who::Usb => &self.usb,
            Who::Ledc => &self.ledc,
            Who::Adc => &self.adc,
            Who::I2c => &self.i2c,
            Who::Rmt => &self.rmt,
            Who::Spi => &self.spi,
            Who::Wifi => &self.wifi,
        }
    }

    fn who_mut(&mut self, who: Who) -> &mut dyn Block {
        match who {
            Who::Systimer => &mut self.systimer,
            Who::Timers0 => &mut self.timers[0],
            Who::Timers1 => &mut self.timers[1],
            Who::Rtc => &mut self.rtc,
            Who::Uart0 => &mut self.uarts[0],
            Who::Uart1 => &mut self.uarts[1],
            Who::Usb => &mut self.usb,
            Who::Ledc => &mut self.ledc,
            Who::Adc => &mut self.adc,
            Who::I2c => &mut self.i2c,
            Who::Rmt => &mut self.rmt,
            Who::Spi => &mut self.spi,
            Who::Wifi => &mut self.wifi,
        }
    }

    /// One of [`Soc::when`] does something by itself at another tick now.
    fn wake(&mut self, who: usize, at: u64) {
        // While the chip sleeps only what is always on does.
        let is_off = self.rtc.sleeps() && who != Who::Rtc as usize;
        self.when[who] = if is_off { NEVER } else { at };
        let first = self.when.iter().copied().min().unwrap_or(NEVER);
        self.is_turned |= first < self.event;
        self.event = first;
    }

    /// The radio, after something was given to it or it did something.
    fn look_at_radio(&mut self, now: u64) {
        self.radio.take(&mut self.wifi, &self.memory, now);
        self.wake(WHO.len(), self.radio.next());
    }

    /// Who was touched may do something at another time now, and ask or not.
    fn look_at(&mut self, who: Who, now: u64) {
        self.wake(who as usize, self.who(who).next());
        match who {
            Who::Systimer => {
                let alarms = u64::from(self.systimer.alarms());
                self.ask(source::SYSTIMER, 3, alarms);
            }
            Who::Timers0 | Who::Timers1 => {
                let n = who as usize - Who::Timers0 as usize;
                let asks = self.timers[n].which_ask();
                self.ask(source::TIMERS[n], 2, asks.into());
                if self.timers[n].is_bitten() {
                    self.is_turned = true;
                }
            }
            Who::Rtc => {
                let asks = self.rtc.asks();
                self.ask(source::RTC, 1, asks.into());
                self.is_turned |= self.rtc.is_bitten();
            }
            Who::Uart0 | Who::Uart1 => {
                let n = who as usize - Who::Uart0 as usize;
                let asks = self.uarts[n].asks();
                self.ask(source::UART[n], 1, asks.into());
                let was = self.signals;
                self.signals.put([6, 9][n], self.uarts[n].sends(), true);
                self.is_moved |= was != self.signals;
            }
            Who::Usb => {
                let asks = self.usb.asks();
                self.ask(source::USB, 1, asks.into());
            }
            Who::Ledc => {
                let asks = self.ledc.asks();
                self.ask(source::LEDC, 1, asks.into());
                let was = self.signals;
                self.ledc.signal(&mut self.signals, now);
                self.is_moved |= was != self.signals;
            }
            Who::Adc => {
                let asks = self.adc.asks();
                self.ask(source::ADC, 1, asks.into());
            }
            Who::I2c => {
                let asks = self.i2c.asks();
                self.ask(source::I2C, 1, asks.into());
                let was = self.signals;
                self.i2c.signal(&mut self.signals);
                self.is_moved |= was != self.signals;
            }
            Who::Rmt => {
                let asks = self.rmt.asks();
                self.ask(source::RMT, 1, asks.into());
                let was = self.signals;
                self.rmt.signal(&mut self.signals);
                self.is_moved |= was != self.signals;
            }
            Who::Spi => {
                let asks = self.spi.asks();
                self.ask(source::SPI, 1, asks.into());
                let was = self.signals;
                self.spi.signal(&mut self.signals);
                self.is_moved |= was != self.signals;
            }
            Who::Wifi => {
                let asks = self.wifi.asks();
                self.ask(source::WIFI, 1, asks.into());
                self.look_at_radio(now);
            }
        }
    }

    /// The DMA and those it works for, which never do anything by themselves.
    fn look_at_carried(&mut self) {
        let (aes, sha) = (self.aes.asks(), self.sha.asks());
        self.ask(source::DMA, 3, self.dma.which_ask().into());
        self.ask(source::AES, 1, aes.into());
        self.ask(source::SHA, 1, sha.into());
    }

    fn look_at_all(&mut self, now: u64) {
        for who in WHO {
            self.look_at(who, now);
        }
    }

    /// `count` sources from the first on ask as the bits of `which` say.
    fn ask(&mut self, first: u32, count: u32, which: u64) {
        let mask = ((1 << count) - 1) << first;
        self.sources = self.sources & !mask | which << first & mask;
        self.interrupts.hear(self.sources);
        self.choose();
    }

    fn choose(&mut self) {
        let line = self.interrupts.line();
        self.is_turned |= line != self.line;
        self.line = line;
    }

    /// Everyone does what it does by itself at `now`.
    fn turn(&mut self, now: u64) {
        if self.when[WHO.len()] <= now {
            self.radio.turn(&mut self.wifi, &mut self.memory, now);
            self.look_at(Who::Wifi, now);
        }
        for who in WHO {
            if self.when[who as usize] <= now {
                self.who_mut(who).turn(now);
                self.look_at(who, now);
            }
        }
    }

    /// The level outside of a pin is another.
    fn hear(&mut self, pin: usize, voltage: Option<Volt>, now: u64) {
        self.pins.hear(pin, voltage);
        if self.rtc.sleeps() {
            self.rtc.hears(self.pins.outside());
            self.look_at(Who::Rtc, now);
        }
        if let Some(channel) = self.adc.millivolts.get_mut(pin) {
            *channel = voltage.map_or(0.0, |voltage| voltage.0 * 1e3);
        }
        self.lead_in(now);
    }

    /// Gives the peripherals what is on the pins they listen to.
    fn lead_in(&mut self, now: u64) {
        let asks = self.pins.asks();
        self.ask(source::PINS, 1, asks.into());
        for (n, (who, signal)) in [(Who::Uart0, 6), (Who::Uart1, 9)].into_iter().enumerate() {
            self.uarts[n].hears(self.pins.heard(signal), now);
            self.look_at(who, now);
        }
        self.spi.hears(self.pins.heard(SPI.comes));
        self.i2c
            .hears(self.pins.heard(I2C.clock), self.pins.heard(I2C.data), now);
        self.look_at(Who::I2c, now);
    }

    /// The clocks were set.
    fn set_clocks(&mut self, cycle: u64) -> Option<()> {
        let (each, bus) = self.clocks.ticks()?;
        if each != self.pace.each() {
            self.pace.change(cycle, each);
            self.is_turned = true;
        }
        let now = self.pace.tick(cycle);
        for timers in self.timers.iter_mut() {
            timers.clocked(now, bus);
        }
        for uart in self.uarts.iter_mut() {
            uart.clocked(bus, now);
        }
        self.ledc.clocked(bus, now);
        self.rmt.clocked(bus);
        self.spi.clocked(bus);
        for who in [
            Who::Timers0,
            Who::Timers1,
            Who::Uart0,
            Who::Uart1,
            Who::Ledc,
        ] {
            self.look_at(who, now);
        }
        Some(())
    }

    /// Some of the blocks are as after a reset, by their bits in the two words
    /// that reset them.
    fn start_blocks(&mut self, which: u64, cycle: u64) -> Option<()> {
        if which == 0 {
            return Some(());
        }
        let (now, bus) = (self.pace.tick(cycle), self.clocks.ticks()?.1);
        let mut resets = |bits: &[u32], does: &mut dyn FnMut(&mut Self)| {
            if bits.iter().any(|bit| which >> bit & 1 == 1) {
                does(self);
            }
        };
        for (n, bit) in [(0, 2), (1, 5)] {
            resets(&[bit], &mut |soc| soc.uarts[n] = Uart::new(bus));
        }
        for (n, bit) in [(0, 13), (1, 15)] {
            resets(&[bit], &mut |soc| {
                soc.timers[n] = Timers::new(now, bus, false);
            });
        }
        resets(&[6], &mut |soc| soc.spi = Spi::new(bus, &SPI));
        resets(&[7], &mut |soc| soc.i2c = I2c::new(&I2C));
        resets(&[9], &mut |soc| soc.rmt = Rmt::new(bus));
        resets(&[11], &mut |soc| soc.ledc = Ledc::new(bus, &LEDC));
        resets(&[28], &mut |soc| soc.adc.reset());
        resets(&[29], &mut |soc| soc.systimer.reset(now));
        resets(&[33], &mut |soc| soc.aes = Aes::default());
        resets(&[34], &mut |soc| soc.sha = Sha::default());
        resets(&[38], &mut |soc| soc.dma = Dma::default());
        self.look_at_carried();
        self.lead_in(now);
        self.look_at_all(now);
        Some(())
    }

    /// Shows a page of the flash where the table says, both where it is read
    /// and where it is run.
    fn show(&mut self, page: usize) {
        let to = self.leads[page];
        let from = (to & NOWHERE == 0).then_some((to as usize & 0xff) << 16);
        let at = (page as u32) << 16;
        self.memory.show(0x3c00_0000 + at, 0x1_0000, from);
        self.memory.show(0x4200_0000 + at, 0x1_0000, from);
    }

    /// The pins that are told to stay as they are do.
    fn hold(&mut self) {
        let held = self.rtc.holds();
        if self.pins.hold(held, &self.signals) {
            self.is_moved = true;
            self.is_turned = true;
        }
    }

    /// Asks for the sum of what is in the memory that is always on, by which
    /// the ROM knows on waking that it is as it was left. How the chip
    /// reckons it is written nowhere; nobody but it does, so that it is
    /// another number is never seen.
    fn sum(&mut self, asked: u32) -> Option<()> {
        const START: u32 = 1 << 8;
        const DONE: u32 = 1 << 31;
        if asked & START == 0 {
            self.system.set(0x48, asked & !DONE);
            return Some(());
        }
        let (from, count) = (asked >> 9 & 0x7ff, (asked >> 20 & 0x7ff) + 1);
        let mut sum = !0u32;
        for word in from..from + count {
            let word: [u8; 4] = self.memory.near(LASTS + word * 4 % LASTING)?;
            sum = (0..32).fold(sum ^ u32::from_le_bytes(word), |sum, _| {
                sum >> 1 ^ if sum & 1 == 0 { 0 } else { 0xedb8_8320 }
            });
        }
        self.system.set(0x4c, !sum);
        self.system.set(0x48, asked | DONE);
        Some(())
    }

    /// The next random number.
    const fn random(&mut self) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 32) as u32
    }

    fn read_register(&mut self, at: u32, now: u64) -> Option<u32> {
        let (block, at) = (at >> 12 & 0xfff, at & 0xfff);
        match block {
            0x00 => self.touch(Who::Uart0, now, |uart| uart.read(at, now)),
            0x10 => self.touch(Who::Uart1, now, |uart| uart.read(at, now)),
            0x02 => self.flash.read(at, now),
            0x03 => self.cache_flash.read(at, now),
            0x04 => self.pins.read(at, now),
            0x05 | 0x06 => self.fronts[block as usize - 5].read(at, now),
            0x08 if at < 0x800 => self.rtc.read(at, now),
            0x08 => self.efuse.read(at - 0x800, now),
            0x09 => self.pins.read_mux(at),
            0x0e => self.analog.read(at, now),
            0x11 => self.blue.read(at, now),
            0x13 => self.touch(Who::I2c, now, |i2c| i2c.read(at, now)),
            0x16 => self.rmt.read(at, now),
            0x19 => self.ledc.read(at, now),
            0x1c | 0x1d => self.base.read((block - 0x1c) << 12 | at, now),
            0x1f => self.timers[0].read(at, now),
            0x20 => self.timers[1].read(at, now),
            0x23 => self.systimer.read(at, now),
            0x24 => self.spi.read(at, now),
            0x26 if at == 0xb0 => Some(self.random()),
            0x26 => self.system.read(at, now),
            0x33..=0x35 => self.wifi.read((block - 0x33) << 12 | at, now),
            0x3a => self.aes.read(at, now),
            0x3b => self.sha.read(at, now),
            0x3f => self.dma.read(at, now),
            0x40 => self.adc.read(at, now),
            0x43 => self.touch(Who::Usb, now, |usb| usb.read(at, now)),
            0xc0 => self.clocks.read(at, now),
            0xc1 => self.guard.read(at, now),
            0xc2 => self.interrupts.read(at, now),
            0xc4 => self.cache.read(at, now),
            0xc5 => self.leads.get(at as usize / 4).copied(),
            0xce => self.debug.read(at, now),
            0xd0 => self.world.read(at, now),
            _ => None,
        }
    }

    fn touch<T>(&mut self, who: Who, now: u64, does: impl FnOnce(&mut dyn Block) -> T) -> T {
        let did = does(self.who_mut(who));
        self.look_at(who, now);
        did
    }

    fn write_register(&mut self, at: u32, value: u32, cycle: u64) -> Option<()> {
        let now = self.pace.tick(cycle);
        let (block, at) = (at >> 12 & 0xfff, at & 0xfff);
        match block {
            0x00 => self.touch(Who::Uart0, now, |uart| uart.write(at, value, now)),
            0x10 => self.touch(Who::Uart1, now, |uart| uart.write(at, value, now)),
            0x02 => {
                self.flash.write(at, value, now)?;
                if let Some(changed) = self.flash.work(self.memory.flash(), now)? {
                    self.memory.flash_changed(changed);
                }
                Some(())
            }
            0x03 => self.cache_flash.write(at, value, now),
            0x04 | 0x09 => {
                if block == 4 {
                    self.pins.write(at, value, now)?;
                } else {
                    self.pins.write_mux(at, value)?;
                }
                self.is_moved = true;
                self.is_turned = true;
                self.lead_in(now);
                Some(())
            }
            0x05 | 0x06 => self.fronts[block as usize - 5].write(at, value, now),
            0x08 if at < 0x800 => {
                self.rtc.hears(self.pins.outside());
                self.touch(Who::Rtc, now, |rtc| rtc.write(at, value, now))?;
                self.hold();
                Some(())
            }
            0x08 => self.efuse.write(at - 0x800, value, now),
            0x0e => self.analog.write(at, value, now),
            0x11 => self.blue.write(at, value, now),
            0x13 => self.touch(Who::I2c, now, |i2c| i2c.write(at, value, now)),
            0x16 => self.touch(Who::Rmt, now, |rmt| rmt.write(at, value, now)),
            0x19 => self.touch(Who::Ledc, now, |ledc| ledc.write(at, value, now)),
            0x1c | 0x1d => self.base.write((block - 0x1c) << 12 | at, value, now),
            0x1f => self.touch(Who::Timers0, now, |timers| timers.write(at, value, now)),
            0x20 => self.touch(Who::Timers1, now, |timers| timers.write(at, value, now)),
            0x23 => self.touch(Who::Systimer, now, |timer| timer.write(at, value, now)),
            0x24 => self.touch(Who::Spi, now, |spi| spi.write(at, value, now)),
            0x26 => {
                // The Wi-Fi is let go after it was held.
                if at == 0x18 && self.system.get(at) & !value & 1 << 2 != 0 {
                    self.wifi.restart();
                    self.radio.restart();
                }
                if at == 0x48 {
                    return self.sum(value);
                }
                self.system.write(at, value, now)
            }
            0x33..=0x35 => {
                let at = (block - 0x33) << 12 | at;
                self.touch(Who::Wifi, now, |wifi| wifi.write(at, value, now))
            }
            0x3a => {
                self.aes.write(at, value, now)?;
                if let Some(count) = self.aes.waits() {
                    let text = self.dma.take(&mut self.memory, blocks::AES, (count, 16))?;
                    let done = self.aes.through(&text)?;
                    self.dma.give(&mut self.memory, blocks::AES, &done)?;
                }
                self.look_at_carried();
                Some(())
            }
            0x3b => {
                self.sha.write(at, value, now)?;
                if let Some((count, mut is_first)) = self.sha.waits() {
                    let text = self.dma.take(&mut self.memory, blocks::SHA, (count, 64))?;
                    for block in text.as_chunks::<4>().0.as_chunks().0 {
                        self.sha.take(block.map(u32::from_le_bytes), is_first);
                        is_first = false;
                    }
                }
                self.look_at_carried();
                Some(())
            }
            0x3f => {
                self.dma.write(at, value, now)?;
                self.look_at_carried();
                Some(())
            }
            0x40 => self.touch(Who::Adc, now, |adc| adc.write(at, value, now)),
            0x43 => self.touch(Who::Usb, now, |usb| usb.write(at, value, now)),
            0xc0 => {
                let (held, ticks) = (self.clocks.held(), self.clocks.ticks());
                self.clocks.write(at, value, now)?;
                // A program calls itself through here all the time, to go from
                // one of its tasks to another, and no clock changes for that.
                if self.clocks.ticks() != ticks {
                    self.set_clocks(cycle)?;
                }
                let calls = self.clocks.calls();
                self.ask(source::CALLS, 4, calls.into());
                self.start_blocks(self.clocks.held() & !held, cycle)
            }
            0xc1 => self.guard.write(at, value, now),
            0xc2 => {
                self.interrupts.write(at, value, now)?;
                self.choose();
                Some(())
            }
            0xc4 => {
                let value = match at {
                    // What the cache is asked to do, it has done.
                    0x1c => value & !3 | 1 << 2,
                    0x28 => value & !1 | 1 << 1,
                    0x34 => value & !1 | 1 << 1,
                    0x40 => value | 1 << 3,
                    0xcc => value & 3 | (value & 1) << 2,
                    0xb0 => 1,
                    _ => value,
                };
                self.cache.write(at, value, now)
            }
            0xc5 => {
                let page = at as usize / 4;
                *self.leads.get_mut(page)? = value & 0x1ff;
                self.show(page);
                Some(())
            }
            0xce => self.debug.write(at, value, now),
            0xd0 => self.world.write(at, value, now),
            _ => None,
        }
    }
}

/// What the registers of the cache hold after a reset.
const CACHE: &[(u32, u32)] = &[
    (0x04, 3),
    (0x08, 5),
    (0x1c, 1 << 2),
    (0x28, 1 << 1),
    (0x34, 1 << 1),
    (0x40, 1 << 3),
    (0x54, 0x4200_0000),
    (0x58, 0x427f_ffff),
    (0x5c, 0x3c00_0000),
    (0x60, 0x3c7f_ffff),
    (0x94, !0),
    (0x9c, !0),
    (0xac, 5),
    (0xb0, 1),
    (0xb8, 7),
    (0xc8, 7),
    (0xd0, 1),
    (0xe0, 0x800),
    (0xe4, 0x800),
    (0xe8, 0xff),
    (0x100, 1),
    (0x3fc, 0x0200_7160),
];

/// What is at an address of a peripheral, for who reads why a run stopped.
fn name(at: u32) -> &'static str {
    match at >> 12 & 0xfff {
        0x00 => "the serial port 0",
        0x02 | 0x03 => "the controller of the flash",
        0x04 | 0x09 => "the pins",
        0x05 | 0x06 | 0x1c | 0x1d => "the radio",
        0x08 if at & 0xfff >= 0x800 => "the fuses",
        0x08 => "the part that is always on",
        0x0e => "the analog part",
        0x10 => "the serial port 1",
        0x11 => "the Bluetooth",
        0x13 => "the I²C port",
        0x16 => "the remote control (RMT)",
        0x19 => "the PWM (LEDC)",
        0x1f | 0x20 => "a group of timers",
        0x23 => "the timer of the system",
        0x24 => "the SPI port",
        0x2b => "the CAN port",
        0x2d => "the I²S port",
        0x33..=0x35 => "the Wi-Fi",
        0x3a => "the AES block",
        0x3b => "the hash block",
        0x3c => "the RSA block",
        0x3f => "the DMA",
        0x40 => "the analog converter",
        0x43 => "the USB port",
        0xc0 => "the clocks",
        _ => "a peripheral",
    }
}

impl Bus for Soc {
    #[inline]
    fn code(&self, at: u32) -> Option<u32> {
        if at < 0x4000_0000 {
            return None;
        }
        if let Some(word) = self.memory.near(at) {
            return Some(u32::from_le_bytes(word));
        }
        let [a, b] = self.memory.near(at)?;
        Some(u32::from_le_bytes([a, b, 0, 0]))
    }

    #[inline]
    fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        self.memory.near(at)
    }

    #[inline]
    fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool {
        self.memory.keep(at, bytes)
    }

    fn read(&mut self, at: u32, _: u32, cycle: u64) -> Result<u32, Refused> {
        if at >> 28 != 6 {
            return Err(Refused::Absent);
        }
        let now = self.pace.tick(cycle);
        let word = self
            .read_register(at & !3, now)
            .ok_or_else(|| Refused::Unsupported(format!("reading 0x{at:08x}, of {}", name(at))))?;
        Ok(word >> (8 * (at & 3)))
    }

    fn write(&mut self, at: u32, len: u32, value: u32, cycle: u64) -> Result<(), Refused> {
        if at >> 28 != 6 {
            let bytes = &value.to_le_bytes()[..len as usize];
            if !self.memory.write(at, bytes) {
                return Err(Refused::Absent);
            }
            self.is_turned |= self.memory.is_rewritten();
            return Ok(());
        }
        let done = if len == 4 && at.is_multiple_of(4) {
            self.write_register(at, value, cycle)
        } else {
            None
        };
        self.is_turned |= self.memory.is_rewritten();
        done.ok_or_else(|| {
            if at == FLASH_COMMAND {
                return Refused::Unsupported(self.flash.about(value));
            }
            if at == TO_SLEEP {
                return Refused::Unsupported("a light sleep".into());
            }
            Refused::Unsupported(format!(
                "writing 0x{value:x} at 0x{at:08x}, of {}",
                name(at)
            ))
        })
    }

    #[inline]
    fn turned(&mut self) -> bool {
        // A pin that may have moved is told at once, and not when the next
        // thing happens.
        std::mem::take(&mut self.is_turned) || self.is_moved
    }

    fn rewritten(&mut self) -> bool {
        self.memory.rewritten()
    }

    fn runs(&mut self, from: u32, to: u32) {
        self.memory.runs(from, to);
    }
}

/// An ESP32-C3 with 4 MB of flash inside, as on nearly every board.
#[derive(Debug)]
pub struct Esp32c3 {
    descriptor: Descriptor,
    cpu: Cpu,
    pieces: Pieces,
    soc: Soc,
    /// How each pin was last said to drive.
    shown: [Drive; PINS],
    now: Time,
}

state!(struct Esp32c3 { cpu, soc, shown, now } leaves { descriptor, pieces });

impl Chip for Esp32c3 {
    const ROM: &[u8] = include_bytes!("../rom/esp32c3_rev3_rom.elf");

    const TALKS: [PinId; 2] = [PinId(21), PinId(20)];

    fn new(rom: &[u8], image: &[u8], supply: Volt) -> Result<Self, ChipError> {
        let rom = rom::read(rom, ROM).map_err(ChipError::Rom)?;
        Ok(Self {
            descriptor: Descriptor {
                name: "esp32c3".into(),
                fidelity: Fidelity::Instruction,
                capabilities: vec![
                    Capability::Gpio,
                    Capability::Timers,
                    Capability::Uart,
                    Capability::Pwm,
                    Capability::Adc,
                    Capability::I2c,
                    Capability::Spi,
                    Capability::Interrupts,
                ],
                pins: (0..PINS)
                    .map(|pin| PinInfo {
                        name: format!("GPIO{pin}"),
                    })
                    .collect(),
            },
            cpu: Cpu::new(ROM.code),
            pieces: Pieces::new(),
            soc: Soc::new(&rom, &chip::flash(image)?, supply),
            shown: [Drive::HighZ; PINS],
            now: Time::ZERO,
        })
    }

    fn set_air(&mut self, air: Air) {
        self.soc.radio.set_air(air);
        self.soc.look_at_radio(pace::clock().cycles_at(self.now));
    }

    fn air(&self) -> Option<&Air> {
        self.soc.radio.air()
    }

    fn change_air<T>(&mut self, at: Time, how: impl FnOnce(&mut Air) -> T) -> Option<T> {
        self.come(at);
        let done = self.soc.radio.air_mut().map(how);
        self.soc.look_at_radio(pace::clock().cycles_at(self.now));
        done
    }

    fn frames_lost(&self) -> u32 {
        self.soc.radio.lost
    }

    fn pin_use(&self, pin: PinId) -> PinUse {
        let pin = usize::from(pin.0);
        let Some(drive) = self.shown.get(pin) else {
            return PinUse::default();
        };
        let pins = &self.soc.pins;
        let is_measured = u32::from(self.soc.adc.measured) >> pin & 1 != 0;
        pins.uses.of(pin, *drive, is_measured, pins.is_on_bus(pin))
    }
}

impl Esp32c3 {
    /// How many bytes are surely kept for [`Esp32c3::take_usb`].
    pub const TOLD: usize = MOST / 2;

    /// The processor, to look at.
    pub const fn cpu(&self) -> &Cpu {
        &self.cpu
    }

    /// Types on the computer at the other end of the USB cable, at an instant
    /// of the bench.
    pub fn type_usb(&mut self, at: Time, bytes: &[u8]) {
        self.come(at);
        self.soc.usb.hears(bytes);
        self.soc
            .look_at(Who::Usb, pace::clock().cycles_at(self.now));
    }

    /// What the computer at the other end of the USB cable got since it was
    /// last asked, and when. It is not part of what [`Engine::snapshot`] keeps,
    /// and only the last [`Esp32c3::TOLD`] are there for who asks late.
    pub fn take_usb(&mut self) -> Vec<(Time, u8)> {
        let told = std::mem::take(&mut self.soc.usb.told);
        told.into_iter()
            .map(|(tick, byte)| (pace::clock().time_of(tick), byte))
            .collect()
    }

    /// It is `at` now. One that waited for an interrupt went on waiting until
    /// then, as it does when it is taken there by [`Engine::advance`].
    fn come(&mut self, at: Time) {
        self.now = self.now.max(at);
        if self.cpu.waits && self.soc.line.is_none() {
            let until = self.soc.pace.cycle(pace::after(self.now));
            self.cpu.wait(until.max(self.cpu.cycles));
        }
    }

    /// Starts again, for a reason.
    fn start(&mut self, bite: Bite) {
        let now = self.soc.pace.tick(self.cpu.cycles);
        let cause = match bite {
            Bite::Interrupt => return,
            Bite::Processor => Cause::SoftwareProcessor,
            Bite::System => Cause::Software,
            Bite::Chip => Cause::Power,
        };
        self.start_for(bite, cause, now);
    }

    fn start_for(&mut self, bite: Bite, cause: Cause, now: u64) {
        self.cpu.restart(ROM.code);
        if bite == Bite::Chip {
            self.soc.rtc = Rtc::new();
        }
        self.soc.rtc.start(cause, now);
        self.soc.hold();
        if bite != Bite::Processor {
            self.soc.reset(self.cpu.cycles);
        }
        self.soc.look_at_all(now);
    }

    /// Whether something asked for a new start, and does it.
    fn starts_again(&mut self) {
        let now = self.soc.pace.tick(self.cpu.cycles);
        if let Some(is_asleep) = self.soc.rtc.turns() {
            self.soc.hold();
            self.soc.pins.is_off = is_asleep;
            if is_asleep {
                self.cpu.restart(ROM.code);
                self.cpu.waits = true;
                self.soc.reset(self.cpu.cycles);
            } else {
                // All that was written is gone but for what is always on, and
                // so is what the computer sent to a port that was not there.
                self.soc.memory.clear(WRITTEN - MEMORY);
                self.soc.usb.forget();
                self.start_for(Bite::System, Cause::Sleep, now);
            }
        } else if let Some(bite) = self.soc.rtc.again() {
            self.start(bite);
        } else if let Some(bite) = self.soc.timers.iter_mut().find_map(Timers::bite) {
            let cause = match bite {
                Bite::Processor => Cause::MainDogProcessor,
                _ => Cause::MainDog,
            };
            self.start_for(bite, cause, now);
        } else if let Some(bite) = self.soc.rtc.bite() {
            let cause = match bite {
                Bite::Processor => Cause::SlowDogProcessor,
                Bite::Chip => Cause::SlowDogChip,
                _ => Cause::SlowDog,
            };
            self.start_for(bite, cause, now);
        }
    }

    /// Tells how the pins drive, where that is new.
    fn show(&mut self, out: &mut Vec<Output>) {
        if !std::mem::take(&mut self.soc.is_moved) {
            return;
        }
        for (pin, shown) in self.shown.iter_mut().enumerate() {
            let drive = self.soc.pins.drive(pin, &self.soc.signals);
            if drive != *shown {
                *shown = drive;
                let pins = &mut self.soc.pins;
                if pins.uses.is_new(pin, drive) && !pins.is_on_bus(pin) {
                    pins.uses.drives(pin, drive);
                }
                out.push(Output::Drive {
                    pin: PinId(pin as u16),
                    drive,
                });
            }
        }
    }
}

impl Engine for Esp32c3 {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        let tick = if self.soc.is_moved || self.soc.is_turned {
            return Some(self.now);
        } else if self.cpu.waits && self.soc.line.is_none() {
            self.soc.event
        } else {
            self.soc.event.min(self.soc.pace.tick(self.cpu.cycles))
        };
        (tick != NEVER).then(|| pace::clock().time_of(tick).max(self.now))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        let mut end = pace::after(deadline);
        let mut at = pace::clock().cycles_at(self.now);
        let had = out.len();
        loop {
            // What happened is told, and goes on to the end of its instant.
            self.show(out);
            if out.len() > had {
                end = end.min(at + 1);
            }
            if self.soc.memory.is_rewritten() && self.soc.memory.rewritten() {
                self.pieces.forget();
            }
            self.cpu.line = self.soc.line;
            self.soc.is_turned = false;
            let limit = self.soc.event.min(end);
            let until = self.soc.pace.cycle(limit);
            if self.cpu.cycles < until {
                let left = self.pieces.run(&mut self.cpu, &mut self.soc, until);
                match left {
                    Left::There => {}
                    Left::Turned => {
                        // The one that did it began the cycle before.
                        at = self
                            .soc
                            .pace
                            .tick(self.cpu.cycles.saturating_sub(1))
                            .max(at);
                        self.starts_again();
                        continue;
                    }
                    Left::Waits => self.cpu.wait(until),
                    Left::Unsupported(what) => {
                        self.now = pace::clock().time_of(self.soc.pace.tick(self.cpu.cycles));
                        return Err(EngineError::Unsupported(what));
                    }
                }
            }
            if self.soc.event < end {
                // One set to an instant that is past is due now.
                at = self.soc.event.max(at);
                self.soc.turn(at);
                self.soc.is_turned = false;
                self.starts_again();
                continue;
            }
            break;
        }
        if out.len() > had {
            self.now = pace::clock().time_of(at);
            Ok(Stop::Output)
        } else {
            self.now = deadline;
            Ok(Stop::Deadline)
        }
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.come(at);
        match input {
            Input::Pin { pin, voltage } if usize::from(pin.0) < PINS => {
                let now = pace::clock().cycles_at(at);
                self.soc.hear(pin.0.into(), voltage, now);
                if self.soc.rtc.is_bitten() {
                    self.starts_again();
                }
                Ok(())
            }
            _ => Err(EngineError::Unsupported(format!("the input {input:?}"))),
        }
    }

    fn reset(&mut self) {
        self.cpu = Cpu::new(ROM.code);
        self.soc.power();
        self.shown = [Drive::HighZ; PINS];
        self.now = Time::ZERO;
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        self.save(to);
        Ok(())
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        self.restore(from)?;
        self.soc.usb.told.clear();
        self.soc.show_all();
        Ok(())
    }
}
