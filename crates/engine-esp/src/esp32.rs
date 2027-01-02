//! The ESP32, the first of them: what is where, its two processors, and the
//! engine.

mod adc;
mod aes;
mod air;
mod analog;
mod cache;
mod dport;
mod efuse;
mod flash;
mod i2c;
mod ledc;
mod pads;
mod pins;
mod rmt;
mod rtc;
mod sha;
mod spi;
mod timers;
mod uart;

use protobench_air::Air;
use protobench_contracts::{
    Capability, Descriptor, Drive, Engine, EngineError, Fidelity, Input, Output, PinId, PinInfo,
    PinUse, State, Stop, Time, Volt, state,
};

use self::{
    adc::Adc,
    aes::Aes,
    air::{FRONT, WIFI},
    analog::Analog,
    cache::Cache,
    dport::Dport,
    efuse::Efuse,
    flash::Flash,
    ledc::Groups,
    pins::{PINS, Pins},
    rmt::Rmt,
    rtc::{Cause, Rtc},
    sha::Sha,
    timers::Group,
    uart::Port,
};
use crate::{
    blocks::{Bite, Block, Each, Front, Kept, Signals, Wifi},
    chip::{self, Chip, ChipError},
    memory::Memory,
    pace::{self, CRYSTAL, NEVER, Pace},
    radio::Radio,
    riscv::{Bus, Left, Refused},
    rom,
    xtensa::{Cpu, Pieces},
};

/// Where the ROM is, and the memory it starts with values of its own.
const ROM: rom::Layout = rom::Layout {
    code: 0x4000_0000,
    len: 0x7_0000,
    data: 0x3ff9_0000,
    apart: 0x6_0000,
    memory: (0x3ffa_e000, 0x4000_0000),
};

/// Bytes of the memory only code and whole words are in, of the other, and of
/// each of the two that are always on.
const FOR_CODE: usize = 0x3_0000;
const FOR_DATA: usize = 0x5_2000;
const ALWAYS_ON: usize = 0x2000;
const WRITTEN: usize = FOR_CODE + FOR_DATA + 2 * ALWAYS_ON;

/// What the two processors say they are.
const NAMES: [u32; 2] = [0xcdcd, 0xabab];

/// Cycles the two processors go one ahead of the other at most, while neither
/// touches anything but memory.
const SLICE: u64 = 256;

/// Who asks for an interrupt, by its place among them.
mod source {
    pub(super) const WIFI: usize = 0;
    pub(super) const TIMERS: [usize; 2] = [14, 18];
    pub(super) const PINS: usize = 22;
    pub(super) const CALLS: usize = 24;
    pub(super) const UART: usize = 34;
    pub(super) const SPI: usize = 30;
    pub(super) const LEDC: usize = 43;
    pub(super) const RTC: usize = 46;
    pub(super) const RMT: usize = 47;
    pub(super) const I2C: usize = 49;
}

/// The signals of the serial ports.
const UART: [u8; 3] = [14, 17, 198];

/// What does something by itself, by its place in `Soc::when`.
#[derive(Clone, Copy)]
enum Who {
    Timers0,
    Timers1,
    Rtc,
    Uart0,
    Uart1,
    Uart2,
    Adc,
    Ledc,
    Rmt,
    I2c0,
    I2c1,
    Spi2,
    Spi3,
    Wifi,
}

const WHO: [Who; 14] = [
    Who::Timers0,
    Who::Timers1,
    Who::Rtc,
    Who::Uart0,
    Who::Uart1,
    Who::Uart2,
    Who::Adc,
    Who::Ledc,
    Who::Rmt,
    Who::I2c0,
    Who::I2c1,
    Who::Spi2,
    Who::Spi3,
    Who::Wifi,
];
const PORTS: [Who; 3] = [Who::Uart0, Who::Uart1, Who::Uart2];
const I2C: [Who; 2] = [Who::I2c0, Who::I2c1];

/// All that is on the bus of the processors.
#[derive(Debug)]
struct Soc {
    memory: Memory,
    pace: Pace,
    dport: Dport,
    rtc: Rtc,
    efuse: Efuse,
    flash: Flash,
    cache_flash: Kept,
    pins: Pins,
    uarts: Each<Port, 3>,
    timers: Each<Group, 2>,
    adc: Adc,
    ledc: Groups,
    rmt: Rmt,
    i2c: Each<i2c::Port, 2>,
    spi: Each<spi::Port, 2>,
    aes: Aes,
    wifi: Wifi,
    radio: Radio,
    front: Front,
    /// The base band of the radio, of which nothing is known here.
    base: Kept,
    /// More of the radio, and two parts of the Bluetooth, which the Wi-Fi sets
    /// up too. Nothing is known of them either.
    others: Each<Kept, 3>,
    caches: Each<Cache, 2>,
    sha: Sha,
    analog: Analog,
    /// The settings of the system.
    system: Kept,
    /// The sound ports, which are only here to be told to be still.
    sound: Each<Kept, 2>,
    /// Which pages of the flash are shown, to each processor.
    leads: Vec<u32>,
    /// Where the generator of random numbers is.
    random: u64,
    /// The tick each does something next, the radio last, and the first of
    /// them.
    when: [u64; WHO.len() + 1],
    event: u64,
    /// The tick of the last access to a register.
    touched: u64,
    is_turned: bool,
    /// A pin may be driven in another way.
    is_moved: bool,
    signals: Signals,
}

state!(struct Soc {
    memory, pace, dport, rtc, efuse, flash, cache_flash, pins, uarts, timers, adc, ledc, rmt, i2c,
    spi, aes, wifi, radio, front, base, others, caches, sha, analog, system, sound, leads, random, when, event, touched, is_turned, is_moved, signals,
} leaves {});

/// Any but 0.
const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

/// The words of the table of what the flash is shown as, for one processor;
/// that of the other comes after. This is the bit of one that shows nothing.
const LEADS: usize = 0x800;
const NOWHERE: u32 = 1 << 8;
/// How many of them are where the flash is read, and where the first of those
/// where it is run is.
const READ: usize = 64;
const RUN: usize = 77;

/// Where the flash is told to do something.
const FLASH_COMMAND: u32 = 0x3ff4_2000;

fn base() -> Kept {
    Kept::new(&[(0, 0x1ffc)], &[])
}

