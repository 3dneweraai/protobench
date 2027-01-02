use protobench_contracts::{Drive, Ohm, Volt, state};

use super::{Block, Signals, Uses, bit, bits};

/// How the pins of a chip are laid out: which signals reach which pin with
/// nothing in between.
#[derive(Debug)]
pub(crate) struct Map {
    /// How many pins there are.
    pub(crate) count: usize,
    /// The setting of each pin after a reset.
    pub(crate) reset: &'static [(usize, u32)],
    /// Pin, function, the signal that comes in and goes out there, and whether
    /// it does go out.
    pub(crate) direct: &'static [(u8, u32, u8, bool)],
    /// Pins with something inside the chip on them: they are not driven from
    /// here.
    pub(crate) taken: u32,
    /// The signals of the serial ports, of the I²C and of the SPI.
    pub(crate) buses: &'static [std::ops::RangeInclusive<u32>],
}

/// The pins: what each is set up to do, the matrix that leads any signal to
/// any of them, and their interrupts (chapter 5 of the manual).
#[derive(Debug)]
pub(crate) struct Pins {
    map: &'static Map,
    supply: f64,
    out: u32,
    enable: u32,
    /// The levels outside.
    level: u32,
    status: u32,
    conf: [u32; 32],
    mux: [u32; 32],
    leads_in: [u32; 128],
    leads_out: [u32; 32],
    straps: u32,
    /// Settings that do nothing here.
    rest: [u32; 4],
    /// Those that stay as they were when they were told to, and how that is.
    held: u32,
    holds: [Drive; 32],
    /// The chip sleeps, and what is not held is let go.
    pub(crate) is_off: bool,
    pub(crate) uses: Uses,
}

state!(struct Pins {
    out, enable, level, status, conf, mux, leads_in, leads_out, straps, rest, held, holds, is_off,
    uses,
} leaves { map, supply });

/// The strongest and the weakest of the four strengths a pin is set to: what
/// is left of the supply when it gives the current it is for.
pub(crate) const STRENGTHS: [f64; 4] = [132.0, 66.0, 33.0, 16.5];
/// The resistors inside a pin.
pub(crate) const PULL: f64 = 45_000.0;

const INPUT: u32 = 9;
const UP: u32 = 8;
const DOWN: u32 = 7;

impl Pins {
    pub(crate) fn new(map: &'static Map, supply: Volt, straps: u32) -> Self {
        let mut pins = Self {
            map,
            supply: supply.0,
            out: 0,
            enable: 0,
            level: 0,
            status: 0,
            conf: [0; 32],
            mux: [0; 32],
            leads_in: [0; 128],
            leads_out: [0x80; 32],
            straps,
            rest: [0; 4],
            held: 0,
            holds: [Drive::HighZ; 32],
            is_off: false,
            uses: Uses::default(),
        };
        pins.reset();
        pins
    }

    pub(crate) fn reset(&mut self) {
        (self.out, self.enable, self.status) = (0, 0, 0);
        (self.conf, self.leads_in, self.leads_out) = ([0; 32], [0; 128], [0x80; 32]);
        self.mux = [2 << 10; 32];
        for (pin, mux) in self.map.reset {
            self.mux[*pin] = *mux;
        }
    }

    /// As when power comes, with nothing outside yet.
    pub(crate) fn power(&mut self) {
        self.level = 0;
        self.rest = [0; 4];
        self.held = 0;
        self.is_off = false;
        self.uses = Uses::default();
        self.reset();
    }

    /// Takes the voltage on a pin: a high level from three quarters of the
    /// supply on, a low one up to a quarter, and in between what it was.
    pub(crate) fn hear(&mut self, pin: usize, voltage: Option<Volt>) {
        let was = self.level;
        let up = match voltage {
            Some(voltage) if voltage.0 >= 0.75 * self.supply => true,
            Some(voltage) if voltage.0 <= 0.25 * self.supply => false,
            Some(_) => bit(was, pin as u32),
            // Nothing holds it but what is inside.
            None if bit(self.held, pin as u32) => {
                matches!(self.holds[pin], Drive::Source { voltage, .. } if voltage.0 > 0.0)
            }
            None => bit(self.mux[pin], UP),
        };
        self.level = was & !(1 << pin) | u32::from(up) << pin;
        self.watch(was);
    }

    /// These stay as they are now, whatever is written, and the others do not.
    /// Whether that is news.
    pub(crate) fn hold(&mut self, which: u32, signals: &Signals) -> bool {
        for pin in 0..self.map.count {
            if bit(which & !self.held, pin as u32) {
                self.holds[pin] = self.drive(pin, signals);
            }
        }
        std::mem::replace(&mut self.held, which) != which
    }

    /// The levels outside, whether the program can read them or not.
    pub(crate) const fn outside(&self) -> u32 {
        self.level
    }

    /// What the program reads: the pins whose input is on.
    fn seen(&self, level: u32) -> u32 {
        let on = (0..self.map.count).fold(0, |on, pin| on | (self.mux[pin] >> INPUT & 1) << pin);
        level & on
    }

    /// Raises the interrupts of the pins, given the levels before.
    fn watch(&mut self, was: u32) {
        let (was, is) = (self.seen(was), self.seen(self.level));
        for pin in 0..self.map.count {
            let (was, is) = (bit(was, pin as u32), bit(is, pin as u32));
            let rings = match bits(self.conf[pin], 7, 3) {
                1 => is && !was,
                2 => was && !is,
                3 => was != is,
                4 => !is,
                5 => is,
                _ => false,
            };
            self.status |= u32::from(rings) << pin;
        }
    }

    fn rings(&self) -> u32 {
        (0..self.map.count).fold(0, |rings, pin| rings | (self.conf[pin] >> 13 & 1) << pin)
            & self.status
    }

