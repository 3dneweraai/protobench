//! What is said to the bootloader: the STK500 protocol, version 1, as far as
//! optiboot has it. That of a Mega speaks version 2, which is in `version2`.
//!
//! Every command ends in a space, and every answer is between two bytes, one
//! that says it is in step and one that says it is done. A command that does
//! not end where the bootloader takes it to makes it give up and start the
//! program, so no byte may be too many: nothing is sent before the last
//! command was answered. That matters most at the start. After a reset the
//! board says nothing for 65 ms, while its crystal gets steady, and then
//! optiboot blinks the LED for 0.4 s before it looks at what came, of which
//! the chip keeps three bytes: a command asked twice by then comes out as
//! one and a half.
//!
//! The older bootloader of a Nano, `ATmegaBOOT`, takes the same commands, at
//! another speed. It blinks for 0.2 s, and starts the program after five words
//! it does not understand, so the board is reset again before it is asked at
//! its own speed. It answers when it is told to leave, and starts the program
//! only a while later.

use std::time::Duration;

use crate::{BAUD, Chip, Failure, Image, Problem, Transport, Way, way::Speech};

pub(crate) mod version2;

/// What ends a command, and what is around an answer.
const END: u8 = b' ';
const IN_STEP: u8 = 0x14;
const DONE: u8 = 0x10;

const HELLO: u8 = 0x30;
const VERSION: u8 = 0x41;
const LEAVE: u8 = 0x51;
const ADDRESS: u8 = 0x55;
const WRITE: u8 = 0x64;
const READ: u8 = 0x74;
const SIGNATURE: u8 = 0x75;
/// The two numbers of its version, for [`VERSION`].
const MAJOR: u8 = 0x81;
const MINOR: u8 = 0x82;
/// Which memory to write or read.
const FLASH: u8 = b'F';

/// How long the lines rest before a reset. What passes the reset on to the
/// chip is a capacitor, which has to empty first.
const REST: Duration = Duration::from_millis(250);
/// How long they are on for it.
const PULSE: Duration = Duration::from_millis(1);
/// From the reset to the first word: the chip is awake by then.
const AWAKE: Duration = Duration::from_millis(120);
/// How long to wait for the answer to the first word: past the blinking.
const HEARD: Duration = Duration::from_millis(450);
/// And to any other. The longest, for a page, takes some 10 ms.
const ANSWERED: Duration = Duration::from_secs(1);
/// With nothing for this long, nothing more is coming; and how long to wait
/// for that from a program that never stops talking.
const QUIET: Duration = Duration::from_millis(20);
const TALKING: Duration = Duration::from_millis(100);

/// How many times the board is reset, and asked after each.
const RESETS: u32 = 3;
const ASKS: u32 = 3;
/// The same for each speed, of a board that may be at one of two: a silent port
/// is given up as soon.
const RESETS_OF_EACH: u32 = 2;
const ASKS_OF_EACH: u32 = 2;

/// A board that answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Board {
    /// Its chip.
    pub chip: Chip,
    /// The version of its bootloader.
    pub bootloader: (u8, u8),
    /// The speed it answered at, in bits a second.
    pub baud: u32,
}

/// How far it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// The board is reset and asked who it is, this time counted from 1.
    Calling(u32),
    /// Bytes written, of how many.
    Writing(usize, usize),
    /// Bytes read back and found right, of how many.
    Checking(usize, usize),
}

/// A program the board has, whole, and is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sent {
    /// The board it was sent to.
    pub board: Board,
    /// The bytes it takes.
    pub bytes: usize,
}

/// Sends a program to the board: resets it, sees that it has the chip the
/// program is for, writes the program page by page, reads all of it back, and
/// lets it run. Tells how far it is on the way.
pub async fn send(
    port: &mut impl Transport,
    image: &Image,
    mut tell: impl FnMut(Progress),
) -> Result<Sent, Failure> {
    let mut link = Link::new(port, image.way());
    let sent = link.send(image, &mut tell).await;
    link.settle().await;
    sent.map_err(|problem| Failure {
        problem,
        is_halfway: link.has_begun,
    })
}

/// Asks the board on this port what it is, as a board of this kind is asked,
/// and changes nothing in it. The program it has starts again, as it does after
/// any reset.
pub async fn identify(port: &mut impl Transport, way: Way) -> Result<Board, Problem> {
    let mut link = Link::new(port, way);
    let board = link.meet(&mut |_| {}).await;
    if board.is_ok() {
        link.leave().await;
    }
    link.settle().await;
    board
}

