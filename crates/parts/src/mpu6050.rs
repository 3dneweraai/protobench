//! The motion sensor of every kit, an MPU6050 on its board, the GY-521: how
//! it is tilted, how fast it turns, how it is pushed and how warm it is.
//!
//! It is in a hand. The hand takes it to where it is told at a speed a hand
//! goes at, and the sensor feels what comes of that: the weight of things in
//! its three axes, and the turning while it turns. So the angle a sketch works
//! out from one agrees with the angle it adds up from the other.
//!
//! It is a perfect one. A real one is some degrees a second and some
//! hundredths of a g out while it is still, no two by the same, and trembles
//! a little, which is why a sketch measures that first. Its filter does not
//! delay what it feels either. The queue of its samples, the bus it can be a
//! master of, its test of itself and its motion processor, whose program is
//! the secret of its maker, are not simulated: the run stops there and says
//! so.

use protobench_contracts::{EngineError, Span, State, Time, Unfit, snapshots, state};

use crate::{Device, Dial, Own};

/// What a hand does with the sensor. Cloned, it is the same hand.
#[derive(Debug, Clone, Default)]
pub struct Hand {
    /// Where it is taken to, in degrees: around X, which lifts its side Y,
    /// around Y, which lowers its side X, and around Z, as on a table. All at
    /// zero it lies flat, and Z feels 1 g.
    pub turns: [Dial; 3],
    /// How it is pushed along X, Y and Z, in g, besides its weight.
    pub pushes: [Dial; 3],
    /// How warm it is, in degrees Celsius.
    pub celsius: Dial,
}

/// Kept and put back in place, as each of its dials.
impl State for Hand {
    fn save(&self, to: &mut Vec<u8>) {
        let Self {
            turns,
            pushes,
            celsius,
        } = self;
        turns[..].save(to);
        pushes[..].save(to);
        celsius.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.turns[..].restore(from)?;
        self.pushes[..].restore(from)?;
        self.celsius.restore(from)
    }
}

/// The sensor. On a bus it is an [`I2c`](crate::I2c) of this, with `INT` for
/// its own pin and `AD0` for the one that says its address.
#[derive(Debug)]
pub struct Mpu6050 {
    hand: Hand,
    /// Whether AD0 is high, which makes it the other address.
    is_other: bool,
    registers: [u8; Self::LAST as usize + 1],
    /// Where the next byte is read or written, and whether the master has yet
    /// to say it.
    pointer: u8,
    is_told: bool,
    /// The samples as they were when the master called.
    latched: [u8; 14],
    /// Where the hand has it, in degrees.
    pose: [f64; 3],
    /// When it last felt, and what it felt then: g, and degrees a second.
    felt: Time,
    force: [f64; 3],
    spin: [f64; 3],
    /// What it takes for its rest, to feel a movement by, and for how many
    /// milliseconds it has been moving.
    rest: [f64; 3],
    moving: f64,
    /// Since when INT says something, when it does not go on until it is read.
    rang: Option<Time>,
}
state!(struct Mpu6050 {
    hand, is_other, registers, pointer, is_told, latched, pose, felt, force,
    spin, rest, moving, rang,
});

/// Its registers, by the names of its map.
const ACCEL_OFFSET: u8 = 0x06;
const GYRO_OFFSET: u8 = 0x13;
const SMPLRT_DIV: u8 = 0x19;
const CONFIG: u8 = 0x1a;
const GYRO_CONFIG: u8 = 0x1b;
const ACCEL_CONFIG: u8 = 0x1c;
const MOT_THR: u8 = 0x1f;
const MOT_DUR: u8 = 0x20;
const FIFO_EN: u8 = 0x23;
const INT_PIN_CFG: u8 = 0x37;
const INT_ENABLE: u8 = 0x38;
const INT_STATUS: u8 = 0x3a;
const SAMPLES: u8 = 0x3b;
const TEMP_OUT: u8 = 0x41;
const GYRO_OUT: u8 = 0x43;
const SIGNAL_PATH_RESET: u8 = 0x68;
const USER_CTRL: u8 = 0x6a;
const PWR_MGMT_1: u8 = 0x6b;
const PWR_MGMT_2: u8 = 0x6c;
const WHO_AM_I: u8 = 0x75;

