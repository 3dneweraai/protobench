//! The chip's serial port, `USART0`: a transmitter that puts a frame on `TXD`
//! bit by bit, and a receiver that samples `RXD` and votes, as the datasheet
//! says.
//!
//! Like a timer, it knows cycles and its own clocks, not time, and nothing
//! calls it per clock: it is told a cycle and catches up.
//!
//! Where the datasheet is silent, this is what was chosen. The divider
//! between the baud rate generator and the transmitter never stops and is
//! never reset, so a frame starts on its next clock, up to a bit after `UDR0`
//! is written. And the overrun flag travels with the frame that came after
//! the lost ones, as the other two error flags travel with theirs.

use protobench_contracts::state;

use crate::cpu::Unsupported;

/// A frame came in and was not read: `RXC0`, and `RXCIE0` in `UCSR0B`.
pub(crate) const RXC: u8 = 1 << 7;
/// The last frame is out and no other waits: `TXC0`, and `TXCIE0`.
pub(crate) const TXC: u8 = 1 << 6;
/// `UDR0` takes another byte: `UDRE0`, and `UDRIE0`.
pub(crate) const UDRE: u8 = 1 << 5;
/// The stop bit of the frame to read was low: `FE0`.
const FE: u8 = 1 << 4;
/// Frames were lost before the frame to read: `DOR0`.
const DOR: u8 = 1 << 3;
/// The parity of the frame to read was wrong: `UPE0`.
const UPE: u8 = 1 << 2;
/// Twice the baud rate from the same divisor: `U2X0`.
const U2X: u8 = 1 << 1;
/// `MPCM0`, which drops the frames that are not addresses.
const MPCM: u8 = 1 << 0;

/// `RXEN0` and `TXEN0`, in `UCSR0B`.
const RXEN: u8 = 1 << 4;
const TXEN: u8 = 1 << 3;
/// `UCSZ02`, which with the two in `UCSR0C` makes frames of nine bits.
const UCSZ2: u8 = 1 << 2;
/// The ninth bit, of the frame to read and of the next to send.
const RXB8: u8 = 1 << 1;
const TXB8: u8 = 1 << 0;

/// The vectors, by the flag that asks.
const VECTORS: [(u8, u8); 3] = [(RXC, 18), (UDRE, 19), (TXC, 20)];

/// A clock that ticks every `period` cycles, from `first` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ticks {
    first: u64,
    period: u64,
}
state!(value Ticks { first, period });

impl Ticks {
    /// Ticks up to `cycle`, with it.
    fn by(self, cycle: u64) -> u64 {
        if cycle < self.first {
            0
        } else {
            (cycle - self.first) / self.period + 1
        }
    }

    /// Ticks after `from`, up to `to`.
    fn between(self, from: u64, to: u64) -> u64 {
        self.by(to) - self.by(from)
    }

    /// The cycle of the `n`th tick after `cycle`, counted from 1.
    fn nth(self, cycle: u64, n: u64) -> u64 {
        self.first + (self.by(cycle) + n - 1) * self.period
    }
}

/// A frame that came in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Got {
    data: u16,
    /// Its stop bit was low.
    broken: bool,
    /// Its parity bit was not what its data asks for.
    odd: bool,
    /// Frames before it found no room and were lost.
    after_loss: bool,
}
state!(value Got { data, broken, odd, after_loss });

/// A frame on its way in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shift {
    /// 0 for the start bit, then the data, the parity and the first stop.
    bit: u8,
    /// Samples of this bit already taken.
    taken: u8,
    /// How many of the three in the middle were high.
    high: u8,
    /// What the last sample found.
    level: bool,
    /// The bits so far, the parity after the data.
    data: u16,
}
state!(value Shift { bit, taken, high, level, data });

/// `USART0` of the `ATmega328P`, in asynchronous mode.
// Six things that are so or not, and none says anything of another.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct Uart {
    /// `UCSR0B` without the bit the chip itself sets, and `UCSR0C`.
    control: u8,
    format: u8,
    /// `U2X0`.
    double: bool,
    /// `UBRR0`.
    divisor: u16,
    /// The baud rate generator, which is the clock the receiver samples by,
    /// and that divided by 8 or 16, which is the transmitter's.
    samples: Ticks,
    bits: Ticks,
    /// The cycle it has caught up to.
    at: u64,

    /// It has `TXD`: enabled, or disabled with a frame still to finish.
    sending: bool,
    /// What `UDR0` was given and the shift register has not taken.
    next: Option<u16>,
    /// A frame is on the pin: its levels still to come, the low bit first,
    /// and how many they are.
    busy: bool,
    levels: u16,
    left: u8,
    /// The level on `TXD`.
    out: bool,
    /// `TXC0`.
    sent: bool,

    /// The level on `RXD`, and what the last sample found there.
    line: bool,
    before: bool,
    shift: Option<Shift>,
    /// Two frames wait to be read, and a third in the shift register.
    buffer: [Got; 2],
    held: u8,
    spare: Option<Got>,
    /// A frame was dropped since the last one that found room.
    lost: bool,
}
state!(value Uart {
    control, format, double, divisor, samples, bits, at, sending, next,
    busy, levels, left, out, sent, line, before, shift, buffer, held, spare,
    lost,
});

fn flag(on: bool, mask: u8) -> u8 {
    if on { mask } else { 0 }
}

/// How many data bits `UCSZ0` asks for, if it is a size the chip has.
fn size(control: u8, format: u8) -> Option<u8> {
    match (control & UCSZ2 != 0, format >> 1 & 3) {
        (false, n) => Some(5 + n),
        (true, 3) => Some(9),
        _ => None,
    }
}

/// Stops at what `UCSR0B` and `UCSR0C` would ask for that is not simulated.
fn check(control: u8, format: u8) -> Result<(), Unsupported> {
    match format >> 6 {
        0 => {}
        1 => return Err("the serial port in synchronous mode".into()),
        3 => return Err("the serial port as an SPI master".into()),
        _ => return Err("the serial port in a mode the chip has not".into()),
    }
    if format >> 4 & 3 == 1 {
        return Err("the serial port with a parity the chip has not".into());
    }
    // Turned off, the size does nothing: a program may be on its way to
    // another.
    if control & (RXEN | TXEN) != 0 && size(control, format).is_none() {
        return Err("the serial port with frames of a size the chip has not".into());
    }
    Ok(())
}

