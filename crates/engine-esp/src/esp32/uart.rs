use protobench_contracts::state;

use crate::blocks::{Bits, Block, Kept, Moved, Table, Uart, bit, bits};

const FIFO: u32 = 0x00;
const FRAME: u32 = 0x20;
const LIMITS: u32 = 0x24;
const STATUS: u32 = 0x1c;
const PLACES: u32 = 0x60;

/// Where the shared port has the clock it goes by, and how long a silence is.
const CLOCK: u32 = 0x78;
const SILENCE: u32 = 0x60;
/// And which bit it is at, of what it sends and of what it hears.
const DOING: u32 = 0x6c;

/// `FRAME`: it goes by the clock of the peripherals, and not by the 1 MHz
/// that is there whatever clock the processor has.
const BY_THE_BUS: u32 = 27;

static TABLE: Table = Table {
    whole: &[(0x04, 0x14, 0x04), (0x28, 0x3c, 0x28)],
    bits: &[
        Bits {
            at: LIMITS,
            from: 0,
            count: 7,
            to_at: LIMITS,
            to: 0,
        },
        Bits {
            at: LIMITS,
            from: 8,
            count: 7,
            to_at: LIMITS,
            to: 9,
        },
        Bits {
            at: LIMITS,
            from: 23,
            count: 1,
            to_at: LIMITS,
            to: 20,
        },
        Bits {
            at: LIMITS,
            from: 31,
            count: 1,
            to_at: LIMITS,
            to: 21,
        },
    ],
    // As the other end of a line of two wires.
    never: &[(0x18, 1), (0x44, 1)],
};

/// A serial port of the ESP32 (chapter 13 of its manual): the one the other
/// chips have, with its settings in other places.
#[derive(Debug)]
pub(super) struct Port {
    port: Moved<Uart>,
    /// Bytes read since its queue was last emptied: programs reckon how many
    /// are there from where the queue begins and ends.
    read: u32,
}

state!(struct Port { port, read } leaves {});

impl Port {
    pub(super) fn new(bus: u64) -> Self {
        let kept = Kept::new(
            &[(0x18, 0x18), (FRAME, LIMITS), (0x40, 0x5c), (0x64, 0x7c)],
            &[
                (FRAME, 1 << BY_THE_BUS | 0x1c),
                (LIMITS, 0x60 << 8 | 0x60),
                (0x40, 0x100 << 10 | 0x100),
                (0x48, 0x18_6a00),
                (0x4c, 0x18_6a00),
                (0x50, 0x1e00),
                (0x54, 3 << 8 | 0x2b),
                (0x58, 0x88),
                (0x68, 0xf_ffff),
                (0x6c, 0xf_ffff),
                (0x78, 0x1512_2500),
                (0x7c, 0x500),
            ],
        );
        let mut port = Self {
            port: Moved::new(Uart::new(bus).with_whole_dividers(), kept, &TABLE),
            read: 0,
        };
        port.settle(0);
        port
    }

    pub(super) const fn uart(&mut self) -> &mut Uart {
        &mut self.port.block
    }

    pub(super) fn sends(&self) -> bool {
        self.port.block.sends()
    }

    /// Tells the port what the settings that are of another kind say.
    fn settle(&mut self, now: u64) {
        let (frame, limits) = (self.port.kept.get(FRAME), self.port.kept.get(LIMITS));
        let silence = bits(limits, 24, 7);
        // It counts eights of a bit, or tenths of it by the other clock.
        let (clock, silence) = if bit(frame, BY_THE_BUS) {
            (1 << 20, silence * 8)
        } else {
            (3 << 20 | 39 << 12, silence.div_ceil(8))
        };
        let port = &mut self.port.block;
        if port.read(CLOCK, now) != Some(clock) {
            port.write(CLOCK, clock, now);
        }
        port.write(SILENCE, silence << 16, now);
    }

    fn waiting(&mut self, now: u64) -> u32 {
        self.port.block.read(STATUS, now).unwrap_or(0) & 0xff
    }
}

