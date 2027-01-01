//! A remote control and the eye that sees it: the little black receiver of
//! every kit, a VS1838B, and the flat remote with 21 buttons it comes with.
//!
//! The remote speaks NEC, as most do: a flash of 9 ms and a rest, then 32 bits
//! told by how long the dark after each short flash is, and, for as long as the
//! button is held, a shorter word every 108 ms that only says "still". The
//! flashes blink 38,000 times a second, and the receiver shows none of that:
//! its output is high in the dark and low during each flash.
//!
//! What it sees is what the remote sends, to the microsecond. A real one makes
//! each flash some tens of microseconds longer and each dark as much shorter,
//! by how far the remote is, and sees the sun and some lamps too.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering::Relaxed},
};

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, State, Stop, Time,
    Unfit, Value, Volt, snapshots, state,
};

use crate::Own;
use crate::modules::{describe, hear};

/// A remote control, and the finger on it. Cloned, it is the same remote.
#[derive(Debug, Clone, Default)]
pub struct Remote(Arc<AtomicU64>);

impl Remote {
    /// The address the remote of the kits sends with each button.
    pub const ADDRESS: u8 = 0x00;
    /// Its buttons, as they are printed, row by row, and what each sends.
    pub const BUTTONS: [(&'static str, u8); 21] = [
        ("CH-", 0x45),
        ("CH", 0x46),
        ("CH+", 0x47),
        ("|<<", 0x44),
        (">>|", 0x40),
        (">||", 0x43),
        ("-", 0x07),
        ("+", 0x15),
        ("EQ", 0x09),
        ("0", 0x16),
        ("100+", 0x19),
        ("200+", 0x0d),
        ("1", 0x0c),
        ("2", 0x18),
        ("3", 0x5e),
        ("4", 0x08),
        ("5", 0x1c),
        ("6", 0x5a),
        ("7", 0x42),
        ("8", 0x52),
        ("9", 0x4a),
    ];

    /// In its one number: what the last button sends, whether it is still
    /// down, and above that how many were pressed.
    const DOWN: u64 = 1 << 8;
    const ONE_MORE: u64 = 1 << 9;

    /// A finger presses the button that sends this, and holds it. However soon
    /// it is let go, the remote sends it once.
    pub fn press(&self, command: u8) {
        let count = self.0.load(Relaxed) / Self::ONE_MORE + 1;
        self.0.store(
            (count * Self::ONE_MORE) | Self::DOWN | u64::from(command),
            Relaxed,
        );
    }

    /// The finger lets go.
    pub fn release(&self) {
        self.0.fetch_and(!Self::DOWN, Relaxed);
    }

    /// What the button that is down sends, if one is.
    pub fn held(&self) -> Option<u8> {
        let (command, is_down, _) = self.look();
        is_down.then_some(command)
    }

    fn look(&self) -> (u8, bool, u64) {
        let all = self.0.load(Relaxed);
        let is_down = all & Self::DOWN != 0;
        (all.to_le_bytes()[0], is_down, all / Self::ONE_MORE)
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Remote {
    fn save(&self, to: &mut Vec<u8>) {
        self.0.load(Relaxed).to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.0.store(u64::from_state(from)?, Relaxed);
        Ok(())
    }
}

/// A word on its way through the air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Word {
    /// Its 32 bits, the lowest first; `None` for the one that says "still".
    bits: Option<u32>,
    /// How many times the light went on or off, and when it does again.
    changes: u8,
    next: Time,
}
state!(value Word { bits, changes, next });

/// The short flash, and the two darks after it that tell a bit.
const FLASH: Span = Span::from_ns(562_500);
const ONE: Span = Span::from_ns(1_687_500);

impl Word {
    fn new(since: Time, bits: Option<u32>) -> Self {
        Self {
            bits,
            changes: 0,
            next: since,
        }
    }

    /// How many changes it has: two for the start and for each bit, and two
    /// for the last flash, which tells where the last bit ends.
    fn all(&self) -> u8 {
        if self.bits.is_some() { 68 } else { 4 }
    }

    fn is_over(&self) -> bool {
        self.changes == self.all()
    }

    fn is_lit(&self) -> bool {
        self.changes % 2 == 1
    }

    /// The light goes on or off, and this is how long it stays so.
    fn change(&mut self) {
        self.changes += 1;
        self.next = self.next
            + match (self.changes, self.bits) {
                (1, _) => Span::from_ms(9),
                (2, Some(_)) => Span::from_us(4_500),
                (2, None) => Span::from_us(2_250),
                (n, Some(bits)) if n % 2 == 0 && bits >> ((n / 2 - 2) & 31) & 1 == 1 => ONE,
                _ => FLASH,
            };
    }
}

/// The receiver, with a remote pointed at it.
#[derive(Debug)]
pub struct Eye {
    descriptor: Descriptor,
    remote: Remote,
    volts: [f64; 3],
    /// How many buttons it saw pressed.
    seen: u64,
    word: Option<Word>,
    /// When the remote may begin another word.
    look: Time,
    shown: Own,
    now: Time,
}
state!(struct Eye {
    remote, volts, seen, word, look, shown, now,
} leaves { descriptor });

impl Eye {
    /// What it sees: low while there is light.
    pub const OUT: PinId = PinId(0);
    /// Ground, the leg in the middle.
    pub const GND: PinId = PinId(1);
    /// Supply, from 2.7 to 5.5 V.
    pub const VCC: PinId = PinId(2);

    /// From one word of a button that is held to the next.
    pub const AGAIN: Span = Span::from_ms(108);
    /// How often the remote looks at its buttons.
    const EVERY: Span = Span::from_ms(5);
    /// What holds its output up, and what pulls it down.
    const HIGH: Ohm = Ohm(30_000.0);
    const LOW: Ohm = Ohm(100.0);

    /// One that sees this remote.
    pub fn new(remote: Remote) -> Self {
        // A button that is down is pressed now; one that was let go is not
        // pressed again.
        let (_, is_down, count) = remote.look();
        Self {
            descriptor: describe("vs1838b", &["OUT", "GND", "VCC"]),
            remote,
            volts: [0.0; 3],
            seen: count - u64::from(is_down),
            word: None,
            look: Time::ZERO,
            shown: Own::Free,
            now: Time::ZERO,
        }
    }

    /// Whether the remote lights up now: what the eye does not see.
    pub fn is_lit(&self) -> bool {
        self.word.is_some_and(|word| word.is_lit())
    }

    /// The remote may begin another word now.
    fn begin(&mut self) {
        let (command, is_down, count) = self.remote.look();
        let is_new = count != self.seen;
        self.seen = count;
        if is_new {
            let address = Remote::ADDRESS;
            let bits = u32::from_le_bytes([address, !address, command, !command]);
            self.word = Some(Word::new(self.look, Some(bits)));
        } else if is_down {
            self.word = Some(Word::new(self.look, None));
        }
        let is_quiet = !is_new && !is_down;
        self.look = self.look + if is_quiet { Self::EVERY } else { Self::AGAIN };
    }

    /// What it does with its output.
    fn does(&self) -> Own {
        let [_, ground, supply] = self.volts;
        if supply - ground < 2.7 {
            Own::Free
        } else if self.is_lit() {
            Own::Low
        } else {
            Own::High
        }
    }
}

impl Engine for Eye {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        if self.does() != self.shown {
            return Some(self.now);
        }
        Some(self.word.map_or(self.look, |word| word.next))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        loop {
            let does = self.does();
            if does != self.shown {
                self.shown = does;
                let [_, ground, supply] = self.volts;
                let at = |volts, resistance| Drive::Source {
                    voltage: Volt(volts),
                    resistance,
                };
                let drive = match does {
                    Own::Free => Drive::HighZ,
                    Own::Low => at(ground, Self::LOW),
                    Own::High => at(supply, Self::HIGH),
                };
                out.push(Output::Drive {
                    pin: Self::OUT,
                    drive,
                });
                return Ok(Stop::Output);
            }
            let next = self.word.map_or(self.look, |word| word.next);
            if next > deadline {
                self.now = deadline;
                return Ok(Stop::Deadline);
            }
            self.now = self.now.max(next);
            match &mut self.word {
                Some(word) => {
                    word.change();
                    if word.is_over() {
                        self.word = None;
                    }
                }
                None => self.begin(),
            }
        }
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input).map(drop)
    }

    fn reset(&mut self) {
        *self = Self::new(self.remote.clone());
    }

    snapshots!();
}
