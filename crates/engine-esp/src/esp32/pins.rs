use protobench_contracts::{Drive, Ohm, Volt, state};

use super::pads::Pads;
use crate::blocks::{Block, PULL, STRENGTHS, Signals, Uses, bit, bits};

/// How many pins there are, by the highest number of one.
pub(crate) const PINS: usize = 40;

/// The register of the settings of each pin, by its place among them: they
/// are in the order of the pads around the chip.
const PLACES: [u8; PINS] = [
    0x44, 0x88, 0x40, 0x84, 0x48, 0x6c, 0x60, 0x64, 0x68, 0x54, 0x58, 0x5c, 0x34, 0x38, 0x30, 0x3c,
    0x4c, 0x50, 0x70, 0x74, 0x78, 0x7c, 0x80, 0x8c, 0x90, 0x24, 0x28, 0x2c, 0xff, 0xff, 0xff, 0xff,
    0x1c, 0x20, 0x14, 0x18, 0x04, 0x08, 0x0c, 0x10,
];

/// Those that only hear.
const ONLY_HEARD: u64 = 0xfc << 32;
/// Those the flash is on: they are not driven from here.
const TAKEN: u64 = 0x3f << 6;
/// Those there are.
const THERE: u64 = 0xff_0fff_ffff;

/// What the converter to analog gives a voltage through, in ohms: a guess, as
/// the datasheet has no number for it.
const GIVER: f64 = 600.0;

const INPUT: u32 = 9;
const UP: u32 = 8;
const DOWN: u32 = 7;
const LISTENS: u32 = 1 << INPUT;
const MIDDLE: u32 = 2 << 10;

/// Pin, function, signal, and whether it goes out: what reaches a pin with no
/// matrix in between.
const DIRECT: &[(u8, u32, u8, bool)] = &[
    (1, 0, 14, true),
    (3, 0, 14, false),
    (5, 1, 68, true),
    (9, 4, 17, false),
    (10, 4, 17, true),
    (12, 1, 9, false),
    (13, 1, 10, true),
    (14, 1, 8, true),
    (15, 1, 11, true),
    (16, 4, 198, false),
    (17, 4, 198, true),
    (18, 1, 63, true),
    (19, 1, 64, false),
    (23, 1, 65, true),
];

/// What the always-on part does to a pin it reaches.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Pad {
    /// Its resistors up and down, which are that part's and not those of the
    /// settings of the pin.
    pub(crate) pulls: Option<(bool, bool)>,
    /// The rest of the chip does not see the pin.
    pub(crate) is_taken: bool,
    /// How much of the supply the converter to analog gives.
    pub(crate) gives: Option<f64>,
}

/// The pins of the ESP32 (chapter 4 of its manual): what each is set up to
/// do, the matrix that leads any signal to any of them, and their interrupts.
#[derive(Debug)]
pub(crate) struct Pins {
    supply: f64,
    out: u64,
    enable: u64,
    /// The levels outside.
    level: u64,
    status: u64,
    conf: [u32; PINS],
    mux: [u32; PINS],
    leads_in: Vec<u32>,
    leads_out: [u32; PINS],
    straps: u32,
    /// Settings that do nothing here.
    rest: [u32; 4],
    pads: Pads,
    /// The pins that are heard, which the settings and the pads say.
    on: u64,
    pub(crate) uses: Uses,
}

state!(struct Pins {
    out, enable, level, status, conf, mux, leads_in, leads_out, straps, rest, pads, on, uses,
} leaves { supply });

/// Which half of a register of 40 bits a word is.
const fn half(whole: u64, is_high: bool) -> u32 {
    if is_high {
        (whole >> 32) as u32 & 0xff
    } else {
        whole as u32
    }
}

fn change(whole: &mut u64, value: u32, is_high: bool, how: u32) {
    let value = if is_high {
        u64::from(value & 0xff) << 32
    } else {
        value.into()
    };
    let mask = if is_high { 0xff << 32 } else { 0xffff_ffff };
    match how {
        0 => *whole = *whole & !mask | value,
        1 => *whole |= value,
        _ => *whole &= !value,
    }
}

