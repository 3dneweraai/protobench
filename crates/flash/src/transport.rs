use std::time::Duration;

/// The port is gone: the board was unplugged, or something closed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lost;

/// An open serial port, at [`BAUD`](crate::BAUD).
pub trait Transport {
    /// Sends all of it.
    fn write(&mut self, bytes: &[u8]) -> impl Future<Output = Result<(), Lost>>;

    /// Reads what there is, up to as much as `into` takes, and answers how
    /// many bytes it was. With nothing there it waits for the first, no longer
    /// than `wait`, and then answers 0.
    fn read(
        &mut self,
        into: &mut [u8],
        wait: Duration,
    ) -> impl Future<Output = Result<usize, Lost>>;

    /// Turns the lines DTR and RTS on, which puts them at 0 V, or off. Going
    /// on is what resets the board.
    fn lines(&mut self, on: bool) -> impl Future<Output = Result<(), Lost>>;

    /// Goes on at another speed, in bits a second. The lines stay as they are,
    /// and what came before and was not read is of no use.
    fn rate(&mut self, baud: u32) -> impl Future<Output = Result<(), Lost>>;

    /// The time on a clock that never goes back, from any moment.
    fn clock(&self) -> Duration;

    /// Lets this long go by.
    fn pause(&mut self, time: Duration) -> impl Future<Output = ()>;
}
