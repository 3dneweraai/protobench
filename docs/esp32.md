# The ESP32 and the ESP32-C3

`crates/engine-esp` runs programs for these two as `arduino-cli` leaves them:
the whole flash, with the second bootloader, the table of partitions and the
program, and nothing in it changed. What it starts is the ROM of the chip, as
Espressif publishes it, and the ROM starts the rest.

The ESP32 is the one with two Xtensa LX6 processors, at revision 3, with 4 MB of
flash, as in the modules sold as ESP32-WROOM-32E. The ESP32-C3 has one RISC-V
processor. A project can be on a board with an ESP32-C3, which the window and
the page open and run, and offer to nobody yet.

## On the bench

`library/boards/esp32c3_supermini` is the ESP32-C3 SuperMini, the small board
sold by many makers. A project on it says `"board": "esp32c3_supermini"`. What
is of the real one and not of an Uno:

- Its pins are at 3.3 V, and its light, blue, is lit while pin 8 is **low**.
- A pin of it stands 3.6 V, by the data sheet. One that gets the 5 V of a part is
  told as what burns it, with what to put between them.
- The USB goes to the chip itself. What a program prints with `Serial` goes by
  the cable and is on no pin: 20 and 21 are `Serial0`, which is free.
- A pin is called by its number: `D8` is GPIO8. Pins 0 to 4 measure a voltage.
  12 to 17 are the flash's, 18 and 19 are the USB's, and none is on the board.
- The I²C is on 8 and 9 and the SPI on 4 to 7, where the core of the Arduino has
  them for this board. A program may put them on other pins.

The board has a resistor of 10 kΩ to 3.3 V on each of the pins 2, 8 and 9, which
is not on the bench. The BOOT button does nothing there. Nothing of this was
tried against a real board.

The program of such a project is the whole flash, as one file: what starts the
others, the table of what is where, and the program. The Arduino IDE leaves it
with the name ending in `.merged.bin`, and that is what is dropped on the window.
Beside a project it is kept as Intel HEX, as every program is, and a file with
the program alone is refused. What only looks inside an AVR is not there on this
board: the debugger, its steps and its marks, and what talks to a real board by
the bootloader of an Arduino.

## Compiling for it

A sketch is compiled on the computer Protobench runs on, by the window, by
`protobench test` and by an assistant alike. What does it is looked for in this
order:

1. the program named by `PROTOBENCH_ARDUINO_CLI`;
2. `arduino-cli` on the path, when it has the core of Espressif:
   `arduino-cli core install esp32:esp32 --additional-urls
   https://espressif.github.io/arduino-esp32/package_esp32_index.json`;
3. Docker, with the image `protobench-esp-tools`, or the one named by
   `PROTOBENCH_ESP_IMAGE`. It runs with no network.

`protobench doctor --fix --esp32` makes that image, from the Dockerfile that
comes inside the program; from a checkout it is `docker build -t
protobench-esp-tools tools/esp-tools`. It has the core 4.0.0, what an ESP32-C3
needs of it and nothing of the other chips, and the libraries its Dockerfile
lists, each at one version and seen to compile. It fetches about 1 GB. The
core and the largest libraries are already compiled in it, those of the network
among them.

What the compiler leaves is the flash as the Arduino IDE exports it. Plain C,
with its own `main()`, is compiled for an AVR only. The page and the hosted
server have no compiler for this chip, and say so: there a program comes as a
`.merged.bin`.

`tools/esp-tools/try` is a project that goes the whole way, tried in the CI when
the image changes or how it is asked: `protobench test tools/esp-tools/try`.

## The Wi-Fi around the bench

A board with a radio has an access point near it, called `Protobench` and open.
A project that wants another says so:

```json
"network": {
  "name": "home",
  "password": "a good password",
  "pages": [{"path": "/weather", "content": "{\"celsius\": 21}"}]
}
```

It is the network the program of the sketch asks for, and a real password has no
place in it: who opens the project reads it. Behind it there is one server, which
has the time of day, an MQTT broker with no password on 1883, and web pages on 80.