fn other() -> Kept {
    Kept::new(&[(0, 0xffc)], &[])
}

fn sound() -> Kept {
    Kept::new(&[(0, 0xbc)], &[(0xac, 1 << 21 | 1 << 20)])
}

impl Soc {
    fn new(rom: &[u8], flash: &[u8], supply: Volt) -> Self {
        let mut memory = Memory::new(rom, WRITTEN, flash);
        let written = memory.written();
        let slow = written + FOR_CODE + FOR_DATA;
        memory.map(ROM.code, ROM.len, 0);
        memory.map(ROM.data, ROM.len - ROM.apart, ROM.apart as usize);
        memory.map(0x4007_0000, FOR_CODE as u32, written);
        memory.map(0x3ffa_e000, FOR_DATA as u32, written + FOR_CODE);
        memory.map(0x5000_0000, ALWAYS_ON as u32, slow);
        memory.map(0x3ff8_0000, ALWAYS_ON as u32, slow + ALWAYS_ON);
        memory.map(0x400c_0000, ALWAYS_ON as u32, slow + ALWAYS_ON);
        let mut soc = Self {
            memory,
            pace: Pace::new(CRYSTAL),
            dport: Dport::new(),
            rtc: Rtc::new(),
            efuse: Efuse::new([0x02, 0x00, 0x00, 0x00, 0x00, 0x01]),
            flash: Flash::new(),
            cache_flash: Kept::new(&[(0, 0x3fc)], &[]),
            // Its button is up: it starts from its flash.
            pins: Pins::new(supply, 0x13),
            uarts: Each([0; 3].map(|_| Port::new(CRYSTAL))),
            timers: Each([0, 1].map(|n| Group::new(0, CRYSTAL, n == 0))),
            adc: Adc::new(),
            ledc: Groups::new(CRYSTAL),
            rmt: Rmt::new(CRYSTAL),
            i2c: Each([0, 1].map(|n| i2c::Port::new(n, CRYSTAL))),
            spi: Each([0, 1].map(|n| spi::Port::new(n, CRYSTAL))),
            aes: Aes::default(),
            wifi: Wifi::new(&WIFI),
            radio: Radio::default(),
            front: Front::new(&FRONT),
            base: base(),
            others: Each([(); 3].map(|()| other())),
            caches: Each([(); 2].map(|()| Cache::new())),
            sha: Sha::default(),
            analog: Analog::new(),
            system: Kept::new(&[(0, 0x3c), (0x7c, 0xa0)], SYSTEM),
            sound: Each([sound(), sound()]),
            leads: vec![NOWHERE; 2 * LEADS],
            random: SEED,
            when: [NEVER; WHO.len() + 1],
            event: NEVER,
            touched: 0,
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
        self.pace.change(cycle, CRYSTAL);
        self.dport = Dport::new();
        self.flash.reset();
        self.cache_flash.reset();
        self.pins.reset();
        self.uarts = Each([0; 3].map(|_| Port::new(CRYSTAL)));
        self.timers = Each([0, 1].map(|n| Group::new(now, CRYSTAL, n == 0)));
        self.adc.reset();
        self.efuse.reset();
        self.ledc = Groups::new(CRYSTAL);
        self.rmt = Rmt::new(CRYSTAL);
        self.i2c = Each([0, 1].map(|n| i2c::Port::new(n, CRYSTAL)));
        self.spi = Each([0, 1].map(|n| spi::Port::new(n, CRYSTAL)));
        self.aes = Aes::default();
        self.wifi = Wifi::new(&WIFI);
        self.radio.restart();
        self.front = Front::new(&FRONT);
        self.base.reset();
        self.others.iter_mut().for_each(Kept::reset);
        self.caches.iter_mut().for_each(Cache::forget);
        self.sha = Sha::default();
        self.analog = Analog::new();
        self.system.reset();
        self.sound = Each([sound(), sound()]);
        self.signals = Signals::default();
        self.look_at_all(now);
        self.is_moved = true;
    }

    /// As when power comes, at the first tick.
    fn power(&mut self) {
        self.memory.clear(0);
        self.memory.first_flash();
        self.pace = Pace::new(CRYSTAL);
        self.rtc = Rtc::new();
        self.flash = Flash::new();
        self.random = SEED;
        self.leads.fill(NOWHERE);
        self.show_all();
        self.pins.power();
        self.adc.power();
        self.radio.power();
        self.reset(0);
        self.touched = 0;
        self.is_turned = false;
    }

    fn who(&self, who: Who) -> &dyn Block {
        match who {
            Who::Timers0 => &self.timers[0],
            Who::Timers1 => &self.timers[1],
            Who::Rtc => &self.rtc,
            Who::Uart0 => &self.uarts[0],
            Who::Uart1 => &self.uarts[1],
            Who::Uart2 => &self.uarts[2],
            Who::Adc => &self.adc,
            Who::Ledc => &self.ledc,
            Who::Rmt => &self.rmt,
            Who::I2c0 => &self.i2c[0],
            Who::I2c1 => &self.i2c[1],
            Who::Spi2 => &self.spi[0],
            Who::Spi3 => &self.spi[1],
            Who::Wifi => &self.wifi,
        }
    }

    fn who_mut(&mut self, who: Who) -> &mut dyn Block {
        match who {
            Who::Timers0 => &mut self.timers[0],
            Who::Timers1 => &mut self.timers[1],
            Who::Rtc => &mut self.rtc,
            Who::Uart0 => &mut self.uarts[0],
            Who::Uart1 => &mut self.uarts[1],
            Who::Uart2 => &mut self.uarts[2],
            Who::Adc => &mut self.adc,
            Who::Ledc => &mut self.ledc,
            Who::Rmt => &mut self.rmt,
            Who::I2c0 => &mut self.i2c[0],
            Who::I2c1 => &mut self.i2c[1],
            Who::Spi2 => &mut self.spi[0],
            Who::Spi3 => &mut self.spi[1],
            Who::Wifi => &mut self.wifi,
        }
    }

    /// Who has that place does something next at `at`.
    fn wake(&mut self, who: usize, at: u64) {
        self.when[who] = at;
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
            Who::Timers0 | Who::Timers1 => {
                let n = who as usize - Who::Timers0 as usize;
                self.ask(source::TIMERS[n], 4, self.timers[n].which_ask());
                self.is_turned |= self.timers[n].is_bitten();
            }
            Who::Rtc => {
                self.ask(source::RTC, 1, self.rtc.asks().into());
                self.is_turned |= self.rtc.is_bitten();
            }
            Who::Uart0 | Who::Uart1 | Who::Uart2 => {
                let n = who as usize - Who::Uart0 as usize;
                self.ask(source::UART + n, 1, self.uarts[n].asks().into());
                let was = self.signals;
                self.signals.put(UART[n], self.uarts[n].sends(), true);
                self.is_moved |= was != self.signals;
            }
            Who::Wifi => {
                self.ask(source::WIFI, 1, self.wifi.asks().into());
                self.look_at_radio(now);
            }
            // It asks nobody: the program looks at it.
            Who::Adc => {}
            Who::Ledc => {
                self.ask(source::LEDC, 1, self.ledc.asks().into());
                let was = self.signals;
                self.ledc.signal(&mut self.signals, now);
                self.is_moved |= was != self.signals;
            }
            Who::Rmt => {
                self.ask(source::RMT, 1, self.rmt.asks().into());
                let was = self.signals;
                self.rmt.signal(&mut self.signals);
                self.is_moved |= was != self.signals;
            }
            Who::I2c0 | Who::I2c1 => {
                let n = who as usize - Who::I2c0 as usize;
                self.ask(source::I2C + n, 1, self.i2c[n].asks().into());
                let was = self.signals;
                self.i2c[n].port.signal(&mut self.signals);
                self.is_moved |= was != self.signals;
            }
            Who::Spi2 | Who::Spi3 => {
                let n = who as usize - Who::Spi2 as usize;
                self.ask(source::SPI + n, 1, self.spi[n].asks().into());
                let was = self.signals;
                self.spi[n].port.signal(&mut self.signals);
                self.is_moved |= was != self.signals;
            }
        }
    }

