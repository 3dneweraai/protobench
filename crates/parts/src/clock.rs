//! A clock with a calendar and a battery of its own, on an I²C bus: a DS3231,
//! which knows how warm it is and has two alarms, or a DS1307, the older one.
//!
//! Both keep the time in seven registers, two decimal digits in each, and go
//! on with their battery when the board is off. What a master reads is the
//! time as it was when it called, so that a second that passes half way does
//! not mix two times.
//!
//! It keeps the time of the simulation, to the second: how much a real one
//! gains or loses, two minutes a year for the DS3231 and some minutes a month
//! for the DS1307, is not simulated.

use protobench_contracts::{EngineError, Span, Time, snapshots, state};

use crate::{Device, Own};

/// Which of the two it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockChip {
    /// The good one, with its crystal inside.
    Ds3231,
    /// The older one, of 5 V only, with 56 bytes of memory.
    Ds1307,
}

/// A date and a time, from 2000 to 2099.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    /// From 2000 to 2099.
    pub year: u16,
    /// From 1 to 12.
    pub month: u8,
    /// From 1 to 31.
    pub day: u8,
    /// From 0 to 23.
    pub hour: u8,
    /// From 0 to 59.
    pub minute: u8,
    /// From 0 to 59.
    pub second: u8,
}
state!(value Moment { year, month, day, hour, minute, second });