impl Pins {
    pub(crate) fn new(supply: Volt, straps: u32) -> Self {
        let mut pins = Self {
            supply: supply.0,
            out: 0,
            enable: 0,
            level: 0,
            status: 0,
            conf: [0; PINS],
            mux: [0; PINS],
            leads_in: vec![0; 256],
            leads_out: [0x100; PINS],
            straps,
            rest: [0; 4],
            pads: Pads::new(),
            on: 0,
            uses: Uses::default(),
        };
        pins.reset();
        pins
    }

    pub(crate) fn reset(&mut self) {
        (self.out, self.enable, self.status) = (0, 0, 0);
        (self.conf, self.leads_out) = ([0; PINS], [0x100; PINS]);
        self.leads_in.fill(0);
        // As the real ones were read by esp32sim (its docs, evidence of
        // `io-mux-reset`), which is not all as the table of the manual says.
        for (pin, mux) in self.mux.iter_mut().enumerate() {
            *mux = MIDDLE
                | match pin {
                    0 | 1 | 3 | 5..=11 | 15 => LISTENS | 1 << UP,
                    2 | 4 | 12 => LISTENS | 1 << DOWN,
                    24..=26 | 28.. => 0,
                    _ => LISTENS,
                };
        }
        self.set_on();
    }

    fn set_on(&mut self) {
        self.on = (0..PINS).fold(0, |on, pin| {
            let is_on = bit(self.mux[pin], INPUT) && !self.pads.pad(pin).is_taken;
            on | u64::from(is_on) << pin
        }) & THERE;
    }

    /// As when power comes, with nothing outside yet.
    pub(crate) fn power(&mut self) {
        self.level = 0;
        self.rest = [0; 4];
        self.pads = Pads::new();
        self.uses = Uses::default();
        self.reset();
    }

    /// What the always-on part did to the pins is undone, with that part.
    pub(crate) fn forget_pads(&mut self) {
        self.pads = Pads::new();
        self.set_on();
    }

    /// Takes the voltage on a pin: a high level from three quarters of the
    /// supply on, a low one up to a quarter, and in between what it was.
    pub(crate) fn hear(&mut self, pin: usize, voltage: Option<Volt>) {
        let was = self.level;
        let up = match voltage {
            Some(voltage) if voltage.0 >= 0.75 * self.supply => true,
            Some(voltage) if voltage.0 <= 0.25 * self.supply => false,
            Some(_) => was >> pin & 1 != 0,
            // Nothing holds it but what is inside.
            None => self.pulls(pin).0,
        };
        self.level = was & !(1 << pin) | u64::from(up) << pin;
        self.watch(was);
    }

    /// Whether a pin is pulled up, and down.
    fn pulls(&self, pin: usize) -> (bool, bool) {
        let mux = self.mux[pin];
        self.pads
            .pad(pin)
            .pulls
            .unwrap_or((bit(mux, UP), bit(mux, DOWN)))
    }

    /// What the program reads: the pins whose input is on.
    const fn seen(&self, level: u64) -> u64 {
        level & self.on
    }

    /// Raises the interrupts of the pins, given the levels before.
    fn watch(&mut self, was: u64) {
        let (was, is) = (self.seen(was), self.seen(self.level));
        for (pin, conf) in self.conf.iter().enumerate() {
            let (was, is) = (was >> pin & 1 != 0, is >> pin & 1 != 0);
            let rings = match bits(*conf, 7, 3) {
                1 => is && !was,
                2 => was && !is,
                3 => was != is,
                4 => !is,
                5 => is,
                _ => false,
            };
            self.status |= u64::from(rings) << pin;
        }
    }

    /// The pins that ask one of the two processors, by the bit of their
    /// settings that lets them: 13 and 14 for the second, its usual interrupt
    /// and the one it cannot hold back, and 15 and 16 for the first.
    fn rings(&self, bit: u32) -> u64 {
        (0..PINS).fold(0, |rings, pin| {
            rings | u64::from(self.conf[pin] >> bit & 1) << pin
        }) & self.status
    }

    /// The level a peripheral hears on one of its signals.
    pub(crate) fn heard(&self, signal: u8) -> bool {
        let lead = self.leads_in[usize::from(signal)];
        let level = self.seen(self.level);
        let level = if bit(lead, 7) {
            match lead & 63 {
                0x38 => true,
                0x30 => false,
                pin => level >> pin & 1 != 0,
            }
        } else {
            DIRECT
                .iter()
                .find(|direct| {
                    !direct.3
                        && direct.2 == signal
                        && bits(self.mux[usize::from(direct.0)], 12, 3) == direct.1
                })
                .is_none_or(|direct| level >> direct.0 & 1 != 0)
        };
        level != bit(lead, 6)
    }

