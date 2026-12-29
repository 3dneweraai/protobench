# Architecture

Hexagonal, one crate per module. `contracts` defines what an engine is; `core`
only knows that trait. An engine in Rust, a C library behind FFI and a separate
process are adapters, and swapping one does not touch the rest.

## Time

An integer count of picoseconds. A `Clock` converts from its cycle count every
time, so 240 MHz, whose period is not a whole number of picoseconds, does not
drift.

## Signals, circuits and power

A pin is a voltage behind a resistance, or lets go of the net. Resistors, LEDs
and contacts sit between nets. A `Circuit` takes all of it and answers every
voltage and current. It is a contract of its own, apart from `Engine`: an engine
is told the voltage of a net, and this is what finds it.

`Resistive`, in `core`, is the one the bench uses: nodal analysis, with Newton's
method for diodes. It has no memory, so it refuses a capacitor.

`circuit-ngspice` is for circuits that need time. After a change it runs ngspice
ahead and keeps what it saw, so the core knows when a voltage will next move by
20 mV and lets the engines run until then. Tests check a capacitor's charge
against the formula, and an AVR program that waits for one to charge. ngspice is
loaded while running and nothing links it: without it, the rest still works.

The core adds up charge and energy at every pin and part, so power is measured
the same way for all. Volts, amperes, ohms, watts and joules are separate types:
mixing them does not compile.

## How a run advances

1. Each engine says when it may next do something (`next_event`).
2. The earliest one runs, up to the next event of any other.
3. It stops at the first instant with output. The core solves the circuit it
   changed and tells the pins whose voltage moved.

Engines are never called per cycle. Two processors on one bench take turns at
every instruction, which is correct but slow; that is still to be solved.

## Fidelity

Each engine declares how close to the chip it is (`Behaviour`, `Instruction` or
`Cycle`) and what it simulates. A test states what it needs, and
`Descriptor::satisfies` says what is missing.

An engine that meets something it does not simulate stops with an error. It
never guesses.

## Checking the AVR

The nightly build runs 1,000 random programs on the Rust engine and on simavr,
and compares the voltage on every pin at each of 1,500 cycles. The programs mix
every kind of instruction but calls and returns, and end by showing all the
registers and flags on a port. Where simavr 1.6 strays from the datasheet, the
test leaves the case out and says why.

Neither engine models the input synchronizer yet. On the chip, a pin written by
one instruction is not seen by an `IN` right after it.

Timers and interrupts are checked twice. First by programs written by hand,
short enough to count every cycle from the datasheet: when an overflow
interrupts, when a PWM pin goes up and down, how long it takes to get into a
handler and to wake up. Then against simavr, also nightly: 600 timers, in any
mode and on any clock, interrupting a program that sleeps, with a handler made
at random; 300 programs interrupted by pins that move at random; and 200 square
waves a timer puts on its pins.

There simavr 1.6 is not exact to the cycle. It gets to a handler in no time,
where the chip takes 4 cycles; it writes a register when the instruction begins,
not when it ends; its prescaler starts over with each timer. So these compare
how often an interrupt comes, from which vector, in what order and with the chip
in what state, give or take a few cycles, and not every cycle. simavr has no
phase correct PWM and puts no PWM on the pins, only square waves: the PWM of the
Rust engine is checked against the datasheet alone. No chip was on the desk for
any of it.

A timer does not count cycle by cycle. It works out when it will next have
something to say, a flag or a pin, and the engine goes straight there: a chip
asleep between two interrupts costs nothing.

## In a browser

The same window compiles to WebAssembly, and CI opens it in Chrome and watches
it blink. That holds because the path a project takes, from file to picture, is
all Rust, with no threads, processes or C.

What stays out: simavr is only for checking, and ngspice is a C library. In a
browser ngspice would have to be compiled to WebAssembly by itself and called
through the same `Circuit` trait. Until then a browser has the built-in solver.

## Not decided yet

- When the window should reach for ngspice, and how it gets installed.
- What freezes contracts 1.0. All three kinds of engine now pass, and timers
  and interrupts fit with no change to them; a bus such as I²C has not been
  tried yet.
- How a separate process exchanges data in batches. One round trip took about
  25 µs in a prototype, too slow for one per pin change.
- Radio is planned by packet. The wave will not be simulated.
