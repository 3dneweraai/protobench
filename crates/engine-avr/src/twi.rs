//! The two-wire interface, the chip's name for I²C: SDA on PC4 and SCL on PC5,
//! each only ever pulled low or let go.
//!
//! It is the master of the bus, sending or receiving. Every bit is a level on
//! the two pins at a cycle of its own, and what comes back is read off them:
//! an acknowledge is another device holding SDA low, a clock another device
//! holds low makes it wait, and SDA low where it sent a one is arbitration
//! lost. With no pull-ups the lines never go up, and it waits forever.
//!
//! The datasheet gives the period of SCL, 16 + 2 × TWBR × prescaler cycles,
//! and the order of things, and no more: no chip was measured for this. Here
//! each half of the clock is half that period, SDA changes in the middle of
//! the low half, and a byte with its acknowledge takes nine periods, from the
//! write that asks for it to the flag that ends it. A START pulls SDA down at
//! the write and SCL half a period later. The status reads `0xF8` whenever the
//! flag is down, and switching the interface off forgets what it was doing.
//!
//! It knows cycles, not time, and nothing calls it per cycle: it says when it
//! next has something to do, and is told when a pin moved.

use protobench_contracts::state;

use crate::{Port, cpu::Unsupported};

const TWINT: u8 = 1 << 7;
const TWEA: u8 = 1 << 6;
const TWSTA: u8 = 1 << 5;
const TWSTO: u8 = 1 << 4;
const TWWC: u8 = 1 << 3;
const TWEN: u8 = 1 << 2;
const TWIE: u8 = 1 << 0;
/// What `TWCR` keeps as it was written.
const KEPT: u8 = TWEA | TWSTA | TWSTO | TWEN | TWIE;

/// The status while the flag is down: nothing to tell.
const NOTHING: u8 = 0xf8;
const STARTED: u8 = 0x08;
const STARTED_AGAIN: u8 = 0x10;
const LOST: u8 = 0x38;

/// The two lines, and the bit of port C each is on.
const SDA: usize = 0;
const SCL: usize = 1;
const BITS: [u8; 2] = [4, 5];

/// What it is to the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Nothing: it only listens.
    Idle,
    /// Asked for a START, and the bus is not free yet.
    Waiting,
    Master,
}
state!(
    enum Role {
        Idle,
        Waiting,
        Master,
    }
);

/// What it does next, at a cycle it already knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    None,
    /// A START: SDA goes down with SCL up, then SCL goes down.
    StartData,
    StartClock,
    /// Before a START that repeats, both lines go up again.
    AgainData,
    AgainClock,
    /// A STOP: SDA down, SCL up, then SDA up, and a look at whether it went.
    StopData,
    StopClock,
    StopEnd,
    StopSeen,
    /// One of the eight bits of a byte: SDA, SCL up, SCL down.
    BitData,
    BitUp,
    BitDown,
    /// The same for the acknowledge after them.
    AckData,
    AckUp,
    AckDown,
}
state!(
    enum Op {
        None,
        StartData,
        StartClock,
        AgainData,
        AgainClock,
        StopData,
        StopClock,
        StopEnd,
        StopSeen,
        BitData,
        BitUp,
        BitDown,
        AckData,
        AckUp,
        AckDown,
    }
);

/// What it goes on with once SCL, let go, is seen up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rise {
    Again,
    Stop,
    Bit,
    Ack,
}
state!(
    enum Rise {
        Again,
        Stop,
        Bit,
        Ack,
    }
);

/// Why it holds SCL down with the flag up: what the program's answer means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// After a START: the address goes next.
    Started,
    /// After an address to write to, or a byte sent: another byte may go.
    Sent,
    /// After an address to read from, or a byte it acknowledged: another may
    /// come.
    Received,
    /// After a NACK as receiver: only a START or a STOP is left.
    Refused,
}
state!(
    enum Held {
        Started,
        Sent,
        Received,
        Refused,
    }
);