impl Block for Port {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        match at {
            FIFO => {
                self.read += u32::from(self.waiting(now) != 0);
                self.port.block.read(FIFO, now)
            }
            STATUS => {
                let doing = self.port.block.read(DOING, now)?;
                let all = self.port.block.read(STATUS, now)?;
                Some(all | bits(doing, 4, 4) << 24 | bits(doing, 0, 4) << 8)
            }
            0x30 => Some(0),
            PLACES => {
                let last = self.read + self.waiting(now);
                Some((last % 128) << 13 | (self.read % 128) << 2)
            }
            _ => self.port.read(at, now),
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            FIFO => self.port.block.write(FIFO, value, now),
            FRAME => {
                self.port.kept.set(FRAME, value);
                self.port
                    .block
                    .write(FRAME, value & !(1 << BY_THE_BUS), now)?;
                if bit(value, 17) {
                    self.read = 0;
                }
                self.settle(now);
                Some(())
            }
            LIMITS => {
                self.port.write(LIMITS, value, now)?;
                self.settle(now);
                Some(())
            }
            STATUS | 0x30 | PLACES => Some(()),
            _ => self.port.write(at, value, now),
        }
    }

    fn next(&self) -> u64 {
        self.port.next()
    }

    fn turn(&mut self, now: u64) {
        self.port.turn(now);
    }

    fn asks(&self) -> bool {
        self.port.asks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pace::{BUS, TICKS};

    /// Sends a byte on the port's own wire, and says when each edge was.
    fn edges(port: &mut Port) -> Vec<u64> {
        assert_eq!(port.write(FIFO, 0x55, 0), Some(()));
        let (mut level, mut edges) = (true, Vec::new());
        let mut now = 0;
        loop {
            if port.sends() != level {
                level = !level;
                edges.push(now);
            }
            now = port.next();
            if now == u64::MAX {
                return edges;
            }
            port.turn(now);
        }
    }

    #[test]
    fn it_says_that_a_byte_is_still_on_its_way() {
        let mut port = Port::new(BUS);
        let doing = |port: &mut Port| bits(port.read(STATUS, 0).unwrap_or(0), 24, 4);
        assert_eq!(doing(&mut port), 0);
        assert_eq!(port.write(FIFO, 0x55, 0), Some(()));
        // None waits, and the port is at the bits of one until the last.
        assert_eq!(port.read(STATUS, 0).map(|word| bits(word, 16, 8)), Some(0));
        while port.next() != u64::MAX {
            assert_ne!(doing(&mut port), 0);
            port.turn(port.next());
        }
        assert_eq!(doing(&mut port), 0);
    }

    #[test]
    fn it_goes_by_either_clock() {
        // 9600 baud by the 80 MHz, whose divider takes more than 12 bits, and
        // by the 1 MHz.
        for (frame, divider) in [(0x0800_001c, 5 << 20 | 0x208d), (0x1c, 3 << 20 | 0x68)] {
            let mut port = Port::new(BUS);
            assert_eq!(port.write(FRAME, frame, 0), Some(()));
            assert_eq!(port.write(0x14, divider, 0), Some(()));
            let edges = edges(&mut port);
            assert_eq!(edges.len(), 10);
            let bit = (edges[9] - edges[0]) / 9;
            assert!(bit.abs_diff(TICKS / 9600) < TICKS / 9600 / 500, "{bit}");
        }
    }

    #[test]
    fn how_many_bytes_wait_is_told_by_where_they_are() {
        let mut port = Port::new(BUS);
        assert_eq!(port.write(0x14, 694, 0), Some(()));
        let mut now = 0;
        for _ in 0..3 {
            for level in [
                false, true, false, true, false, true, false, true, false, true,
            ] {
                port.uart().hears(level, now);
                let until = now + 694 * BUS;
                while port.next() < until {
                    let at = port.next();
                    port.turn(at);
                }
                now = until;
            }
        }
        assert_eq!(port.read(STATUS, now).map(|word| word & 0xff), Some(3));
        assert_eq!(port.read(FIFO, now), Some(0x55));
        assert_eq!(port.read(PLACES, now), Some(3 << 13 | 1 << 2));
        assert_eq!(port.write(FRAME, 0x0802_001c, now), Some(()));
        assert_eq!(port.read(PLACES, now), Some(0));
    }
}
