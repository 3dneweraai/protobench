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
| `parts` | A resistor to a fixed voltage and a push button. |

[docs/architecture.md](docs/architecture.md) explains how they fit together.

## Phase 0

- [x] Contracts, scheduler, nets and power
- [x] Conformance checks
- [x] An AVR engine in Rust that passes them
- [ ] ngspice, a C library, behind the same trait
- [ ] simavr, a separate process, behind the same trait
- [ ] Contracts 1.0

The contracts stay open to change until all three kinds of engine pass.

## Run it

```sh
cargo test --workspace
cargo run --release -p protobench-engine-avr --example speed
```

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