// Each is so or not by itself: what the byte under way is, and how it went.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub(crate) struct Twi {
    /// `TWBR`, `TWAR`, `TWAMR` and `TWDR`.
    rate: u8,
    own: u8,
    mask: u8,
    data: u8,
    /// `TWCR` without its flag and without `TWWC`, and the two bits of `TWSR`
    /// that divide the clock.
    control: u8,
    prescale: u8,
    /// `TWINT`, the status that came with it, and the cycle it went up in.
    flagged: bool,
    status: u8,
    since: u64,
    /// `TWWC`: `TWDR` was written while a byte could be going through it.
    collided: bool,
    role: Role,
    held: Option<Held>,
    op: Op,
    /// The cycle of `op`; `u64::MAX` when there is none.
    due: u64,
    rise: Option<Rise>,
    /// The lines it pulls down, and the levels on them.
    pulls: [bool; 2],
    level: [bool; 2],
    /// Another master began and has not ended.
    busy: bool,
    /// How many bits of its address went by, and which.
    heard: Option<(u8, u8)>,
    /// The byte under way: how many bits are done, whether it sends them,
    /// whether it is the address, and whether that is to read from.
    bits: u8,
    sends: bool,
    is_address: bool,
    reads: bool,
    /// The bit on its way is a one: SDA is let go.
    one: bool,
    /// It acknowledges the byte, or the byte was acknowledged.
    acks: bool,
    acked: bool,
    lost: bool,
    /// The START on its way repeats: the bus is already its own.
    again: bool,
    failed: Option<Unsupported>,
}
state!(value Twi {
    rate, own, mask, data, control, prescale, flagged, status, since,
    collided, role, held, op, due, rise, pulls, level, busy, heard, bits,
    sends, is_address, reads, one, acks, acked, lost, again, failed,
});

impl Twi {
    pub(crate) fn new() -> Self {
        Self {
            rate: 0,
            own: 0xfe,
            mask: 0,
            data: 0xff,
            control: 0,
            prescale: 0,
            flagged: false,
            status: NOTHING,
            since: 0,
            collided: false,
            role: Role::Idle,
            held: None,
            op: Op::None,
            due: u64::MAX,
            rise: None,
            pulls: [false; 2],
            level: [false; 2],
            busy: false,
            heard: None,
            bits: 0,
            sends: false,
            is_address: false,
            reads: false,
            one: false,
            acks: false,
            acked: false,
            lost: false,
            again: false,
            failed: None,
        }
    }

    /// As after a reset, with the two wires where they are.
    pub(crate) fn restart(&mut self) {
        *self = Self {
            level: self.level,
            ..Self::new()
        };
    }

    /// Whether it is in the middle of nothing on the bus.
    pub(crate) fn rests(&self) -> bool {
        self.role == Role::Idle && self.due == u64::MAX
    }

    pub(crate) fn is_on(&self) -> bool {
        self.control & TWEN != 0
    }

    /// Half a period of SCL, in cycles.
    fn half(&self) -> u64 {
        8 + (u64::from(self.rate) << (2 * self.prescale))
    }

    /// One of its registers, counted from `TWBR`.
    pub(crate) fn read(&self, which: u16) -> u8 {
        match which {
            0 => self.rate,
            1 => self.prescale | if self.flagged { self.status } else { NOTHING },
            2 => self.own,
            3 => self.data,
            4 => self.control | flag(self.flagged, TWINT) | flag(self.collided, TWWC),
            _ => self.mask,
        }
    }

    /// Writes one of them, at the cycle `when`. `off` is `PRTWI`, which takes
    /// its clock away.
    pub(crate) fn write(
        &mut self,
        which: u16,
        value: u8,
        when: u64,
        off: bool,
    ) -> Result<(), Unsupported> {
        self.run_to(when);
        match which {
            0 => self.rate = value,
            1 => self.prescale = value & 3,
            2 => self.own = value,
            // Only between two bytes, which is while the flag is up.
            3 if self.flagged => (self.data, self.collided) = (value, false),
            3 => self.collided = true,
            4 => self.set_control(value, when, off)?,
            _ => self.mask = value & 0xfe,
        }
        // What starts at once.
        self.run_to(when);
        Ok(())
    }

