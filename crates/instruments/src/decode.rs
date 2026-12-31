//! What lines say to each other, read off their edges as a device on the bus
//! reads them.
//!
//! Every decoder answers up to where nothing that comes later can change what
//! it said, and from where to look on: a recording that grows is read once.

mod bus;
mod pulse;
mod serial;
#[cfg(test)]
mod tests;
mod wire;
mod words;

use wire::Wire;
pub use words::{Names, Row, Said, hertz, rows, time};

use crate::{Capture, Line};

/// How to read some lines. Each is told by its place in the recording.
#[derive(Debug, Clone, PartialEq)]
pub enum Decoder {
    /// A serial port, one way.
    Uart {
        /// The line.
        line: usize,
        /// Bits a second; `None` to find out by the shortest pulse.
        baud: Option<f64>,
        /// How many bits a byte has, 5 to 9.
        bits: u8,
        /// Whether there is a bit of parity, and whether it is odd.
        odd: Option<bool>,
    },
    /// I²C.
    I2c {
        /// The data.
        sda: usize,
        /// The clock.
        scl: usize,
    },
    /// SPI.
    Spi {
        /// The clock.
        clock: usize,
        /// The data, one way or both: MOSI, then MISO.
        data: [Option<usize>; 2],
        /// The line that is low while this device is talked to. Without it a
        /// byte begins after the clock rested.
        select: Option<usize>,
        /// 0 to 3, as datasheets number them: the higher bit is where the
        /// clock rests, the lower whether it is read at the second edge.
        mode: u8,
        /// Whether the lowest bit goes first.
        lowest_first: bool,
    },
    /// 1-Wire, such as a DS18B20 speaks.
    OneWire {
        /// The line.
        line: usize,
    },
    /// The frame of a DHT11 or a DHT22.
    Dht {
        /// The line.
        line: usize,
    },
    /// The colors of a strip of WS2812.
    Ws2812 {
        /// The line.
        line: usize,
    },
    /// How often it goes up, and for how much of the time.
    Pwm {
        /// The line.
        line: usize,
    },
    /// Where each pulse sends a servo.
    Servo {
        /// The line.
        line: usize,
    },
}

/// Something that was said, and from when to when, in picoseconds since power
/// came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// When it began.
    pub from: u64,
    /// When it was over.
    pub to: u64,
    /// Which way it went, on a bus with two.
    pub lane: usize,
    /// What it was.
    pub what: What,
    /// What was wrong with it.
    pub fault: Option<Fault>,
}

impl Item {
    fn new(from: u64, to: u64, what: What) -> Self {
        Self {
            from,
            to,
            lane: 0,
            what,
            fault: None,
        }
    }
}

/// What was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// Up to nine bits of a serial port.
    Frame {
        /// The bits.
        value: u16,
    },
    /// A master takes an I²C bus, or keeps it for another talk.
    Start {
        /// Whether it kept it.
        again: bool,
    },
    /// Who a master talks to.
    Address {
        /// Seven bits.
        address: u8,
        /// Whether to read from it.
        read: bool,
        /// Whether it answered.
        ack: bool,
    },
    /// A byte on I²C.
    Data {
        /// The byte.
        value: u8,
        /// Whether who took it said so.
        ack: bool,
    },
    /// A master lets go of an I²C bus.
    Stop,
    /// A byte on SPI.
    Byte(u8),
    /// So many bits that did not get to be what they were to be.
    Bits(u8),
    /// A master wakes all there is on a 1-Wire bus.
    Reset {
        /// Whether something said it is there.
        present: bool,
    },
    /// A byte on 1-Wire.
    Slots {
        /// The byte.
        value: u8,
        /// How many came between the reset and it.
        place: usize,
    },
    /// A 1-Wire line held low for so long, which is nothing.
    Slot(u64),
    /// A DHT asked by a line held low for so long.
    Asked(u64),
    /// What a DHT answered.
    Climate {
        /// Humidity, in tenths of a percent.
        percent: i32,
        /// Temperature, in tenths of a degree Celsius.
        celsius: i32,
    },
    /// What a light of a strip was sent: red, green and blue.
    Color([u8; 3]),
    /// A line that goes up and down, turn after turn all alike.
    Turns {
        /// How many.
        count: u64,
        /// How long all of them took.
        span: u64,
        /// How much of that it was high.
        high: u64,
    },
    /// Pulses for a servo, one after the other all alike.
    Servo {
        /// How many.
        count: u64,
        /// How long one is.
        high: u64,
    },
}

