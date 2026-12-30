//! What a pin is held by: whether a way with no gap in it goes from one point
//! of the circuit to another. The solver cannot tell a pin that floats from one
//! that is held by the ten gigaohms of an open button; this can.

use protobench_project::{Kind, Netlist, Project, Terminal};

use crate::protocol::{PINS, pin_of};

/// The legs of a part that push: what they are at is up to the part.
pub(crate) fn outputs(kind: Kind) -> &'static [usize] {
    match kind {
        // Q1 to Q7, Q7S and Q0.
        Kind::ShiftRegister => &[0, 1, 2, 3, 4, 5, 6, 8, 14],
        Kind::DistanceSensor { .. } => &[2],
        Kind::MotionSensor { .. } => &[1],
        _ => &[],
    }
}

/// The ways through a part, as it lies there with nobody's hand on it.
fn conducts(kind: Kind) -> Vec<(usize, usize)> {
    let all = kind.branches();
    let some = |which: &[usize]| which.iter().filter_map(|n| all.get(*n).copied()).collect();
    match kind {
        Kind::Button
        | Kind::Switch { closed: false }
        | Kind::Keypad
        | Kind::Capacitor { .. }
        | Kind::Electrolytic { .. } => Vec::new(),
        // Its two resistors, and not its contacts.
        Kind::Encoder { .. } => some(&[0, 1]),
        // Its coil, and the contact that rests closed.
        Kind::Relay => some(&[0, 1]),
        // From the base to the emitter: the rest is shut.
        Kind::Transistor => some(&[1]),
        // What it takes, and not what each output gives.
        Kind::ShiftRegister => some(&[0]),
        _ => all.to_vec(),
    }
}

/// The least that keeps a pin well under the 40 mA it takes, in ohms.
const LIMITS: f64 = 200.0;

/// The ways through a part that let by more than a pin should take, now or
/// once a hand or its coil closes them.
fn opens(kind: Kind) -> Vec<(usize, usize)> {
    let all = kind.branches();
    let some = |which: &[usize]| which.iter().filter_map(|n| all.get(*n).copied()).collect();
    match kind {
        Kind::Resistor { ohms } if ohms >= LIMITS => Vec::new(),
        Kind::Resistor { .. }
        | Kind::Button
        | Kind::Switch { .. }
        | Kind::Keypad
        | Kind::Relay
        // The end of a knob that is turned all the way.
        | Kind::Potentiometer { .. }
        | Kind::Led { .. }
        | Kind::RgbLed
        | Kind::SevenSegment
        | Kind::Diode
        | Kind::Transistor
        | Kind::Buzzer
        | Kind::PassiveBuzzer
        | Kind::Motor
        | Kind::Servo
        | Kind::Ws2812 => all.to_vec(),
        Kind::Encoder { .. } => some(&[2, 3, 4]),
        _ => Vec::new(),
    }
}

/// Points of the circuit, and what is joined to what.
#[derive(Debug, Clone)]
struct Joined(Vec<usize>);

impl Joined {
    fn of(&self, mut at: usize) -> usize {
        while self.0[at] != at {
            at = self.0[at];
        }
        at
    }

    fn join(&mut self, one: usize, other: usize) {
        let (one, other) = (self.of(one), self.of(other));
        self.0[one] = other;
    }
}

/// The points there is a way to from some, but for `ends` and what is beyond them.
fn reached(count: usize, ways: &[(usize, usize)], from: &[usize], ends: &[usize]) -> Vec<bool> {
    let mut all = vec![false; count];
    let mut next: Vec<usize> = from
        .iter()
        .copied()
        .filter(|at| !ends.contains(at))
        .collect();
    while let Some(at) = next.pop() {
        if std::mem::replace(&mut all[at], true) {
            continue;
        }
        let beyond = ways.iter().filter_map(|(a, b)| match at {
            _ if at == *a => Some(*b),
            _ if at == *b => Some(*a),
            _ => None,
        });
        next.extend(beyond.filter(|at| !ends.contains(at)));
    }
    all
}

/// What is joined to what, of the pins and the power of a project.
#[derive(Debug, Clone)]
pub(crate) struct Ways {
    /// Through anything that lets current by, and each of those ways.
    through: Joined,
    conducts: Vec<(usize, usize)>,
    /// Through anything at all, a contact or a capacitor too.
    all: Vec<(usize, usize)>,
    /// The points 5V can get to with nothing on the way that limits the
    /// current; and those the output of a part can.
    five_at: Vec<bool>,
    pushed_at: Vec<bool>,
    /// Those a shift register can: what it holds is not known.
    fickle_at: Vec<bool>,
    /// The point of each pin, and of the power. Those nothing is plugged in
    /// have one each of their own.
    pins: Vec<usize>,
    five: usize,
    ground: usize,
    /// The points of the pins that start a distance sensor.
    asking: Vec<usize>,
    /// The pins something is plugged into.
    used: u32,
}