impl Uart {
    pub(crate) fn new() -> Self {
        Self {
            control: 0,
            // Eight bits, no parity, one stop.
            format: 0x06,
            double: false,
            divisor: 0,
            samples: Ticks {
                first: 1,
                period: 1,
            },
            bits: Ticks {
                first: 16,
                period: 16,
            },
            at: 0,
            sending: false,
            next: None,
            busy: false,
            levels: 0,
            left: 0,
            out: true,
            sent: false,
            line: false,
            before: true,
            shift: None,
            buffer: [Got::default(); 2],
            held: 0,
            spare: None,
            lost: false,
        }
    }

    fn size(&self) -> u8 {
        size(self.control, self.format).unwrap_or(8)
    }

    /// Whether the parity is odd, if there is a parity bit.
    fn parity(&self) -> Option<bool> {
        (self.format >> 5 & 1 == 1).then_some(self.format >> 4 & 1 == 1)
    }

    /// Samples in a bit, and the last of the three that vote.
    fn sampling(&self) -> (u8, u8) {
        if self.double { (8, 6) } else { (16, 10) }
    }

    /// The levels of a frame with `data`, the first in the low bit, and how
    /// many they are.
    fn frame(&self, data: u16) -> (u16, u8) {
        let size = self.size();
        let data = data & ((1 << size) - 1);
        // The start bit is the zero below the data.
        let (mut levels, mut count) = (data << 1, 1 + size);
        if let Some(odd) = self.parity() {
            let ones = data.count_ones() % 2 == 1;
            levels |= u16::from(ones != odd) << count;
            count += 1;
        }
        let stops = 1 + (self.format >> 3 & 1);
        levels |= ((1 << stops) - 1) << count;
        (levels, count + stops)
    }

    /// Whether the transmitter has something to do on its next clock.
    fn has_work(&self) -> bool {
        self.sending && (self.busy || self.next.is_some())
    }

    fn put(&mut self) {
        self.out = self.levels & 1 == 1;
        self.levels >>= 1;
        self.left -= 1;
    }

    /// One clock of the transmitter.
    fn shift_out(&mut self) {
        if self.left > 0 {
            self.put();
            return;
        }
        if self.busy {
            // The last stop bit is over.
            self.busy = false;
            self.sent |= self.next.is_none();
        }
        if let Some(data) = self.next.take() {
            (self.levels, self.left) = self.frame(data);
            self.busy = true;
            self.put();
        } else {
            // Turned off on the way, it lets go of the pin only now.
            self.sending = self.control & TXEN != 0;
        }
    }

    /// `clocks` of the receiver, with the line as it is.
    fn sample(&mut self, mut clocks: u64) {
        let (per, last) = self.sampling();
        while clocks > 0 {
            let Some(mut shift) = self.shift else {
                if !self.before || self.line {
                    self.before = self.line;
                    return;
                }
                // High, then low: the first sample of a start bit.
                self.before = false;
                self.shift = Some(Shift {
                    bit: 0,
                    taken: 1,
                    high: 0,
                    level: false,
                    data: 0,
                });
                clocks -= 1;
                continue;
            };
            if shift.taken >= last {
                // The rest of the bit, which nobody looks at.
                let rest = u64::from(per.saturating_sub(shift.taken)).min(clocks);
                clocks -= rest;
                shift.taken += u8::try_from(rest).unwrap_or(per);
                if rest > 0 {
                    shift.level = self.line;
                }
                if shift.taken >= per {
                    shift = Shift {
                        bit: shift.bit + 1,
                        taken: 0,
                        high: 0,
                        ..shift
                    };
                }
                self.shift = Some(shift);
                continue;
            }
            let step = u64::from(last - shift.taken).min(clocks);
            clocks -= step;
            let to = shift.taken + u8::try_from(step).unwrap_or(last);
            // Of these, the three in the middle of the bit vote.
            let voters = to.saturating_sub(shift.taken.max(last - 3));
            shift.high += voters * u8::from(self.line);
            // The sample before the last of these.
            let before = if step > 1 { self.line } else { shift.level };
            (shift.taken, shift.level) = (to, self.line);
            self.shift = Some(shift);
            if to == last {
                self.decide(shift, before);
            }
        }
    }

    /// The three samples of a bit are in; `before` is what the second of
    /// them found.
    fn decide(&mut self, mut shift: Shift, before: bool) {
        let high = shift.high >= 2;
        let stop = 1 + self.size() + u8::from(self.parity().is_some());
        if shift.bit == 0 {
            if high {
                // A spike, not a start bit.
                (self.shift, self.before) = (None, self.line);
            } else if self.held == 2 && self.spare.take().is_some() {
                // No room in the buffer, and the shift register is wanted.
                self.lost = true;
            }
        } else if shift.bit < stop {
            shift.data |= u16::from(high) << (shift.bit - 1);
            self.shift = Some(shift);
        } else {
            // Only the first stop bit is looked at. A start bit may follow
            // from its last vote on: the datasheet counts a sender as not
            // too fast while the second vote is still in the stop bit, so
            // a line that is low by the third has to be a start bit, and
            // one that was low all along, a break, has not.
            (self.shift, self.before) = (None, before);
            let size = self.size();
            let data = shift.data & ((1 << size) - 1);
            let ones = data.count_ones() % 2 == 1;
            let came = shift.data >> size & 1 == 1;
            let got = Got {
                data,
                broken: !high,
                odd: self.parity().is_some_and(|odd| came != (ones != odd)),
                after_loss: false,
            };
            if self.held < 2 {
                self.keep(got);
            } else {
                self.spare = Some(got);
            }
        }
    }

    /// Moves a frame from the shift register to the buffer.
    fn keep(&mut self, got: Got) {
        self.buffer[usize::from(self.held)] = Got {
            after_loss: std::mem::take(&mut self.lost),
            ..got
        };
        self.held += 1;
    }