    /// The level a peripheral hears on one of its signals.
    pub(crate) fn heard(&self, signal: u8) -> bool {
        let lead = self.leads_in[usize::from(signal)];
        let level = self.seen(self.level);
        let level = if bit(lead, 6) {
            match lead & 31 {
                0x1e => true,
                0x1f => false,
                pin => bit(level, pin),
            }
        } else {
            self.map
                .direct
                .iter()
                .find(|direct| {
                    direct.2 == signal && bits(self.mux[usize::from(direct.0)], 12, 3) == direct.1
                })
                .is_none_or(|direct| bit(level, direct.0.into()))
        };
        level != bit(lead, 5)
    }

    /// The pins whose input is on and that drive nothing.
    fn listening(&self) -> u64 {
        u64::from(self.seen(u32::MAX) & !self.enable & !self.map.taken)
    }

    /// Whether a serial port, the I²C or the SPI has a pin.
    pub(crate) fn is_on_bus(&self, pin: usize) -> bool {
        let is_bus = |signal: u32| self.map.buses.iter().any(|bus| bus.contains(&signal));
        let function = bits(self.mux[pin], 12, 3);
        let mut direct = self.map.direct.iter();
        if let Some(direct) =
            direct.find(|direct| usize::from(direct.0) == pin && direct.1 == function)
        {
            return is_bus(direct.2.into());
        }
        let hears = |signal: u32| {
            let lead = self.leads_in[signal as usize];
            bit(lead, 6) && bits(lead, 0, 5) as usize == pin
        };
        function <= 1
            && (is_bus(bits(self.leads_out[pin], 0, 8))
                || self.map.buses.iter().cloned().flatten().any(hears))
    }

    /// How a pin drives, given what the peripherals do.
    pub(crate) fn drive(&self, pin: usize, signals: &Signals) -> Drive {
        if bit(self.map.taken, pin as u32) {
            return Drive::HighZ;
        }
        if bit(self.held, pin as u32) {
            return self.holds[pin];
        }
        if self.is_off {
            return Drive::HighZ;
        }
        let mux = self.mux[pin];
        let function = bits(mux, 12, 3);
        let direct = self
            .map
            .direct
            .iter()
            .find(|direct| usize::from(direct.0) == pin && direct.1 == function);
        let of = |signal| signals.get(signal);
        let (level, driven) = match direct {
            Some(direct) if direct.3 => of(direct.2.into()),
            Some(_) => (false, false),
            // Every other function is the matrix, or an input.
            None if function <= 1 => {
                let lead = self.leads_out[pin];
                let signal = lead & 0xff;
                let enabled = bit(self.enable, pin as u32);
                let (level, driven) = if signal >= 0x80 {
                    (bit(self.out, pin as u32), enabled)
                } else {
                    let (level, driven) = of(signal);
                    (level, if bit(lead, 9) { enabled } else { driven })
                };
                (level != bit(lead, 8), driven != bit(lead, 10))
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
        match (bit(mux, UP), bit(mux, DOWN)) {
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

    /// The register of the settings of a pin, for the block beside.
    pub(crate) fn read_mux(&self, at: u32) -> Option<u32> {
        match at {
            0 => Some(self.rest[0]),
            4..=0x80 => self.mux.get(at as usize / 4 - 1).copied(),
            0xfc => Some(0x0200_6050),
            _ => None,
        }
    }

    pub(crate) fn write_mux(&mut self, at: u32, value: u32) -> Option<()> {
        match at {
            0 => self.rest[0] = value,
            4..=0x80 => {
                let pin = at as usize / 4 - 1;
                let mux = self.mux.get_mut(pin).filter(|_| pin < self.map.count)?;
                self.uses.sets_up(pin, *mux, value);
                *mux = value;
                self.watch(self.level);
            }
            _ => return None,
        }
        Some(())
    }
}

impl Block for Pins {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        let word = at as usize / 4;
        Some(match at {
            0x00 => self.rest[1],
            0x04 => self.out,
            0x08 | 0x0c | 0x24 | 0x28 | 0x48 | 0x4c => 0,
            0x1c => self.rest[2],
            0x20 => self.enable,
            0x38 => self.straps,
            0x3c => {
                self.uses.reads(self.listening());
                self.seen(self.level)
            }
            0x44 => self.status,
            0x5c => self.rings(),
            0x60 | 0x64 => 0,
            0x74..0xf4 => self.conf[word - 0x74 / 4],
            0x154..0x354 => self.leads_in[word - 0x154 / 4],
            0x554..0x5d4 => self.leads_out[word - 0x554 / 4],
            0x62c => 1,
            0x6fc => 0x0200_6130,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        let word = at as usize / 4;
        match at {
            0x00 => self.rest[1] = value,
            0x04 => self.out = value,
            0x08 => self.out |= value,
            0x0c => self.out &= !value,
            0x1c => self.rest[2] = value,
            0x20 => self.enable = value,
            0x24 => self.enable |= value,
            0x28 => self.enable &= !value,
            0x44 => self.status = value,
            0x48 => self.status |= value,
            0x4c => {
                self.status &= !value;
                // One that is about a level asks for as long as it is there.
                self.watch(self.level);
            }
            0x74..0xf4 => {
                self.conf[word - 0x74 / 4] = value;
                if bits(value, 7, 3) != 0 {
                    self.uses.waits_for(word - 0x74 / 4);
                }
                self.watch(self.level);
            }
            0x154..0x354 => self.leads_in[word - 0x154 / 4] = value,
            0x554..0x5d4 => self.leads_out[word - 0x554 / 4] = value,
            0x62c => {}
            _ => return None,
        }
        Some(())
    }

    fn asks(&self) -> bool {
        self.rings() != 0
    }
}