/// How many days a month has. The chips take every fourth year for a leap one.
fn days(month: u8, year: u16) -> u8 {
    match month {
        2 if year.is_multiple_of(4) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Moment {
    /// Whether there is such a day and such a time.
    pub fn is_real(&self) -> bool {
        (2000..2100).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=days(self.month, self.year)).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
            && self.second < 60
    }

    /// The day of the week, from 1 for Monday to 7 for Sunday.
    pub fn weekday(&self) -> u8 {
        let years = self.year.saturating_sub(2000);
        let before = |month| u16::from(days(month, self.year));
        let passed = years * 365
            + years.div_ceil(4)
            + (1..self.month).map(before).sum::<u16>()
            + u16::from(self.day)
            - 1;
        // The first of January of 2000 was a Saturday.
        u8::try_from((passed + 5) % 7).unwrap_or(0) + 1
    }

    /// One second later. Answers whether it is another day.
    fn tick(&mut self) -> bool {
        self.second += 1;
        if self.second < 60 {
            return false;
        }
        (self.second, self.minute) = (0, self.minute + 1);
        if self.minute < 60 {
            return false;
        }
        (self.minute, self.hour) = (0, self.hour + 1);
        if self.hour < 24 {
            return false;
        }
        (self.hour, self.day) = (0, self.day + 1);
        if self.day > days(self.month, self.year) {
            (self.day, self.month) = (1, self.month + 1);
        }
        if self.month > 12 {
            (self.month, self.year) = (1, self.year + 1);
        }
        if self.year > 2099 {
            self.year = 2000;
        }
        true
    }
}

/// What it wakes up to with nothing to remember.
const FORGOT: Moment = Moment {
    year: 2000,
    month: 1,
    day: 1,
    hour: 0,
    minute: 0,
    second: 0,
};

/// Two decimal digits in a byte.
fn digits(number: u8) -> u8 {
    ((number / 10) << 4) | (number % 10)
}

/// The number two decimal digits say, if it is one of these.
fn number(byte: u8, from: u8, to: u8) -> Result<u8, EngineError> {
    let number = (byte >> 4) * 10 + (byte & 0x0f);
    if byte & 0x0f < 10 && (from..=to).contains(&number) {
        Ok(number)
    } else {
        // The datasheet does not say what it does then.
        Err(EngineError::Unsupported(format!(
            "a clock told {byte:#04x} where two decimal digits from {from} to {to} go"
        )))
    }
}

/// The chip. On a bus it is an [`I2c`](crate::I2c) of this.
#[derive(Debug)]
pub struct Clock {
    chip: ClockChip,
    /// What it is set to as the run starts, if it is.
    start: Option<Moment>,
    /// What it shows, the day of the week as it counts it, and whether it
    /// tells the hours up to 12.
    shows: Moment,
    weekday: u8,
    is_twelve: bool,
    /// When the second it shows began. A chip that stands still has none.
    since: Option<Time>,
    /// Until when it was followed.
    at: Time,
    /// The registers after the time: the alarms, the control, the status and
    /// what it is out by, or the memory.
    kept: [u8; 57],
    /// Where the next byte is read or written, and whether the master has yet
    /// to say it.
    pointer: u8,
    is_told: bool,
    /// The time as it was when the master called.
    latched: [u8; 7],
    battery: bool,
    celsius: f64,
    /// How warm it was when it last looked, in quarters of a degree, and in
    /// how many seconds it looks again.
    felt: i32,
    looks: u8,
}
state!(struct Clock {
    shows, weekday, is_twelve, since, at, kept, pointer, is_told, latched,
    battery, celsius, felt, looks,
} leaves { chip, start });

const SECOND: Span = Span::from_ms(1_000);

/// How many halves of a wave of so many a second passed.
fn halves(passed: Span, rate: u32) -> u128 {
    u128::from(passed.as_ps()) * u128::from(rate) * 2 / u128::from(SECOND.as_ps())
}

impl Clock {
    /// Its address on the bus, the same for both.
    pub const ADDRESS: u8 = 0x68;
    /// The registers after the time, by their number in the DS3231.
    const CONTROL: u8 = 0x0e;
    const STATUS: u8 = 0x0f;
    /// The one of the DS1307, before its memory.
    const OLD_CONTROL: u8 = 0x07;
    /// It stopped since somebody last said it had not.
    const STOPPED: u8 = 0x80;
    /// How often a DS3231 looks at how warm it is.
    const LOOKS: u8 = 64;

    /// A chip with a good battery. With no moment to start at, it was never
    /// set.
    pub fn new(chip: ClockChip, start: Option<Moment>) -> Self {
        let mut clock = Self {
            chip,
            start,
            shows: FORGOT,
            weekday: 1,
            is_twelve: false,
            since: None,
            at: Time::ZERO,
            kept: [0; 57],
            pointer: 0,
            is_told: false,
            latched: [0; 7],
            battery: true,
            celsius: 25.0,
            felt: 100,
            looks: Self::LOOKS,
        };
        clock.forget();
        if let Some(start) = start {
            clock.set(Time::ZERO, start);
        }
        clock
    }

    /// Somebody sets it, at `at`, to a moment there is.
    pub fn set(&mut self, at: Time, to: Moment) {
        (self.at, self.since) = (at, Some(at));
        (self.shows, self.weekday) = (to, to.weekday());
        if self.chip == ClockChip::Ds3231 {
            *self.register(Self::STATUS) &= !Self::STOPPED;
        }
    }

    /// What it shows at `at`.
    pub fn shows(&self, at: Time) -> Moment {
        let (mut shows, mut since) = (self.shows, self.since);
        while let Some(began) = since.filter(|since| at - *since >= SECOND) {
            shows.tick();
            since = Some(began + SECOND);
        }
        shows
    }

    /// Whether it is counting.
    pub fn is_running(&self) -> bool {
        self.since.is_some()
    }

    /// Puts its battery in, or takes it out: it matters once the power goes.
    pub fn set_battery(&mut self, is_in: bool) {
        self.battery = is_in;
    }

    /// How warm it is around it. A DS3231 looks every 64 seconds.
    pub fn set_celsius(&mut self, celsius: f64) {
        self.celsius = celsius.clamp(-40.0, 85.0);
    }

    /// Whether it pulls its SQW pin low at `at`: a square wave, or an alarm
    /// that went off. Nothing else moves that pin, and it needs a pull-up.
    pub fn pulls(&self, at: Time) -> bool {
        let control = self.control();
        if self.is_interrupt() {
            let status = self.kept[usize::from(Self::STATUS - 7)];
            return control & status & 0b11 != 0;
        }
        match (self.rate(), self.since) {
            // Low in the first half of each.
            (Some(rate), Some(since)) => halves(at - since, rate).is_multiple_of(2),
            // Held where the program put it.
            _ => self.chip == ClockChip::Ds1307 && control & 0x80 == 0,
        }
    }

    fn control(&self) -> u8 {
        self.kept[usize::from(match self.chip {
            ClockChip::Ds3231 => Self::CONTROL - 7,
            ClockChip::Ds1307 => Self::OLD_CONTROL - 7,
        })]
    }

    /// Whether SQW is what tells of an alarm.
    fn is_interrupt(&self) -> bool {
        self.chip == ClockChip::Ds3231 && self.control() & 0b100 != 0
    }

    /// How many times a second SQW goes up and down, if it does.
    fn rate(&self) -> Option<u32> {
        let control = self.control();
        match self.chip {
            ClockChip::Ds3231 if self.is_interrupt() => None,
            ClockChip::Ds3231 => Some([1, 1_024, 4_096, 8_192][usize::from(control >> 3 & 0b11)]),
            ClockChip::Ds1307 if control & 0x10 == 0 => None,
            ClockChip::Ds1307 => Some([1, 4_096, 8_192, 32_768][usize::from(control & 0b11)]),
        }
    }

    /// One of the registers after the time.
    fn register(&mut self, number: u8) -> &mut u8 {
        &mut self.kept[usize::from(number - 7)]
    }

    /// The last register there is.
    fn last(&self) -> u8 {
        match self.chip {
            ClockChip::Ds3231 => 0x12,
            ClockChip::Ds1307 => 0x3f,
        }
    }

    /// As it is after it had no power at all.
    fn forget(&mut self) {
        (self.shows, self.weekday, self.is_twelve) = (FORGOT, 1, false);
        (self.since, self.kept) = (None, [0; 57]);
        match self.chip {
            ClockChip::Ds3231 => {
                *self.register(Self::CONTROL) = 0x1c;
                *self.register(Self::STATUS) = 0x88;
            }
            ClockChip::Ds1307 => *self.register(Self::OLD_CONTROL) = 0x03,
        }
    }

    /// Goes on to `at`, second by second.
    fn pass(&mut self, at: Time) {
        self.at = at;
        while let Some(since) = self.since.filter(|since| at - *since >= SECOND) {
            self.since = Some(since + SECOND);
            if self.shows.tick() {
                self.weekday = self.weekday % 7 + 1;
            }
            if self.chip == ClockChip::Ds3231 {
                self.rings();
                self.looks -= 1;
                if self.looks == 0 {
                    self.look();
                }
            }
        }
    }

    fn look(&mut self) {
        self.looks = Self::LOOKS;
        // From -160 to 340.
        #[allow(clippy::cast_possible_truncation)]
        let quarters = libm::round(self.celsius * 4.0) as i32;
        self.felt = quarters;
    }

    /// Raises the flag of an alarm whose time this second is.
    fn rings(&mut self) {
        let time = self.time();
        // Seconds, minutes, hours, and the day of the month or of the week.
        // The bit on top of each says not to mind it.
        let is_now = |alarm: &[u8], from: usize| {
            let same = |(n, set): (usize, &u8)| {
                let (is_any, set) = (set & 0x80 != 0, set & 0x7f);
                let shown = match n {
                    3 if set & 0x40 != 0 => self.weekday | 0x40,
                    3 => time[4],
                    n => time[n],
                };
                is_any || set == shown
            };
            (from..4).zip(alarm).all(same)
        };
        let first = is_now(&self.kept[..4], 0);
        let second = self.shows.second == 0 && is_now(&self.kept[4..7], 1);
        *self.register(Self::STATUS) |= u8::from(first) | u8::from(second) << 1;
    }

    /// The seven registers of the time.
    fn time(&self) -> [u8; 7] {
        let hour = match (self.is_twelve, self.shows.hour) {
            (false, hour) => digits(hour),
            (true, hour) => {
                let after_noon = u8::from(hour >= 12) << 5;
                0x40 | after_noon | digits((hour + 11) % 12 + 1)
            }
        };
        let stands_still = self.chip == ClockChip::Ds1307 && self.since.is_none();
        [
            digits(self.shows.second) | u8::from(stands_still) << 7,
            digits(self.shows.minute),
            hour,
            self.weekday,
            digits(self.shows.day),
            digits(self.shows.month),
            // At most 99.
            digits(u8::try_from(self.shows.year - 2000).unwrap_or(0)),
        ]
    }

    /// Writes one of the seven registers of the time.
    fn set_time(&mut self, at: Time, register: u8, byte: u8) -> Result<(), EngineError> {
        match register {
            0 => {
                self.shows.second = number(byte & 0x7f, 0, 59)?;
                // The second begins as it is written. A DS1307 stands still
                // for as long as the bit on top is set.
                let stands_still = self.chip == ClockChip::Ds1307 && byte & 0x80 != 0;
                self.since = (!stands_still).then_some(at);
            }
            1 => self.shows.minute = number(byte & 0x7f, 0, 59)?,
            2 => {
                self.is_twelve = byte & 0x40 != 0;
                self.shows.hour = if self.is_twelve {
                    number(byte & 0x1f, 1, 12)? % 12 + 12 * (byte >> 5 & 1)
                } else {
                    number(byte & 0x3f, 0, 23)?
                };
            }
            // Its days have no names, only an order. RTClib leaves a DS1307 at
            // zero, which is none of them, and it counts on from there.
            3 => self.weekday = byte & 0x07,
            4 => self.shows.day = number(byte & 0x3f, 1, 31)?,
            // The bit on top, in the DS3231, is the century.
            5 => self.shows.month = number(byte & 0x1f, 1, 12)?,
            _ => self.shows.year = 2000 + u16::from(number(byte, 0, 99)?),
        }
        Ok(())
    }

    fn write(&mut self, at: Time, byte: u8) -> Result<(), EngineError> {
        match (self.chip, self.pointer) {
            (_, register @ 0..=6) => self.set_time(at, register, byte)?,
            (ClockChip::Ds3231, Self::CONTROL) => {
                if byte & 0x80 != 0 {
                    return Err(EngineError::Unsupported(
                        "a clock told to stand still on its battery".into(),
                    ));
                }
                // Told to look at how warm it is, it does, and says it is done.
                if byte & 0x20 != 0 {
                    self.look();
                }
                *self.register(Self::CONTROL) = byte & !0x20;
            }
            (ClockChip::Ds3231, Self::STATUS) => {
                // Its flags are put out by a program and never lit.
                let flags = *self.register(Self::STATUS) & byte & 0x83;
                *self.register(Self::STATUS) = flags | byte & 0x08;
            }
            // How warm it is, nobody says to it.
            (ClockChip::Ds3231, 0x11 | 0x12) => {}
            (_, register) => *self.register(register) = byte,
        }
        self.next_register();
        Ok(())
    }

    fn next_register(&mut self) {
        self.pointer = if self.pointer >= self.last() {
            0
        } else {
            self.pointer + 1
        };
    }
}

impl Device for Clock {
    const OWN: Option<&'static str> = Some("SQW");

    fn answers(&self, address: u8) -> bool {
        address == Self::ADDRESS
    }

    fn called(&mut self, at: Time, reads: bool) -> Result<(), EngineError> {
        self.pass(at);
        self.latched = self.time();
        self.is_told = reads;
        Ok(())
    }

    fn take(&mut self, at: Time, byte: u8) -> Result<bool, EngineError> {
        self.pass(at);
        if self.is_told {
            self.write(at, byte)?;
        } else {
            (self.pointer, self.is_told) = (byte % (self.last() + 1), true);
        }
        Ok(true)
    }

    fn give(&mut self, at: Time) -> Result<u8, EngineError> {
        self.pass(at);
        let [.., whole, quarters] = (self.felt << 6).to_be_bytes();
        let byte = match (self.chip, self.pointer) {
            (_, register @ 0..=6) => self.latched[usize::from(register)],
            (ClockChip::Ds3231, 0x11) => whole,
            (ClockChip::Ds3231, 0x12) => quarters,
            (_, register) => *self.register(register),
        };
        self.next_register();
        // Around again, it is a new time.
        if self.pointer == 0 {
            self.latched = self.time();
        }
        Ok(byte)
    }

    /// While an alarm may move its pin, each second as it begins; while it
    /// makes a square wave, each side of it. All the rest it works out when it
    /// is asked.
    fn next(&self) -> Option<Time> {
        let since = self.since?;
        if let Some(rate) = self.rate() {
            let second = u128::from(SECOND.as_ps());
            let half = halves(self.at - since, rate) + 1;
            let after = (half * second).div_ceil(u128::from(rate) * 2);
            return u64::try_from(after)
                .ok()
                .map(|ps| since + Span::from_ps(ps));
        }
        let may_ring = self.is_interrupt() && self.control() & 0b11 != 0;
        may_ring.then(|| since + SECOND)
    }

    fn own(&self, at: Time) -> Own {
        if self.pulls(at) { Own::Low } else { Own::Free }
    }

    fn wake(&mut self, at: Time) {
        self.pass(at);
    }

    fn powered(&mut self, at: Time) {
        self.pass(at);
        // It starts to count by itself, and says that it had stopped.
        if self.since.is_none() && self.chip == ClockChip::Ds3231 {
            self.since = Some(at);
        }
        if self.chip == ClockChip::Ds3231 {
            self.look();
        }
    }

    fn unpowered(&mut self, at: Time) {
        self.pass(at);
        (self.pointer, self.is_told) = (0, false);
        if !self.battery {
            self.forget();
        }
    }

    fn least(&self) -> f64 {
        match self.chip {
            ClockChip::Ds3231 => 2.3,
            // Under one and a quarter of its battery it does not answer.
            ClockChip::Ds1307 => 3.75,
        }
    }

    fn reset(&mut self) {
        *self = Self::new(self.chip, self.start);
    }

    snapshots!();
}
