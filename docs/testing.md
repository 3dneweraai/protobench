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

Sending a program to an Uno or a Nano is tested against the bootloaders real
ones have, running in the simulated chip: optiboot, and the older one a Nano may
have come with. They are in the Arduino core for AVR:

```sh
from=https://raw.githubusercontent.com/arduino/ArduinoCore-avr/1.8.8/bootloaders
curl -fsSLo optiboot.hex $from/optiboot/optiboot_atmega328.hex
curl -fsSLo atmegaboot.hex $from/atmega/ATmegaBOOT_168_atmega328.hex
PROTOBENCH_OPTIBOOT=$PWD/optiboot.hex PROTOBENCH_ATMEGABOOT=$PWD/atmegaboot.hex \
  cargo test -p protobench-flash -- --ignored
```

What the CI runs, and when, is in [ci.md](ci.md).
