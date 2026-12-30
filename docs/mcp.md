# Building with an assistant

`protobench mcp` speaks the Model Context Protocol on its standard input and
output, one JSON-RPC message a line, in its versions 2025-06-18, 2025-03-26
and 2024-11-05. It is the same program as the window, so what an assistant
builds and measures is what you see when you open the file.

```json
{ "mcpServers": { "protobench": { "command": "protobench", "args": ["mcp"] } } }
```

With Claude Code: `claude mcp add protobench -- protobench mcp`.

The window tells the same, with where the program is on your computer already
filled in and a button to copy it: the star in its title bar, **Build with
AI**.

## Installing

On Linux and macOS, in a terminal:

```sh
curl -fsSL https://github.com/3dneweraai/protobench/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/3dneweraai/protobench/releases/latest/download/install.ps1 | iex
```

Neither asks for a password. Each fetches the release for the computer,
checks it against the `SHA256SUMS` published with it, and puts `protobench`
in `~/.local/bin`, or in `%LOCALAPPDATA%\Programs\protobench`, which it adds
to the `PATH` of the person. Then it runs `protobench doctor --fix`, which
gets a compiler when there is none: see [Compiling](#compiling).

| To | Linux and macOS | Windows |
| --- | --- | --- |
| leave the compiler for later | `… \| sh -s -- --no-compiler` | `$env:PROTOBENCH_NO_COMPILER = '1'` |
| install one release, and not the newest | `PROTOBENCH_VERSION=v0.1.0` | `$env:PROTOBENCH_VERSION = 'v0.1.0'` |
| put the command in another folder | `PROTOBENCH_INSTALL_DIR=…` | `$env:PROTOBENCH_INSTALL_DIR = '…'` |

The checksum tells that what arrived is what was published, and not who
published it. To take it all away, remove the command, and the folder
`protobench doctor --fix` names when it gets a compiler.

There is a release for Linux on x86-64 with glibc 2.35 or newer, for Windows
on x86-64, and for macOS on Apple silicon and on Intel. Anywhere else, or to
build it yourself, with Rust:

```sh
cargo install --locked --git https://github.com/3dneweraai/protobench protobench
```

`protobench doctor` tells what an assistant needs and whether it is there:

```
protobench 0.1.0

Firmware: ready. Protobench's own avr-gcc, in /home/ada/.local/share/protobench/avr-gcc/bin, compiled a test program.
Window: ready. It is drawn by a graphics card (Vulkan).
GitHub: no account connected. The window asks for one when it opens, to keep your projects; an assistant needs none.

An assistant can build and test here. To give it the bench:
    claude mcp add protobench -- protobench mcp
```

It compiles a small program to know, and does not take the word of a file
being there. It ends in failure when firmware cannot be compiled, and only
then: a computer with nothing to draw the window with still builds and tests,
and gets no pictures.

## What it can do

Five tools, made to take few words and few turns.

| Tool | What it does |
| --- | --- |
| `parts` | Tells every kind of part, its legs and settings, the board's pins, and the examples. |
| `read` | Reads a project, or `example:<name>`, as `build` takes it, with its firmware's source and what is joined to what. |
| `build` | Writes a project: the parts, what is joined, and the firmware, as an Arduino sketch or in plain C. With no `parts`, the circuit stays and only what is given changes. |
| `run` | Runs it, or `example:<name>`, from power-on for a time, pressing buttons, turning knobs and typing to the serial port on the way, and tells what every part did. Can return a picture. |
| `show` | Opens the project in the window, once: the window follows the file. |

The window that `show` opens follows the project file. Each time `build`
writes it again, the bench changes to what it holds now, with its new program,
and what was there comes back with undo: the person watches the circuit being
made, and touches it at any point. The same goes for a file opened by hand
with `protobench my-project.json` and edited in an editor.

It goes the other way too. What the person changes by hand in the window, a
part moved, a value set, a wire taken away, is written to the same file a
second after the hand is off it, so the assistant finds it with `read` and
goes on from there. An example or another project opened in that window is
not the file's project, and is not written over it. With a GitHub
account connected, what is built this way is kept there like any project made
by hand, with the program and the C it was compiled from.

The program goes both ways as well. The files of the window show the
source beside the file, and what the person builds there is written as the
server writes it: `<name>.hex` and its source beside the project, which then
names that program. `read` gives the assistant the code as the person left
it.

`parts`, `read` and `run` change nothing and say so (`readOnlyHint`), so a
client can let them go without asking each time.

`build` asks only what a person would say: which parts, and which legs and
pins are one point.

```json
{
  "path": "/home/ada/night-light/night-light.json",
  "name": "Night light",
  "parts": [
    { "id": "R1", "kind": "light_sensor" },
    { "id": "R2", "kind": "resistor", "ohms": 10000 },
    { "id": "R3", "kind": "resistor", "ohms": 220 },
    { "id": "D1", "kind": "led", "color": "yellow" }
  ],
  "nets": [
    ["5V", "R1.1"],
    ["A0", "R1.2", "R2.1"],
    ["GND", "R2.2", "D1.-"],
    ["D9", "R3.1"],
    ["R3.2", "D1.+"]
  ],
  "code": "void setup() { pinMode(9, OUTPUT); }\nvoid loop() { ... }"
}
```

It finds a place for each part on the breadboard and lays the wires, power
along the rails. A part given with its `legs` stays where it is, and `wires`
given are kept, so a circuit made by hand is changed without being laid again.
`"layout": "loose"` leaves out the breadboard. Nothing is written when
something is wrong: an unknown leg, a setting its kind does not have, a part
with no room, a program that does not compile. The answer says what, and what
there is in its place.

`path` is the whole path of the file, and `~/` is the home folder; a path
that is not whole is taken from the folder the server was started in. The
examples are read and run, and not written over.

To change the firmware alone, leave `parts` out: the circuit in the file
stays as it is, each part and wire where it was, and `code` is compiled for
it. The same goes for `name`, `author` and `license`.

```json
{ "path": "/home/ada/night-light/night-light.json", "code": "..." }
```

Every `run` starts from power-on. Its `steps` are done in order, and each
does one thing:

| Step | What it does |
| --- | --- |
| `{"ms": 500}` | Runs for that long, and tells what happened meanwhile. |
| `{"press": "S1"}`, `{"release": "S1"}` | Holds a button down, or the knob of an encoder, and lets go of it. |
| `{"press": "KP1", "key": "5"}`, `{"release": "KP1", "key": "5"}` | Holds a key of a keypad down, and lets go of it. |
| `{"set": "R1", "turn": 0.8}` | Changes settings of a part: a knob, a sensor, a switch. |
| `{"type": "on"}` | Types a line to the serial port, ended by a line feed. |
| `{"until": 24}`, `{"step": "line"}`, `{"read": "count"}` | Looks inside the program: see [Finding out why](#finding-out-why). |

The last step is an `ms` step, which tells what the ones before it did, or one
that looks inside. All of them are checked before the first one runs. A call
runs 120 seconds of the circuit's time at most, all its steps together. It also
takes 40 seconds at most on the clock of whoever waits: a busy circuit that is
not done by then stops where it is, tells what it saw up to there, and says how
much was left.
With `"picture": true` the answer has a picture of the bench as it ends up,
a PNG of 960 by 600.

`run` answers with what a meter would read, averaged over each stretch:

```
At 0.300 s, after 300 ms:
  R1 potentiometer ohms=10000.0 turn=0.9: 500 µA, 4.50 V
  R2 resistor ohms=220.0: 7.72 mA, 1.70 V — pulsed too fast to see, on about 89% of the time, peak 8.71 mA
  D1 led color=white: 7.72 mA, 2.54 V — pulsed too fast to see, on about 89% of the time, peak 8.71 mA
  S1 button: 0 A, 5.00 V, not held
  pins now: D2 5.00 V, D9 4.78 V, A0 4.50 V
```

What blinks is told by how many times it came on, and what flickers faster
than an eye follows, as PWM does, by how much of the time it is on. With it
come what the board said on its serial port in that stretch, what a display
shows, the digit a seven-segment ends up with, the outputs of a shift
register, how often a DHT sensor answered and how often it was asked in a way
it does not answer to, the click the knob of an encoder is at, the keys of a
keypad that are held and the ones a scan reads, the color of each light of a
strip and the pulses it heard that were no bit, whether a buzzer sounds and
the note of a passive one, and
the board's own LED on D13 when it was on. A step `{"type": "on"}` types a line
to the board, as a serial monitor does.

A display of dots tells in each stretch how many of them are lit and where,
and at the end of the call it is drawn once, a `#` for each dot that is lit,
cut to the rows and columns that have any.

And `DANGER` for what would burn on a table: an LED with no resistor, a
pin asked for more than it gives, a short.

### Finding out why

When a program does not do what it should, a `run` stops it where it matters
and reads what it holds there:

| Step | What it does |
| --- | --- |
| `{"until": 24}` | Runs until it is about to do line 24 of its source, or the next line that does something. Also the name of a function, `"loop"`, or the address of an instruction, `"0x1a4"`. `"times": 3` is the third time it gets there, and `"ms": 5000` waits for longer than the usual second. |
| `{"step": "line"}` | Goes on to the next line, over what this one calls. `"into"` goes into the function it calls, `"out"` out of the one it is in, and `"instruction"` does one instruction. `"times"` does it again. |
| `{"read": ["count", "where.x", "hits[2]"]}` | Tells variables by name, with their types. Also a static one inside a function, `"twice::calls"`; a register, `"PORTB"`, `"TCNT1"`, `"r24"`, `"SP"`; and bytes, `"0x100:16"`, `"eeprom:0:8"`, `"flash:0:32"`. |

`read` takes whole groups too: `variables`, all those of the source;
`registers`; `stack`, with the most it ever held and whether it met the
variables; `pins`, by their Arduino names; `timers`, with the PWM they make in
Hz and percent; `peripherals`, the converter, the serial port and the
interrupts; and `program`, the instructions it is about to do.

```json
[{ "until": 16, "times": 3 }, { "read": ["count", "PORTB"] }, { "step": "line" }]
```

```
At 0.040009 s, stopped at line 16: line 16 in main()
  16: if (count == 5) {
At 0.040009 s, line 16 in main():
  count = 6 (uint8_t)
  PORTB = 0x00 (0b00000000)
At 0.040009 s, line 19 in main()
  19: _delay_ms(20);
```

A line that is never reached is told as that, with where the program is
instead, which is often the answer. The lines are those of the source `build`
was given, a sketch or plain C. Where the source is not beside the firmware, or
makes another program, the answer says so, and addresses, instructions,
registers and memory still work. A local variable the compiler keeps in a
register has no place to be read from: make it `volatile` and global for as
long as you look.

## Compiling

Firmware is an Arduino sketch or plain C, and `build` tells which by what the
code has. A sketch has `setup()` and `loop()` and no `main()`, or includes
`<Arduino.h>`. Anything else is C, with `int main(void)` and the registers of
the chip. The source is kept beside the project, `<name>.ino` for a sketch and
`<name>.c` for C, and goes to GitHub with it.

A sketch is compiled for the Uno by arduino-cli, as the Arduino IDE does it,
with the Arduino core for AVR. The server looks for it in this order:

1. the program named by `PROTOBENCH_ARDUINO_CLI`;
2. `arduino-cli` on the path, after `arduino-cli core install arduino:avr`
   and `arduino-cli lib install Servo "LiquidCrystal I2C"`;
3. Docker, with the image `protobench-avr-tools`, or the one named by
   `PROTOBENCH_AVR_IMAGE`. It runs with no network.

Plain C is compiled by avr-gcc, with avr-libc. The server looks for it in this
order:

1. the program named by `PROTOBENCH_AVR_GCC`;
2. `avr-gcc` on the path (`gcc-avr` and `avr-libc` on Debian and Ubuntu,
   `brew install osx-cross/avr/avr-gcc` on macOS);
3. the one `protobench doctor --fix` got, in Protobench's own folder;
4. Docker, with the same image.

On a computer with none of them, one command gets one, with nothing else to
install and no password:

```sh
protobench doctor --fix
```

It fetches avr-gcc 7.3.0 with avr-libc as Arduino builds them for its own
boards, about 40 MB from `downloads.arduino.cc`, and unpacks it, some 215 MB,
in `~/.local/share/protobench` (`~/Library/Application Support/protobench` on
macOS, `%LOCALAPPDATA%\protobench` on Windows). The file has to have the
SHA-256 that Arduino's index of packages gives for it, which is written in
the program: another file is thrown away, and nothing is installed. The
compiler is GPL software that Protobench runs and does not carry. Unpacking
it needs the `tar` of the system, and `bzip2` on Linux. On a Mac with Apple
silicon it runs with Rosetta, since Arduino builds it for Intel alone.

With Docker, `protobench doctor --fix --docker` makes the image instead, from
the Dockerfile that comes inside the program. From a checkout it is the same
as:

```sh
docker build -t protobench-avr-tools tools/avr-tools
```

The image has both, with the Arduino core already compiled: a sketch takes a
second or two. One made before sketches were accepted has no arduino-cli, and
`build` says to make it again.

With none of them, `build` still works for a circuit with firmware already
compiled, or with none: the chip then does nothing.

### What a sketch has

What the Arduino core gives: `pinMode`, `digitalWrite`, `digitalRead`,
`analogRead`, `analogWrite`, `delay`, `millis`, `micros`, `tone`, `pulseIn`,
`shiftOut`, `attachInterrupt`, `Serial`, `String`. And these libraries: `Wire`,
`SPI`, `EEPROM` and `SoftwareSerial`, which come with the core, `Servo`, and
`LiquidCrystal_I2C` for the display, which is at address 0x27.

What of the Arduino world is not there:

- Another board. There is the Uno, and its chip starts the sketch at once,
  with no bootloader before it.
- Another library. The image fetches none when a sketch asks for one, and
  `build` then says which ones there are. With an arduino-cli of your own, a
  sketch has the libraries installed in it; a part that is not on the bench is
  still not there to answer.
- What the chip does not simulate yet, which `parts` lists. A sketch that
  touches it stops the run, as plain C does, and the run says what it was: so
  does a library that needs it.
- `analogReference(EXTERNAL)` measures against nothing: the board has no AREF
  pin here, and every reading above 0 V is then 1023. `DEFAULT` and
  `INTERNAL`, 1.1 V, are there.
- Sending the program to a real board. `<name>.hex` is what avrdude takes.

Two things are as on a table, and may surprise. `Servo.write()` makes pulses
of 544 to 2400 µs, which turn the servo here from 4° to 171°:
`attach(pin, 500, 2500)` turns it all the way. And `tone()` pulses its pin
at the note asked for, which `run` tells as pulses, and not by its note; the
buzzer here beeps by itself while it has 5 V.

## Over HTTP

`protobench mcp --http 127.0.0.1:8787` gives the same tools at
`http://127.0.0.1:8787/mcp`, by the Streamable HTTP transport. With `--hosted`
it is for people it does not know: `path` is then the name of a project the
server keeps for the session, firmware is compiled shut in a container, and
`show` answers a link that opens the project in the page. All of it, with what
it defends against and what it does not, is in
[mcp-hosting.md](mcp-hosting.md).

## What it does not do

It does not ask the model anything, and it does not need a network: it is a
bench for an assistant, not an assistant. It writes only the files it is told
to: the project, and `<name>.ino` or `<name>.c` and `<name>.hex` beside it.