/// What came back to the first word.
enum Reply {
    InStep,
    Noise,
    Nothing,
}

struct Link<'a, T> {
    port: &'a mut T,
    /// Whether a page of the program was sent, and so the one that was there
    /// is gone.
    has_begun: bool,
    /// The speed of the port.
    baud: u32,
    way: Way,
    /// Of the last message, in version 2.
    number: u8,
}

impl<'a, T: Transport> Link<'a, T> {
    fn new(port: &'a mut T, way: Way) -> Self {
        Self {
            port,
            has_begun: false,
            baud: BAUD,
            way,
            number: 0,
        }
    }

    /// Has the port at a speed.
    async fn rate(&mut self, baud: u32) -> Result<(), Problem> {
        if self.baud != baud {
            self.port.rate(baud).await?;
            self.baud = baud;
        }
        Ok(())
    }

    /// Leaves the port as it came, for whoever talks to the program next.
    async fn settle(&mut self) {
        // One that is gone is told by whoever uses it next.
        let _ = self.rate(BAUD).await;
    }

    async fn send(
        &mut self,
        image: &Image,
        tell: &mut impl FnMut(Progress),
    ) -> Result<Sent, Problem> {
        let board = self.meet(tell).await?;
        if board.chip != self.way.chip {
            self.leave().await;
            return Err(Problem::OtherChip {
                chip: board.chip,
                way: self.way,
            });
        }
        self.put(image, tell).await?;
        self.leave().await;
        Ok(Sent {
            board,
            bytes: image.size(),
        })
    }

    /// Resets the board until its bootloader answers, and asks what it is.
    async fn meet(&mut self, tell: &mut impl FnMut(Progress)) -> Result<Board, Problem> {
        let way = self.way;
        let mut heard = false;
        let (resets, asks) = match way.bauds {
            [_] => (RESETS, ASKS),
            _ => (RESETS_OF_EACH, ASKS_OF_EACH),
        };
        let bauds = (0..resets).flat_map(|_| way.bauds);
        for (time, baud) in (1..).zip(bauds) {
            tell(Progress::Calling(time));
            self.rate(*baud).await?;
            self.reset().await?;
            for _ in 0..asks {
                match self.greet().await? {
                    Reply::InStep => {
                        // The answer to a word before this one may be on its
                        // way still.
                        self.drain().await?;
                        return self.ask_what_it_is().await;
                    }
                    Reply::Noise => heard = true,
                    Reply::Nothing => {}
                }
            }
        }
        Err(if heard {
            Problem::Stranger
        } else {
            Problem::NoAnswer
        })
    }

    async fn reset(&mut self) -> Result<(), Problem> {
        self.port.lines(false).await?;
        self.port.pause(REST).await;
        self.port.lines(true).await?;
        self.port.pause(PULSE).await;
        // Off again, or a board with no capacitor there would stay reset.
        self.port.lines(false).await?;
        self.port.pause(AWAKE).await;
        // What the program before was saying is not an answer.
        self.drain().await
    }

    /// Reads until nothing comes.
    async fn drain(&mut self) -> Result<(), Problem> {
        let mut left = [0; 256];
        let end = self.port.clock() + TALKING;
        while self.port.clock() < end && self.port.read(&mut left, QUIET).await? > 0 {}
        Ok(())
    }

    /// Reads what comes until the clock says `end`: at least a byte, or none
    /// at all.
    async fn read(&mut self, into: &mut [u8], end: Duration) -> Result<usize, Problem> {
        let left = end.saturating_sub(self.port.clock());
        if left.is_zero() {
            return Ok(0);
        }
        Ok(self.port.read(into, left).await?)
    }

    /// Says the first word, and waits for the answer to it over what else may
    /// come.
    async fn greet(&mut self) -> Result<Reply, Problem> {
        if self.way.speech == Speech::Second {
            return self.sign_on().await;
        }
        self.port.write(&[HELLO, END]).await?;
        let end = self.port.clock() + HEARD;
        let (mut last, mut byte) = (None, [0]);
        while self.read(&mut byte, end).await? > 0 {
            if (last, byte[0]) == (Some(IN_STEP), DONE) {
                return Ok(Reply::InStep);
            }
            last = Some(byte[0]);
        }
        Ok(if last.is_some() {
            Reply::Noise
        } else {
            Reply::Nothing
        })
    }

