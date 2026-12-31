//! An Uno that is not there, for tests: its bootloader answers as optiboot
//! does, down to what it does not forgive, and its time is counted, not
//! waited for.
//!
//! What it keeps to was read from optiboot 4.4, the one Arduino puts in an
//! Uno. That of an older Nano, [`Fake::older`], is as the source of
//! `ATmegaBOOT` has it. The real ones are run in the tests of this crate, inside
//! the simulated chip.

use std::{collections::VecDeque, time::Duration};

use crate::{BAUD, Chip, Lost, Transport};

/// How long a byte takes at this speed.
fn byte_at(baud: u32) -> Duration {
    Duration::from_micros(10_000_000 / u64::from(baud) + 1)
}
/// The speed of the older bootloader, and how long it blinks the LED for.
const OLDER: u32 = 57_600;
const OLDER_BLINKS: Duration = Duration::from_millis(200);
/// How many words it does not understand it takes before it starts the program.
const PATIENCE: u32 = 5;
/// From the reset to the bootloader, and how long it then blinks the LED for
/// before it looks at what came.
const STARTS: Duration = Duration::from_millis(65);
const BLINKS: Duration = Duration::from_millis(375);
/// With nobody talking for this long it starts the program, and when it was
/// told what makes no sense, or to leave, after this.
const BORED: Duration = Duration::from_secs(1);
const LEAVES: Duration = Duration::from_millis(16);
/// To erase a page and write it.
const BURNS: Duration = Duration::from_millis(9);
/// How long the line has to rest for the next reset to get through.
const EMPTIES: Duration = Duration::from_millis(50);
/// Bytes the chip keeps while nobody looks.
const KEPT: usize = 3;
const PAGE: usize = 128;
const FLASH: usize = 0x8000;

