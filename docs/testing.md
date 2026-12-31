# Testing it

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

And ngspice, its own (`libngspice0`):

```sh
cargo test -p protobench-circuit-ngspice -- --ignored
```

Sending a program to an Uno is tested against the bootloader a real one has,
running in the simulated chip. That is optiboot, from the Arduino core for AVR:

```sh
curl -fsSLo optiboot.hex https://raw.githubusercontent.com/arduino/ArduinoCore-avr/1.8.8/bootloaders/optiboot/optiboot_atmega328.hex
PROTOBENCH_OPTIBOOT=$PWD/optiboot.hex cargo test -p protobench-flash -- --ignored
```

What the CI runs, and when, is in [ci.md](ci.md).