impl What {
    /// How much of the time a line that turns is high, from 0 to 1.
    #[allow(clippy::cast_precision_loss)]
    pub fn duty(&self) -> Option<f64> {
        match *self {
            Self::Turns { span, high, .. } => Some(high as f64 / span as f64),
            _ => None,
        }
    }

    /// How many turns a second it makes.
    #[allow(clippy::cast_precision_loss)]
    pub fn hertz(&self) -> Option<f64> {
        match *self {
            Self::Turns { span, count, .. } => Some(count as f64 * 1e12 / span as f64),
            _ => None,
        }
    }

    /// Where a pulse sends a servo, in degrees: 0.5 ms is one end, and 2.5 ms
    /// the other.
    #[allow(clippy::cast_precision_loss)]
    pub fn angle(high: u64) -> Option<f64> {
        let ms = high as f64 / 1e9;
        // A little past its ends it still knows which end was meant.
        let angle = (ms - 0.5) / 2.0 * 180.0;
        (0.4..=2.6).contains(&ms).then_some(angle.clamp(0.0, 180.0))
    }
}

/// What was wrong with something that was said. Times are in picoseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// A serial line is low where its stop bit should be.
    NoStop,
    /// The bits of a serial frame do not add up to its parity.
    Parity,
    /// A serial line was held low for longer than a frame.
    Break,
    /// Nothing answers at this address of an I²C bus.
    NoAnswer(u8),
    /// A byte written on I²C was not taken.
    Refused(u8),
    /// A byte was cut short, after so many bits.
    Cut(u8),
    /// Nothing said it is there after a reset of a 1-Wire bus.
    Nobody,
    /// A 1-Wire line was held low for this long, which is nothing.
    OddSlot(u64),
    /// A DHT was asked, with the line held low for this long, and did not
    /// answer.
    Silent(u64),
    /// An answer had fewer bits than it has to.
    Short {
        /// How many came.
        bits: u8,
        /// Out of how many.
        of: u8,
    },
    /// The sum a DHT sent is not that of its bytes.
    Sum {
        /// What it sent.
        told: u8,
        /// What it is.
        is: u8,
    },
    /// A pulse for a strip of lights that is neither a 0 nor a 1.
    Stray(u64),
    /// A pulse that sends a servo nowhere.
    NoAngle(u64),
}

/// What a decoder read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Read {
    /// What was said, the oldest first.
    pub items: Vec<Item>,
    /// How many of them nothing that comes later can change.
    pub done: usize,
    /// From where to read on for what comes after those.
    pub next: u64,
}

impl Read {
    /// All of it is said and done, up to an instant.
    fn whole(items: Vec<Item>, until: u64) -> Self {
        Self {
            done: items.len(),
            items,
            next: until,
        }
    }

    /// From the item `done` on, which began at an instant, it goes on.
    fn open(items: Vec<Item>, done: usize, began: u64) -> Self {
        Self {
            items,
            done,
            // The change at that instant has to be seen again.
            next: began.saturating_sub(1),
        }
    }
}

impl Decoder {
    /// A serial port as most send: eight bits, no parity.
    pub fn uart(line: usize, baud: Option<f64>) -> Self {
        Self::Uart {
            line,
            baud,
            bits: 8,
            odd: None,
        }
    }

    /// The lines it reads, in the order it names them.
    pub fn lines(&self) -> Vec<usize> {
        match *self {
            Self::Uart { line, .. }
            | Self::OneWire { line }
            | Self::Dht { line }
            | Self::Ws2812 { line }
            | Self::Pwm { line }
            | Self::Servo { line } => vec![line],
            Self::I2c { sda, scl } => vec![sda, scl],
            Self::Spi {
                clock,
                data,
                select,
                ..
            } => [Some(clock), data[0], data[1], select]
                .into_iter()
                .flatten()
                .collect(),
        }
    }

