//! The chips, for who puts one on a bench.
//!
//! Each is a type of its own, whose every function is compiled here, in this
//! crate: the engine goes by the chip, and compiled where it is used it would
//! be as slow there as the rest of a program that is being tested.

use protobench_contracts::{
    Descriptor, Engine, EngineError, Hertz, Input, Output, PinId, Stop, Time, Volt,
};

use crate::{
    ConverterLook, FlashError, Mark, OutputLook, Pads, PinUse, Port, Serial, TimerLook, Trail,
    chip::{Chip, M328p, M2560},
    disassemble,
    engine::Avr,
};

macro_rules! chip {
    (
        $(#[$about:meta])*
        $name:ident is $chip:ty, with $pins:literal pins on
        $ports:literal ports, $eeprom:literal bytes of EEPROM and $timers:literal timers of
        $outputs:literal outputs, whose flash
        has addresses of $at:ty
    ) => {
        $(#[$about])*
        #[derive(Debug)]
        pub struct $name(Avr<$chip>);

        impl $name {
            /// How many pins its ports have. They are numbered port by port, in
            /// the order of their letters, and any pin with no port after them.
            pub const PINS: u16 = $pins;

            /// A pin, by the letter of its port and its bit there. `None` when
            /// the chip has not that one.
            pub fn pin(port: char, bit: u16) -> Option<PinId> {
                <$chip>::pin(port, bit).map(PinId)
            }

            /// The name the datasheet gives a register of the I/O, by its
            /// address among the data.
            pub fn register_name(at: u16) -> Option<&'static str> {
                <$chip>::register(at).map(|(_, name, ..)| name)
            }

            /// An instruction as text, as [`crate::disassemble`] writes it, with
            /// the registers of this chip.
            pub fn disassemble(word: u16, next: u16, at: $at) -> (String, u16) {
                disassemble::text::<$chip>(word, next, at.into())
            }

            /// Describes an engine of this chip, whichever engine it is.
            pub fn describe(name: &str) -> Descriptor {
                Pads::described::<$chip>(name)
            }

            /// Appends what changes on its pins when the registers of its ports
            /// go from `before` to `after`.
            pub fn moves(
                pads: Pads,
                before: [Port; $ports],
                after: [Port; $ports],
                out: &mut Vec<Output>,
            ) {
                pads.changed::<$chip>(before, after, out);
            }

            /// Updates the levels on its ports once `pin` is at `voltage`, as
            /// [`Pads::read`] does.
            pub fn hears(
                pads: Pads,
                levels: &mut [u8; $ports],
                pin: PinId,
                voltage: Option<Volt>,
            ) {
                pads.heard::<$chip>(levels, pin, voltage);
            }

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

            /// The same with fuses that leave this many bytes for it: a Nano
            /// comes with 2048, whichever of the two it has.
            ///
            /// # Panics
            ///
            /// When no fuse of the chips says so many.
            #[must_use]
            pub fn with_bootloader_of(self, bytes: usize) -> Self {
                Self(self.0.with_bootloader_of(bytes))
            }

            /// Fused to leave this many bytes at the end of the flash for a
            /// bootloader, which the program it was given has not: it starts at
            /// address 0, and reads those fuses if it looks.
            ///
            /// # Panics
            ///
            /// When no fuse of the chips says so many.
            pub fn fused_for(&mut self, bytes: usize) {
                self.0.fused_for(bytes);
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

            /// The chip's first serial port, which on its board is that of the
            /// cable, to follow from outside the bench: how fast it is, how it
            /// makes its frames, whether it is on.
            pub fn serial(&self) -> Serial {
                self.0.serials()[0].clone()
            }

            /// All of its serial ports, by their number.
            pub fn serials(&self) -> &[Serial] {
                self.0.serials()
            }

            /// The address in bytes of the instruction it does next, as a
            /// listing of the program gives it.
            pub fn program_counter(&self) -> $at {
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
            pub fn flash(&self, at: $at) -> u8 {
                self.0.flash(at)
            }

            /// The EEPROM.
            pub fn eeprom(&self) -> &[u8; $eeprom] {
                self.0.eeprom()
            }

            /// Its timers, by their number.
            pub fn timers(&self) -> [TimerLook<[OutputLook; $outputs]>; $timers] {
                self.0.timers()
            }

            /// Its analog converter.
            pub fn converter(&self) -> ConverterLook {
                self.0.converter()
            }

            /// The instruction at an address in bytes, as avr-objdump writes it,
            /// and the bytes it takes.
            pub fn instruction(&self, at: $at) -> (String, u16) {
                self.0.instruction(at)
            }

            /// Stops the program before each of these instructions, given by
            /// their addresses in bytes, and no longer where it did before. The
            /// run then ends with [`EngineError::Paused`], and the next one goes
            /// on from there. With none, it costs nothing.
            pub fn stop_at(&mut self, addresses: &[$at]) {
                self.0.stop_at(addresses);
            }

            /// Where it stops, as [`Self::stop_at`] was told.
            pub fn stops(&self) -> Vec<$at> {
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
            pub fn look_for(&mut self, trail: Option<Trail<$at>>) {
                self.0.look_for(trail);
            }

            /// The last of what it looks for that there was, since it began to
            /// look.
            pub fn last_mark(&self) -> Option<Mark<$at>> {
                self.0.last_mark()
            }

            /// What the program does with a pin, since power came on.
            pub fn pin_use(&self, pin: PinId) -> PinUse {
                self.0.pin_use(pin)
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
    Atmega328p is M328p, with 23 pins on 3 ports, 1024 bytes of EEPROM and 3 timers of 2
    outputs, whose flash has addresses of u16
}

chip! {
    /// The `ATmega2560` of an Arduino Mega 2560.
    ///
    /// It has 256 KB of flash, 8 KB of RAM and 4 KB of EEPROM, its eleven
    /// ports, its six timers, its four serial ports, a converter of sixteen
    /// inputs, and what the smaller chip has besides. A program that uses its
    /// external memory, or has the converter read the difference of two
    /// inputs, stops and is told which register it was.
    Atmega2560 is M2560, with 86 pins on 11 ports, 4096 bytes of EEPROM and 6 timers of 3
    outputs, whose flash has addresses of u32
}