    fn look_at_all(&mut self, now: u64) {
        for who in WHO {
            self.look_at(who, now);
        }
    }

    /// `count` sources from the first on ask as the bits of `which` say.
    fn ask(&mut self, first: usize, count: usize, which: u32) {
        self.is_turned |= self.dport.ask(first, count, which);
    }

    /// Everyone does what it does by itself at `now`.
    fn turn(&mut self, now: u64) {
        for who in WHO {
            if self.when[who as usize] <= now {
                self.who_mut(who).turn(now);
                self.look_at(who, now);
            }
        }
        if self.when[WHO.len()] <= now {
            self.radio.turn(&mut self.wifi, &mut self.memory, now);
            self.look_at(Who::Wifi, now);
        }
    }

    /// The level outside of a pin is another.
    fn hear(&mut self, pin: usize, voltage: Option<Volt>, now: u64) {
        self.pins.hear(pin, voltage);
        self.adc
            .hears(pin, voltage.map_or(0.0, |voltage| voltage.0));
        self.lead_in(now);
    }

    /// Gives the peripherals what is on the pins they listen to.
    fn lead_in(&mut self, now: u64) {
        let (asks, shouts) = (self.pins.asks(), self.pins.shouts());
        for who in 0..2 {
            let which = u32::from(shouts[who]) << 1 | u32::from(asks[who]);
            self.is_turned |= self.dport.ask_one(who, source::PINS, 2, which);
        }
        for (n, who) in PORTS.into_iter().enumerate() {
            let level = self.pins.heard(UART[n]);
            self.uarts[n].uart().hears(level, now);
            self.look_at(who, now);
        }
        for (n, who) in I2C.into_iter().enumerate() {
            let shape = &i2c::SHAPES[n];
            let (clock, data) = (self.pins.heard(shape.clock), self.pins.heard(shape.data));
            self.i2c[n].port.hears(clock, data, now);
            self.look_at(who, now);
        }
        for (shape, one) in spi::SHAPES.iter().zip(self.spi.iter_mut()) {
            one.port.hears(self.pins.heard(shape.comes));
        }
    }

    /// Ticks of a cycle of the processors, and of the peripherals' clock.
    fn ticks(&self) -> Option<(u64, u64)> {
        let divider = self.system.get(0) & 0x3ff;
        self.dport.ticks(self.rtc.source(), divider)
    }

    /// The clocks may have been set.
    fn set_clocks(&mut self, was: Option<(u64, u64)>, cycle: u64) -> Option<()> {
        let is = self.ticks();
        if is == was {
            return Some(());
        }
        let (each, bus) = is?;
        if each != self.pace.each() {
            self.pace.change(cycle, each);
            self.is_turned = true;
        }
        let now = self.pace.tick(cycle);
        for timers in self.timers.iter_mut() {
            timers.clocked(now, bus);
        }
        for port in self.uarts.iter_mut() {
            port.uart().clocked(bus, now);
        }
        self.ledc.clocked(bus, now);
        self.rmt.clocked(bus);
        for one in self.i2c.iter_mut() {
            one.port.go_by(bus);
        }
        for one in self.spi.iter_mut() {
            one.port.clocked(bus);
        }
        self.look_at_all(now);
        Some(())
    }

    /// Some of the blocks are as after a reset, by their bits in the word
    /// that resets them.
    fn start_blocks(&mut self, which: u32, now: u64) -> Option<()> {
        if which == 0 {
            return Some(());
        }
        let bus = self.ticks()?.1;
        for (n, bit) in [2, 5, 23].into_iter().enumerate() {
            if which >> bit & 1 != 0 {
                self.uarts[n] = Port::new(bus);
            }
        }
        for (n, bit) in [13, 15].into_iter().enumerate() {
            if which >> bit & 1 != 0 {
                self.timers[n] = Group::new(now, bus, false);
            }
        }
        for (n, bit) in [7, 18].into_iter().enumerate() {
            if which >> bit & 1 != 0 {
                self.i2c[n] = i2c::Port::new(n, bus);
            }
        }
        for (n, bit) in [6, 16].into_iter().enumerate() {
            if which >> bit & 1 != 0 {
                self.spi[n] = spi::Port::new(n, bus);
            }
        }
        if which >> 9 & 1 != 0 {
            self.rmt = Rmt::new(bus);
        }
        if which >> 11 & 1 != 0 {
            self.ledc = Groups::new(bus);
        }
        self.lead_in(now);
        self.look_at_all(now);
        Some(())
    }

