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

## Not decided yet

- How a separate process exchanges data in batches. One round trip took about
  25 µs in a prototype, too slow for one per pin change.
- How an analog net joins two pins that are not on the same net.
- Radio is planned by packet. The wave will not be simulated.