    fn set_control(&mut self, value: u8, when: u64, off: bool) -> Result<(), Unsupported> {
        if value & TWEN == 0 {
            // Whatever was under way ends here, and the pins go back to the
            // port.
            *self = Self {
                rate: self.rate,
                own: self.own,
                mask: self.mask,
                data: self.data,
                prescale: self.prescale,
                collided: self.collided,
                level: self.level,
                control: value & KEPT & !TWSTO,
                failed: self.failed.take(),
                ..Self::new()
            };
            return Ok(());
        }
        if off {
            return Err("the two-wire interface turned off to save power".into());
        }
        let cleared = self.flagged && value & TWINT != 0;
        self.control = value & KEPT;
        if !cleared && self.flagged {
            // SCL stays down, and nothing moves, until the flag is taken down.
            return Ok(());
        }
        self.flagged = false;
        let quarter = self.half() / 2;
        if self.role != Role::Master {
            // Not the master: TWSTO only brings it back to rest.
            self.control &= !TWSTO;
            self.held = None;
            if value & TWSTA == 0 {
                (self.role, self.op, self.due) = (Role::Idle, Op::None, u64::MAX);
            } else if self.role == Role::Idle {
                (self.role, self.again) = (Role::Waiting, false);
                self.then(Op::StartData, when);
            }
            return Ok(());
        }
        let Some(held) = self.held.take() else {
            // In the middle of something, which goes on.
            return Ok(());
        };
        if value & TWSTO != 0 {
            self.then(Op::StopData, when + quarter);
            return Ok(());
        }
        if value & TWSTA != 0 {
            self.again = true;
            self.then(Op::AgainData, when + quarter);
            return Ok(());
        }
        (self.is_address, self.sends) = match held {
            Held::Started => (true, true),
            Held::Sent => (false, true),
            Held::Received => (false, false),
            Held::Refused => {
                return Err(
                    "going on after a NACK as master receiver, which the datasheet does not define"
                        .into(),
                );
            }
        };
        if self.is_address {
            self.reads = self.data & 1 != 0;
        }
        (self.bits, self.lost, self.acked) = (0, false, false);
        self.then(Op::BitData, when + quarter);
        Ok(())
    }

    fn then(&mut self, op: Op, at: u64) {
        (self.op, self.due) = (op, at);
    }

    fn flag(&mut self, status: u8, at: u64) {
        (self.flagged, self.status, self.since) = (true, status, at);
    }

    fn fail(&mut self, what: &str) {
        self.failed.get_or_insert_with(|| what.into());
        (self.op, self.due, self.rise) = (Op::None, u64::MAX, None);
    }

    /// What stopped it, once: something on the bus that is not simulated.
    pub(crate) fn failed(&mut self) -> Option<Unsupported> {
        self.failed.take()
    }

    /// Whether there is something for [`Self::failed`] to say.
    pub(crate) fn is_stopped(&self) -> bool {
        self.failed.is_some()
    }

    /// The cycle it next does something by itself; `u64::MAX` when it waits
    /// for the program or for a pin.
    pub(crate) fn next(&self) -> u64 {
        self.due
    }

    /// The cycle it asks for an interrupt from; `u64::MAX` if it does not.
    /// It goes on asking until the program takes the flag down.
    pub(crate) fn asks(&self) -> u64 {
        if self.flagged && self.control & (TWEN | TWIE) == TWEN | TWIE {
            self.since
        } else {
            u64::MAX
        }
    }

    /// Does all it has to do up to `cycle`.
    pub(crate) fn run_to(&mut self, cycle: u64) {
        while self.due <= cycle {
            let at = self.due;
            self.due = u64::MAX;
            self.step(at);
        }
    }