- **Every name leads to that server.** A program that asks
  `http://api.example.com/weather` for something gets the page `/weather`, and
  one that publishes on a broker of the Internet does it on the one of the bench.
  Nothing leaves the computer.
- `/echo` answers with what it was sent, and a path with no page answers 404.
  `status` has a page answer another number.
- A page the program serves is opened from the bench, as by a browser on the same
  network: it goes where it is sent when that is the same program, and keeps
  neither cookies nor what it opened before.
- There is no HTTPS: a connection to the port 443 is refused. Neither are there
  WebSockets on that server, nor a second station.
- An access point that the program itself makes (`WiFi.softAP()`) has nobody to
  join it.

Networks of other names that a program looks for are kept, so that what is wrong
with a program that never joins can be told. What is done on the network is in
the recording of the run as any other thing a person does, so going back in it
and doing it again bring the same.

## Running a program by hand

```sh
cargo run --release -p protobench-engine-esp --bin esp -- blink.ino.merged.bin --for 3000 --pins
```

The beginning of the file says which of the two it is for. It prints what the
program says on its serial port, and with `--pins` each change of a pin.
`--type`, `--down` and `--up` do what a person does; `--network`, `--password`,
`--name` and `--page` put a Wi-Fi network around the board. With no argument it
says them all. It ends with an error at the first thing a program does that is
not simulated, and names it.

## How it is made

The processors, in `riscv` and `xtensa`, know nothing of what is around them but
a bus. Each takes a program to pieces that run with no question in between, up to
the next jump, and keeps them until the memory they came from changes.

What is the same in both chips is written once, in `blocks`, and takes the map of
its registers from the chip: `c3.rs`, or `esp32.rs` and what is beside it.

The two processors of the ESP32 run one at a time, always the one that is behind.
In memory one may be up to 256 cycles ahead of the other, by slices that begin at
the same cycles in every run. A register is only touched by the one that is
behind, so what they ask of the blocks comes in the order of the cycles.

Time is a count of ticks of 960 MHz, of which every clock of the chip is a whole
number. Each block says when it next does something by itself, and the processor
runs until then in one go. When it waits for an interrupt, time jumps to it, so
`delay()` costs nothing. What happens at one instant happens in the order of the
list `Who`, and never in the order in which it was asked for: where a run is cut
changes nothing in it, and tests cut one in several ways to hold it to that.

The radio is not a model of radio waves. The library of Espressif that runs it is
in every program, closed, and runs as it is: what is simulated are the registers
it talks to. The frames it sends go to `crates/air`, which is an access point
with a network behind it: addresses, names, the time of day, a web server and an
MQTT broker, all inside the simulation. Nothing leaves the computer, and nothing
comes from outside, so a run with a network is the same every time too.

Random numbers come from a fixed seed, and the address of the chip is fixed.

## What it is compared with

| What | With | Where |
| --- | --- | --- |
| How each instruction reads | the disassembler of GCC, over the 341,044 instructions of a program with Wi-Fi in the ESP32-C3, and the 221,692 of a program and of the ROM in the ESP32 | `riscv/named.rs` and `xtensa/named.rs`, by hand |
| What each instruction does | the QEMU of Espressif: every short one there is, and long ones drawn at random | `riscv/against.rs` and `xtensa/against.rs`, by hand |
| The start and the text on the serial port | the same QEMU, with the same image. In the ESP32 one word of it is another, which tells how GPIO0 was | by hand |
| Pins, PWM, I²C, SPI, a strip of lights, the converter | the parts of the bench, which are the ones the Uno is on | `tests/bench.rs`, in the CI |
| Wi-Fi, HTTP and MQTT | the library of Espressif in the program on one side, and what the server and the broker were told on the other | `tests/bench.rs`, in the CI |
| The same run on Linux and in WebAssembly | each other, by all of the state | `scripts/same.sh`, in the CI |

The programs of the tests are built with the core 4.0.0 of the Arduino. The same
sketches built with the core 3.3.13 run in both chips too, which was seen by hand
and is not in the CI. In the ESP32-C3 that core joins a Wi-Fi network through the
DMA, and 4.0.0 does not. It also takes the last step of a duty for always up, so
that a fade to the top ends with no pulses at all.