    /// Reads `UDR0`: the oldest frame, which makes room for another.
    fn take(&mut self) -> u8 {
        let [low, _] = self.buffer[0].data.to_le_bytes();
        if self.held == 0 {
            return low;
        }
        if self.held == 2 {
            self.buffer[0] = self.buffer[1];
        }
        self.held -= 1;
        if let Some(got) = self.spare.take() {
            self.keep(got);
        }
        low
    }

    /// `UCSR0A`.
    fn flags(&self) -> u8 {
        let head = if self.held > 0 {
            self.buffer[0]
        } else {
            Got::default()
        };
        flag(self.held > 0, RXC)
            | flag(self.sent, TXC)
            | flag(self.next.is_none(), UDRE)
            | flag(head.broken, FE)
            | flag(head.after_loss, DOR)
            | flag(head.odd, UPE)
            | flag(self.double, U2X)
    }

    /// Catches up to `cycle`. It never goes back.
    pub(crate) fn run_to(&mut self, cycle: u64) {
        if cycle <= self.at {
            return;
        }
        if self.has_work() {
            for _ in 0..self.bits.between(self.at, cycle) {
                self.shift_out();
                if !self.has_work() {
                    break;
                }
            }
        }
        // Idle with the line as the last sample found it, nothing changes.
        if self.control & RXEN != 0 && (self.shift.is_some() || self.before != self.line) {
            self.sample(self.samples.between(self.at, cycle));
        }
        self.at = cycle;
    }

    /// As it will be at `cycle`, if `RXD` stays as it is.
    pub(crate) fn ahead(&self, cycle: u64) -> Self {
        let mut ahead = *self;
        ahead.run_to(cycle);
        ahead
    }

    /// Reads one of its registers, counted from `UCSR0A`, in the cycle
    /// `when`.
    pub(crate) fn read(&mut self, which: u16, when: u64) -> u8 {
        self.run_to(when);
        let [low, high] = self.divisor.to_le_bytes();
        match which {
            0 => self.flags(),
            1 => {
                let ninth = self.held > 0 && self.buffer[0].data >> 8 & 1 == 1;
                self.control | flag(ninth, RXB8)
            }
            2 => self.format,
            4 => low,
            5 => high,
            _ => self.take(),
        }
    }

    /// What `UCSR0A` holds at the cycle `when`, with nothing read.
    pub(crate) fn status(&self, when: u64) -> u8 {
        self.ahead(when).flags()
    }

    /// Writes one of its registers, counted from `UCSR0A`, at the cycle
    /// `when`.
    pub(crate) fn write(&mut self, which: u16, value: u8, when: u64) -> Result<(), Unsupported> {
        self.run_to(when);
        match which {
            0 => {
                if value & MPCM != 0 {
                    return Err("the multi-processor mode of the serial port".into());
                }
                // A one written to the flag takes it down.
                self.sent &= value & TXC == 0;
                if self.double != (value & U2X != 0) {
                    self.double = value & U2X != 0;
                    self.retime(when, false);
                }
            }
            1 => {
                check(value, self.format)?;
                let changed = self.control ^ value;
                self.control = value & !RXB8;
                if changed & RXEN != 0 {
                    // Turned off, what it had is gone; turned on, it starts
                    // looking for a start bit.
                    (self.shift, self.before) = (None, true);
                    (self.held, self.spare, self.lost) = (0, None, false);
                }
                if value & TXEN != 0 {
                    self.sending = true;
                } else if !self.busy && self.next.is_none() {
                    self.sending = false;
                }
            }
            2 => {
                check(self.control, value)?;
                self.format = value;
            }
            4 | 5 => {
                let [low, high] = self.divisor.to_le_bytes();
                self.divisor = if which == 4 {
                    u16::from_le_bytes([value, high])
                } else {
                    u16::from_le_bytes([low, value & 0x0f])
                };
                // Only the low byte makes the generator start over.
                self.retime(when, which == 4);
            }
            _ => {
                // Written while the last byte still waits, it is ignored.
                if self.next.is_none() {
                    let ninth = u16::from(self.control & TXB8) << 8;
                    self.next = Some(u16::from(value) | ninth);
                }
            }
        }
        Ok(())
    }

    /// The clocks after `UBRR0` or `U2X0` was written at `when`. The
    /// generator, a counter that goes down to zero, takes the new divisor
    /// when it gets there, or at once when told to `reload`. The divider
    /// after it keeps its count.
    fn retime(&mut self, when: u64, reload: bool) {
        let period = u64::from(self.divisor) + 1;
        let per = u64::from(self.sampling().0);
        let next = self.samples.nth(when, 1);
        // Clocks of the generator before the next one of the transmitter.
        let left = (self.bits.nth(when, 1).saturating_sub(next) / self.samples.period) % per;
        let first = if reload { when + period } else { next };
        self.samples = Ticks { first, period };
        self.bits = Ticks {
            first: first + left * period,
            period: per * period,
        };
    }

    /// `RXD` went up or down at `cycle`. A sample in that same cycle still
    /// finds it as it was.
    pub(crate) fn hear(&mut self, high: bool, cycle: u64) {
        self.run_to(cycle);
        self.line = high;
    }

    /// `RXD` went up or down with the clock of the I/O stopped, in a deep
    /// sleep: nothing samples it.
    pub(crate) fn miss(&mut self, high: bool) {
        (self.line, self.before) = (high, high);
    }

    /// The clock runs again at `cycle`, and nothing of the time before is
    /// sampled.
    pub(crate) fn wake(&mut self, cycle: u64) {
        self.at = self.at.max(cycle);
    }

    /// Whether it is in the middle of nothing: no frame going out, none
    /// coming in.
    pub(crate) fn rests(&self) -> bool {
        !self.has_work() && self.shift.is_none()
    }

    /// As after a reset at `cycle`, with `RXD` where it is.
    pub(crate) fn restart(&mut self, cycle: u64) {
        *self = Self {
            line: self.line,
            at: cycle,
            ..Self::new()
        };
    }

