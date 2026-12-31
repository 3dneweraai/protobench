//! Modules with a chip of their own: they are fed, listen and answer.

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Ohm, Output, PinId, PinInfo, Span,
    Stop, Time, Volt, snapshots, state,
};

use crate::Dial;

pub(crate) fn describe(name: &str, pins: &[&str]) -> Descriptor {
    let pin = |name: &&str| PinInfo {
        name: (*name).into(),
    };
    Descriptor {
        name: name.into(),
        fidelity: Fidelity::Behaviour,
        capabilities: Vec::new(),
        pins: pins.iter().map(pin).collect(),
    }
}

/// Takes the voltage of a pin. One that nothing holds counts as 0 V.
pub(crate) fn hear(volts: &mut [f64], input: Input) -> Result<usize, EngineError> {
    match input {
        Input::Pin { pin, voltage } if usize::from(pin.0) < volts.len() => {
            let pin = usize::from(pin.0);
            volts[pin] = voltage.map_or(0.0, |v| v.0);
            Ok(pin)
        }
        other => Err(EngineError::Unsupported(format!("{other:?}"))),
    }
}

/// The ultrasonic distance sensor everyone has, an HC-SR04: a pulse on `TRIG`
/// makes it shout, and `ECHO` stays high for as long as the sound takes to come
/// back.
#[derive(Debug)]
pub struct Ranger {
    descriptor: Descriptor,
    /// How far the thing in front is, in centimeters.
    distance: Dial,
    volts: [f64; 4],
    /// When `TRIG` went high.
    rose: Option<Time>,
    /// When `ECHO` goes high, and when it goes low again.
    echo: Option<(Time, Time)>,
    shown: Drive,
    now: Time,
}
state!(struct Ranger {
    distance, volts, rose, echo, shown, now,
} leaves { descriptor });

impl Ranger {
    /// Supply, 5 V.
    pub const VCC: PinId = PinId(0);
    /// Starts a measurement as it falls.
    pub const TRIG: PinId = PinId(1);
    /// High for 58.3 µs a centimeter.
    pub const ECHO: PinId = PinId(2);
    /// Ground.
    pub const GND: PinId = PinId(3);

    /// From falling `TRIG` to rising `ECHO`: eight waves at 40 kHz, and some.
    const DELAY: Span = Span::from_us(450);
    /// With nothing in front, `ECHO` gives up after this.
    const SILENCE: Span = Span::from_ms(38);
    /// The farthest it hears, in centimeters.
    pub const FARTHEST: f64 = 400.0;

    /// A sensor with a thing `distance` centimeters in front of it.
    pub fn new(distance: Dial) -> Self {
        Self {
            descriptor: describe("hc-sr04", &["VCC", "TRIG", "ECHO", "GND"]),
            distance,
            volts: [0.0; 4],
            rose: None,
            echo: None,
            shown: Drive::HighZ,
            now: Time::ZERO,
        }
    }

    fn is_fed(&self) -> bool {
        self.volts[0] - self.volts[3] > 4.0
    }

    fn wanted(&self) -> Drive {
        if !self.is_fed() {
            return Drive::HighZ;
        }
        let is_high = self.echo.is_some_and(|(up, _)| up <= self.now);
        Drive::Source {
            voltage: Volt(if is_high {
                self.volts[0]
            } else {
                self.volts[3]
            }),
            resistance: Ohm(100.0),
        }
    }

    fn echo_time(&self) -> Span {
        let far = self.distance.get();
        if !(2.0..=Self::FARTHEST).contains(&far) {
            return Self::SILENCE;
        }
        // There and back at 343 m/s: 58.3 µs a centimeter. At most 400 of them.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Span::from_ps((far * 2.0 / 34_300.0 * 1e12) as u64)
    }
}

impl Engine for Ranger {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        if self.wanted() != self.shown {
            return Some(self.now);
        }
        let (up, down) = self.echo?;
        Some(if self.now < up { up } else { down })
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while let Some(at) = self.next_event().filter(|at| *at <= deadline) {
            self.now = at;
            if self.echo.is_some_and(|(_, down)| down <= at) {
                self.echo = None;
            }
            let drive = self.wanted();
            if drive != self.shown {
                self.shown = drive;
                out.push(Output::Drive {
                    pin: Self::ECHO,
                    drive,
                });
                return Ok(Stop::Output);
            }
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        let is_high = self.is_fed() && self.volts[1] - self.volts[3] > 2.5;
        match (is_high, self.rose) {
            (true, None) => self.rose = Some(at),
            (false, Some(rose)) => {
                self.rose = None;
                // Ten microseconds, says the datasheet; less is not heard.
                if self.is_fed() && self.echo.is_none() && at - rose >= Span::from_us(9) {
                    let up = at + Self::DELAY;
                    self.echo = Some((up, up + self.echo_time()));
                }
            }
            _ => {}
        }
        if !self.is_fed() {
            self.echo = None;
        }
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self::new(self.distance.clone());
    }

