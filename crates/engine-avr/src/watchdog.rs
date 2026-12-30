//! The watchdog: a counter on an oscillator of its own, at 128 kHz, that the
//! program has to start over with `wdr` before it gets to its end.
//!
//! At its end it asks for an interrupt, resets the chip, or does the first
//! and then the second, as `WDIE` and `WDE` say. Turning it off or changing
//! how long it takes needs two writes within four cycles: one with `WDCE`
//! and `WDE`, then the one that changes it.

use protobench_contracts::state;

use crate::cpu::Unsupported;

const WDIF: u8 = 1 << 7;
const WDIE: u8 = 1 << 6;
const WDCE: u8 = 1 << 4;
const WDE: u8 = 1 << 3;
/// `WDP3` to `WDP0`, which are not side by side.
const RATE: u8 = 1 << 5 | 0x07;

/// Cycles `WDCE` stays up for.
const OPEN: u64 = 4;
/// What its oscillator makes in a second.
const OSCILLATOR: u64 = 128_000;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Watchdog {
    /// `WDIE`, `WDE` and the four bits of `WDP`, where `WDTCSR` has them.
    control: u8,
    /// `WDIF`, as far as `at`.
    flagged: bool,
    /// The cycle its counter started from zero, and the one it was last
    /// looked at.
    fed: u64,
    at: u64,
    /// The cycle `WDCE` goes down in; zero when it is down.
    open: u64,
    /// Cycles of the clock in a second.
    hertz: u64,
}
state!(value Watchdog { control, flagged, fed, at, open, hertz });

impl Watchdog {
    /// Off, as after power comes on.
    pub(crate) fn new(hertz: u64) -> Self {
        Self {
            control: 0,
            flagged: false,
            fed: 0,
            at: 0,
            open: 0,
            hertz,
        }
    }

    /// After a reset at `cycle`. One the watchdog itself made leaves it on,
    /// at its shortest: a program that does not turn it off is reset again.
    pub(crate) fn restart(&mut self, cycle: u64, bitten: bool) {
        *self = Self {
            control: if bitten { WDE } else { 0 },
            fed: cycle,
            at: cycle,
            ..Self::new(self.hertz)
        };
    }

    fn rate(control: u8) -> u8 {
        control >> 2 & 0x08 | control & 0x07
    }

    /// Cycles of the chip's clock from zero to its end.
    fn period(&self) -> u64 {
        (2_048 << Self::rate(self.control)) * self.hertz / OSCILLATOR
    }

    /// The first cycle after `after` its counter gets to its end in. It goes
    /// around and gets there again, a period later.
    fn next(&self, after: u64) -> u64 {
        let period = self.period().max(1);
        self.fed + ((after - self.fed) / period + 1) * period
    }

    /// Catches up to `cycle`. It never goes back.
    pub(crate) fn run_to(&mut self, cycle: u64) {
        if cycle <= self.at {
            return;
        }
        if self.control & WDIE != 0 && self.next(self.at) <= cycle {
            self.flagged = true;
        }
        self.at = cycle;
    }

    /// `WDTCSR` at the cycle `when`.
    pub(crate) fn read(&self, when: u64) -> u8 {
        let mut ahead = *self;
        ahead.run_to(when);
        let flag = if ahead.flagged { WDIF } else { 0 };
        let open = if when < self.open { WDCE } else { 0 };
        self.control | flag | open
    }

    /// Writes `WDTCSR` at the cycle `when`. `bitten` says `WDRF` is still up
    /// in `MCUSR`, and while it is `WDE` cannot go down.
    pub(crate) fn write(&mut self, value: u8, when: u64, bitten: bool) -> Result<(), Unsupported> {
        self.run_to(when);
        if value & WDIF != 0 {
            self.flagged = false;
        }
        let was_on = self.control & (WDIE | WDE) != 0;
        let open = self.open != 0 && when <= self.open;
        let mut control = self.control & !WDIE | value & WDIE;
        if open {
            control = control & !(WDE | RATE) | value & (WDE | RATE);
        }
        // It can always be turned on.
        if bitten {
            control |= WDE;
        }
        control |= value & WDE;
        if control & (WDIE | WDE) != 0 && Self::rate(control) > 9 {
            return Err("a watchdog time-out longer than the chip has (WDP above 9)".into());
        }
        self.control = control;
        self.open = if value & (WDCE | WDE) == WDCE | WDE {
            when + OPEN
        } else {
            0
        };
        // Its oscillator starts with it.
        if !was_on {
            self.fed = when;
        }
        Ok(())
    }