    fn step(&mut self, at: u64) {
        let half = self.half();
        let quarter = half / 2;
        match std::mem::replace(&mut self.op, Op::None) {
            Op::None => {}
            Op::StartData => {
                let is_free = self.level[SDA] && self.level[SCL];
                if self.again && !is_free {
                    return self.fail("a repeated START while another device holds SDA low");
                }
                if !self.again && (!is_free || self.busy) {
                    // Not yet: a pin will say when.
                    self.role = Role::Waiting;
                    return;
                }
                self.role = Role::Master;
                self.pulls[SDA] = true;
                self.then(Op::StartClock, at + half);
            }
            Op::StartClock => {
                self.pulls[SCL] = true;
                self.held = Some(Held::Started);
                let status = if self.again { STARTED_AGAIN } else { STARTED };
                self.again = false;
                self.flag(status, at);
            }
            Op::AgainData => {
                self.pulls[SDA] = false;
                self.then(Op::AgainClock, at + half - quarter);
            }
            Op::AgainClock => self.let_go(Rise::Again, at),
            Op::StopData => {
                self.pulls[SDA] = true;
                self.then(Op::StopClock, at + half - quarter);
            }
            Op::StopClock => self.let_go(Rise::Stop, at),
            Op::StopEnd => {
                self.pulls[SDA] = false;
                self.then(Op::StopSeen, at + 1);
            }
            Op::StopSeen => {
                if !self.level[SDA] {
                    return self.fail("a STOP while another device holds SDA low");
                }
                self.control &= !TWSTO;
                self.role = Role::Idle;
                if self.control & TWSTA != 0 {
                    // And a START after it, once the bus has been free a while.
                    self.role = Role::Waiting;
                    self.then(Op::StartData, at + half - 1);
                }
            }
            Op::BitData => {
                // The highest bit goes first. Receiving, or having lost, it
                // lets go and listens.
                self.one = !self.sends || self.lost || self.data & 0x80 != 0;
                self.pulls[SDA] = !self.one;
                self.then(Op::BitUp, at + half - quarter);
            }
            Op::BitUp => self.let_go(Rise::Bit, at),
            Op::BitDown => {
                self.pulls[SCL] = true;
                self.bits += 1;
                let next = if self.bits < 8 {
                    Op::BitData
                } else {
                    Op::AckData
                };
                self.then(next, at + quarter);
            }
            Op::AckData => {
                // Receiving, it answers; sending, it listens.
                self.acks = !self.sends && self.control & TWEA != 0;
                self.pulls[SDA] = self.acks;
                self.then(Op::AckUp, at + half - quarter);
            }
            Op::AckUp => self.let_go(Rise::Ack, at),
            Op::AckDown => self.end_byte(at),
        }
    }

    /// Lets go of SCL, and goes on when it is up: at once, unless another
    /// device holds it down.
    fn let_go(&mut self, rise: Rise, at: u64) {
        self.pulls[SCL] = false;
        if self.level[SCL] {
            self.rose(rise, at);
        } else {
            self.rise = Some(rise);
        }
    }

    /// SCL is up, at the cycle `at`: the bit on SDA counts now.
    fn rose(&mut self, rise: Rise, at: u64) {
        let half = self.half();
        match rise {
            Rise::Again => self.then(Op::StartData, at + half),
            Rise::Stop => self.then(Op::StopEnd, at + half),
            Rise::Bit => {
                let bit = self.level[SDA];
                // It let go of SDA and another device holds it down.
                if self.sends && self.one && !bit {
                    self.lost = true;
                }
                // The register takes what is on the bus, whoever put it there.
                self.data = self.data << 1 | u8::from(bit);
                self.then(Op::BitDown, at + half);
            }
            Rise::Ack => {
                let is_low = !self.level[SDA];
                if self.sends {
                    self.acked = is_low;
                } else if !self.acks && is_low {
                    self.lost = true;
                }
                self.then(Op::AckDown, at + half);
            }
        }
    }