The QEMU of Espressif has no pins, PWM, I²C, SPI, converter or radio. For those
there is the manual and what the driver of Espressif expects, and no real board
yet. That is weaker than what the Uno has.

Its fidelity is `Instruction`: what a program does is right, and when, to about
what a delay asks for. How many cycles each instruction takes is the usual
number, and not one that was measured.

In the ESP32, code that is not in the cache takes 1.9 µs a line to come from the
flash, which is counted from what goes on the wires at the speed the Arduino IDE
sets, and was not measured. Data read from the flash does not wait, and in the
ESP32-C3 nothing does.

## How long it takes

A program that waits with `delay()` takes much less than the time it simulates:
four seconds of the one with Wi-Fi take about one in the ESP32. One whose
`loop()` never waits has every cycle done, and in the ESP32 may take longer than
the time it simulates: on the computer this was written on, busy with other work,
1.3 s for each second, and 0.6 s in the ESP32-C3. A browser was not measured.

## What stops a run

- The DMA for anything but the AES and hash blocks: SPI, the converter putting
  its measurements in memory, and memory to memory.
- The I²S and CAN ports, RSA and what else has no block of its own.
- Sleep: `esp_deep_sleep_start()` and `esp_light_sleep_start()`.
- A flash that is written by more than one wire at a time, and one with a
  command that is not of the usual ones.
- I²C as a slave, the remote control (RMT) receiving, with a carrier or with two
  channels that start together.
- A serial port in infrared or RS-485, one that measures the speed of who sends,
  one that sends a break, and one that tells the other end when to wait.
- Pins that are held as they are, pins the processor drives by itself (dedicated
  GPIO), and in the ESP32 pins that the always-on part drives or reads
  (`rtc_gpio_get_level()`).
- Bluetooth.
- In the ESP32, too: the old timers (FRC), the touch pads, the small processor of
  the always-on part (ULP), outputs by density (sigma-delta), the SD cards, the
  Ethernet, and bytes read from or written to memory that only takes whole words.

## What is not as in the chip, and says nothing

- A block works before its clock is on, and memory is read while the cache is
  off, where the chip would stop.
- The cipher, the hash and the DMA that serves them are done at once, where the
  chip takes some microseconds.
- The protection of the memory, the watch on the stack and what is told apart
  as safe and unsafe keep what they are told and do nothing.
- The converter has no noise, and bends away from a straight line as much as the
  driver of Espressif allows for: a typical chip, and not the one on a table.
- The thermometer inside reads 25 °C, and in a range other than the usual one of
  the driver, some other number.
- PWM leaves out the sixteenths of a step that a duty can have.
- SPI lets go of who it chose half a clock after the last bit, however long it is
  told to hold on.
- The counter of the processor counts its cycles, whatever it is told to count.
- The super watchdog never bites, and the alarm of the clock that is always on
  never rings: a program uses that one to wake from sleep.
- The slow clock is 136 kHz in the ESP32-C3 and 150 kHz in the ESP32, and
  erasing and writing the flash take their usual times. Both change from one chip
  to the next.
- In the air nothing is lost unless the network is told to lose it, and what is
  sent takes the time of 24 Mb/s.
- The instructions of the ESP32 that guess at a division or a root, and the one
  that multiplies and adds for them, are not in QEMU. The division the compiler
  makes of them is exact over 20,000 pairs of numbers; the root was held to
  nothing, and a guess by itself may not be the one the chip makes.
- Blocks of the radio of which nothing is known keep what they are told.
- Two registers of a set that is only kept give back what was written, where the
  chip may give something else.

## At the start of the serial port

`Serial.begin()` of the core 4.0.0 leaves the pin it talks on low for some 9 µs
in the ESP32-C3, and for longer in the ESP32, before it gives it to the port. A
computer at 115200 baud takes that for the start of a byte, and may read the
first bytes wrong. It is the program that does it, and the bench shows it.