    /// Shows a page of the flash where the table of the first processor says.
    /// Both always give the same: a program that made them differ would not
    /// see it here.
    fn show(&mut self, page: usize) {
        let to = self.leads[page];
        let from = (to & NOWHERE == 0).then_some((to as usize & 0xff) << 16);
        let at = match page {
            0..READ => 0x3f40_0000 + ((page as u32) << 16),
            RUN..0x100 => 0x4000_0000 + ((page as u32 - 64) << 16),
            _ => return,
        };
        self.memory.show(at, 0x1_0000, from);
    }

    fn show_all(&mut self) {
        for page in 0..0x100 {
            self.show(page);
        }
    }

    /// The next random number.
    const fn random(&mut self) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 32) as u32
    }

    fn touch<T>(&mut self, who: Who, now: u64, does: impl FnOnce(&mut dyn Block) -> T) -> T {
        let did = does(self.who_mut(who));
        self.look_at(who, now);
        did
    }

    fn read_register(&mut self, whole: u32, now: u64) -> Option<u32> {
        let (block, at) = (whole >> 12 & 0xfff, whole & 0xfff);
        match block {
            0xf00 => self.dport.read(at, now),
            0xf01 => self.aes.read(at, now),
            0xf03 => self.sha.read(at, now),
            0xf10..=0xf13 => self.leads.get(place_of(whole)).copied(),
            0xf40 => self.touch(Who::Uart0, now, |port| port.read(at, now)),
            0xf42 => self.flash.read(at, now),
            0xf43 => self.cache_flash.read(at, now),
            0xf44 => self.pins.read(at, now),
            0xf48 if at < 0x400 => self.rtc.read(at, now),
            0xf48 if at < 0x800 => self.pins.read_pads(at - 0x400),
            0xf48 if at < 0xc00 => self.adc.read(at - 0x800, now),
            0xf49 => self.pins.read_mux(at),
            0xf46 => self.front.read(at, now),
            0xf4e => self.analog.read(at, now),
            0xf4f => self.sound[0].read(at, now),
            0xf50 => self.touch(Who::Uart1, now, |port| port.read(at, now)),
            0xf53 => self.touch(Who::I2c0, now, |i2c| i2c.read(at, now)),
            0xf56 => self.rmt.read(at, now),
            0xf59 => self.ledc.read(at, now),
            0xf5a => self.efuse.read(at, now),
            0xf5f => self.timers[0].read(at, now),
            0xf60 => self.timers[1].read(at, now),
            0xf64 => self.spi[0].read(at, now),
            0xf65 => self.spi[1].read(at, now),
            0xf66 => self.system.read(at, now),
            0xf67 => self.touch(Who::I2c1, now, |i2c| i2c.read(at, now)),
            0xf6d => self.sound[1].read(at, now),
            0xf6e => self.touch(Who::Uart2, now, |port| port.read(at, now)),
            0xf5c | 0xf5d => self.base.read((block & 1) << 12 | at, now),
            0xf45 => self.others[0].read(at, now),
            0xf51 => self.others[1].read(at, now),
            0xf71 => self.others[2].read(at, now),
            0xf75 if at == 0x144 => Some(self.random()),
            0xf73..=0xf75 => self.wifi.read((block - 0xf73) << 12 | at, now),
            _ => None,
        }
    }

    fn write_register(&mut self, whole: u32, value: u32, cycle: u64) -> Option<()> {
        let now = self.pace.tick(cycle);
        let (block, at) = (whole >> 12 & 0xfff, whole & 0xfff);
        match block {
            0xf00 => {
                let (held, ticks) = (self.dport.held(), self.ticks());
                let was_held = self.dport.is_radio_held();
                self.dport.write(at, value, now)?;
                if let Some(who) = dport::forgets(at, value) {
                    self.caches[who].forget();
                }
                if self.dport.is_radio_held() && !was_held {
                    self.wifi = Wifi::new(&WIFI);
                    self.radio.restart();
                    self.look_at(Who::Wifi, now);
                }
                self.set_clocks(ticks, cycle)?;
                self.ask(source::CALLS, 4, self.dport.calls());
                // The second processor may be held or not now.
                self.is_turned = true;
                self.start_blocks(self.dport.held() & !held, now)
            }
            0xf01 => self.aes.write(at, value, now),
            0xf03 => self.sha.write(at, value, now),
            0xf10..=0xf13 => {
                let page = place_of(whole);
                *self.leads.get_mut(page)? = value & 0x1ff;
                self.show(page);
                Some(())
            }
            0xf40 => self.touch(Who::Uart0, now, |port| port.write(at, value, now)),
            0xf42 => {
                self.flash.write(at, value, now)?;
                if let Some(changed) = self.flash.work(self.memory.flash(), now)? {
                    self.memory.flash_changed(changed);
                }
                Some(())
            }
            0xf43 => self.cache_flash.write(at, value, now),
            0xf44 | 0xf49 => {
                if block == 0xf44 {
                    self.pins.write(at, value, now)?;
                } else {
                    self.pins.write_mux(at, value)?;
                }
                self.moved(now);
                Some(())
            }
            0xf48 if at < 0x400 => {
                let ticks = self.ticks();
                self.touch(Who::Rtc, now, |rtc| rtc.write(at, value, now))?;
                self.is_turned = true;
                self.set_clocks(ticks, cycle)
            }
            0xf48 if at < 0x800 => {
                self.pins.write_pads(at - 0x400, value)?;
                self.moved(now);
                Some(())
            }
            0xf48 if at < 0xc00 => {
                self.touch(Who::Adc, now, |adc| adc.write(at - 0x800, value, now))
            }
            0xf46 => self.front.write(at, value, now),
            0xf4e => self.analog.write(at, value, now),
            // To take from memory, or put there.
            0xf4f | 0xf6d if matches!(at, 0x30 | 0x34) && value >> 29 & 1 != 0 => None,
            0xf4f => self.sound[0].write(at, value, now),
            0xf50 => self.touch(Who::Uart1, now, |port| port.write(at, value, now)),
            0xf53 => self.touch(Who::I2c0, now, |i2c| i2c.write(at, value, now)),
            0xf56 => self.touch(Who::Rmt, now, |rmt| rmt.write(at, value, now)),
            0xf59 => self.touch(Who::Ledc, now, |ledc| ledc.write(at, value, now)),
            0xf5a => self.efuse.write(at, value, now),
            0xf64 => self.touch(Who::Spi2, now, |spi| spi.write(at, value, now)),
            0xf65 => self.touch(Who::Spi3, now, |spi| spi.write(at, value, now)),
            0xf67 => self.touch(Who::I2c1, now, |i2c| i2c.write(at, value, now)),
            0xf5f => self.touch(Who::Timers0, now, |timers| timers.write(at, value, now)),
            0xf60 => self.touch(Who::Timers1, now, |timers| timers.write(at, value, now)),
            0xf66 => {
                let ticks = self.ticks();
                self.system.write(at, value, now)?;
                self.set_clocks(ticks, cycle)
            }
            0xf5c | 0xf5d => self.base.write((block & 1) << 12 | at, value, now),
            0xf45 => self.others[0].write(at, value, now),
            0xf51 => self.others[1].write(at, value, now),
            0xf71 => self.others[2].write(at, value, now),
            0xf73..=0xf75 => {
                let at = (block - 0xf73) << 12 | at;
                self.touch(Who::Wifi, now, |wifi| wifi.write(at, value, now))
            }
            0xf6d => self.sound[1].write(at, value, now),
            0xf6e => self.touch(Who::Uart2, now, |port| port.write(at, value, now)),
            _ => None,
        }
    }

    /// The pins were set in another way.
    fn moved(&mut self, now: u64) {
        self.is_moved = true;
        self.is_turned = true;
        self.lead_in(now);
    }

    fn unsupported(&self, at: u32, value: Option<u32>) -> Refused {
        let who = name(at);
        Refused::Unsupported(match value {
            None => format!("reading 0x{at:08x}, of {who}"),
            Some(value) if at == FLASH_COMMAND => self.flash.about(value),
            Some(value) => format!("writing 0x{value:x} at 0x{at:08x}, of {who}"),
        })
    }
}

