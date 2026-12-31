//! The chips, for who puts one on a bench.
//!
//! Each is a type of its own, whose every function is compiled here, in this
//! crate: the engine goes by the chip, and compiled where it is used it would
//! be as slow there as the rest of a program that is being tested.

use protobench_contracts::{
    Descriptor, Engine, EngineError, Hertz, Input, Output, PinId, Stop, Time, Volt,
};

use crate::{
    ConverterLook, FlashError, Mark, PinUse, Serial, TimerLook, Trail, chip::M328p, engine::Avr,
};

macro_rules! chip {
    (
        $(#[$about:meta])*
        $name:ident is $chip:ty, with $eeprom:literal bytes of EEPROM and $timers:literal timers
    ) => {
        $(#[$about])*
        #[derive(Debug)]
        pub struct $name(Avr<$chip>);

        impl $name {
            /// A chip with `program` in its flash, in 16-bit words from address
            /// 0.
            pub fn new(program: &[u16], clock: Hertz, supply: Volt) -> Result<Self, FlashError> {
                Avr::new(program, clock, supply).map(Self)
            }

            /// The chip fused as the one of its board is, with a bootloader:
            /// every reset, and power coming on, starts in the boot section, at
            /// the end of the flash, and not at address 0. The program it was
            /// given has to have one there.
            #[must_use]
            pub fn with_bootloader(self) -> Self {
                Self(self.0.with_bootloader())
            }

            /// Pulls its pin RESET low and lets it go, now: what the button of
            /// the board does, and the computer at the other end of its cable.
            /// The program starts again with `EXTRF` up in `MCUSR`, which is how
            /// a bootloader knows somebody may want to talk to it; the RAM, the
            /// EEPROM and the flash keep what they held. The time the crystal is
            /// waited for, 65 ms on such a board, is not counted.
            pub fn pull_reset(&mut self) {
                self.0.pull_reset();
            }

            /// The chip's serial port, to follow from outside the bench: how
            /// fast it is, how it makes its frames, whether it is on.
            pub fn serial(&self) -> Serial {
                self.0.serial()
            }

            /// The address in bytes of the instruction it does next, as a
            /// listing of the program gives it.
            pub fn program_counter(&self) -> u16 {
                self.0.program_counter()
            }

            /// The stack pointer: the next thing put on the stack goes there.
            pub fn stack_pointer(&self) -> u16 {
                self.0.stack_pointer()
            }

            /// The lowest the stack pointer has been since power-on.
            pub fn deepest_stack(&self) -> u16 {
                self.0.deepest_stack()
            }

            /// Cycles since power-on, by the end of the last instruction.
            pub fn cycles(&self) -> u64 {
                self.0.cycles()
            }

            /// The instant the last instruction was over. It may be past the
            /// bench's, for the chip goes ahead while nobody is told of
            /// anything.
            pub fn time(&self) -> Time {
                self.0.time()
            }

            /// Whether it is asleep, waiting for something to wake it.
            pub fn is_asleep(&self) -> bool {
                self.0.is_asleep()
            }

            /// A byte of the space its registers, its I/O and its RAM share: 0
            /// to 31 for `r0` to `r31`, the I/O from 0x20, the RAM after it. As
            /// the program would read it now, without what reading it would do.
            /// `None` where the chip has nothing.
            pub fn data(&self, at: u16) -> Option<u8> {
                self.0.data(at)
            }

            /// A byte of the flash.
            pub fn flash(&self, at: u16) -> u8 {
                self.0.flash(at)
            }

            /// The EEPROM.
            pub fn eeprom(&self) -> &[u8; $eeprom] {
                self.0.eeprom()
            }

            /// Its timers, by their number.
            pub fn timers(&self) -> [TimerLook; $timers] {
                self.0.timers()
            }

            /// Its analog converter.
            pub fn converter(&self) -> ConverterLook {
                self.0.converter()
            }

            /// The instruction at an address in bytes, as avr-objdump writes it,
            /// and the bytes it takes.
            pub fn instruction(&self, at: u16) -> (String, u16) {
                self.0.instruction(at)
            }

            /// Stops the program before each of these instructions, given by
            /// their addresses in bytes, and no longer where it did before. The
            /// run then ends with [`EngineError::Paused`], and the next one goes
            /// on from there. With none, it costs nothing.
            pub fn stop_at(&mut self, addresses: &[u16]) {
                self.0.stop_at(addresses);
            }

            /// Where it stops, as [`Self::stop_at`] was told.
            pub fn stops(&self) -> Vec<u16> {
                self.0.stops()
            }

            /// Does not stop where the program is now, only when it comes back
            /// there.
            pub fn pass_stop(&mut self) {
                self.0.pass_stop();
            }

            /// Looks for something in what the chip does from now on, or, with
            /// `None`, for nothing any more. What it does is the same, only
            /// slower to simulate.
            pub fn look_for(&mut self, trail: Option<Trail>) {
                self.0.look_for(trail);
            }

            /// The last of what it looks for that there was, since it began to
            /// look.
            pub fn last_mark(&self) -> Option<Mark> {
                self.0.last_mark()
            }

            /// What the program does with a pin, since power came on.
            pub fn pin_use(&self, pin: PinId) -> PinUse {
                self.0.pin_use(pin)
            }

            #[cfg(test)]
            pub(crate) fn cpu_mut(&mut self) -> &mut crate::cpu::Cpu<$chip> {
                &mut self.0.cpu
            }
        }

        impl Engine for $name {
            fn descriptor(&self) -> &Descriptor {
                self.0.descriptor()
            }

            fn now(&self) -> Time {
                self.0.now()
            }

            fn next_event(&self) -> Option<Time> {
                self.0.next_event()
            }

            fn advance(
                &mut self,
                deadline: Time,
                out: &mut Vec<Output>,
            ) -> Result<Stop, EngineError> {
                self.0.advance(deadline, out)
            }

            fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
                self.0.apply(at, input)
            }

            fn reset(&mut self) {
                self.0.reset();
            }

            fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
                self.0.snapshot(to)
            }

            fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
                self.0.rewind(from)
            }
        }
    };
}

chip! {
    /// The `ATmega328P` of an Arduino Uno.
    Atmega328p is M328p, with 1024 bytes of EEPROM and 3 timers
}
