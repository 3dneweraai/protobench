# Architecture

Hexagonal, one crate per module. `contracts` defines what an engine is; `core`
only knows that trait. An engine in Rust, a C library behind FFI and a separate
process are adapters, and swapping one does not touch the rest.

## Time

An integer count of picoseconds. A `Clock` converts from its cycle count every
time, so 240 MHz, whose period is not a whole number of picoseconds, does not
drift.

## Signals and power

A pin is a voltage behind a resistance, or lets go of the net. The core solves
each net, finds the current at every pin and adds up the energy. Engines and
parts never report their own power, so it is measured the same way for all.

Volts, amperes, ohms, watts and joules are separate types: mixing them does not
compile.

## How a run advances

1. Each engine says when it may next do something (`next_event`).
2. The earliest one runs, up to the next event of any other.
3. It stops at the first instant with output. The core solves the nets it
   touched and tells the pins on them.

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
and compares the voltage on every pin of port B at each of 1,000 cycles. Where
simavr 1.6 strays from the datasheet, the test leaves the case out and says why:
`SBI PINB,n` flips every pin that reads high, not only the one named.

Neither engine models the input synchronizer yet. On the chip, a pin written by
one instruction is not seen by an `IN` right after it.

## Not decided yet

- What the analog engine is. `Engine` receives the voltage of a net that is
  already solved, but ngspice has to solve that net together with the circuit.
  It probably needs a trait of its own: the core hands it what every pin does
  and gets voltages and currents back.

- How a separate process exchanges data in batches. One round trip took about
  25 µs in a prototype, too slow for one per pin change.
- Radio is planned by packet. The wave will not be simulated.
