//! What is said to the bootloader of a Mega: the STK500 protocol, version 2,
//! as far as Arduino's `stk500boot` has it.
//!
//! What goes and what comes back is in messages that say how long they are,
//! carry a number and end in a sum, so one that lost a byte is known, and the
//! bootloader does not answer it. It writes its pages one after the other
//! from the first, whatever address it was told: it erases the page that comes
//! after the last it erased. So a program goes from its beginning, a whole
//! page at a time, and never part of it again before another reset.

use std::time::Duration;

use super::{ANSWERED, HEARD, Link, Reply};
use crate::{Chip, Problem, Transport};

/// What a message begins with, and what is before its body.
const START: u8 = 0x1b;
const TOKEN: u8 = 0x0e;
/// The bytes of a message before its body.
const HEAD: usize = 5;

const SIGN_ON: u8 = 0x01;
const PARAMETER: u8 = 0x03;
const ADDRESS: u8 = 0x06;
const ENTER: u8 = 0x10;
const LEAVE: u8 = 0x11;
const WRITE: u8 = 0x13;
const READ: u8 = 0x14;
const SIGNATURE: u8 = 0x1b;
/// The two numbers of its version, for [`PARAMETER`].
const MAJOR: u8 = 0x91;
const MINOR: u8 = 0x92;
/// An answer that is not a refusal.
const FINE: u8 = 0;

/// A message as it goes on the wire.
pub(crate) fn framed(number: u8, body: &[u8]) -> Vec<u8> {
    let [high, low] = u16::try_from(body.len()).unwrap_or(0).to_be_bytes();
    let mut message = vec![START, number, high, low, TOKEN];
    message.extend(body);
    message.push(sum(&message));
    message
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| sum ^ byte)
}

/// The body of the first message there with this number, whatever is around it.
pub(crate) fn found(bytes: &[u8], number: u8) -> Option<&[u8]> {
    (0..bytes.len()).find_map(|at| {
        let [START, its, high, low, TOKEN, rest @ ..] = &bytes[at..] else {
            return None;
        };
        let long = usize::from(u16::from_be_bytes([*high, *low]));
        let whole = bytes.get(at..=at + HEAD + long)?;
        (*its == number && sum(whole) == 0).then(|| &rest[..long])
    })
}

impl<T: Transport> Link<'_, T> {
    /// Says the first word, and waits for the answer over what else may come.
    pub(super) async fn sign_on(&mut self) -> Result<Reply, Problem> {
        Ok(match self.exchange(&[SIGN_ON], HEARD).await? {
            Ok(body) if body.starts_with(&[SIGN_ON, FINE]) => Reply::InStep,
            Ok(_) | Err(true) => Reply::Noise,
            Err(false) => Reply::Nothing,
        })
    }

    /// Its chip, and the version of its bootloader.
    pub(super) async fn who(&mut self) -> Result<(Chip, (u8, u8)), Problem> {
        // What a programmer would do to the chip to begin. The bootloader is in
        // it, and only says yes.
        let begin = [ENTER, 200, 100, 25, 32, 0, 0x53, 3, 0xac, 0x53, 0x00, 0x00];
        self.demand(&begin, &mut []).await?;
        let mut chip = [0; 3];
        for (byte, n) in chip.iter_mut().zip(0..) {
            let mut one = [0; 2];
            self.demand(&[SIGNATURE, 4, 0x30, 0, n, 0], &mut one)
                .await?;
            *byte = one[0];
        }
        let (mut major, mut minor) = ([0], [0]);
        self.demand(&[PARAMETER, MAJOR], &mut major).await?;
        self.demand(&[PARAMETER, MINOR], &mut minor).await?;
        Ok((Chip(chip), (major[0], minor[0])))
    }

    /// Says which page comes next, by the address of its first byte.
    pub(super) async fn point_at(&mut self, at: u32) -> Result<(), Problem> {
        // It counts in words, and takes the highest bit for a chip with more
        // than 64 K of them.
        let [a, b, c, d] = ((at / 2) | 0x8000_0000).to_be_bytes();
        self.demand(&[ADDRESS, a, b, c, d], &mut []).await
    }

    pub(super) async fn write_page(&mut self, page: &[u8]) -> Result<(), Problem> {
        let [high, low] = u16::try_from(page.len()).unwrap_or(0).to_be_bytes();
        // How a programmer would write it, which the bootloader does not read.
        let mut body = vec![WRITE, high, low, 0xc1, 10, 0x40, 0x4c, 0x20, 0, 0];
        body.extend(page);
        self.demand(&body, &mut []).await
    }

    pub(super) async fn read_page(&mut self, page: &mut [u8]) -> Result<(), Problem> {
        let [high, low] = u16::try_from(page.len()).unwrap_or(0).to_be_bytes();
        // It says once more that all is fine after them.
        let mut there = vec![0; page.len() + 1];
        self.demand(&[READ, high, low, 0x20], &mut there).await?;
        page.copy_from_slice(&there[..page.len()]);
        Ok(())
    }

    /// Tells it to start the program.
    pub(super) async fn let_go(&mut self) -> Result<(), Problem> {
        self.demand(&[LEAVE, 1, 1], &mut []).await
    }

    /// Sends a message and takes what its answer has after the yes.
    async fn demand(&mut self, body: &[u8], answer: &mut [u8]) -> Result<(), Problem> {
        let said = match self.exchange(body, ANSWERED).await? {
            Ok(said) => said,
            Err(true) => return Err(Problem::Garbled),
            Err(false) => return Err(Problem::Stopped),
        };
        match &said[..] {
            [command, FINE, rest @ ..] if *command == body[0] && rest.len() == answer.len() => {
                answer.copy_from_slice(rest);
                Ok(())
            }
            _ => Err(Problem::Garbled),
        }
    }

    /// Sends a message and waits this long for the one that answers it. When
    /// none comes, answers whether anything else did.
    async fn exchange(
        &mut self,
        body: &[u8],
        wait: Duration,
    ) -> Result<Result<Vec<u8>, bool>, Problem> {
        self.number = self.number.wrapping_add(1);
        let message = framed(self.number, body);
        self.port.write(&message).await?;
        let end = self.port.clock() + wait;
        let (mut heard, mut part) = (Vec::new(), [0; 256]);
        loop {
            let more = self.read(&mut part, end).await?;
            if more == 0 {
                return Ok(Err(!heard.is_empty()));
            }
            heard.extend(&part[..more]);
            if let Some(body) = found(&heard, self.number) {
                return Ok(Ok(body.to_vec()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_found_among_what_else_comes_and_only_when_it_is_whole() {
        let message = framed(7, &[SIGN_ON, FINE, 0x1b]);
        assert_eq!(message, [0x1b, 7, 0, 3, 0x0e, 1, 0, 0x1b, 11]);
        let mut heard = vec![b'h', START, 9];
        heard.extend(&message);
        assert_eq!(found(&heard, 7), Some(&[SIGN_ON, FINE, 0x1b][..]));
        assert_eq!(found(&heard, 8), None, "it answers another");
        assert_eq!(found(&heard[..heard.len() - 1], 7), None);
        for at in 3..heard.len() {
            let mut spoiled = heard.clone();
            spoiled[at] ^= 0x10;
            assert_eq!(found(&spoiled, 7), None, "byte {at}");
        }
    }
}