    /// The pins that are heard and that drive nothing.
    const fn listening(&self) -> u64 {
        self.on & !self.enable & !TAKEN
    }

    /// Whether a serial port, an I²C or an SPI has a pin.
    pub(crate) fn is_on_bus(&self, pin: usize) -> bool {
        // The two SPI that programs have, the three serial ports, and the I²C.
        let is_bus =
            |signal: u32| matches!(signal, 8..=19 | 29 | 30 | 63..=70 | 95 | 96 | 198..=200);
        let function = bits(self.mux[pin], 12, 3);
        let mut direct = DIRECT.iter();
        if let Some(direct) =
            direct.find(|direct| usize::from(direct.0) == pin && direct.1 == function)
        {
            return is_bus(direct.2.into());
        }
        let hears = |(signal, lead): (u32, &u32)| {
            bit(*lead, 7) && (*lead & 63) as usize == pin && is_bus(signal)
        };
        function == 2
            && (is_bus(bits(self.leads_out[pin], 0, 9)) || (0..).zip(&self.leads_in).any(hears))
    }

    /// How a pin drives, given what the peripherals do.
    pub(crate) fn drive(&self, pin: usize, signals: &Signals) -> Drive {
        if TAKEN >> pin & 1 != 0 || THERE >> pin & 1 == 0 {
            return Drive::HighZ;
        }
        let pad = self.pads.pad(pin);
        if let Some(volts) = pad.gives {
            return Drive::Source {
                voltage: Volt(volts * self.supply),
                resistance: Ohm(GIVER),
            };
        }
        let mux = self.mux[pin];
        let function = bits(mux, 12, 3);
        let direct = DIRECT
            .iter()
            .find(|direct| usize::from(direct.0) == pin && direct.1 == function);
        let (level, driven) = match direct {
            _ if pad.is_taken || ONLY_HEARD >> pin & 1 != 0 => (false, false),
            Some(direct) if direct.3 => signals.get(direct.2.into()),
            Some(_) => (false, false),
            None if function == 2 || (function == 0 && !matches!(pin, 12..=15)) => {
                let lead = self.leads_out[pin];
                let signal = lead & 0x1ff;
                let enabled = self.enable >> pin & 1 != 0;
                let (level, driven) = if signal >= 0x100 {
                    (self.out >> pin & 1 != 0, enabled)
                } else {
                    let (level, driven) = signals.get(signal);
                    (level, if bit(lead, 10) { enabled } else { driven })
                };
                (level != bit(lead, 9), driven != bit(lead, 11))
            }
            None => (false, false),
        };
        let volts = |up: bool| Volt(if up { self.supply } else { 0.0 });
        // With an open drain it only pulls down.
        if driven && !(level && bit(self.conf[pin], 2)) {
            return Drive::Source {
                voltage: volts(level),
                resistance: Ohm(STRENGTHS[bits(mux, 10, 2) as usize]),
            };
        }
        match self.pulls(pin) {
            (false, false) => Drive::HighZ,
            (true, true) => Drive::Source {
                voltage: Volt(self.supply / 2.0),
                resistance: Ohm(PULL / 2.0),
            },
            (up, _) => Drive::Source {
                voltage: volts(up),
                resistance: Ohm(PULL),
            },
        }
    }

    fn pin_of(at: u32) -> Option<usize> {
        PLACES.iter().position(|place| u32::from(*place) == at)
    }

    /// The settings of a pin, in the block beside.
    pub(crate) fn read_mux(&self, at: u32) -> Option<u32> {
        match at {
            0 => Some(self.rest[0]),
            _ => Some(self.mux[Self::pin_of(at)?]),
        }
    }

    pub(crate) fn write_mux(&mut self, at: u32, value: u32) -> Option<()> {
        if at == 0 {
            self.rest[0] = value;
            return Some(());
        }
        let pin = Self::pin_of(at)?;
        // The resistors of those that only hear are not there.
        let none = if ONLY_HEARD >> pin & 1 != 0 {
            1 << UP | 1 << DOWN
        } else {
            0
        };
        let is = value & !none;
        self.uses.sets_up(pin, self.mux[pin], is);
        self.mux[pin] = is;
        self.set_on();
        self.watch(self.level);
        Some(())
    }