/// Which word of the table of the flash is at an address.
const fn place_of(at: u32) -> usize {
    (at & 0x3fff) as usize / 4
}

/// What the settings of the system hold after a reset. The last is the third
/// bit of the revision.
const SYSTEM: &[(u32, u32)] = &[
    (0x00, 1 << 13),
    (0x04, 39),
    (0x08, 79),
    (0x0c, 11),
    (0x10, 15 << 19 | 15 << 15 | 4 << 7 | 1 << 6),
    (0x14, 255 << 1),
    (0x18, 2 << 24 | 8 << 16 | 255 << 8 | 8),
    (0x3c, 99),
    (0x7c, 1 << 31 | 0x1604_2000),
];

/// What is at an address of a peripheral, for who reads why a run stopped.
fn name(at: u32) -> &'static str {
    match at >> 12 & 0xfff {
        0xf00 => "the clocks, the caches and the interrupts (DPORT)",
        0xf01 => "the AES block",
        0xf02 => "the RSA block",
        0xf03 => "the hash block",
        0xf40 | 0xf50 | 0xf6e => "a serial port",
        0xf42 | 0xf43 => "the controller of the flash",
        0xf44 | 0xf49 => "the pins",
        0xf45 | 0xf46 | 0xf5c | 0xf5d => "the radio",
        0xf47 => "the old timers (FRC)",
        0xf48 if at & 0xfff >= 0xc00 => "the I²C of the always-on part",
        0xf48 if at & 0xfff >= 0x800 => "the converter to digital and the touch pads",
        0xf48 => "the part that is always on",
        0xf4e => "the analog part",
        0xf4f | 0xf6d => "a sound port (I²S)",
        0xf53 | 0xf67 => "an I²C port",
        0xf56 => "the remote control (RMT)",
        0xf57 => "the counter of pulses",
        0xf59 => "the PWM (LEDC)",
        0xf5a => "the fuses",
        0xf5e | 0xf6c => "the PWM for motors",
        0xf5f | 0xf60 => "a group of timers",
        0xf64 | 0xf65 => "an SPI port",
        0xf66 => "the settings of the system",
        0xf68 | 0xf4b | 0xf55 | 0xf58 => "the port of SD cards",
        0xf69 | 0xf6a => "the Ethernet",
        0xf6b => "the CAN port",
        0xf71..=0xf72 => "the Bluetooth",
        0xf73..=0xf75 => "the Wi-Fi",
        _ => "a peripheral",
    }
}

/// Where the peripherals are, and where they are again.
const REGISTERS: std::ops::Range<u32> = 0x3ff0_0000..0x3ff8_0000;
const AGAIN: std::ops::Range<u32> = 0x6000_0000..0x6004_0000;

/// What one of the processors reaches, and until when.
struct Side<'a> {
    soc: &'a mut Soc,
    /// The last cycle at which it may touch what the other may touch too.
    until: u64,
    is_second: bool,
}

/// What the ROM says is in its own data, as the file of Espressif has it. That
/// is what the first processor reads: the second has a copy of that data for
/// itself, and reads each of these moved by the same distance. The file has
/// both copies, and ESP-IDF names both (`__stack_app`, `g_ticks_per_us_app`).
const OF_THE_FIRST: std::ops::RangeInclusive<u32> = 0x3ffe_0010..=0x3ffe_3f20;
const TO_THE_SECOND: u32 = 0x3f10;

/// Whether an address is in the ROM.
const fn is_rom(at: u32) -> bool {
    at.wrapping_sub(ROM.code) < ROM.len || at.wrapping_sub(ROM.data) < ROM.len - ROM.apart
}

impl Side<'_> {
    /// The register at an address, if the processor may go there now.
    fn register(&self, at: u32, cycle: u64) -> Result<u32, Refused> {
        let at = if AGAIN.contains(&at) {
            at - AGAIN.start + 0x3ff4_0000
        } else {
            at
        };
        if !REGISTERS.contains(&at) {
            return Err(Refused::Absent);
        }
        if cycle > self.until {
            return Err(Refused::Later);
        }
        Ok(at)
    }
}