    /// `wdr`: the counter starts over.
    pub(crate) fn feed(&mut self, when: u64) {
        self.run_to(when);
        self.fed = when;
    }

    /// From which cycle it asks for an interrupt; `u64::MAX` if it does not.
    pub(crate) fn asks(&self) -> u64 {
        if self.control & WDIE == 0 {
            u64::MAX
        } else if self.flagged {
            0
        } else {
            self.next(self.at)
        }
    }

    /// Its interrupt is served at `cycle`, which takes the flag down. With
    /// `WDE` up that was its one warning: the next time it resets.
    pub(crate) fn served(&mut self, cycle: u64) {
        self.run_to(cycle);
        self.flagged = false;
        if self.control & WDE != 0 {
            self.control &= !WDIE;
        }
    }

    /// The cycle it resets the chip in; `u64::MAX` if it will not.
    pub(crate) fn bites(&self) -> u64 {
        if self.control & (WDIE | WDE) == WDE {
            self.next(self.at)
        } else {
            u64::MAX
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16 ms at 16 MHz.
    const SHORTEST: u64 = 256_000;

    fn watchdog() -> Watchdog {
        Watchdog::new(16_000_000)
    }

    /// The two writes of the timed sequence, two cycles apart.
    fn set(watchdog: &mut Watchdog, value: u8, when: u64) {
        watchdog.write(WDCE | WDE, when, false).unwrap();
        watchdog.write(value, when + 2, false).unwrap();
    }

    #[test]
    fn it_resets_the_chip_at_the_end_of_each_time_out_the_datasheet_lists() {
        // 16 ms, 32 ms and so on to 8 s.
        for (rate, ms) in [16_u64, 32, 64, 125, 250, 500, 1_000, 2_000, 4_000, 8_000]
            .into_iter()
            .enumerate()
        {
            let rate = u8::try_from(rate).unwrap();
            let mut watchdog = watchdog();
            set(&mut watchdog, WDE | rate & 7 | (rate & 8) << 2, 1_000);
            let cycles = watchdog.bites() - 1_000;
            assert_eq!(cycles, SHORTEST << rate);
            // The datasheet rounds its table.
            let exact = cycles * 1_000 / 16_000_000;
            assert!(exact.abs_diff(ms) * 20 <= ms, "{rate}: {exact} ms");
            assert_eq!(watchdog.asks(), u64::MAX);
        }
        // On another clock it is as long, in other cycles.
        let mut slow = Watchdog::new(8_000_000);
        slow.write(WDE, 0, false).unwrap();
        assert_eq!(slow.bites(), SHORTEST / 2);
    }

    #[test]
    fn wdr_starts_the_counter_over() {
        let mut watchdog = watchdog();
        watchdog.write(WDE, 100, false).unwrap();
        assert_eq!(watchdog.bites(), 100 + SHORTEST);
        watchdog.feed(200_000);
        assert_eq!(watchdog.bites(), 200_000 + SHORTEST);
    }

    #[test]
    fn it_turns_on_freely_and_off_only_in_the_four_cycles_after_wdce() {
        let mut watchdog = watchdog();
        watchdog.write(WDE, 0, false).unwrap();
        assert_eq!(watchdog.read(1), WDE);
        // Zero written alone changes nothing.
        watchdog.write(0, 10, false).unwrap();
        assert_eq!(watchdog.read(11), WDE);
        // Nor does a slower rate.
        watchdog.write(WDE | 7, 20, false).unwrap();
        assert_eq!(watchdog.read(21), WDE);
        // WDCE reads as one for four cycles, and five is too late.
        watchdog.write(WDCE | WDE, 100, false).unwrap();
        assert_eq!(watchdog.read(103), WDCE | WDE);
        assert_eq!(watchdog.read(104), WDE);
        watchdog.write(0, 105, false).unwrap();
        assert_eq!(watchdog.read(106), WDE);
        // Four is in time.
        watchdog.write(WDCE | WDE, 200, false).unwrap();
        watchdog.write(0, 204, false).unwrap();
        assert_eq!(watchdog.read(205), 0);
        assert_eq!(watchdog.bites(), u64::MAX);
    }

    #[test]
    fn a_rate_changes_only_in_the_four_cycles_after_wdce() {
        let mut watchdog = watchdog();
        set(&mut watchdog, WDE | 1 << 5 | 1, 0);
        assert_eq!(watchdog.read(3), WDE | 1 << 5 | 1);
        // Turned on by the first of the two writes.
        assert_eq!(watchdog.bites(), SHORTEST << 9);
        let error = watchdog.write(WDCE | WDE, 10, false);
        assert_eq!(error, Ok(()));
        let error = watchdog.write(WDE | 1 << 5 | 2, 12, false).unwrap_err();
        assert_eq!(
            error,
            "a watchdog time-out longer than the chip has (WDP above 9)"
        );
    }

    #[test]
    fn alone_wdie_asks_for_an_interrupt_every_time_out_and_never_resets() {
        let mut watchdog = watchdog();
        watchdog.write(WDIE, 50, false).unwrap();
        assert_eq!(watchdog.bites(), u64::MAX);
        assert_eq!(watchdog.asks(), 50 + SHORTEST);
        assert_eq!(watchdog.read(50 + SHORTEST - 1), WDIE);
        assert_eq!(watchdog.read(50 + SHORTEST), WDIF | WDIE);
        watchdog.served(50 + SHORTEST + 3);
        assert_eq!(watchdog.read(50 + SHORTEST + 4), WDIE);
        // A period after the last, not after it was served.
        assert_eq!(watchdog.asks(), 50 + 2 * SHORTEST);
        // A one written to the flag takes it down too.
        watchdog.run_to(50 + 2 * SHORTEST);
        assert_eq!(watchdog.asks(), 0);
        watchdog
            .write(WDIF | WDIE, 50 + 2 * SHORTEST + 9, false)
            .unwrap();
        assert_eq!(watchdog.asks(), 50 + 3 * SHORTEST);
    }

    #[test]
    fn with_wdie_and_wde_it_warns_once_and_then_resets() {
        let mut watchdog = watchdog();
        watchdog.write(WDIE | WDE, 0, false).unwrap();
        assert_eq!((watchdog.asks(), watchdog.bites()), (SHORTEST, u64::MAX));
        // Until the warning is heard it goes on warning.
        watchdog.run_to(3 * SHORTEST);
        assert_eq!((watchdog.asks(), watchdog.bites()), (0, u64::MAX));
        watchdog.served(3 * SHORTEST + 10);
        assert_eq!(watchdog.read(3 * SHORTEST + 11), WDE);
        assert_eq!(
            (watchdog.asks(), watchdog.bites()),
            (u64::MAX, 4 * SHORTEST)
        );
    }

    #[test]
    fn after_it_reset_the_chip_it_is_on_and_stays_on_while_wdrf_is_up() {
        let mut watchdog = watchdog();
        set(&mut watchdog, WDE | 6, 0);
        watchdog.restart(1_000_000, true);
        assert_eq!(watchdog.read(1_000_001), WDE);
        assert_eq!(watchdog.bites(), 1_000_000 + SHORTEST);
        // The timed sequence does not turn it off while WDRF is up.
        watchdog.write(WDCE | WDE, 1_000_010, true).unwrap();
        watchdog.write(0, 1_000_012, true).unwrap();
        assert_eq!(watchdog.read(1_000_013), WDE);
        // And does once it is down.
        set(&mut watchdog, 0, 1_000_020);
        assert_eq!(watchdog.read(1_000_023), 0);
        // After any other reset it is off.
        watchdog.restart(2_000_000, false);
        assert_eq!(watchdog.bites(), u64::MAX);
    }
}
