# Protobench

Prototype electronics with AI: it builds the circuit, writes the firmware and
tests everything in an emulator, in 3D, before any board exists. A native app in
Rust, running on your machine.

> **Status: phase 0.** There is no app yet. This repository holds the contracts
> between the simulator and its engines, and the checks every engine has to pass.

## What is here

| Crate | What it does |
| --- | --- |
| `contracts` | Time, signals, units and the `Engine` trait. No dependencies. |
| `core` | The bench: event scheduler, nets, and the power on each pin. |
| `conformance` | The checks every engine has to pass. |
| `engine-avr` | `ATmega328P` in Rust. So far port B and the instructions a blink needs. |
| `engine-simavr` | The same chip run by simavr, in a separate process. Checks the Rust one. |
| `parts` | A resistor to a fixed voltage and a push button. |

[docs/architecture.md](docs/architecture.md) explains how they fit together.

## Phase 0

- [x] Contracts, scheduler, nets and power
- [x] Conformance checks
- [x] An AVR engine in Rust that passes them
- [x] simavr, a separate process, behind the same trait
- [ ] ngspice, a C library
- [ ] Contracts 1.0

The contracts stay open to change until all three kinds of engine pass.

## Run it

```sh
cargo test --workspace
cargo run --release -p protobench-engine-avr --example speed
```

Checking the AVR against simavr needs its library (`libsimavr-dev` and
`libelf-dev` on Debian and Ubuntu):

```sh
make -C tools/simavr-bridge
cargo test -p protobench-engine-simavr -- --ignored
```

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The exception is
`tools/simavr-bridge`, a separate program under the GPL-3.0-or-later because it
links simavr.