/// In `PWR_MGMT_1`.
const RESETS: u8 = 0x80;
const SLEEPS: u8 = 0x40;
const CYCLES: u8 = 0x20;
const NO_TEMP: u8 = 0x08;
/// In `INT_PIN_CFG`: low when it says something, only pulled low, until it is
/// read, and until anything is.
const LOW: u8 = 0x80;
const OPEN: u8 = 0x40;
const LATCHES: u8 = 0x20;
const ANY_READ: u8 = 0x10;
/// What it says with INT: that it moved, and that there is a sample.
const MOVED: u8 = 0x40;
const SAMPLED: u8 = 0x01;

impl Mpu6050 {
    /// Its address with nothing on AD0, or with ground. With AD0 high it is
    /// the next one.
    pub const ADDRESS: u8 = 0x68;
    const LAST: u8 = WHO_AM_I;
    /// How fast a hand turns it, in degrees a second.
    pub const HAND: f64 = 180.0;
    /// For how long INT says that there is a sample.
    const PULSE: Span = Span::from_us(50);

    /// One in this hand, and where the hand holds it.
    pub fn new(hand: Hand) -> Self {
        let mut sensor = Self {
            pose: [0.0; 3],
            hand,
            is_other: false,
            registers: [0; Self::LAST as usize + 1],
            pointer: 0,
            is_told: false,
            latched: [0; 14],
            felt: Time::ZERO,
            force: [0.0; 3],
            spin: [0.0; 3],
            rest: [0.0; 3],
            moving: 0.0,
            rang: None,
        };
        sensor.pose = sensor.wanted();
        sensor.restart();
        sensor
    }

    /// Where it is, in degrees around X, Y and Z: on its way to where the hand
    /// takes it.
    pub fn pose(&self) -> [f64; 3] {
        self.pose
    }

    fn wanted(&self) -> [f64; 3] {
        self.hand.turns.each_ref().map(Dial::get)
    }

    /// As it is after a reset: asleep, with nothing measured.
    fn restart(&mut self) {
        self.registers = [0; Self::LAST as usize + 1];
        *self.register(PWR_MGMT_1) = SLEEPS;
        *self.register(WHO_AM_I) = Self::ADDRESS;
        (self.moving, self.rang) = (0.0, None);
    }

    fn at(&self, register: u8) -> u8 {
        self.registers[usize::from(register)]
    }

    fn register(&mut self, register: u8) -> &mut u8 {
        &mut self.registers[usize::from(register)]
    }

    fn is_asleep(&self) -> bool {
        self.at(PWR_MGMT_1) & SLEEPS != 0
    }

    /// From one sample to the next.
    fn period(&self) -> Span {
        // Its gyroscope goes at 8 kHz with no filter, and at 1 kHz with one.
        let us = if matches!(self.at(CONFIG) & 7, 0 | 7) {
            125
        } else {
            1_000
        };
        Span::from_us(us * (u64::from(self.at(SMPLRT_DIV)) + 1))
    }

    /// Takes the samples there are until `at`.
    fn pass(&mut self, at: Time) {
        while !self.is_asleep() && at - self.felt >= self.period() {
            let period = self.period();
            self.felt = self.felt + period;
            self.feel(period.as_secs_f64());
            self.measure();
            self.minds(period.as_secs_f64());
        }
        if self.is_asleep() {
            // The hand goes on, and nobody feels it.
            self.turn((at - self.felt).as_secs_f64());
            self.felt = at;
        }
    }

    /// The hand takes it on for so long. Answers how fast each angle goes.
    fn turn(&mut self, seconds: f64) -> [f64; 3] {
        let most = Self::HAND * seconds;
        let wanted = self.wanted();
        let mut speeds = [0.0; 3];
        for ((angle, wanted), speed) in self.pose.iter_mut().zip(wanted).zip(&mut speeds) {
            let step = (wanted - *angle).clamp(-most, most);
            *angle += step;
            if seconds > 0.0 {
                *speed = step / seconds;
            }
        }
        speeds
    }