    snapshots!();
}

/// A motion sensor, an HC-SR501: its output goes high as something warm moves
/// in front of it, and stays so for a while.
#[derive(Debug)]
pub struct Motion {
    descriptor: Descriptor,
    /// Above 0 while something moves.
    moving: Dial,
    volts: [f64; 3],
    /// When it looks next.
    look: Time,
    /// Until when its output stays high.
    until: Option<Time>,
    shown: Drive,
    now: Time,
}
state!(struct Motion {
    moving, volts, look, until, shown, now,
} leaves { descriptor });

impl Motion {
    /// Supply, 5 V.
    pub const VCC: PinId = PinId(0);
    /// 3.3 V while it sees something move.
    pub const OUT: PinId = PinId(1);
    /// Ground.
    pub const GND: PinId = PinId(2);

    const EVERY: Span = Span::from_ms(10);
    /// How long it stays high after the last movement: the shortest its screw
    /// sets.
    const HOLD: Span = Span::from_ms(2_500);

    /// A sensor, and whether something moves in front of it.
    pub fn new(moving: Dial) -> Self {
        Self {
            descriptor: describe("hc-sr501", &["VCC", "OUT", "GND"]),
            moving,
            volts: [0.0; 3],
            look: Time::ZERO,
            until: None,
            shown: Drive::HighZ,
            now: Time::ZERO,
        }
    }
}

impl Engine for Motion {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        Some(self.look)
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while self.look <= deadline {
            self.now = self.look;
            self.look = self.now + Self::EVERY;
            let is_fed = self.volts[0] - self.volts[2] > 4.0;
            if is_fed && self.moving.get() > 0.5 {
                self.until = Some(self.now + Self::HOLD);
            }
            self.until = self.until.filter(|until| is_fed && *until > self.now);
            let above = if self.until.is_some() { 3.3 } else { 0.0 };
            let drive = if is_fed {
                Drive::Source {
                    voltage: Volt(self.volts[2] + above),
                    resistance: Ohm(1_000.0),
                }
            } else {
                Drive::HighZ
            };
            if drive != self.shown {
                self.shown = drive;
                out.push(Output::Drive {
                    pin: Self::OUT,
                    drive,
                });
                return Ok(Stop::Output);
            }
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input).map(drop)
    }

    fn reset(&mut self) {
        *self = Self::new(self.moving.clone());
    }

    snapshots!();
}

/// The ear of a hobby servo: how long each pulse on its signal is says where to
/// go, 0.5 ms for one end and 2.5 ms for the other.
#[derive(Debug)]
pub struct ServoEar {
    descriptor: Descriptor,
    /// Where it was last told to go, in degrees.
    target: Dial,
    volts: [f64; 3],
    rose: Option<Time>,
    now: Time,
}
state!(struct ServoEar {
    target, volts, rose, now,
} leaves { descriptor });

impl ServoEar {
    /// Ground, the brown wire.
    pub const GND: PinId = PinId(0);
    /// Supply, the red wire.
    pub const VCC: PinId = PinId(1);
    /// The orange wire.
    pub const SIGNAL: PinId = PinId(2);

    /// An ear that says on `target` where to go.
    pub fn new(target: Dial) -> Self {
        Self {
            descriptor: describe("servo", &["GND", "VCC", "SIG"]),
            target,
            volts: [0.0; 3],
            rose: None,
            now: Time::ZERO,
        }
    }
}

impl Engine for ServoEar {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        None
    }

    fn advance(&mut self, deadline: Time, _: &mut Vec<Output>) -> Result<Stop, EngineError> {
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        let is_fed = self.volts[1] - self.volts[0] > 4.0;
        let is_high = is_fed && self.volts[2] - self.volts[0] > 2.0;
        match (is_high, self.rose) {
            (true, None) => self.rose = Some(at),
            (false, Some(rose)) => {
                self.rose = None;
                let pulse = (at - rose).as_secs_f64() * 1e3;
                if is_fed && (0.3..3.0).contains(&pulse) {
                    let degrees = (pulse - 0.5) / 2.0 * 180.0;
                    self.target.set(degrees.clamp(0.0, 180.0));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self::new(self.target.clone());
    }

    snapshots!();
}
