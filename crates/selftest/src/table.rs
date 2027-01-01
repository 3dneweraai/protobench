//! A real Uno on a table that is not there, for tests: a bootloader, and then
//! the chip running what was sent to it, wired as a project says.

use std::time::Duration;

use protobench_flash::{Lost, Transport, fake::Fake};
use protobench_project::Project;

use crate::Simulated;

/// A board on a table: the bootloader, and then the chip running what was
/// written, wired as a project says.
#[derive(Debug)]
pub struct Table {
    boot: Fake,
    there: Project,
    on: Option<(Simulated, Duration)>,
    /// Whether what is said to its program gets lost.
    pub is_deaf: bool,
}

impl Table {
    /// One that is wired as `there`, and has had no program sent to it yet.
    pub fn new(there: Project, boot: Fake) -> Self {
        Self {
            boot,
            there,
            on: None,
            is_deaf: false,
        }
    }

    /// All its flash.
    pub fn flash(&self) -> &[u8] {
        self.boot.flash()
    }

    /// The program starts when the bootloader is done.
    fn settle(&mut self) {
        let is_on = self.boot.is_running() && self.boot.resets() > 0;
        if is_on && self.on.is_none() {
            let (words, _) = self.boot.flash()[..0x7e00].as_chunks();
            let words = words.iter().map(|word| u16::from_le_bytes(*word));
            let words: Vec<u16> = words.collect();
            let board = Simulated::with(&self.there, &words);
            self.on = board.map(|board| (board, self.boot.clock()));
        }
    }
}

impl Transport for Table {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        match &mut self.on {
            Some(_) if self.is_deaf => {}
            Some((board, _)) => board.write(bytes).await?,
            None => self.boot.write(bytes).await?,
        }
        self.settle();
        Ok(())
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        let count = match &mut self.on {
            Some((board, _)) => board.read(into, wait).await?,
            None => self.boot.read(into, wait).await?,
        };
        self.settle();
        Ok(count)
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        let gone = self.clock().saturating_sub(self.boot.clock());
        self.boot.pause(gone).await;
        self.boot.lines(on).await?;
        if !self.boot.is_running() {
            self.on = None;
        }
        self.settle();
        Ok(())
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        self.boot.rate(baud).await
    }

    fn clock(&self) -> Duration {
        match &self.on {
            Some((board, since)) => *since + board.clock(),
            None => self.boot.clock(),
        }
    }

    async fn pause(&mut self, time: Duration) {
        match &mut self.on {
            Some((board, _)) => board.pause(time).await,
            None => self.boot.pause(time).await,
        }
        self.settle();
    }
}