/// What is wrong with the board, or with what is between it and here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Nothing is there that answers.
    Silent,
    /// It has no bootloader, and a program that talks all the time.
    Chatty,
    /// This many resets do not get through.
    Deaf(u32),
    /// It goes silent after this many bytes were sent to it.
    Stops(usize),
    /// It loses this byte of what is sent to it, counted from 0.
    Loses(usize),
    /// The byte at this address of the flash is worn out: its lowest bit
    /// stays at 0.
    Worn(u16),
    /// It is unplugged after this many bytes were sent to it.
    Unplugged(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doing {
    /// The program runs.
    Running,
    /// The bootloader is there, from this moment on.
    Booting(Duration),
    /// It starts the program at this moment, and hears nothing until then.
    Leaving(Duration),
}

/// The pretend board, and the port it is on.
#[derive(Debug, Clone)]
pub struct Fake {
    chip: Chip,
    /// The speed of its bootloader, and the one the port is at.
    speaks: u32,
    baud: u32,
    /// How many words it did not understand since the reset.
    mistakes: u32,
    trouble: Option<Trouble>,
    flash: Vec<u8>,
    /// What optiboot keeps a page in on its way.
    buffer: [u8; PAGE],
    doing: Doing,
    now: Duration,
    /// Whether the lines are on, and since when they are as they are.
    on: bool,
    since: Duration,
    resets: u32,
    received: usize,
    waiting: VecDeque<u8>,
    command: Vec<u8>,
    /// The byte the next command is about.
    address: usize,
    /// When it last heard something.
    heard: Duration,
    answers: VecDeque<(Duration, u8)>,
}

impl Default for Fake {
    fn default() -> Self {
        Self::new()
    }
}

impl Fake {
    /// An Uno with some other program in it, which is running and says
    /// nothing.
    pub fn new() -> Self {
        Self {
            chip: Chip::UNO,
            speaks: BAUD,
            baud: BAUD,
            mistakes: 0,
            trouble: None,
            flash: vec![0xa5; FLASH],
            buffer: [0; PAGE],
            doing: Doing::Running,
            now: Duration::ZERO,
            on: false,
            since: Duration::ZERO,
            resets: 0,
            received: 0,
            waiting: VecDeque::new(),
            command: Vec::new(),
            address: 0,
            heard: Duration::ZERO,
            answers: VecDeque::new(),
        }
    }

    /// The same with something wrong with it.
    #[must_use]
    pub fn with(mut self, trouble: Trouble) -> Self {
        self.trouble = Some(trouble);
        self
    }

    /// A Nano with the bootloader they came with until 2018.
    pub fn older() -> Self {
        Self {
            speaks: OLDER,
            ..Self::new()
        }
    }

    fn is_older(&self) -> bool {
        self.speaks == OLDER
    }

    /// How long it blinks the LED for before it looks at what came.
    fn blinks(&self) -> Duration {
        if self.is_older() {
            OLDER_BLINKS
        } else {
            BLINKS
        }
    }

    /// The speed its port was left at.
    pub fn baud(&self) -> u32 {
        self.baud
    }

    /// The same with another chip on it.
    #[must_use]
    pub fn of(mut self, chip: Chip) -> Self {
        self.chip = chip;
        self
    }

    /// All its flash. A new one has 0xA5 everywhere, the bootloader's place
    /// too: that is where nothing may be written.
    pub fn flash(&self) -> &[u8] {
        &self.flash
    }

    /// Whether the program is running, and not the bootloader.
    pub fn is_running(&self) -> bool {
        match self.doing {
            Doing::Running => true,
            Doing::Booting(_) => false,
            Doing::Leaving(at) => at <= self.now,
        }
    }

    /// How many resets got through to it.
    pub fn resets(&self) -> u32 {
        self.resets
    }

    fn is_lost(&self) -> bool {
        matches!(self.trouble, Some(Trouble::Unplugged(after)) if self.received >= after)
    }

    /// The bootloader, if it is done blinking by the moment `to`, looks at
    /// what came meanwhile.
    fn look(&mut self, to: Duration) {
        if let Doing::Booting(from) = self.doing {
            let looks = from + self.blinks();
            if to >= looks {
                self.heard = self.heard.max(looks);
                while let Some(byte) = self.waiting.pop_front() {
                    self.take(byte, looks);
                }
            }
        }
    }

    /// Starts the program, if it is time to.
    fn go_on(&mut self) {
        self.look(self.now);
        match self.doing {
            Doing::Booting(_) if self.now > self.heard + BORED => self.doing = Doing::Running,
            Doing::Leaving(at) if self.now >= at => self.doing = Doing::Running,
            _ => {}
        }
    }

    /// A byte gets to the board.
    fn hear(&mut self, byte: u8) {
        let count = self.received;
        self.received += 1;
        self.go_on();
        let is_deaf = match self.trouble {
            Some(Trouble::Silent | Trouble::Chatty) => true,
            Some(Trouble::Stops(after)) => count >= after,
            Some(Trouble::Loses(which)) => count == which,
            _ => false,
        };
        let Doing::Booting(from) = self.doing else {
            return;
        };
        if is_deaf || self.now < from {
            return;
        }
        // At another speed it hears other bytes, and none it knows.
        let byte = if self.baud == self.speaks {
            byte
        } else {
            !byte | 0x80
        };
        if self.now >= from + self.blinks() {
            self.take(byte, self.now);
            return;
        }
        // The last to come takes the place of the one before it.
        if self.waiting.len() == KEPT {
            self.waiting.pop_back();
        }
        self.waiting.push_back(byte);
    }

    /// The bootloader takes a byte, at the moment `at`.
    fn take(&mut self, byte: u8, at: Duration) {
        if !matches!(self.doing, Doing::Booting(_)) {
            return;
        }
        self.heard = self.heard.max(at);
        self.command.push(byte);
        if self.is_older() && byte >= 0x80 && self.command.len() == 1 {
            // It waits for a word it knows, but not for ever.
            self.command.clear();
            self.mistake(at);
            return;
        }
        // How long the command is, with the space that ends it.
        let length = match self.command[..] {
            [b'A', ..] => 3,
            [b'B', ..] => 22,
            [b'E', ..] => 7,
            [b'U', ..] => 4,
            [b'V', ..] => 6,
            [b'd', _, low, ..] => 5 + usize::from(low),
            [b'd' | b't', ..] => 5,
            _ => 2,
        };
        if self.command.len() < length {
            return;
        }
        let command = std::mem::take(&mut self.command);
        if command.last() != Some(&b' ') {
            if self.is_older() {
                self.mistake(at);
                return;
            }
            self.doing = Doing::Leaving(at + LEAVES);
            return;
        }
        self.answer(&command, at);
    }

    /// The older one starts the program after some words it does not know.
    fn mistake(&mut self, at: Duration) {
        self.mistakes += 1;
        if self.mistakes == PATIENCE {
            self.doing = Doing::Leaving(at);
        }
    }

    fn answer(&mut self, command: &[u8], at: Duration) {
        let mut said = vec![0x14];
        let mut takes = Duration::ZERO;
        match *command {
            [b'A', 0x81, _] if self.is_older() => said.push(1),
            [b'A', 0x82, _] if self.is_older() => said.push(16),
            [b'A', 0x81 | 0x82, _] => said.push(4),
            [b'A', ..] => said.push(3),
            // It answers, and goes on waiting for more.
            [b'Q', _] if self.is_older() => {}
            [b'Q', _] => self.doing = Doing::Leaving(at + LEAVES),
            [b'U', low, high, _] => {
                self.address = usize::from(u16::from_le_bytes([low, high])) * 2;
            }
            [b'V', ..] => said.push(0),
            [b'u', _] => said.extend(self.chip.0),
            [b'd', _, _, _, ref data @ .., _] => {
                // It writes all of its buffer, whatever came.
                for (cell, byte) in self.buffer.iter_mut().zip(data) {
                    *cell = *byte;
                }
                self.burn();
                takes = BURNS;
            }
            [b't', _, length, _, _] => {
                let length = usize::from(length);
                let there = (self.address..self.address + length).map(|at| self.cell(at));
                said.extend(there);
                self.address += length;
            }
            _ => {}
        }
        said.push(0x10);
        let mut when = at + takes;
        for byte in said {
            when += byte_at(self.speaks);
            self.answers.push_back((when, byte));
        }
    }

    fn burn(&mut self) {
        let page = self.address % FLASH / PAGE * PAGE;
        for (cell, byte) in self.flash[page..page + PAGE].iter_mut().zip(self.buffer) {
            *cell = byte;
        }
    }

    fn cell(&self, at: usize) -> u8 {
        let at = at % FLASH;
        let worn = matches!(self.trouble, Some(Trouble::Worn(worn)) if usize::from(worn) == at);
        self.flash[at] & if worn { 0xfe } else { 0xff }
    }
}

// It never waits: its time is counted.
#[allow(clippy::unused_async_trait_impl)]
impl Transport for Fake {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        for byte in bytes {
            if self.is_lost() {
                return Err(Lost);
            }
            self.now += byte_at(self.baud);
            self.hear(*byte);
        }
        Ok(())
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        if self.is_lost() {
            return Err(Lost);
        }
        let end = self.now + wait;
        self.look(end);
        if self.trouble == Some(Trouble::Chatty) && self.answers.is_empty() {
            for (n, byte) in (1..).zip(*b"hello\n") {
                self.answers
                    .push_back((self.now + byte_at(self.baud) * n, byte));
            }
        }
        let first = self.answers.front().map(|(at, _)| *at);
        self.now = first.map_or(end, |at| at.clamp(self.now, end));
        self.go_on();
        let mut count = 0;
        for cell in into {
            let Some((at, byte)) = self.answers.front().copied() else {
                break;
            };
            if at > self.now {
                break;
            }
            self.answers.pop_front();
            *cell = byte;
            count += 1;
        }
        Ok(count)
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        if self.is_lost() {
            return Err(Lost);
        }
        if on == self.on {
            return Ok(());
        }
        let rested = self.now.saturating_sub(self.since) >= EMPTIES;
        (self.on, self.since) = (on, self.now);
        if on && rested {
            self.resets += 1;
            let missed =
                matches!(self.trouble, Some(Trouble::Deaf(resets)) if self.resets <= resets);
            if !missed {
                self.doing = Doing::Booting(self.now + STARTS);
                self.heard = self.now;
                self.mistakes = 0;
                self.waiting.clear();
                self.command.clear();
            }
        }
        Ok(())
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        if self.is_lost() {
            return Err(Lost);
        }
        self.baud = baud;
        self.answers.clear();
        Ok(())
    }

    fn clock(&self) -> Duration {
        self.now
    }

    async fn pause(&mut self, time: Duration) {
        self.now += time;
        self.go_on();
    }
}
