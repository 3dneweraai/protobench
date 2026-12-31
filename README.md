# Protobench

Prototype electronics with AI: it builds the circuit, writes the firmware and
tests everything in an emulator, in 3D, before any board exists. A native app in
Rust, running on your machine.

![A board and a breadboard on a desk, a red LED lit](docs/bench.png)

> **Status: early.** You can build a circuit by hand: drag parts from the list
> onto the breadboard, pull wires from hole to hole, and watch it run with every
> current measured. What you build is kept in a public repository on your
> GitHub, by itself. The window shows the program in C and, on a desktop with
> avr-gcc or Docker, builds what you change in it; in a browser it runs a
> `.hex` you give it. All of it runs on an emulated ATmega328P. An assistant
> builds, programs and tests a project through `protobench mcp`; there is no
> assistant inside the window yet.

## How accurate it is

It is compared, over and over, with the datasheet of the chip, with
[simavr](https://github.com/buserror/simavr) and with
[ngspice](https://ngspice.sourceforge.io).
[A page has the numbers](https://3dneweraai.github.io/protobench/accuracy/):
what was compared, how much of it came out the same, what differs and why, and
what is not simulated. They are written by a run, never by hand, and one command
makes them again on your computer: [docs/accuracy.md](docs/accuracy.md).

## Made with it

[![An Arduino Uno wired to a breadboard, a keypad, a strip of lights and a display that draws a melody](docs/maestro-2kb.webp)](https://github.com/3dneweraai/maestro-2kb)

**[Maestro 2KB](https://github.com/3dneweraai/maestro-2kb)** is an Arduino Uno
that composes music with a transformer, note by note, inside its 2 KB of
memory. [Run it in the browser](https://3dneweraai.github.io/protobench/?open=3dneweraai/maestro-2kb),
with no account and nothing to install. Its tests play it here and compare
every note with a reference in Python.

## Every project is open

A project made with Protobench names an open license, or it does not open. The
window asks for a GitHub account, and keeps each project of yours in a public
repository there, where anyone can open it by its address. A link opens it in
a browser for whoever has it, to look at and run, with no account and nothing
to install.

Under the name of the project the window says which account is connected,
which repository the project is kept in, and whether what is on the bench is
there yet. A project given a new name has its repository renamed after it. A
project can be unlinked from Protobench: its repository stays on GitHub as it
is, and the bench stops sending to it. Each published project carries a
picture of its bench. `Browse projects` shows yours and everyone's as cards
over the bench, to search, sort, open, rename and unlink. See
[docs/open-projects.md](docs/open-projects.md).

## Install it

On Linux and macOS, in a terminal:

```sh
curl -fsSL https://github.com/3dneweraai/protobench/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/3dneweraai/protobench/releases/latest/download/install.ps1 | iex
```

It asks for no password. It fetches the newest release, checks it against the
checksums published with it, puts the `protobench` command in a folder of
yours (`~/.local/bin`, or `%LOCALAPPDATA%\Programs\protobench`), and gets a
compiler for firmware when the computer has none. It ends by telling what is
there and how to give the bench to an assistant; `protobench doctor` tells it
again at any time.

There is a release for Linux on x86-64 (glibc 2.35 or newer: Ubuntu 22.04,
Debian 12, Fedora 36), for Windows on x86-64, and for macOS on Apple silicon
and on Intel. They are not signed by Apple or Microsoft: one fetched with a
browser, and not with the script, is stopped by the system until you allow
it. Anywhere else, with [Rust](https://rustup.rs):

```sh
cargo install --locked --git https://github.com/3dneweraai/protobench protobench
```

## Run it

```sh
protobench                       # the window, with the crossing example
protobench my-project.json       # with a project of yours
protobench owner/name            # with one kept on GitHub
protobench example:dimmer        # with an example
protobench shot bench.png        # a picture, with no window
protobench doctor                # what is on this computer, and what is missing
```

From a checkout of this repository, `cargo run --release --` stands for
`protobench`.

A buzzer is heard, unless the loudspeaker at the top of the window is turned
off. On Linux the window is built against ALSA: `sudo apt install
libasound2-dev`.

In a browser, with WebGPU or WebGL 2: `scripts/web.sh` builds `web/`, ready to
be served as it is.

The window shows the files of the project too: the sheet in the title bar, or
the key F, puts them beside the bench, open on the code of the program. The
project file is text that can be typed in, and what is typed goes on the bench
as soon as it is a project the bench can build; the code is written and built
there; the program and what publishing adds are there to read.

## Ask for anything

Ctrl+K, or Command+K on a Mac, opens one field over everything, from wherever
you are; so does the magnifying glass among the tools. Type what you want and
press Enter: run, pause, the oscilloscope, undo, reporting a problem; any
part, which comes to your hand to be put down; an example or a project of
yours, which opens; or a part of the bench, by its name or its `id`, which is
selected and seen up close. "How to wire a DHT22" opens the guide of that part
where it tells so. The letters only have to come in their order, accents make
no difference, both languages are understood whichever one is spoken, and a
part is found by what it does too:
"temperature", "som", "10k". Each action shows the key that does the same, and
one that cannot be done now says why. With nothing typed, it shows what you
used last and every action there is.

## Build with AI

`protobench mcp` is a [Model Context Protocol](https://modelcontextprotocol.io)
server: an assistant that speaks it builds a circuit from what is joined to
what, looks for what is wrong with it and cures it, writes the firmware as an
Arduino sketch or in C, runs it and reads every current back. Point a client at
it:

```json
{ "mcpServers": { "protobench": { "command": "protobench", "args": ["mcp"] } } }
```

With Claude Code: `claude mcp add protobench -- protobench mcp`.

Then ask for what you want: "a night light that comes on in the dark". The
window follows the file the assistant writes, so you watch the circuit being
built and can touch it at any point. You both work on it at once: the window
shows who is connected and what they just did, marks it on the bench, and keeps
what each of you changed; of the same thing, the last change stays. Undo is of
what you did, and what the assistant did is taken back by itself. The star in
the title bar of the window, **Build with AI**, has all of this ready to copy.
[docs/mcp.md](docs/mcp.md) tells what the assistant can do, and what compiling
needs. `protobench mcp --http` gives the same over HTTP, also to people it does
not know: [docs/mcp-hosting.md](docs/mcp-hosting.md).

## Names, locks and several at once

Every part has an `id`, such as `R1`, which wires, the program and assistants
know it by. It can also have a name of your own, up to 40 letters: select it
and press F2, or double-click its title in the inspector. Enter or a click
anywhere else keeps what you typed, Escape gives up, and nothing typed takes
the name away. The name is what the tags on the bench, the measurements and
the oscilloscope show from then on, with the `id` beside it.

Shift+click, or Ctrl+click (Command on a Mac), adds a part to what is selected
or takes it out, and a drag with Ctrl held draws a rectangle that selects the
parts in it. Several are locked, unlocked or removed together. Escape selects
nothing.

With a finger, press a part and hold it: from then on a tap adds a part or
takes it out, and a drag over the empty bench draws the rectangle. A bar says
how many are selected, locks, duplicates or removes them, and ends it with **Done**. Two
fingers still slide the bench and bring it nearer. What a finger presses, such
as a push button, goes on being pressed: start with another part, or with
**Select several** in the inspector.

Drag one of the selected parts and all of them move, as far apart as they were.
The wires between them go along, and a wire to anything else stays in its hole,
as it does when one part is moved. If one of them does not fit, none of them
moves, and the window says why. What is locked stays where it is. The arrow
keys move what is selected by one hole, and by five with Shift, to where they
point on the screen. Each move is one step to undo. Parts that lie on the desk
move together too.

Ctrl+C copies what is selected, with the values, the names and the sides of the
parts and the wires among them, and Ctrl+X takes it off the bench too. Ctrl+V
puts the copy in your hand: it follows the pointer, and a click, or a tap,
leaves it where it fits, with an `id` of its own for each part and the next
number after its name, such as `Porch light 2`. Esc gives up. Ctrl+D duplicates
in one go, to the nearest free place, joined to nothing that was there but the
rails. On a Mac it is Command. The inspector has a button for each. A copy goes
on the clipboard as text, so it can be pasted in another project, in another
window or in a browser; any other text pastes nothing. An assistant duplicates
parts with the tool `duplicate`.

The padlock in the inspector, or Shift+L, locks what is selected where it is.
A locked part is not dragged, turned or removed until it is unlocked, neither
by you nor by an assistant. All else goes on: its button is pressed, its values
change, wires go to it. The board and the breadboard have no padlock: the board
never moves, and the breadboard is only taken away with nothing plugged in it.
Names and locks are kept in the project file as `name` and `locked`, and undo
takes them back like any change.

## Make it on a real table

The cart in the title bar, or the key B, shows the shopping list of the
project: the board, the breadboard, every part with its value and how many, and
the jumper wires. Its other page tells how to wire it, leg by leg and wire by
wire, in the words printed on a breadboard. Both can be copied as text, and an
assistant can read them too. `Where to buy` opens a page with the list and the
stores that have each thing. See [docs/shopping-list.md](docs/shopping-list.md).

## When something goes wrong

Protobench tells its makers nothing unless you say yes. When it breaks, a
window shows the report, word for word, and you send it, copy it, open an issue
with it, or do neither. **Report a problem**, in the menu of the language or
with F1, is for what it does not notice by itself.
[docs/privacy.md](docs/privacy.md) tells what goes and what never does.

## The program

Among the files of the project is what the program on the bench was made from:
the C of an example, of a project from GitHub, or the file beside the one the
window follows. On a desktop you change it and press **Build**, or Ctrl+Enter:
what the compiler refuses is shown at its lines, and what it accepts goes on
the bench, where undo takes it back like any change. It needs the same
compiler as `protobench mcp`. In a browser there is no compiler: the code is
only read, and a `.hex` picked or dropped on the page becomes the program of
the project, kept between visits. A new project starts with a program that
does nothing.

## On a real Uno

With an Arduino Uno plugged into the computer, the USB sign at the end of the
bar with the clock, or the key U, opens a panel that sends it the program on the
bench. The panel lists what is plugged in by what it is, an Arduino Uno or a
clone by its chip, finds a board that is plugged in while it is open, and says
how far the sending is. Each byte is read back from the board before it is
called sent, and no other tool has to be installed.

When it does not go, the panel says why and what to do: the command that lets a
Linux account use the port, another program that holds it, a cable that only
carries power, the driver of a clone, a board that is not an Uno. Only an Uno
can be sent to.

The same panel tests what you built. **Test the wiring** feels what is wired to
each pin and tells what is not as in the project: an LED the wrong way round, a
wire one row over, a part that is missing. **Compare with the simulated one** runs
your program on both boards and tells where they part. Either takes the place of
what is on the board for some seconds, and then the program of the project goes
there. [How the test works](docs/wiring-test.md), and
[how the two are compared](docs/real-and-simulated.md).

The serial monitor hears it too: **Real board** in it opens the port, at the rate
the program on the bench speaks at or another you pick, starts the program over,
writes or draws what comes and sends what you type. What the simulated board said
stays apart. The port is let go of when the monitor is closed, and while a program
is sent.

In a browser it works the same in Chrome and Edge on a computer, which have Web
Serial: the browser asks once which port the page may use. There is no compiler
there, so what goes is the program the project came with, or the `.hex` given to
it. Safari, Firefox and phones may have no way to a board, and the panel says
so.

An assistant can do it when you ask: it lists the ports, sends a project to the
one you name, tells what the board prints, tests whether it is wired as the
project says, and tells where it parts from the simulated one. See
[docs/mcp.md](docs/mcp.md#on-a-real-uno).

## History

Every version of a project that was saved is there to go back to: the key H, or
**History** in the panel that opens from the line under the project's name,
lists them by day, each with what changed in it. A click puts one on a bench of
its own to look at and to run, with your project untouched, and marks on it what
is different now, in the circuit and in the program. From there you go
back to now, or restore it, which is a new version and one step for undo. The
tag beside a version gives it a name, such as "works with the sensor". A
project that is not on GitHub has its history on this computer, where an
assistant can go back to a version too.

## Instruments

The square wave at the top of the window, or the key O, opens an oscilloscope
under the bench. Put it on up to four points, by their names or by a click on
a pin, a hole or a leg: it draws volts, or high and low where that is all
there is, and reads the frequency, the duty and the extremes of each. It sets
itself; the time base, the trigger, a single shot and two cursors are there
for the rest. Choose UART, I²C or SPI and what the bus says is written under
its traces, byte by byte, and listed.

The serial monitor writes what the board says, or draws it: lines of numbers,
such as `512` or `asked:4000,there:2722`, become curves, as in the Arduino
IDE. The example *Filter* shows both: a fast PWM that a capacitor makes into a
steady voltage.

## The schematic

The resistor on its way to ground, by the oscilloscope, or the key S, draws the
circuit on the bench as an electrical diagram, with nothing to arrange. It is
beside the bench, or in its place on a phone, and follows every change. What
the pointer is on in one is marked in the other, and a click on a symbol opens
the inspector of its part. Drag it to move it, scroll or pinch to come nearer,
and double-click the empty page to see all of it. The **V** writes the voltage
of each wire and the current of each part on it. The arrow into a tray saves it
as an SVG or a PNG, among what you download. The circuit is still changed on
the bench: the schematic only shows it.

A project on GitHub has it in its README, and an assistant asks for it, with
the netlist as data, by the tool `schematic`.

## Arduino sketches

What a tutorial tells you to paste runs here, on the simulated chip and
against the simulated parts: a sketch with `setup()` and `loop()`, and the
libraries most of them include. Servo, Wire, SPI, EEPROM, SoftwareSerial,
LiquidCrystal and LiquidCrystal I2C, Adafruit NeoPixel, FastLED, the DHT
sensor library, Adafruit SSD1306 with GFX, U8g2, Keypad, Encoder and NewPing
come in the container `protobench doctor --fix --docker` makes, each at a
fixed version, and compiling reaches no network. `examples/sketches` has one
for each part, and `protobench doctor` tells which are there.
[docs/mcp.md](docs/mcp.md#what-a-sketch-has) has the rest.

## What is wrong with a circuit

While you build, the button under the run controls counts what is wrong: an LED
with no resistor, 5V joined to GND, a part the wrong way around, a leg left
loose, a button with nothing that holds its pin. A click on it, or the key P,
lists all of it, the worst first, each with what to do about it. A click on one
goes to its part on the bench and says why it matters. There is a mark over each
of those parts too, and a click on the mark opens the list at it. What would
burn on a real table is told apart from what only does not work, and from what
is just worth knowing. Where a change is certain to put it right, the list has a
button that does it: turn the part around, or put in the resistor that is
missing. Undo takes it back. It is looked at again with each change, and while the
circuit runs, by what goes through its parts and pins.

## Inside the chip

The chip in the tools at the top right, or the key I, shows what is inside the
ATmega328P while it runs or stands still: the instruction it is at, the
registers and the status flags, each port bit by bit with the name of its
Arduino pin, the timers and the PWM they make, the converter, the serial port,
the RAM, the EEPROM, and how much of the memory the program and its stack take.
What changed since it last stopped is marked.

With the source of the program there are its variables too, by name, and it is
gone through by lines: a click beside a line in the code stops the program
there, F10 goes to the next line, F11 into the function it calls, Shift+F11 out
of it, and F9 does one instruction. A sketch is gone through by the lines you
wrote. A program that came only as a `.hex`, and any program in a browser, is
shown as instructions and goes on by those. An assistant can do the same: see
[docs/mcp.md](docs/mcp.md#finding-out-why).

## Parts

All of them work, not only look right: resistor, potentiometer, ceramic and
electrolytic capacitors, diode, NPN transistor, push button, switch, rotary
encoder with its button (KY-040), membrane keypad of 4 × 4 keys, light,
temperature, distance (HC-SR04) and motion (HC-SR501) sensors, temperature and
humidity on one wire (DHT11 and DHT22), LEDs, RGB LED, a strip of eight lights
of any color (WS2812, sold as NeoPixel), 7-segment display, a 16 × 2 LCD and a
128 × 64 OLED (SSD1306) on I²C, a buzzer that beeps by itself and a passive
one that plays the note it is given, servo, DC motor, relay and a shift
register (74HC595). The chip has its digital pins, its analog converter, its
three timers with PWM, its interrupts, I²C and SPI as a master, and its serial
port, with a monitor in the window to read what it says and type to it. What it
does not do yet, such as being a slave on a bus, stops the program and says so.

`examples/` has a project for most of them, each with its firmware in C, and
`examples/sketches` the same as Arduino sketches.

## What is here

| Crate | What it does |
| --- | --- |
| `contracts` | Time, signals, units, and the `Engine` and `Circuit` traits. No dependencies. |
| `core` | The bench: event scheduler, a circuit solver, and the power in every part. |
| `conformance` | The checks every engine has to pass. |
| `engine-avr` | `ATmega328P` in Rust, exact to the cycle: every instruction, the analog converter and comparator, the three timers with PWM, the serial port, I²C and SPI as a master, the EEPROM, the watchdog, interrupts and every sleep. |
| `engine-simavr` | The same chip run by simavr, in a separate process. Checks the Rust one. |
| `circuit-ngspice` | Circuits with capacitors, solved by ngspice when it is installed. The window does not use it yet. |
| `flash` | Sending a program to a real Uno, by what its bootloader understands. It opens no port: whoever has one lends it. |
| `parts` | A supply and a push button on a timer, for tests, and the chip between a board's serial port and its USB cable. A device on an I²C bus, bit by bit, and the display that is one. |
| `project` | The project file, and the bench it describes. |
| `schematic` | The circuit of a project drawn as an electrical diagram, laid out by itself. |
| `publish` | A project in a public repository on GitHub: putting it there, opening one, and its versions, there and on this computer. |
| `report` | What a report of a fault says, what is taken out of it, and how it is sent. |
| `view` | The bench in 3D, with wgpu. |
| `app` | The window, on a desktop and in a browser, and the MCP server. |

[docs/architecture.md](docs/architecture.md) explains how they fit together.
[docs/privacy.md](docs/privacy.md) tells what a report of a fault has in it and
what it never has.

## Phase 0

- [x] Contracts, scheduler, nets and power
- [x] Conformance checks
- [x] An AVR engine in Rust that passes them
- [x] simavr, a separate process, behind the same trait
- [x] A contract for circuit solvers, and one in Rust for resistors, diodes,
      transistors and capacitors
- [x] ngspice, a C library, behind that contract
- [ ] Contracts 1.0

The contracts stay open to change until all three kinds of engine pass.

## Test it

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

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The exception is
`tools/simavr-bridge`, a separate program under the GPL-3.0-or-later because it
links simavr.

An Arduino sketch is compiled by arduino-cli (GPL-3.0), a separate program,
with the Arduino core for AVR (LGPL-2.1) and libraries, each with a license of
its own. None of them is in this repository: `tools/avr-tools/Dockerfile`
names them with their licenses, and fetches them when its image is made. A
firmware compiled from a sketch has their code in it.

The serial ports of a computer are reached by
[serialport](https://github.com/serialport/serialport-rs), under the MPL-2.0 and
used as it is published.

optiboot, the bootloader of an Uno, is under the GPL-2.0-or-later. It is not in
this repository, nor in anything built from it: the tests above fetch it, and
`crates/flash` was written from what it answers.