    /// The ninth clock is over: says how the byte went, and holds SCL down
    /// until the program answers.
    fn end_byte(&mut self, at: u64) {
        if self.lost {
            // The bus is another's, until its STOP: it lets go of both lines.
            (self.pulls, self.role, self.busy) = ([false; 2], Role::Idle, true);
            if self.is_address && self.control & TWEA != 0 && self.is_own(self.data) {
                return self
                    .fail("slave mode: the chip was called by its address after losing the bus");
            }
            return self.flag(LOST, at);
        }
        self.pulls[SCL] = true;
        let (status, held) = match (self.is_address, self.sends) {
            (true, _) if self.reads && self.acked => (0x40, Held::Received),
            (true, _) if self.reads => (0x48, Held::Refused),
            (true, _) if self.acked => (0x18, Held::Sent),
            (true, _) => (0x20, Held::Sent),
            (false, true) if self.acked => (0x28, Held::Sent),
            (false, true) => (0x30, Held::Sent),
            (false, false) if self.acks => (0x50, Held::Received),
            (false, false) => (0x58, Held::Refused),
        };
        self.held = Some(held);
        self.flag(status, at);
    }

    /// Whether an address byte on the bus is the one in `TWAR`, or the general
    /// call it was told to answer.
    fn is_own(&self, byte: u8) -> bool {
        let address = byte >> 1;
        let is_general = address == 0 && self.own & 1 != 0;
        is_general || (address ^ self.own >> 1) & !(self.mask >> 1) == 0
    }

    /// SDA or SCL went up or down, at `cycle`. What it does about it comes at
    /// a later cycle.
    pub(crate) fn pin(&mut self, line: usize, is_high: bool, cycle: u64) {
        self.level[line] = is_high;
        if !self.is_on() {
            return;
        }
        let is_waiting = self.role == Role::Waiting && self.op == Op::None;
        let soon = cycle + self.half();
        if line == SCL {
            if !is_high {
                return;
            }
            if let Some(rise) = self.rise.take() {
                return self.rose(rise, cycle);
            }
            if self.role == Role::Master {
                return;
            }
            self.hear();
            if is_waiting && self.level[SDA] && !self.busy {
                self.then(Op::StartData, soon);
            }
            return;
        }
        if !self.level[SCL] {
            return;
        }
        // SDA moved with SCL up: a START as it falls, a STOP as it rises.
        if self.role == Role::Master {
            // Its own, unless a byte is on its way.
            if matches!(self.op, Op::BitDown | Op::AckDown) {
                self.fail("a START or STOP in the middle of a byte on the I²C bus (bus error)");
            }
            return;
        }
        self.busy = !is_high;
        self.heard = self.busy.then_some((0, 0));
        if is_waiting && is_high {
            self.then(Op::StartData, soon);
        }
    }

    /// A bit another master sends: after a START, the first eight are an
    /// address, and answering to its own is what a slave does.
    fn hear(&mut self) {
        let Some((bits, byte)) = self.heard else {
            return;
        };
        let byte = byte << 1 | u8::from(self.level[SDA]);
        if bits < 7 {
            self.heard = Some((bits + 1, byte));
            return;
        }
        self.heard = None;
        if self.control & TWEA != 0 && self.is_own(byte) {
            self.fail("slave mode: another master called the chip by its address");
        }
    }

    /// Takes PC4 and PC5 from the port while it is on: pulled down or let
    /// go, with the pull-up `PORTC` asks for.
    pub(crate) fn pads(&self, port: &mut Port) {
        if !self.is_on() {
            return;
        }
        for (pulls, bit) in self.pulls.into_iter().zip(BITS) {
            port.ddr = port.ddr & !(1 << bit) | u8::from(pulls) << bit;
            if pulls {
                port.port &= !(1 << bit);
            }
        }
    }
}

fn flag(on: bool, mask: u8) -> u8 {
    if on { mask } else { 0 }
}