    /// What it feels at the end of so long in the hand.
    fn feel(&mut self, seconds: f64) {
        let [around_x, around_y, around_z] = self.turn(seconds);
        let [(sin_x, cos_x), (sin_y, cos_y)] =
            [self.pose[0], self.pose[1]].map(|angle| libm::sincos(angle.to_radians()));
        // Which way is up, seen from the sensor, and how it turns about its
        // own axes.
        let up = [-sin_y, sin_x * cos_y, cos_x * cos_y];
        for ((force, up), push) in self.force.iter_mut().zip(up).zip(&self.hand.pushes) {
            *force = up + push.get();
        }
        self.spin = [
            around_x - around_z * sin_y,
            around_y * cos_x + around_z * sin_x * cos_y,
            around_z * cos_x * cos_y - around_y * sin_x,
        ];
    }

    /// Puts what it feels in its registers, but for what is told to rest.
    fn measure(&mut self) {
        let rests = self.at(PWR_MGMT_2);
        let force = 16_384.0 / f64::from(1_u8 << (self.at(ACCEL_CONFIG) >> 3 & 3));
        let spin = 32_768.0 / 250.0 / f64::from(1_u8 << (self.at(GYRO_CONFIG) >> 3 & 3));
        // What a sketch that measured how far out it is asks it to add: as at
        // 8 g, and at 1,000 degrees a second.
        let offset = |register: u8| {
            let from = usize::from(register);
            f64::from(i16::from_be_bytes([
                self.registers[from],
                self.registers[from + 1],
            ]))
        };
        let more_force = [0, 2, 4].map(|n| offset(ACCEL_OFFSET + n) / 4_096.0);
        let more_spin = [0, 2, 4].map(|n| offset(GYRO_OFFSET + n) / 32.768);
        for axis in 0..3_u8 {
            let n = usize::from(axis);
            if rests & 0x20 >> axis == 0 {
                self.put(SAMPLES + 2 * axis, (self.force[n] + more_force[n]) * force);
            }
            if rests & 0x04 >> axis == 0 {
                self.put(GYRO_OUT + 2 * axis, (self.spin[n] + more_spin[n]) * spin);
            }
        }
        if self.at(PWR_MGMT_1) & NO_TEMP == 0 {
            self.put(TEMP_OUT, (self.hand.celsius.get() - 36.53) * 340.0);
        }
    }

    /// A number in two registers, at the end of its scale when it is off it.
    fn put(&mut self, register: u8, value: f64) {
        #[allow(clippy::cast_possible_truncation)]
        let bytes = (libm::round(value) as i16).to_be_bytes();
        let from = usize::from(register);
        self.registers[from..from + 2].copy_from_slice(&bytes);
    }

    /// Whether it moved: what is left of the force once what does not change
    /// is taken from it, for as long as it was told.
    fn minds(&mut self, seconds: f64) {
        // How slow a change may be to pass for rest, in turns a second.
        let slowest = match self.at(ACCEL_CONFIG) & 7 {
            0 => f64::INFINITY,
            1 => 5.0,
            2 => 2.5,
            3 => 1.25,
            4 => 0.63,
            _ => 0.0,
        };
        let part = (slowest * std::f64::consts::TAU * seconds).min(1.0);
        let mut most = 0.0_f64;
        for (rest, force) in self.rest.iter_mut().zip(self.force) {
            *rest += (force - *rest) * part;
            most = most.max((force - *rest).abs());
        }
        let is_moving = most > f64::from(self.at(MOT_THR)) * 0.002;
        self.moving = if is_moving {
            self.moving + seconds * 1_000.0
        } else {
            0.0
        };
        let moved = is_moving && self.moving >= f64::from(self.at(MOT_DUR));
        let news = SAMPLED | if moved { MOVED } else { 0 };
        *self.register(INT_STATUS) |= news;
        if news & self.at(INT_ENABLE) != 0 {
            self.rang = Some(self.felt);
        }
    }

    fn write(&mut self, register: u8, byte: u8) -> Result<(), EngineError> {
        let not_done = match register {
            0..=0x05 | 0x0c if byte != 0 => "calibrated by its own registers",
            GYRO_CONFIG | ACCEL_CONFIG if byte & 0xe0 != 0 => "asked to test itself",
            FIFO_EN if byte != 0 => "asked to queue its samples",
            USER_CTRL if byte & 0xc0 != 0 => {
                "asked to queue its samples, or for its motion processor"
            }
            USER_CTRL if byte & 0x20 != 0 => "asked to be the master of a bus",
            0x24..=0x36 | 0x63..=0x67 if byte != 0 => "asked to be the master of a bus",
            0x6d..=0x74 => "asked for its motion processor",
            INT_ENABLE if byte & !(MOVED | SAMPLED) != 0 => {
                "asked to tell of more than samples and movement"
            }
            PWR_MGMT_1 if byte & (RESETS | CYCLES) == CYCLES => "asked to sleep and wake by itself",
            _ => "",
        };
        if !not_done.is_empty() {
            let what = format!("a motion sensor {not_done}");
            return Err(EngineError::Unsupported(what));
        }
        match register {
            PWR_MGMT_1 if byte & RESETS != 0 => self.restart(),
            // What is only read, and what makes it forget what it measured.
            INT_STATUS..=0x62 | SIGNAL_PATH_RESET | WHO_AM_I => {}
            _ => *self.register(register) = byte,
        }
        Ok(())
    }

