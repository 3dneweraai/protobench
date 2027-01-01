//! A Mega 2560 that is not there, for tests: its bootloader answers as
//! Arduino's `stk500boot` does, as its source has it. Its time is counted, not
//! waited for.

use std::{collections::VecDeque, time::Duration};

use crate::{
    BAUD, Chip, Lost, Transport,
    stk500::version2::{found, framed},
};

const FLASH: usize = 0x4_0000;
const PAGE: usize = 256;
/// Where the bootloader is: it does not write over itself.
const OWN: usize = 0x3_e000;
/// How long a byte takes.
const BYTE: Duration = Duration::from_micros(87);
/// From the reset to the bootloader, and how long that waits for a word before
/// it starts the program.
const STARTS: Duration = Duration::from_millis(65);
const BORED: Duration = Duration::from_secs(1);
/// To erase a page and write it.
const BURNS: Duration = Duration::from_millis(9);

/// The pretend board, and the port it is on.
#[derive(Debug, Clone)]
pub struct FakeMega {
    flash: Vec<u8>,
    /// The page it erases next, whatever address it is told.
    erases: usize,
    address: usize,
    /// Since when the bootloader is there; `None` while the program runs.
    boots: Option<Duration>,
    heard: Duration,
    on: bool,
    now: Duration,
    message: Vec<u8>,
    answers: VecDeque<(Duration, u8)>,
    /// How many bytes were sent to it, and which of them it loses.
    received: usize,
    loses: Option<usize>,
}

impl Default for FakeMega {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeMega {
    /// With some other program in it, which is running and says nothing.
    pub fn new() -> Self {
        Self {
            flash: vec![0xa5; FLASH],
            erases: 0,
            address: 0,
            boots: None,
            heard: Duration::ZERO,
            on: false,
            now: Duration::ZERO,
            message: Vec::new(),
            answers: VecDeque::new(),
            received: 0,
            loses: None,
        }
    }

    /// The same, that loses this byte of what is sent to it, counted from 0.
    #[must_use]
    pub fn losing(mut self, byte: usize) -> Self {
        self.loses = Some(byte);
        self
    }

    /// All its flash. A new one has 0xA5 everywhere, the bootloader's place
    /// too: that is where nothing may be written.
    pub fn flash(&self) -> &[u8] {
        &self.flash
    }

    /// Whether the program is running, and not the bootloader.
    pub fn is_running(&self) -> bool {
        self.boots.is_none()
    }

    /// How many bytes were sent to it.
    pub fn received(&self) -> usize {
        self.received
    }

    fn go_on(&mut self) {
        if self.boots.is_some() && self.now > self.heard + BORED {
            self.boots = None;
        }
    }

    fn hear(&mut self, byte: u8) {
        let is_lost = self.loses == Some(self.received);
        self.received += 1;
        self.go_on();
        let is_there = self.boots.is_some_and(|from| self.now >= from);
        if is_lost || !is_there {
            return;
        }
        self.heard = self.now;
        self.message.push(byte);
        // It looks for the beginning of one, and from there takes as many
        // bytes as it says, right or wrong.
        match self.message[..] {
            [first, ..] if first != 0x1b => self.message.clear(),
            [_, _, _, _, token, ..] if token != 0x0e => self.message.clear(),
            [_, number, high, low, _, ..] => {
                let long = usize::from(u16::from_be_bytes([high, low])) + 6;
                if self.message.len() == long {
                    let message = std::mem::take(&mut self.message);
                    if let Some(body) = found(&message, number) {
                        self.answer(number, body);
                    }
                }
            }
            _ => {}
        }
    }

    fn answer(&mut self, number: u8, body: &[u8]) {
        let mut said = vec![body[0], 0];
        let mut takes = Duration::ZERO;
        match *body {
            [0x01] => {
                said.push(8);
                said.extend(b"AVRISP_2");
            }
            [0x03, 0x91] => said.push(2),
            [0x03, 0x92] => said.push(10),
            [0x06, a, b, c, d] => {
                // The highest bit goes out as the words become bytes.
                let words = u32::from_be_bytes([a, b, c, d]);
                self.address = usize::try_from(words << 1).unwrap_or(0);
            }
            [0x10, ..] => {}
            [0x11, ..] => self.boots = None,
            [0x13, high, low, _, _, _, _, _, _, _, ref page @ ..] => {
                let long = usize::from(u16::from_be_bytes([high, low]));
                if self.erases < OWN {
                    self.flash[self.erases..self.erases + PAGE].fill(0xff);
                    self.erases += PAGE;
                }
                // What was not erased only loses ones.
                for (at, byte) in (self.address..).zip(&page[..long]) {
                    if at < OWN {
                        self.flash[at] &= *byte;
                    }
                }
                self.address += long;
                takes = BURNS;
            }
            [0x14, high, low, _] => {
                let long = usize::from(u16::from_be_bytes([high, low]));
                said.extend(&self.flash[self.address..self.address + long]);
                said.push(0);
                self.address += long;
            }
            [0x1b, _, _, _, n, _] => {
                said.extend([Chip::MEGA.0[usize::from(n)], 0]);
            }
            _ => said[1] = 0xc0,
        }
        let mut when = self.now + takes;
        for byte in framed(number, &said) {
            when += BYTE;
            self.answers.push_back((when, byte));
        }
    }
}

// It never waits: its time is counted.
#[allow(clippy::unused_async_trait_impl)]
impl Transport for FakeMega {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        for byte in bytes {
            self.now += BYTE;
            self.hear(*byte);
        }
        Ok(())
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        let end = self.now + wait;
        let first = self.answers.front().map(|(at, _)| *at);
        self.now = first.map_or(end, |at| at.clamp(self.now, end));
        self.go_on();
        let mut count = 0;
        for cell in into {
            let Some((_, byte)) = self.answers.front().filter(|(at, _)| *at <= self.now) else {
                break;
            };
            *cell = *byte;
            self.answers.pop_front();
            count += 1;
        }
        Ok(count)
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        if on && !self.on {
            self.boots = Some(self.now + STARTS);
            self.heard = self.now;
            self.erases = 0;
            self.message.clear();
        }
        self.on = on;
        Ok(())
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        assert_eq!(baud, BAUD, "it speaks at one speed");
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