    /// What the always-on part does to the pins, in the block of that part.
    pub(crate) fn read_pads(&mut self, at: u32) -> Option<u32> {
        self.pads.read(at, 0)
    }

    pub(crate) fn write_pads(&mut self, at: u32, value: u32) -> Option<()> {
        self.pads.write(at, value, 0)?;
        self.set_on();
        self.watch(self.level);
        Some(())
    }

    /// Whether a pin asks each processor.
    pub(crate) fn asks(&self) -> [bool; 2] {
        [15, 13].map(|bit| self.rings(bit) != 0)
    }

    /// Whether one does with the interrupt that is not held back.
    pub(crate) fn shouts(&self) -> [bool; 2] {
        [16, 14].map(|bit| self.rings(bit) != 0)
    }
}

impl Block for Pins {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        let word = at as usize / 4;
        Some(match at {
            0x00 => self.rest[1],
            0x04 => half(self.out, false),
            0x10 => half(self.out, true),
            0x1c => self.rest[2],
            0x20 => half(self.enable, false),
            0x2c => half(self.enable, true),
            0x08 | 0x0c | 0x14 | 0x18 | 0x24 | 0x28 | 0x30 | 0x34 => 0,
            0x38 => self.straps,
            0x3c | 0x40 => {
                let is_high = at == 0x40;
                let of = if is_high { !0 << 32 } else { 0xffff_ffff };
                self.uses.reads(self.listening() & of);
                half(self.seen(self.level), is_high)
            }
            0x44 => half(self.status, false),
            0x50 => half(self.status, true),
            0x48 | 0x4c | 0x54 | 0x58 => 0,
            0x60 | 0x74 => half(self.rings(13), at == 0x74),
            0x64 | 0x78 => half(self.rings(14), at == 0x78),
            0x68 | 0x7c => half(self.rings(15), at == 0x7c),
            0x6c | 0x80 => half(self.rings(16), at == 0x80),
            0x70 | 0x84 => 0,
            0x88..0x128 => self.conf[word - 0x88 / 4],
            0x130..0x530 => self.leads_in[word - 0x130 / 4],
            0x530..0x5d0 => self.leads_out[word - 0x530 / 4],
            // The outputs that go by how dense they are: only whether their
            // clock is on.
            0xf24 => self.rest[3],
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        let word = at as usize / 4;
        match at {
            0x00 => self.rest[1] = value,
            0x04..=0x18 => {
                let n = word as u32 - 1;
                change(&mut self.out, value, n >= 3, n % 3);
            }
            0x1c => self.rest[2] = value,
            0x20..=0x34 => {
                let n = word as u32 - 8;
                change(&mut self.enable, value, n >= 3, n % 3);
            }
            0x44..=0x58 => {
                let n = word as u32 - 17;
                change(&mut self.status, value, n >= 3, n % 3);
                // One that is about a level asks for as long as it is there.
                self.watch(self.level);
            }
            0x88..0x128 => {
                self.conf[word - 0x88 / 4] = value;
                if bits(value, 7, 3) != 0 {
                    self.uses.waits_for(word - 0x88 / 4);
                }
                self.watch(self.level);
            }
            0x130..0x530 => self.leads_in[word - 0x130 / 4] = value,
            0x530..0x5d0 => self.leads_out[word - 0x530 / 4] = value,
            0xf24 => self.rest[3] = value,
            _ => return None,
        }
        Some(())
    }

    /// Which of the processors they ask is not for this to say.
    fn asks(&self) -> bool {
        Self::asks(self) != [false; 2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_out_is_not_heard_by_who_sends_it() {
        let mut pins = Pins::new(Volt(3.3), 0);
        // The serial port on its own pins, 1 and 3, with no matrix between.
        for pin in [1, 3] {
            pins.write_mux(PLACES[pin].into(), LISTENS).unwrap();
        }
        pins.hear(1, Some(Volt(0.0)));
        pins.hear(3, Some(Volt(3.3)));
        assert!(pins.heard(14));
        pins.hear(3, Some(Volt(0.0)));
        assert!(!pins.heard(14));
    }
}