impl Ways {
    pub(crate) fn new(project: &Project) -> Self {
        let netlist = Netlist::new(project);
        let mut count = netlist.nets().len();
        let mut of = |terminal: Terminal| {
            netlist.of_terminal(terminal).unwrap_or_else(|| {
                count += 1;
                count - 1
            })
        };
        let pins: Vec<usize> = (0..PINS).map(|n| of(pin_of(n))).collect();
        let (five, ground) = (of(Terminal::Five), of(Terminal::Ground));
        let mut through = Joined((0..count).collect());
        let (mut conducting, mut straight, mut all) = (Vec::new(), Vec::new(), Vec::new());
        let (mut pushed, mut asking) = (Vec::new(), Vec::new());
        let mut fickle = Vec::new();
        for (n, part) in project.parts.iter().enumerate() {
            let net = |leg: usize| netlist.of_leg(n, leg);
            let both = |(from, to): (usize, usize)| Some((net(from)?, net(to)?));
            for (from, to) in conducts(part.kind).into_iter().filter_map(both) {
                through.join(from, to);
                conducting.push((from, to));
            }
            all.extend(part.kind.branches().iter().copied().filter_map(both));
            straight.extend(opens(part.kind).into_iter().filter_map(both));
            pushed.extend(outputs(part.kind).iter().copied().filter_map(net));
            match part.kind {
                Kind::DistanceSensor { .. } => asking.extend(net(1)),
                Kind::ShiftRegister => {
                    fickle.extend(outputs(part.kind).iter().copied().filter_map(net));
                }
                _ => {}
            }
        }
        let used = (0..PINS)
            .filter(|n| netlist.of_terminal(pin_of(*n)).is_some())
            .fold(0, |all, n| all | 1 << n);
        // Ground holds whatever gets to it: nothing goes on from there.
        let five_at = reached(count, &straight, &[five], &[ground]);
        let pushed_at = reached(count, &straight, &pushed, &[ground]);
        let fickle_at = reached(count, &straight, &fickle, &[ground]);
        Self {
            through,
            conducts: conducting,
            all,
            fickle_at,
            five_at,
            pushed_at,
            pins,
            five,
            ground,
            asking,
            used,
        }
    }

    fn pin(&self, n: u8) -> usize {
        self.pins.get(usize::from(n)).copied().unwrap_or(self.five)
    }

    /// Whether something is plugged into a pin.
    pub(crate) fn is_used(&self, n: u8) -> bool {
        self.used >> n & 1 == 1
    }

    /// Whether 5V is joined straight to ground.
    pub(crate) fn is_short(&self) -> bool {
        self.five == self.ground
    }

    /// Whether 5V gets to a pin, or does once a finger is on something, with
    /// nothing between that limits the current.
    pub(crate) fn may_be_five(&self, n: u8) -> bool {
        self.five_at[self.pin(n)]
    }

    /// Whether the output of a part gets to a pin, in the same way.
    pub(crate) fn is_pushed(&self, n: u8) -> bool {
        self.pushed_at[self.pin(n)]
    }

    /// Whether what pushes a pin may be either way.
    pub(crate) fn is_fickle(&self, n: u8) -> bool {
        self.fickle_at[self.pin(n)]
    }

    /// The pins there is a way to from one, but by the power.
    pub(crate) fn joined_to(&self, n: u8) -> u32 {
        let power = [self.five, self.ground];
        let at = reached(self.through.0.len(), &self.conducts, &[self.pin(n)], &power);
        let pins = (0..PINS).filter(|n| at[self.pin(*n)]);
        pins.fold(1 << n, |all, n| all | 1 << n)
    }

    /// The nets that have to do with some pins: those there is any way to,
    /// through a contact or a capacitor too, but by the power.
    pub(crate) fn about(&self, pins: &[u8]) -> Vec<bool> {
        let power = [self.five, self.ground];
        let from: Vec<usize> = pins.iter().map(|n| self.pin(*n)).collect();
        let mut all = reached(self.through.0.len(), &self.all, &from, &power);
        // What is wrong with the power is felt anywhere.
        for at in power {
            all[at] = true;
        }
        all
    }

    /// Whether pulling a pin up starts a distance sensor.
    pub(crate) fn asks(&self, n: u8) -> bool {
        self.asking.contains(&self.pin(n))
    }

    /// Whether a pin is held by the power, or by the pin that is `pulled`.
    pub(crate) fn is_held(&self, n: u8, pulled: Option<u8>) -> bool {
        let by = [
            Some(self.five),
            Some(self.ground),
            pulled.map(|p| self.pin(p)),
        ];
        let pin = self.through.of(self.pin(n));
        self.is_pushed(n)
            || by
                .into_iter()
                .flatten()
                .any(|by| self.through.of(by) == pin)
    }
}