/// A word of the ROM, to the second processor.
fn as_the_second_reads<const N: usize>(mut bytes: [u8; N]) -> [u8; N] {
    if let Some(word) = bytes.first_chunk_mut::<4>() {
        let value = u32::from_le_bytes(*word);
        if OF_THE_FIRST.contains(&value) {
            *word = (value + TO_THE_SECOND).to_le_bytes();
        }
    }
    bytes
}

/// Memory that only gives and takes whole words.
const WORDS: std::ops::Range<u32> = 0x4000_0000..0x5000_0000;

impl Bus for Side<'_> {
    #[inline]
    fn code(&self, at: u32) -> Option<u32> {
        if at < WORDS.start {
            return None;
        }
        if let Some(word) = self.soc.memory.near(at) {
            return Some(u32::from_le_bytes(word));
        }
        let [a, b] = self.soc.memory.near(at)?;
        Some(u32::from_le_bytes([a, b, 0, 0]))
    }

    #[inline]
    fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        if N < 4 && WORDS.contains(&at) {
            return None;
        }
        let bytes = self.soc.memory.near(at);
        if N == 4 && self.is_second && is_rom(at) {
            return bytes.map(as_the_second_reads);
        }
        bytes
    }

    #[inline]
    fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool {
        if N < 4 && WORDS.contains(&at) {
            return false;
        }
        self.soc.memory.keep(at, bytes)
    }

    fn read(&mut self, at: u32, len: u32, cycle: u64) -> Result<u32, Refused> {
        if len < 4 && WORDS.contains(&at) {
            return Err(Refused::Unsupported(format!(
                "reading {len} bytes at 0x{at:08x}, which gives only whole words"
            )));
        }
        let at = self.register(at, cycle)?;
        let now = self.soc.pace.tick(cycle);
        self.soc.touched = now;
        let word = self.soc.read_register(at & !3, now);
        let word = word.ok_or_else(|| self.soc.unsupported(at, None))?;
        Ok(word >> (8 * (at & 3)))
    }

    fn write(&mut self, at: u32, len: u32, value: u32, cycle: u64) -> Result<(), Refused> {
        if len < 4 && WORDS.contains(&at) {
            return Err(Refused::Unsupported(format!(
                "writing {len} bytes at 0x{at:08x}, which takes only whole words"
            )));
        }
        let bytes = &value.to_le_bytes()[..len as usize];
        if self.soc.memory.write(at, bytes) {
            return Ok(());
        }
        let at = self.register(at, cycle)?;
        self.soc.touched = self.soc.pace.tick(cycle);
        let done = if len == 4 && at.is_multiple_of(4) {
            self.soc.write_register(at, value, cycle)
        } else {
            None
        };
        done.ok_or_else(|| self.soc.unsupported(at, Some(value)))
    }

    #[inline]
    fn turned(&mut self) -> bool {
        // A pin that may have moved is told at once, and not when the next
        // thing happens.
        self.soc.is_turned || self.soc.is_moved || self.soc.memory.is_rewritten()
    }

    fn rewritten(&mut self) -> bool {
        // Both processors have to be told, which the engine does.
        false
    }

    fn runs(&mut self, from: u32, to: u32) {
        self.soc.memory.runs(from, to);
    }

    #[inline]
    fn line(&self, at: u32) -> Option<u32> {
        Cache::line(at)
    }

    #[inline]
    fn brings(&mut self, line: u32) -> u64 {
        // Nearly always none, and to divide takes long.
        match self.soc.caches[usize::from(self.is_second)].brings(line) {
            0 => 0,
            ticks => ticks.div_ceil(self.soc.pace.each()),
        }
    }
}

/// One of the two processors.
#[derive(Debug)]
struct Core {
    cpu: Cpu,
    pieces: Pieces,
    /// It is held at its start.
    is_held: bool,
    /// Its instructions follow one another: it is not held, nor stopped, nor
    /// does it wait for an interrupt that did not come.
    is_running: bool,
    is_stopped: bool,
}

state!(struct Core { cpu, is_held, is_running, is_stopped } leaves { pieces });

impl Core {
    fn new(who: usize) -> Self {
        Self {
            cpu: Cpu::new(NAMES[who]),
            pieces: Pieces::new(),
            is_held: who == 1,
            is_running: who == 0,
            is_stopped: false,
        }
    }

    /// The cycle something inside it wakes it, while it waits.
    const fn alarm(&self) -> u64 {
        if self.is_running || self.is_held || self.is_stopped {
            NEVER
        } else {
            self.cpu.next_alarm()
        }
    }
}

/// An ESP32 with 4 MB of flash beside it, as in the modules on nearly every
/// board.
#[derive(Debug)]
pub struct Esp32 {
    descriptor: Descriptor,
    cores: Each<Core, 2>,
    soc: Soc,
    /// How each pin was last said to drive.
    shown: [Drive; PINS],
    now: Time,
}

state!(struct Esp32 { cores, soc, shown, now } leaves { descriptor });

impl Chip for Esp32 {
    const ROM: &[u8] = include_bytes!("../rom/esp32_rev300_rom.elf");

    const TALKS: [PinId; 2] = [PinId(1), PinId(3)];