    async fn ask_what_it_is(&mut self) -> Result<Board, Problem> {
        if self.way.speech == Speech::Second {
            let (chip, bootloader) = self.who().await?;
            return Ok(Board {
                chip,
                bootloader,
                baud: self.baud,
            });
        }
        let mut chip = [0; 3];
        self.ask(&[SIGNATURE], &mut chip).await?;
        let (mut major, mut minor) = ([0], [0]);
        self.ask(&[VERSION, MAJOR], &mut major).await?;
        self.ask(&[VERSION, MINOR], &mut minor).await?;
        Ok(Board {
            chip: Chip(chip),
            bootloader: (major[0], minor[0]),
            baud: self.baud,
        })
    }

    /// Writes the program and reads it back.
    async fn put(&mut self, image: &Image, tell: &mut impl FnMut(Progress)) -> Result<(), Problem> {
        let of = image.size();
        let mut done = 0;
        tell(Progress::Writing(0, of));
        for (at, page) in image.pages() {
            self.go_to(at).await?;
            self.has_begun = true;
            self.write(&page).await?;
            done += page.len();
            tell(Progress::Writing(done.min(of), of));
        }
        let mut done = 0;
        tell(Progress::Checking(0, of));
        for (at, page) in image.pages() {
            self.go_to(at).await?;
            let there = self.read_back(page.len()).await?;
            let other = page.iter().zip(&there).position(|(a, b)| a != b);
            if let Some(place) = other {
                // A place in a page: below 256.
                let place = u32::try_from(place).unwrap_or(0);
                return Err(Problem::Differs { at: at + place });
            }
            done += page.len();
            tell(Progress::Checking(done.min(of), of));
        }
        Ok(())
    }

    /// Says which page comes next, by the address of its first byte.
    async fn go_to(&mut self, at: u32) -> Result<(), Problem> {
        if self.way.speech == Speech::Second {
            return self.point_at(at).await;
        }
        // The bootloader counts in words, and its chip has 16 K of them.
        let [low, high, ..] = (at / 2).to_le_bytes();
        self.ask(&[ADDRESS, low, high], &mut []).await
    }

    /// Writes the page it is at.
    async fn write(&mut self, page: &[u8]) -> Result<(), Problem> {
        if self.way.speech == Speech::Second {
            return self.write_page(page).await;
        }
        let [high, low] = length(page.len());
        let mut command = vec![WRITE, high, low, FLASH];
        command.extend(page);
        self.ask(&command, &mut []).await
    }

    /// Reads the page it is at, of this many bytes.
    async fn read_back(&mut self, bytes: usize) -> Result<Vec<u8>, Problem> {
        let mut there = vec![0; bytes];
        if self.way.speech == Speech::Second {
            self.read_page(&mut there).await?;
        } else {
            let [high, low] = length(bytes);
            self.ask(&[READ, high, low, FLASH], &mut there).await?;
        }
        Ok(there)
    }

    /// Lets the program run. The bootloader does so by itself a second after
    /// the last word, so there is nothing to say if it does not answer.
    async fn leave(&mut self) {
        let _ = match self.way.speech {
            Speech::First => self.ask(&[LEAVE], &mut []).await,
            Speech::Second => self.let_go().await,
        };
    }

    /// Sends a command and takes its answer.
    async fn ask(&mut self, command: &[u8], answer: &mut [u8]) -> Result<(), Problem> {
        let mut said = command.to_vec();
        said.push(END);
        self.port.write(&said).await?;
        let end = self.port.clock() + ANSWERED;
        let mut whole = vec![0; answer.len() + 2];
        let mut got = 0;
        while got < whole.len() {
            let more = self.read(&mut whole[got..], end).await?;
            if more == 0 {
                return Err(Problem::Stopped);
            }
            got += more;
            if whole[0] != IN_STEP {
                return Err(Problem::Garbled);
            }
        }
        let [_, inside @ .., DONE] = &whole[..] else {
            return Err(Problem::Garbled);
        };
        answer.copy_from_slice(inside);
        Ok(())
    }
}

/// The bytes of a page, as a command says them: the high one first.
fn length(bytes: usize) -> [u8; 2] {
    u16::try_from(bytes).unwrap_or(0).to_be_bytes()
}