    /// Whether INT has something to say.
    fn says(&self, at: Time) -> bool {
        if self.at(INT_PIN_CFG) & LATCHES != 0 {
            return self.at(INT_STATUS) & self.at(INT_ENABLE) != 0;
        }
        self.rang.is_some_and(|rang| at - rang < Self::PULSE)
    }
}

impl Device for Mpu6050 {
    const OWN: Option<&'static str> = Some("INT");
    const STRAP: Option<&'static str> = Some("AD0");

    fn answers(&self, address: u8) -> bool {
        address == Self::ADDRESS + u8::from(self.is_other)
    }

    fn strapped(&mut self, is_high: bool) {
        self.is_other = is_high;
    }

    fn called(&mut self, at: Time, reads: bool) -> Result<(), EngineError> {
        self.pass(at);
        let from = usize::from(SAMPLES);
        self.latched
            .copy_from_slice(&self.registers[from..from + 14]);
        self.is_told = reads;
        Ok(())
    }

    fn take(&mut self, at: Time, byte: u8) -> Result<bool, EngineError> {
        self.pass(at);
        if self.is_told {
            if self.pointer > Self::LAST {
                return Ok(false);
            }
            self.write(self.pointer, byte)?;
            self.pointer += 1;
        } else {
            (self.pointer, self.is_told) = (byte, true);
        }
        Ok(true)
    }

    fn give(&mut self, at: Time) -> Result<u8, EngineError> {
        self.pass(at);
        let register = self.pointer;
        if register > Self::LAST {
            return Ok(0);
        }
        if matches!(register, 0x72..=0x74) {
            let what = "a motion sensor asked for the queue of its samples";
            return Err(EngineError::Unsupported(what.into()));
        }
        self.pointer += 1;
        let sample = register.checked_sub(SAMPLES).map(usize::from);
        let latched = sample.and_then(|n| self.latched.get(n)).copied();
        let byte = latched.unwrap_or(self.at(register));
        if register == INT_STATUS || self.at(INT_PIN_CFG) & ANY_READ != 0 {
            *self.register(INT_STATUS) = 0;
        }
        Ok(byte)
    }

    /// Each sample, while it is awake, and the end of what INT says of it.
    fn next(&self) -> Option<Time> {
        if self.is_asleep() {
            return None;
        }
        let sample = self.felt + self.period();
        let quiet = self.rang.map(|rang| rang + Self::PULSE);
        Some(quiet.map_or(sample, |quiet| quiet.min(sample)))
    }

    fn wake(&mut self, at: Time) {
        self.pass(at);
        if self.rang.is_some_and(|rang| at - rang >= Self::PULSE) {
            self.rang = None;
        }
    }

    fn own(&self, at: Time) -> Own {
        let how = self.at(INT_PIN_CFG);
        let is_high = self.says(at) != (how & LOW != 0);
        match (is_high, how & OPEN != 0) {
            (false, _) => Own::Low,
            (true, true) => Own::Free,
            (true, false) => Own::High,
        }
    }

    /// Its board makes 3.3 V of what it is fed, and has the two resistors of
    /// the bus on that.
    fn logic(&self, supply: f64) -> f64 {
        supply.min(3.3)
    }

    fn least(&self) -> f64 {
        3.0
    }

    fn powered(&mut self, at: Time) {
        self.pass(at);
        self.restart();
    }

    fn unpowered(&mut self, at: Time) {
        self.pass(at);
        self.restart();
        (self.pointer, self.is_told) = (0, false);
    }

    fn reset(&mut self) {
        *self = Self::new(self.hand.clone());
    }

    snapshots!();
}