    fn new(rom: &[u8], image: &[u8], supply: Volt) -> Result<Self, ChipError> {
        let rom = rom::read(rom, ROM).map_err(ChipError::Rom)?;
        Ok(Self {
            descriptor: Descriptor {
                name: "esp32".into(),
                fidelity: Fidelity::Instruction,
                capabilities: vec![
                    Capability::Gpio,
                    Capability::Timers,
                    Capability::Uart,
                    Capability::Adc,
                    Capability::Pwm,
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
            cores: Each([0, 1].map(Core::new)),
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
        self.now = self.now.max(at);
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
        let is_measured = self.soc.adc.measured >> pin & 1 != 0;
        pins.uses.of(pin, *drive, is_measured, pins.is_on_bus(pin))
    }
}

impl Esp32 {
    /// One of the two processors, to look at.
    pub fn cpu(&self, who: usize) -> Option<&Cpu> {
        self.cores.get(who).map(|core| &core.cpu)
    }

    /// Starts again, for a reason: all of it, or those of the processors that
    /// `whom` says.
    fn start_for(&mut self, bite: Bite, cause: Cause, whom: [bool; 2], now: u64) {
        let cycle = self.cycle(now);
        if bite == Bite::Processor {
            for who in (0..2).filter(|who| whom[*who]) {
                // One that is held at its start is there already.
                if !self.cores[who].is_held {
                    self.soc.rtc.start_one(who, cause);
                    self.start_one(who, cycle);
                }
            }
            return;
        }
        if bite == Bite::Chip {
            self.soc.rtc = Rtc::new();
            self.soc.pins.forget_pads();
        }
        self.soc.rtc.start(cause, now);
        self.soc.reset(cycle);
        self.start_one(0, cycle);
        self.cores[1].is_held = true;
        self.cores[1].is_running = false;
        self.soc.look_at_all(now);
    }

    /// The cycle that begins at a tick, or the one after.
    fn cycle(&self, tick: u64) -> u64 {
        self.soc.pace.cycle(tick)
    }

    fn start_one(&mut self, who: usize, cycle: u64) {
        let core = &mut self.cores[who];
        core.cpu.wait(cycle);
        core.cpu.restart();
        core.is_held = false;
        core.is_running = true;
    }

    /// Whether something asked for a new start, and does it.
    fn starts_again(&mut self, now: u64) {
        if let Some(bite) = self.soc.rtc.again() {
            let cause = match bite {
                Bite::Processor => Cause::SoftwareProcessor,
                _ => Cause::Software,
            };
            self.start_for(bite, cause, [true, false], now);
        } else if let Some((n, bite)) = (0..2).find_map(|n| Some((n, self.soc.timers[n].bite()?))) {
            let cause = match (bite, n) {
                (Bite::Processor, _) => Cause::MainDogProcessor,
                (_, 0) => Cause::MainDog,
                _ => Cause::SecondMainDog,
            };
            // Each of these watches one of them.
            self.start_for(bite, cause, [n == 0, n == 1], now);
        } else if let Some(bite) = self.soc.rtc.bite() {
            let cause = match bite {
                Bite::Processor => Cause::SlowDogProcessor,
                Bite::Chip => Cause::SlowDogChip,
                _ => Cause::SlowDog,
            };
            let whom = self.soc.rtc.bites();
            self.start_for(bite, cause, whom, now);
        }
    }

    /// Code that is another is read again.
    fn forget_rewritten(&mut self) {
        if self.soc.memory.is_rewritten() && self.soc.memory.rewritten() {
            for core in self.cores.iter_mut() {
                core.pieces.forget();
            }
        }
    }

    /// Tells the processors what is around them at `now`: who holds them,
    /// which interrupts ask, and which code is another.
    fn tell(&mut self, now: u64) {
        self.forget_rewritten();
        let cycle = self.cycle(now);
        let stops = self.soc.rtc.stops();
        let is_held = self.soc.dport.is_second_held();
        // Asked of one that is held, it does nothing later.
        let starts_second = self.soc.rtc.starts_second();
        if is_held {
            self.cores[1].is_held = true;
        } else if self.cores[1].is_held {
            self.soc.rtc.start_one(1, Cause::ByTheFirst);
            self.start_one(1, cycle);
        } else if starts_second {
            self.soc.rtc.start_one(1, Cause::SoftwareProcessor);
            self.start_one(1, cycle);
        }
        let stops = [stops[0], stops[1] || self.soc.dport.is_second_stopped()];
        for (who, core) in self.cores.iter_mut().enumerate() {
            core.cpu.set_lines(self.soc.dport.lines(who));
            core.is_stopped = stops[who];
            let is_running = !core.is_held
                && !core.is_stopped
                && (!core.cpu.waits || core.cpu.called().is_some());
            if is_running && !core.is_running {
                core.cpu.wait(cycle);
            }
            core.is_running = is_running;
        }
    }

    /// The processor that is behind, if one runs: the first, when neither is.
    fn behind(&self) -> Option<usize> {
        let running = (0..2).filter(|who| self.cores[*who].is_running);
        running.min_by_key(|who| self.cores[*who].cpu.cycles)
    }

    /// The tick of the first alarm of a processor that waits.
    fn alarm(&self) -> u64 {
        let first = self.cores.iter().map(Core::alarm).min();
        match first.unwrap_or(NEVER) {
            NEVER => NEVER,
            cycle => self.soc.pace.tick_from(cycle),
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

    /// Runs the processor that is behind, which is at a tick before `next`
    /// and `end`: what is due next, and where the bench wants to look.
    fn run(&mut self, who: usize, next: u64, end: u64) -> Left {
        let bound = self.cycle(next);
        let other = &self.cores[1 - who];
        let (until, may) = if other.is_running {
            // Memory is touched in slices that begin at the same cycles
            // however a run is cut, and all else in the order of the cycles.
            let at = self.cores[who].cpu.cycles;
            let slice = (at / SLICE + 1) * SLICE;
            let last = bound.min(self.cycle(end)) - 1;
            // At the same cycle the first goes first, whoever was let run.
            let others = other.cpu.cycles - who as u64;
            (slice.min(bound), others.min(last))
        } else {
            (bound.min(self.cycle(end)), NEVER)
        };
        loop {
            let core = &mut self.cores[who];
            let mut side = Side {
                soc: &mut self.soc,
                until: may,
                is_second: who == 1,
            };
            let left = core.pieces.run(&mut core.cpu, &mut side, until);
            let is_other = self.soc.memory.is_rewritten();
            self.forget_rewritten();
            // That code is another does not end its turn: what counts as code
            // that was run is not the same after going back in time. All else
            // does, and so does having to wait for the other processor.
            if !is_other || left != Left::Turned || self.soc.is_turned || self.soc.is_moved {
                return left;
            }
        }
    }
}

impl Engine for Esp32 {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        if self.soc.is_moved || self.soc.is_turned {
            return Some(self.now);
        }
        let behind = self
            .behind()
            .map_or(NEVER, |who| self.soc.pace.tick(self.cores[who].cpu.cycles));
        let tick = self.soc.event.min(self.alarm()).min(behind);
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
            self.tell(at);
            self.soc.is_turned = false;
            let next = self.soc.event.min(self.alarm());
            let behind = self.behind();
            let tick = behind.map_or(NEVER, |who| self.soc.pace.tick(self.cores[who].cpu.cycles));
            if tick.min(next) >= end {
                break;
            }
            let Some(who) = behind.filter(|_| tick < next) else {
                // One set to an instant that is past is due now.
                at = next.max(at);
                let cycle = self.cycle(at);
                for core in self.cores.iter_mut() {
                    if core.alarm() <= cycle {
                        core.cpu.wait(cycle);
                    }
                }
                if self.soc.event <= at {
                    self.soc.turn(at);
                }
                self.starts_again(at);
                continue;
            };
            match self.run(who, next, end) {
                Left::There | Left::Waits => {}
                Left::Turned => {
                    at = at.max(self.soc.touched);
                    self.starts_again(at);
                }
                Left::Unsupported(what) => {
                    let tick = self.soc.pace.tick(self.cores[who].cpu.cycles);
                    self.now = self.now.max(pace::clock().time_of(tick));
                    return Err(EngineError::Unsupported(what));
                }
            }
        }
        if out.len() > had {
            self.now = self.now.max(pace::clock().time_of(at));
            Ok(Stop::Output)
        } else {
            self.now = deadline;
            Ok(Stop::Deadline)
        }
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = self.now.max(at);
        match input {
            Input::Pin { pin, voltage } if usize::from(pin.0) < PINS => {
                let now = pace::clock().cycles_at(at);
                self.soc.hear(pin.0.into(), voltage, now);
                Ok(())
            }
            _ => Err(EngineError::Unsupported(format!("the input {input:?}"))),
        }
    }

    fn reset(&mut self) {
        self.cores = Each([0, 1].map(Core::new));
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
        self.soc.show_all();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;

    const CODE: u32 = 0x4008_0000;
    /// A word in the memory beside the code, which counts as code that was run.
    const SHARED: u32 = CODE + 0x80;
    /// One the always-on part keeps for the program.
    const KEPT: u32 = 0x3ff4_804c;

    /// Two programs that go round for ever, in 11 cycles and in some more, and
    /// add to the same word of the memory and to the same register.
    fn both() -> Esp32 {
        let mut chip = Esp32::new(Esp32::ROM, &[], Volt(3.3)).unwrap();
        let goes_round: [&[u8]; 6] = [
            &[0x22, 0x20, 0x00], // l32i a2, a0, 0
            &[0x2a, 0x22],       // add.n a2, a2, a2
            &[0x1b, 0x22],       // addi.n a2, a2, 1
            &[0x22, 0x60, 0x00], // s32i a2, a0, 0
            &[0x42, 0x21, 0x00], // l32i a4, a1, 0
            &[0x4a, 0x32],       // add.n a3, a2, a4
        ];
        let keeps: &[u8] = &[0x32, 0x61, 0x00]; // s32i a3, a1, 0
        for who in 0..2 {
            let mut code = goes_round.concat();
            code.extend_from_slice(keeps);
            for _ in 0..3 * who {
                code.extend_from_slice(&[0x1b, 0x55]); // addi.n a5, a5, 1
            }
            let back = 0_u32.wrapping_sub(code.len() as u32 + 4);
            code.extend_from_slice(&(back << 6 | 6).to_le_bytes()[..3]); // j
            let at = CODE + 0x40 * who as u32;
            assert!(chip.soc.memory.write(at, &code));
            let core = &mut chip.cores[who];
            core.cpu.pc = at;
            (core.cpu.a[0], core.cpu.a[1]) = (SHARED, KEPT);
            (core.is_held, core.is_running) = (false, true);
        }
        for (at, value) in [(0x3ff0_0030, 1), (0x3ff0_002c, 0)] {
            assert!(chip.soc.write_register(at, value, 0).is_some());
        }
        chip
    }

    fn is_at(chip: &Esp32) -> Vec<u8> {
        let mut state = Vec::new();
        chip.snapshot(&mut state).unwrap();
        state
    }

    fn run(chip: &mut Esp32, ns: u64) {
        let deadline = chip.now() + Span::from_ps(1_000 * ns);
        // The pins say once how they are when it starts.
        while chip.now() < deadline {
            chip.advance(deadline, &mut Vec::new()).unwrap();
        }
    }

    #[test]
    fn two_processors_take_turns_the_same_however_they_are_cut() {
        const LASTS: u64 = 120_000;
        let mut whole = both();
        run(&mut whole, LASTS);
        assert!(whole.cores.iter().all(|core| core.cpu.a[3] != 0));
        for step in [25, 40, 75, 1_000] {
            let mut cut = both();
            for _ in 0..LASTS / step {
                run(&mut cut, step);
            }
            assert!(is_at(&cut) == is_at(&whole), "cut each {step} ns");
        }
        // And with the time going back all along.
        let mut again = both();
        for _ in 0..LASTS / 3_000 {
            let was = is_at(&again);
            run(&mut again, 3_000);
            again.rewind(&mut &was[..]).unwrap();
            run(&mut again, 3_000);
        }
        assert!(is_at(&again) == is_at(&whole), "it went back");
    }

    #[test]
    fn a_watchdog_starts_the_processor_it_watches() {
        let mut chip = both();
        // The second main one: a count of 12.5 ns, 8,000 of them, and then it
        // starts a processor again.
        for (at, value) in [(0x4c, 1 << 16), (0x50, 8_000), (0x48, 1 << 31 | 2 << 29)] {
            assert!(
                chip.soc
                    .write_register(0x3ff6_0000 + at, value, 0)
                    .is_some()
            );
        }
        run(&mut chip, 50_000);
        assert_eq!(chip.soc.rtc.read(0x34, 0), Some(0x3041));
        run(&mut chip, 300_000);
        assert_eq!(chip.soc.rtc.read(0x34, 0), Some(0x3000 | 11 << 6 | 1));
        let ran = [0, 1].map(|who| chip.cores[who].cpu.pc.wrapping_sub(CODE) < 0x80);
        assert_eq!(ran, [true, false]);
    }

    #[test]
    fn nothing_outside_is_left_when_the_power_comes_again() {
        let mut chip = both();
        let pin = PinId(36);
        let voltage = Some(Volt(1.0));
        let before = is_at(&both());
        chip.apply(Time::ZERO, Input::Pin { pin, voltage }).unwrap();
        chip.reset();
        let mut first = both();
        first.reset();
        assert!(before != is_at(&first));
        assert!(is_at(&chip) == is_at(&first));
    }
}