    /// How it is set up, packed for [`crate::Serial`]: the cycles of a bit in
    /// the low half, then the data bits, the parity as `UCSR0C` has it, the
    /// second stop bit, and whether the transmitter and the receiver are on.
    pub(crate) fn setup(&self) -> u64 {
        let bit = u64::from(self.sampling().0) * (u64::from(self.divisor) + 1);
        bit | u64::from(self.size()) << 32
            | u64::from(self.format >> 4 & 3) << 36
            | u64::from(self.format >> 3 & 1) << 38
            | u64::from(self.control & TXEN != 0) << 39
            | u64::from(self.control & RXEN != 0) << 40
    }

    /// Whether the receiver is on, and so has `RXD`.
    pub(crate) fn listens(&self) -> bool {
        self.control & RXEN != 0
    }

    /// Whether it is turned on to send.
    pub(crate) fn sends(&self) -> bool {
        self.control & TXEN != 0
    }

    /// The level it puts on `TXD` at `cycle`; `None` when the pin is the
    /// port's.
    pub(crate) fn drives(&self, cycle: u64) -> Option<bool> {
        if !self.sending {
            return None;
        }
        let ahead = self.ahead(cycle);
        ahead.sending.then_some(ahead.out)
    }

    /// The first cycle after `after` at which it moves `TXD` or lets go of
    /// it; `u64::MAX` when it will not.
    pub(crate) fn moves(&self, after: u64) -> u64 {
        if !self.has_work() {
            return u64::MAX;
        }
        let mut ahead = self.ahead(after);
        let (from, was) = (ahead.at, (ahead.sending, ahead.out));
        let mut clocks = 0;
        while ahead.has_work() {
            ahead.shift_out();
            clocks += 1;
            if (ahead.sending, ahead.out) != was {
                return ahead.bits.nth(from, clocks);
            }
        }
        u64::MAX
    }

    /// Clocks of the receiver until a frame is there to read, if `RXD` stays
    /// as it is.
    fn completes(&self) -> Option<u64> {
        if self.control & RXEN == 0 || self.held > 0 {
            return None;
        }
        let (per, last) = self.sampling();
        let mut ahead = *self;
        let mut clocks = 0;
        // A bit a turn, and no frame has this many.
        for _ in 0..16 {
            let step = match ahead.shift {
                None if ahead.before && !ahead.line => 1,
                None => return None,
                Some(shift) if shift.taken < last => last - shift.taken,
                Some(shift) => per.saturating_sub(shift.taken) + last,
            };
            ahead.sample(u64::from(step));
            clocks += u64::from(step);
            if ahead.held > 0 {
                return Some(clocks);
            }
        }
        None
    }

    /// From which cycle it asks for an interrupt, left as it is; `u64::MAX`
    /// when it does not.
    pub(crate) fn asks(&self) -> u64 {
        let enabled = self.control & (RXC | TXC | UDRE);
        if enabled == 0 {
            return u64::MAX;
        }
        if self.flags() & enabled != 0 {
            return self.at;
        }
        let mut first = u64::MAX;
        let (mut ahead, mut clocks) = (*self, 0);
        while enabled & (TXC | UDRE) != 0 && ahead.has_work() {
            ahead.shift_out();
            clocks += 1;
            if ahead.flags() & enabled & (TXC | UDRE) != 0 {
                first = self.bits.nth(self.at, clocks);
                break;
            }
        }
        if enabled & RXC != 0
            && let Some(clocks) = self.completes()
        {
            first = first.min(self.samples.nth(self.at, clocks));
        }
        first
    }

    /// The vector and the flag of what it asks an interrupt for at `cycle`.
    pub(crate) fn asked(&self, cycle: u64) -> Option<(u8, u8)> {
        let enabled = self.control & (RXC | TXC | UDRE);
        if enabled == 0 {
            return None;
        }
        let asked = self.ahead(cycle).flags() & enabled;
        let found = VECTORS.into_iter().find(|(flag, _)| asked & flag != 0);
        found.map(|(flag, vector)| (vector, flag))
    }