    /// The same, knowing how fast a serial line goes, once enough went by on
    /// it to be sure.
    #[must_use]
    pub fn settled(&self, lines: &[Line]) -> Self {
        /// Changes of a line from which its rate is found once and for all.
        const SURE: usize = 60;
        let mut settled = self.clone();
        if let Self::Uart {
            line,
            baud: baud @ None,
            bits,
            odd,
        } = &mut settled
            && let Some(line) = lines.get(*line)
            && line.edges().len() >= SURE
        {
            *baud = serial::baud(&Wire::of(line, 0), *bits, *odd);
        }
        settled
    }

    /// How fast a serial line goes, given or found. `None` for what is no
    /// serial line, and when too little went by to tell.
    pub fn baud(&self, lines: &[Line]) -> Option<f64> {
        match *self {
            Self::Uart {
                line,
                baud,
                bits,
                odd,
            } => baud.or_else(|| {
                let wire = Wire::of(lines.get(line)?, 0);
                serial::baud(&wire, bits, odd)
            }),
            _ => None,
        }
    }

    /// Reads the lines from an instant on. Of a line that is not there it
    /// reads nothing.
    pub fn read(&self, lines: &[Line], from: u64) -> Read {
        self.try_read(lines, from).unwrap_or(Read {
            next: from,
            ..Read::default()
        })
    }

    fn try_read(&self, lines: &[Line], from: u64) -> Option<Read> {
        let wire = |line: usize| Some(Wire::of(lines.get(line)?, from));
        Some(match *self {
            Self::Uart {
                line, bits, odd, ..
            } => {
                let bit = 1e12 / self.baud(lines)?;
                serial::uart(&wire(line)?, bit, bits, odd)
            }
            Self::I2c { sda, scl } => bus::i2c(&wire(sda)?, &wire(scl)?),
            Self::Spi {
                clock,
                data,
                select,
                mode,
                lowest_first,
            } => {
                let data = data.map(|line| line.and_then(wire));
                let select = select.and_then(wire);
                let bus = bus::Spi {
                    clock: &wire(clock)?,
                    data: data.each_ref().map(Option::as_ref),
                    select: select.as_ref(),
                    mode,
                    lowest_first,
                };
                bus::spi(&bus)
            }
            Self::OneWire { line } => serial::one_wire(&wire(line)?),
            Self::Dht { line } => serial::dht(&wire(line)?),
            Self::Ws2812 { line } => pulse::ws2812(&wire(line)?),
            Self::Pwm { line } => pulse::pwm(&wire(line)?),
            Self::Servo { line } => pulse::servo(&wire(line)?),
        })
    }
}

/// What a decoder read of a recording that grows.
#[derive(Debug, Clone)]
pub struct Decoded {
    /// As it was asked for.
    asked: Decoder,
    decoder: Decoder,
    /// How many times the run had gone elsewhere in time by the last reading.
    turns: u64,
    items: Vec<Item>,
    done: usize,
    next: u64,
}

impl Decoded {
    /// Nothing read yet.
    pub fn new(decoder: Decoder) -> Self {
        Self {
            asked: decoder.clone(),
            decoder,
            turns: 0,
            items: Vec::new(),
            done: 0,
            next: 0,
        }
    }

    /// How it reads: with the rate of a serial line, once that is known.
    pub fn decoder(&self) -> &Decoder {
        &self.decoder
    }

    /// What was said, the oldest first.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Reads on, up to where the lines are known, and forgets what was said
    /// before they are. After the run went back in time all is read again.
    pub fn take(&mut self, capture: &Capture) {
        let lines = capture.lines();
        if self.turns != capture.turns() {
            *self = Self::new(self.asked.clone());
            self.turns = capture.turns();
        }
        if matches!(self.decoder, Decoder::Uart { baud: None, .. }) {
            // What was read by a rate that was a guess is read again.
            (self.done, self.next) = (0, 0);
            self.decoder = self.decoder.settled(lines);
        }
        let since = lines.iter().map(Line::from).max().unwrap_or(0);
        self.items.truncate(self.done);
        let gone = self.items.partition_point(|item| item.to < since);
        self.items.drain(..gone);
        let read = self.decoder.read(lines, self.next.max(since));
        let mut items = read.items.into_iter();
        for item in items.by_ref().take(read.done) {
            pulse::put(&mut self.items, item);
        }
        self.done = self.items.len();
        // What may still change is not joined to what will not.
        self.items.extend(items);
        self.next = read.next;
    }
}