    /// An interrupt it asked for with `flag` is served at `cycle`. Only the
    /// end of a transmission is taken back by that: the other two ask for as
    /// long as there is a frame to read or room for a byte.
    pub(crate) fn served(&mut self, flag: u8, cycle: u64) {
        self.run_to(cycle);
        self.sent &= flag != TXC;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small xorshift, so a failure repeats from its seed.
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 20) % n
        }

        fn byte(&mut self) -> u8 {
            self.below(256).to_le_bytes()[0]
        }
    }

    /// How frames are made: data bits, whether the parity is odd if there is
    /// one, and stop bits.
    #[derive(Debug, Clone, Copy)]
    struct Format(u8, Option<bool>, u8);

    impl Format {
        const PLAIN: Self = Self(8, None, 1);

        /// `UCSR0C`, and `UCSZ02` for `UCSR0B`.
        fn registers(self) -> (u8, u8) {
            let Self(bits, parity, stops) = self;
            let size = if bits == 9 { 3 } else { bits - 5 };
            let parity = parity.map_or(0, |odd| 2 | u8::from(odd));
            (
                parity << 4 | (stops - 1) << 3 | size << 1,
                flag(bits == 9, UCSZ2),
            )
        }

        /// A frame as the datasheet draws it, level by level, written here
        /// again so that it is not checked against itself.
        fn levels(self, data: u16) -> Vec<bool> {
            let Self(bits, parity, stops) = self;
            let mut levels = vec![false];
            levels.extend((0..bits).map(|n| data >> n & 1 == 1));
            if let Some(odd) = parity {
                let ones = levels.iter().filter(|level| **level).count() % 2 == 1;
                levels.push(ones != odd);
            }
            levels.extend((0..stops).map(|_| true));
            levels
        }

        fn mask(self) -> u16 {
            (1 << self.0) - 1
        }
    }

    /// A port set up at cycle 0, so that its generator ticks at every
    /// multiple of the divisor plus one, and its transmitter at every 8 or 16
    /// of those.
    fn open(divisor: u16, double: bool, format: Format, control: u8) -> Uart {
        let (c, ninth) = format.registers();
        let [low, high] = divisor.to_le_bytes();
        let mut uart = Uart::new();
        uart.write(0, flag(double, U2X), 0).unwrap();
        uart.write(2, c, 0).unwrap();
        uart.write(5, high, 0).unwrap();
        uart.write(4, low, 0).unwrap();
        uart.write(1, control | ninth, 0).unwrap();
        uart
    }

    /// Puts levels on `RXD`, the `n`th from the cycle `at(n)`.
    fn play(uart: &mut Uart, levels: &[bool], at: impl Fn(u64) -> u64) {
        for (n, level) in (0..).zip(levels) {
            if *level != uart.line {
                uart.hear(*level, at(n));
            }
        }
    }

    /// The line idle from cycle 0, then frames of `data` one after the other
    /// from `start`, `bit` cycles a bit.
    fn receive(uart: &mut Uart, format: Format, start: u64, bit: u64, data: &[u16]) -> u64 {
        uart.hear(true, 0);
        let levels: Vec<bool> = data.iter().flat_map(|d| format.levels(*d)).collect();
        play(uart, &levels, |n| start + n * bit);
        let end = start + bit * u64::try_from(levels.len()).unwrap();
        uart.hear(true, end);
        end
    }

    /// Reads a frame as a program should: the flags first, then the ninth
    /// bit, then the data.
    fn read(uart: &mut Uart, when: u64) -> (u8, u16) {
        let flags = uart.read(0, when);
        let ninth = u16::from(uart.read(1, when) & RXB8) << 7;
        (flags, ninth | u16::from(uart.read(6, when)))
    }

    #[test]
    fn a_frame_goes_out_a_bit_a_clock() {
        // 9600 baud: 104 cycles a clock of the generator, 1664 a bit.
        let mut uart = open(103, false, Format::PLAIN, TXEN);
        assert_eq!(uart.drives(1), Some(true));
        assert_eq!(uart.flags(), UDRE);
        uart.write(6, 0x4b, 5).unwrap();
        // The byte waits in UDR0 for the next clock of the transmitter.
        assert_eq!(uart.ahead(1_663).flags(), 0);
        assert_eq!(uart.ahead(1_664).flags(), UDRE);
        let levels = Format::PLAIN.levels(0x4b);
        assert_eq!(levels.len(), 10);
        for (n, level) in (1..).zip(levels) {
            assert_eq!(uart.drives(1_664 * n), Some(level), "bit {n}");
            assert_eq!(uart.drives(1_664 * (n + 1) - 1), Some(level), "bit {n}");
        }
        // Over when the stop bit is, and not a cycle before.
        assert_eq!(uart.ahead(1_664 * 11 - 1).flags(), UDRE);
        assert_eq!(uart.ahead(1_664 * 11).flags(), UDRE | TXC);
        assert_eq!(uart.drives(1_664 * 20), Some(true));
    }

    #[test]
    fn a_second_byte_waits_and_follows_with_no_gap() {
        let mut uart = open(16, true, Format::PLAIN, TXEN);
        // 8 clocks of 17 cycles a bit, as an Arduino does 115 200 baud.
        let bit = 8 * 17;
        uart.write(6, 0x00, bit).unwrap();
        uart.write(6, 0xff, 2 * bit + 1).unwrap();
        // A third finds no room and is ignored.
        assert_eq!(uart.read(0, 2 * bit + 2) & UDRE, 0);
        uart.write(6, 0x55, 2 * bit + 3).unwrap();
        // The first is out at 2 bits, and over 10 after: there the second
        // moves on, with its start bit, and UDR0 has room again.
        assert_eq!(uart.ahead(12 * bit - 1).flags() & (UDRE | TXC), 0);
        assert_eq!(uart.drives(12 * bit - 1), Some(true));
        assert_eq!(uart.ahead(12 * bit).flags() & (UDRE | TXC), UDRE);
        assert_eq!(uart.drives(12 * bit), Some(false));
        assert_eq!(uart.drives(13 * bit), Some(true));
        assert_eq!(uart.ahead(22 * bit - 1).flags() & TXC, 0);
        assert_eq!(uart.ahead(22 * bit).flags() & TXC, TXC);
        // And nothing else follows.
        assert_eq!(uart.moves(22 * bit), u64::MAX);
        // A one written to the flag takes it down.
        uart.write(0, TXC | U2X, 23 * bit).unwrap();
        assert_eq!(uart.flags(), UDRE | U2X);
    }

    #[test]
    fn turned_off_it_lets_go_of_the_pin_when_the_frame_is_over() {
        let mut uart = open(0, false, Format::PLAIN, TXEN);
        uart.write(6, 0xa5, 3).unwrap();
        uart.write(1, 0, 40).unwrap();
        assert_eq!(uart.drives(16 * 11 - 1), Some(true));
        assert_eq!(uart.drives(16 * 11), None);
        assert_eq!(uart.moves(16 * 10), 16 * 11);
        // With nothing under way, at once.
        let mut uart = open(0, false, Format::PLAIN, TXEN);
        uart.write(1, 0, 40).unwrap();
        assert_eq!(uart.drives(40), None);
        // And a byte given to a transmitter that is off waits for it.
        uart.write(6, 0x0f, 50).unwrap();
        assert_eq!(uart.ahead(10_000).flags(), 0);
        uart.write(1, TXEN, 10_000).unwrap();
        assert_eq!(uart.moves(10_000), 10_000 + 16);
    }

    /// A wire from `TXD` to `RXD`, up to when nothing more moves on it.
    fn looped(uart: &mut Uart, mut at: u64) -> u64 {
        loop {
            let next = uart.moves(at);
            if next == u64::MAX {
                return at;
            }
            let level = uart.drives(next).unwrap_or(true);
            uart.hear(level, next);
            at = next;
        }
    }

    #[test]
    fn every_frame_comes_back_as_it_went() {
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        for bits in 5..=9 {
            for parity in [None, Some(false), Some(true)] {
                for (stops, double) in [(1, false), (2, false), (1, true), (2, true)] {
                    let format = Format(bits, parity, stops);
                    let divisor = u16::try_from(random.below(40)).unwrap();
                    let mut uart = open(divisor, double, format, TXEN | RXEN);
                    uart.hear(true, 0);
                    let mut at = 1;
                    for _ in 0..20 {
                        let data = u16::from(random.byte()) | u16::from(random.byte() & 1) << 8;
                        let [low, high] = data.to_le_bytes();
                        let control = uart.read(1, at);
                        uart.write(1, control & !TXB8 | high, at).unwrap();
                        uart.write(6, low, at).unwrap();
                        // Its last bits may be ones, and move nothing.
                        let frame = 14 * 16 * (u64::from(divisor) + 1);
                        at = looped(&mut uart, at) + frame + random.below(3_000);
                        let what = format!("{data:#05x} as {format:?}, divisor {divisor}");
                        assert_eq!(
                            read(&mut uart, at),
                            (RXC | UDRE | TXC | flag(double, U2X), data & format.mask()),
                            "{what}"
                        );
                        assert_eq!(uart.flags() & RXC, 0, "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_three_samples_in_the_middle_of_a_bit_vote() {
        // A clock of the generator every 10 cycles, from 10: a start bit
        // that falls at 5 has its samples at 10, 20, 30 and so on, and the
        // samples 8, 9 and 10 of the bit `n` at 160 n + 80, 90 and 100.
        let sample = |bit: u64, n: u64| 160 * bit + 10 * n;
        for (from, to, read) in [
            (8, 9, true),
            (9, 10, true),
            (9, 9, false),
            (1, 7, false),
            (11, 16, false),
            (8, 10, true),
        ] {
            let mut uart = open(9, false, Format::PLAIN, RXEN);
            uart.hear(true, 0);
            uart.hear(false, 5);
            // All zeros, but for a pulse over some samples of the fourth bit.
            uart.hear(true, sample(4, from) - 1);
            uart.hear(false, sample(4, to));
            uart.hear(true, 5 + 160 * 9);
            let (flags, data) = read_at_the_end(&mut uart);
            assert_eq!(flags & (RXC | FE), RXC, "{from} to {to}");
            assert_eq!(data, u16::from(read) << 3, "{from} to {to}");
        }
        // With twice the rate there are 8 samples, and 4, 5 and 6 vote.
        for (from, to, read) in [(4, 5, true), (5, 6, true), (5, 5, false), (7, 8, false)] {
            let mut uart = open(9, true, Format::PLAIN, RXEN);
            uart.hear(true, 0);
            uart.hear(false, 5);
            uart.hear(true, 80 * 4 + 10 * from - 1);
            uart.hear(false, 80 * 4 + 10 * to);
            uart.hear(true, 5 + 80 * 9);
            let (flags, data) = read_at_the_end(&mut uart);
            assert_eq!(flags & (RXC | FE), RXC, "{from} to {to}");
            assert_eq!(data, u16::from(read) << 3, "{from} to {to}");
        }
    }

    fn read_at_the_end(uart: &mut Uart) -> (u8, u16) {
        read(uart, 100_000)
    }

    #[test]
    fn the_frame_is_there_at_the_last_vote_of_its_stop_bit() {
        let mut uart = open(9, false, Format::PLAIN, RXEN | RXC);
        uart.hear(true, 0);
        assert_eq!(uart.asks(), u64::MAX);
        uart.hear(false, 5);
        // Nine bits of 16 samples, and 10 of the stop bit: 154 samples, the
        // first at cycle 10. Left as it is the line would give a frame of
        // zeros, with a stop bit that is not one, at that same cycle.
        assert_eq!(uart.asks(), 1_540);
        uart.hear(true, 5 + 160);
        uart.hear(false, 5 + 320);
        uart.hear(true, 5 + 480);
        assert_eq!(uart.asks(), 1_540);
        assert_eq!(uart.ahead(1_539).flags(), UDRE);
        assert_eq!(uart.ahead(1_540).flags(), UDRE | RXC);
        assert_eq!(uart.asked(1_539), None);
        assert_eq!(uart.asked(1_540), Some((18, RXC)));
        assert_eq!(read(&mut uart, 2_000), (UDRE | RXC, 0xfd));
        // Reading it is what takes the request back.
        assert_eq!(uart.asks(), u64::MAX);
    }

    #[test]
    fn a_spike_is_not_a_start_bit() {
        // Low over the samples 1 to 8: one vote of three, and it is noise.
        let mut uart = open(9, false, Format::PLAIN, RXEN | RXC);
        uart.hear(true, 0);
        uart.hear(false, 5);
        uart.hear(true, 85);
        assert_eq!(uart.asks(), u64::MAX);
        assert_eq!(uart.ahead(50_000).flags(), UDRE);
        // Over 1 to 9, two votes: a start bit, and a frame of ones.
        let mut uart = open(9, false, Format::PLAIN, RXEN | RXC);
        uart.hear(true, 0);
        uart.hear(false, 5);
        uart.hear(true, 95);
        assert_eq!(uart.asks(), 1_540);
        assert_eq!(read(&mut uart, 50_000), (UDRE | RXC, 0xff));
    }

    #[test]
    fn a_low_stop_bit_is_a_frame_error_and_a_break_is_one_frame() {
        let mut uart = open(9, false, Format::PLAIN, RXEN);
        // Nine data bits sent to a port that expects eight.
        let end = receive(&mut uart, Format(9, None, 1), 5, 160, &[0x0a5]);
        assert_eq!(read(&mut uart, end + 5_000), (UDRE | RXC | FE, 0xa5));
        assert_eq!(uart.flags(), UDRE);
        // The line held low: a frame of zeros with no stop bit, and then
        // nothing until it goes up and comes down again.
        uart.hear(false, 20_000);
        assert_eq!(read(&mut uart, 500_000), (UDRE | RXC | FE, 0));
        assert_eq!(uart.flags(), UDRE);
        uart.hear(true, 500_003);
        let end = receive(&mut uart, Format::PLAIN, 600_005, 160, &[0x3c]);
        assert_eq!(read(&mut uart, end + 5_000), (UDRE | RXC, 0x3c));
    }

    #[test]
    fn a_wrong_parity_bit_is_told_with_its_frame() {
        for odd in [false, true] {
            let mut uart = open(9, false, Format(7, Some(odd), 1), RXEN);
            // The second comes with the other parity.
            let end = receive(&mut uart, Format(7, Some(odd), 1), 5, 160, &[0x31]);
            uart.hear(true, end);
            let levels = Format(7, Some(!odd), 1).levels(0x52);
            play(&mut uart, &levels, |n| end + 320 + n * 160);
            uart.hear(true, end + 320 + 160 * 10);
            assert_eq!(read(&mut uart, 50_000), (UDRE | RXC, 0x31), "{odd}");
            assert_eq!(read(&mut uart, 50_000), (UDRE | RXC | UPE, 0x52), "{odd}");
            assert_eq!(uart.flags(), UDRE);
        }
        // With no parity asked for, nothing is checked.
        let mut uart = open(9, false, Format::PLAIN, RXEN);
        receive(&mut uart, Format::PLAIN, 5, 160, &[0x01]);
        assert_eq!(read(&mut uart, 50_000), (UDRE | RXC, 0x01));
    }

    #[test]
    fn a_third_frame_waits_and_a_fourth_takes_its_place() {
        let mut uart = open(9, false, Format::PLAIN, RXEN);
        let end = receive(&mut uart, Format::PLAIN, 5, 160, &[1, 2, 3, 4]);
        // The first two are in the buffer; the third was in the shift
        // register when the start bit of the fourth came, and is lost. The
        // fourth says so when it is the one to read.
        assert_eq!(read(&mut uart, end + 100), (UDRE | RXC, 1));
        assert_eq!(read(&mut uart, end + 100), (UDRE | RXC, 2));
        assert_eq!(read(&mut uart, end + 100), (UDRE | RXC | DOR, 4));
        assert_eq!(uart.flags(), UDRE);
        // Three fit: two in the buffer and one waiting behind them.
        let end = receive(&mut uart, Format::PLAIN, end + 1_000, 160, &[5, 6, 7]);
        for data in [5, 6, 7] {
            assert_eq!(read(&mut uart, end + 100), (UDRE | RXC, data));
        }
        // Turned off, it forgets what it had.
        let end = receive(&mut uart, Format::PLAIN, end + 1_000, 160, &[8, 9]);
        uart.write(1, 0, end + 100).unwrap();
        uart.write(1, RXEN, end + 200).unwrap();
        assert_eq!(uart.ahead(end + 50_000).flags(), UDRE);
    }

    /// Whether a frame sent at `rate` times the baud rate of the port, with
    /// another right behind it, comes in right whenever it starts.
    fn takes(format: Format, double: bool, rate: f64) -> bool {
        let per = if double { 8.0 } else { 16.0 };
        // Bits that tell a sample taken in the one beside it, down to the
        // one before the stop bit, which is a zero.
        let ends_low = |data: &u16| format.levels(*data).iter().rev().nth(1) == Some(&false);
        let first = [0x155, 0x0aa, 0x0ad].map(|data| data & format.mask());
        let first = first.into_iter().find(ends_low).unwrap();
        let data = [first, 0x0aa & format.mask()];
        let levels: Vec<bool> = data.iter().flat_map(|d| format.levels(*d)).collect();
        // Any moment between two clocks of the generator, 104 cycles apart.
        (0..104).step_by(3).all(|phase| {
            let mut uart = open(103, double, format, RXEN);
            uart.hear(true, 0);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let at = |n: u64| 1_000 + phase + (n as f64 * 104.0 * per / rate) as u64;
            play(&mut uart, &levels, at);
            uart.hear(true, at(u64::try_from(levels.len()).unwrap()));
            read(&mut uart, 500_000) == (UDRE | RXC | flag(double, U2X), data[0])
        })
    }

    #[test]
    fn it_takes_the_rates_the_datasheet_says_and_no_others() {
        // "Asynchronous Operational Range": the slowest and the fastest a
        // sender may be, next to the receiver, for the bits there are
        // between the start and the stop.
        for double in [false, true] {
            let (s, first, middle) = if double {
                (8.0, 4.0, 5.0)
            } else {
                (16.0, 8.0, 9.0)
            };
            for format in [
                Format(5, None, 1),
                Format::PLAIN,
                Format(8, Some(false), 1),
                Format(9, Some(true), 1),
            ] {
                let d = f64::from(format.0 + u8::from(format.1.is_some()));
                let slow = (d + 1.0) * s / (s - 1.0 + d * s + first);
                let fast = (d + 2.0) * s / ((d + 1.0) * s + middle);
                let what = format!("{format:?}, double {double}: {slow:.4} to {fast:.4}");
                assert!(takes(format, double, 1.0), "{what}");
                assert!(takes(format, double, slow * 1.003), "{what}");
                assert!(takes(format, double, fast * 0.997), "{what}");
                assert!(!takes(format, double, fast * 1.015), "{what}");
                // For a slow sender the table wants all three votes in the
                // stop bit. Two are enough to win, so one a sample slower
                // still gets through, and none slower than that.
                let slowest = (d + 1.0) * s / ((d + 1.0) * s + first);
                assert!(!takes(format, double, slowest * 0.99), "{what}");
            }
        }
    }

    #[test]
    fn the_generator_starts_over_when_its_low_byte_is_written() {
        let mut uart = Uart::new();
        // At power-on it ticks every cycle, and the transmitter every 16.
        assert_eq!((uart.samples.nth(0, 1), uart.bits.nth(0, 1)), (1, 16));
        // Written at cycle 6: the next tick is 104 cycles later. The divider
        // after it had counted 6 of its 16 and keeps them, less the one tick
        // that never came: 9 more ticks to its own.
        uart.write(4, 103, 6).unwrap();
        assert_eq!((uart.samples.nth(6, 1), uart.samples.nth(6, 2)), (110, 214));
        assert_eq!(
            (uart.bits.nth(6, 1), uart.bits.nth(6, 2)),
            (110 + 9 * 104, 110 + 25 * 104)
        );
        // The high byte waits for the tick under way to come.
        uart.write(5, 1, 120).unwrap();
        assert_eq!(
            (uart.samples.nth(120, 1), uart.samples.nth(120, 2)),
            (214, 214 + 360)
        );
        assert_eq!(uart.bits.nth(120, 1), 214 + 8 * 360);
        // And twice the rate is half as many ticks to a bit.
        uart.write(0, U2X, 130).unwrap();
        assert_eq!(
            (uart.bits.nth(130, 1), uart.bits.nth(130, 2)),
            (214, 214 + 8 * 360)
        );
    }

    #[test]
    fn what_is_not_simulated_stops_the_run() {
        let error = |which, value| Uart::new().write(which, value, 0).unwrap_err();
        assert_eq!(error(2, 0x46), "the serial port in synchronous mode");
        assert_eq!(error(2, 0xc6), "the serial port as an SPI master");
        assert_eq!(error(2, 0x86), "the serial port in a mode the chip has not");
        assert_eq!(
            error(2, 0x16),
            "the serial port with a parity the chip has not"
        );
        assert_eq!(
            error(0, MPCM),
            "the multi-processor mode of the serial port"
        );
        // Sizes the chip has not, only once it is turned on.
        let mut uart = Uart::new();
        uart.write(2, 0x00, 0).unwrap();
        uart.write(1, UCSZ2, 0).unwrap();
        let error = uart.write(1, UCSZ2 | TXEN, 0).unwrap_err();
        assert_eq!(
            error,
            "the serial port with frames of a size the chip has not"
        );
        uart.write(2, 0x06, 0).unwrap();
        uart.write(1, UCSZ2 | TXEN, 0).unwrap();
    }

    /// Something a program, or the line, might do.
    fn meddle(random: &mut Random, uart: &mut Uart, other: &mut Uart, at: u64) {
        let value = random.byte();
        match random.below(12) {
            0 | 1 => {
                let level = random.below(2) == 1;
                uart.hear(level, at);
                other.hear(level, at);
            }
            2 | 3 => assert_eq!(uart.read(6, at), other.read(6, at)),
            4..=6 => {
                uart.write(6, value, at).unwrap();
                other.write(6, value, at).unwrap();
            }
            7 => {
                let control = value & !UCSZ2 | TXEN | RXEN;
                let control = if random.below(4) == 0 {
                    value & !UCSZ2
                } else {
                    control
                };
                uart.write(1, control, at).unwrap();
                other.write(1, control, at).unwrap();
            }
            8 => {
                // No mode but the one there is, and no parity it has not.
                let format = value & 0x3f & !(u8::from(value & 0x20 == 0) << 4);
                uart.write(2, format, at).unwrap();
                other.write(2, format, at).unwrap();
            }
            9 => {
                uart.write(0, value & (TXC | U2X), at).unwrap();
                other.write(0, value & (TXC | U2X), at).unwrap();
            }
            10 => {
                uart.write(4, value & 0x07, at).unwrap();
                other.write(4, value & 0x07, at).unwrap();
            }
            _ => {}
        }
    }

    fn state(uart: &Uart) -> String {
        // But for the cycle it has caught up to, which is the question.
        format!("{:?}", Uart { at: 0, ..*uart })
    }

    #[test]
    fn catching_up_is_the_same_as_going_cycle_by_cycle() {
        let mut random = Random(0x2545_f491_4f6c_dd1d);
        for case in 0..2_000 {
            let mut lazy = open(
                u16::try_from(random.below(6)).unwrap(),
                random.below(2) == 1,
                Format::PLAIN,
                TXEN | RXEN,
            );
            let mut eager = lazy;
            let mut at = 0;
            for jump in 0..40 {
                let cycles = match random.below(6) {
                    0 => random.below(4_000),
                    1 | 2 => random.below(300),
                    _ => random.below(20),
                };
                for cycle in at + 1..=at + cycles {
                    eager.run_to(cycle);
                }
                at += cycles;
                lazy.run_to(at);
                assert_eq!(
                    state(&lazy),
                    state(&eager),
                    "case {case}, jump {jump} of {cycles}"
                );
                meddle(&mut random, &mut lazy, &mut eager, at);
            }
        }
    }

    #[test]
    fn it_says_when_it_will_ask_and_when_it_will_move_its_pin() {
        let mut random = Random(0x6a09_e667_f3bc_c908);
        let mut found = [0, 0];
        for case in 0..3_000 {
            let mut uart = open(
                u16::try_from(random.below(4)).unwrap(),
                random.below(2) == 1,
                Format::PLAIN,
                TXEN | RXEN,
            );
            let mut other = uart;
            let mut at = 0;
            for _ in 0..random.below(12) {
                at += random.below(200);
                meddle(&mut random, &mut uart, &mut other, at);
            }
            // Further than this, the test does not look.
            let far = at + 3_000;
            let enabled = uart.control & (RXC | TXC | UDRE);
            let asks = (at..far).find(|cycle| uart.ahead(*cycle).flags() & enabled != 0);
            let near = |cycle: &u64| *cycle < far;
            let said = Some(uart.asks()).filter(near);
            // Asked for already, it says so from where it is, which may be
            // before now.
            assert_eq!(
                said.map(|cycle| cycle.max(at)),
                asks,
                "case {case}: {uart:?}"
            );
            let pin = |uart: &Uart, cycle: u64| {
                uart.ahead(cycle).sending.then_some(uart.ahead(cycle).out)
            };
            let moves = (at + 1..far).find(|cycle| pin(&uart, *cycle) != pin(&uart, at));
            assert_eq!(
                Some(uart.moves(at)).filter(near),
                moves,
                "case {case}: {uart:?}"
            );
            assert_eq!(uart.drives(at), pin(&uart, at), "case {case}");
            found[0] += usize::from(asks.is_some_and(|cycle| cycle > at));
            found[1] += usize::from(moves.is_some());
        }
        assert!(found[0] > 150 && found[1] > 300, "{found:?}");
    }
}
