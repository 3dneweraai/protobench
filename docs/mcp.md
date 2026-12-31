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
Sketches: ready, by arduino-cli in a container of the image protobench-avr-tools. Its libraries, by what a sketch includes: Adafruit_GFX.h, Adafruit_NeoPixel.h, Adafruit_Sensor.h, Adafruit_SSD1306.h, DHT.h, EEPROM.h, Encoder.h, FastLED.h, Keypad.h, LiquidCrystal.h, LiquidCrystal_I2C.h, NewPing.h, Servo.h, SoftwareSerial.h, SPI.h, U8g2lib.h, Wire.h
Window: ready. It is drawn by a graphics card (Vulkan).
GitHub: no account connected. The window asks for one when it opens, to keep your projects; an assistant needs none.

An assistant can build and test here. To give it the bench:
    claude mcp add protobench -- protobench mcp
```

It compiles a small program to know, and does not take the word of a file
being there. It asks arduino-cli which libraries it has, and says how to get
the ones that are missing. It ends in failure when firmware cannot be
compiled, and only then: a computer with nothing to draw the window with still
builds and tests, and gets no pictures.

## What it can do

The tools are made to take few words and few turns.

| Tool | What it does |
| --- | --- |
| `parts` | Tells every kind of part, its legs and settings, the board's pins, and the examples. |
| `read` | Reads a project, or `example:<name>`, as `build` takes it, with its firmware's source and what is joined to what. |
| `build` | Writes a project: the parts, what is joined, and the firmware, as an Arduino sketch or in plain C. With no `parts`, the circuit stays and only what is given changes. |
| `duplicate` | Puts a copy of some parts beside them, with their values and the wires among them, and tells what each copy is called. All else stays as it is. |
| `check` | Tells everything that is wrong with the circuit, as data: what, why, what to do, and where. Also of `example:<name>`. |
| `why` | Tells why a part of a project, or of `example:<name>`, does not do what was expected of it: each thing it needs, what was measured there, and the first that is missing. |
| `fix` | Cures one of those by its `id`, where a change is certain to: turns a part around, or puts in the resistor that is missing. |
| `run` | Runs it, or `example:<name>`, from power-on, or from where the last run ended, for a time, pressing buttons, turning knobs and typing to the serial port on the way, and tells what every part did. Can watch points and buses as a scope does, and return a picture. |
| `test` | Tries the [scenarios](scenarios.md) beside a project, or one that is given, on `example:<name>` too, and tells which passed and why the others did not. |
| `show` | Opens the project in the window, once: the window follows the file. |
| `shopping` | Tells what to buy to make the project, or `example:<name>`, on a real table, and how to wire it by hand: the two tables of [the shopping list](shopping-list.md), as data. |
| `schematic` | Tells the netlist of a project, or `example:<name>`, as JSON, and draws its schematic as an SVG. With `"svg": false`, the netlist alone. With `"format": "kicad"`, the files of [a project of KiCad](kicad.md) as text, in place of the SVG. |
| `ports` | Tells which boards are plugged into the computer, and opens none. |
| `send` | Puts the program of a project on the real Uno at a port, and reads it back. |
| `hear` | Starts the real board at a port over and tells what it prints, for 30 seconds at most. Can type a line to it. |
| `selftest` | Feels what is wired to the real Uno at a port, and tells what is not as the project says: [the wiring test](wiring-test.md). |
| `compare` | Runs the program on the real Uno at a port and on the simulated one, and tells where they part and what most likely makes them: [the comparison](real-and-simulated.md). |
| `report` | Writes down a fault of Protobench, with what the assistant saw, the version, the system and what broke. It sends nothing: it answers the text and a link that opens an issue with it, for the person to read and to post or not. |
| `history` | Lists the versions of a project kept on this computer, each with what changed in it, or tells what changed from one to another or to now, with the lines of the program. |
| `restore` | Puts the circuit and the program back as they were in a version. |

A version is kept before and after each change that a tool makes to a project,
such as a `build` or a `fix`, so what the person did in between is one too, and
a change that made it worse can be undone. [How a circuit is put in
order](arrange.md#for-an-assistant) tells of the tool that moves the parts and
lays the wires again. They are the versions the window shows under **History**, and either
side can go back on what the other did. `restore` keeps how the project is first, and going back is a new
version: nothing is lost by it. The name of the project, its license, who made
it and its repository stay as they are. The versions a project has on GitHub are
seen in the window only.

[The logic analyzer](analyzer.md#capture) tells of the one that records the lines and
reads what is said on them, [the generators](generator.md#drive) of the one that
puts a signal on a point, and [the spectrum](spectrum.md#spectrum) of the two that
tell what a signal is made of and what a filter does to it.

The window that `show` opens follows the project file. Each time `build`
writes it again, the bench changes within about a second to what it holds now,
with its new program: the person watches the circuit being made, and touches
it at any point. The camera stays, and so do what is selected, what is in hand,
the panels that are open and the code being written. The same goes for a file
opened by hand with `protobench my-project.json` and edited in an editor.

It goes the other way too. What the person changes by hand in the window, a
part moved, a value set, a wire taken away, is written to the same file less
than a second after the hand is off it, so the assistant finds it with `read`
and goes on from there. See [Both at once](#both-at-once). An example or another project opened in that window is
not the file's project, and is not written over it. With a GitHub
account connected, what is built this way is kept there like any project made
by hand, with the program and the source it was compiled from.

The program goes both ways as well. The files of the window show the
source beside the file, and what the person builds there is written as the
server writes it: `<name>.hex` and its source beside the project, which then
names that program. `read` gives the assistant the code as the person left
it.

### Both at once

The person and the assistant work on one project at the same time, and neither
waits for the other.

**Who is there.** While an assistant is connected, the window says so beside
its title: a green light, the name the assistant gave itself when it connected,
what it is doing now, and for how long it has been quiet. It goes away when the
assistant does, however its server ended. A hollow light is an assistant that is
connected and is on another project, or on none; a click offers to go to its
project. Each server tells this in small files in Protobench's own folder,
`~/.local/share/protobench/live` on Linux, and nothing of it leaves the
computer. A server over HTTP is not told when an assistant leaves: there, one is
taken for gone after ten minutes with no call. A `--hosted` server tells
nothing, and a page in a browser shows nothing of this.

**What it did.** Under the name, the last things it did show for some seconds:
parts it added, changed or took away, wires, a new program, a run, a build that
was refused. A click shows more of them, each with its time. On the bench, the
parts and the wires it changed are outlined in green for six seconds.

**Who wins.** Changes to different things all stay, whoever made them. Of the
same thing, a value of a part, its place, a wire, the last change stays. A part
that both call `D2` is two parts, and the person's gets another name. When both
want a hole, it is the last one's: a wire of the other goes to a hole beside it
that is the same point, a part goes back to where it was, and one that was new
is dropped, which the window or the answer says.

A `build` tells the whole circuit, as the assistant knows it. So the server
remembers what the assistant last read or told of each project, and puts what
the person did since in what it builds: a part the person added, moved, set or
took away stays so, unless the assistant changed that very part. The answer says
what was kept. It goes on being kept until the assistant calls `read`: from then
on it knows, and a part it leaves out is a part it takes away. A `run` also says
when the person changed the circuit since. The code goes the same way: `code`
told again as it was before the person built another does not replace theirs.
A server that just started knows nothing yet, and a `build` with `parts` over a
project it did not read replaces the circuit.

**What it is called, and what is locked.** A part has an `id`, and may have a
`name` of the person's own, 40 letters at most, which is what the window shows
first. It may also be `locked`: then it stays where it is. `read` tells both,
and `build` takes both with each part. Left out, they stay as they are in the
file, so a circuit told again loses no name and opens no lock; `"name": ""`
takes a name away. Nets and wires still go by the `id`.

**Notes.** A person leaves notes on the bench, with an arrow to a pin or a hole
when they are about it, and on the parts. `read` tells them, the ones of the
bench in `notes` and the others with their part, and `build` writes them the
same way. Left out, they stay; `[]` takes them away. What a person wrote after
the assistant last read the project stays too, when the same is told again.

A `build` that moves a locked part, takes it away or puts something in its
holes is refused, writes nothing and says which part it is. Told with no
`legs`, a locked part stays where it is, and its settings can change. To move
it, the assistant tells it with `"locked": false`; to take it away, it does
that in one `build` and leaves the part out of the next. The answer asks it to
do so only if the person wants it.

**Undo.** Undo and redo in the window are of what the person did there. What an
assistant did stays through them. To take that back, open the panel with the name
of the assistant: **Take back its last change** does it, one change at a time,
and keeps what was done since; undo brings it again. When a file is changed by
anything that is not an assistant connected by MCP, such as an editor, undo
brings back what was on the bench before.

`parts`, `read`, `check`, `run` and `test` change nothing and say so (`readOnlyHint`), so a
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
`"layout": "loose"` leaves out the breadboard.

A part can be asked for on a side of its own with `quarters`, how many quarters
of a turn it is from the way it comes, against the clock as seen from above: 0
shows its front to who opens the bench, 2 its back. In the breadboard, without
`legs`, 0 has its second leg to the right of the first, 1 behind it, across the
gap, 2 to the left and 3 in front; what has its legs in a row, or on both sides
of the gap, has only two ways there, and 1 is as 0 and 3 as 2. With `legs`,
they say which way it is, and `quarters` counts only for what stands on the
desk by a cable, such as a display, or lies there with its legs loose.

When neither is given, Protobench chooses as it does under a hand: what has a
front shows it to the bench as it opens, and among sides that are as good, the
one that covers less of the rest. Which leg goes where is what `nets` say, and
no side changes it. `read` tells the `legs` and the `quarters` of what was laid.

Nothing is written when something is wrong: an unknown leg, a setting its kind
does not have or that is out of its range, a net of one end, a part with no
room, a program that does not compile or that is empty. The answer says what,
and what there is in its place.

`path` is the whole path of the file, and `~/` is the home folder; a path
that is not whole is taken from the folder the server was started in. It ends
in `.json`, or in nothing, which means the same; any other ending is refused.
The examples are read and run, and not written over.

What a person has there is not lost. A `.json` that is no Protobench project
is never replaced. A `.hex`, `.c` or `.ino` of the same name that the project
there did not make is kept beside it, as `<name>.before.ino`, and the answer
says so. Each file is written whole or not at all.

To change the firmware alone, leave `parts` out: the circuit in the file
stays as it is, each part and wire where it was, and `code` is compiled for
it. The same goes for `name`, `author` and `license`. And with `code` left
out, the project keeps the firmware it names, whatever that is called. When
that file is not there, the answer says so. A key of the file that `build` is
not told of stays: its name, its license, the repository it is kept in.

```json
{ "path": "/home/ada/night-light/night-light.json", "code": "..." }
```

A `run` starts from power-on, unless it says to go on. Its `steps` are done in
order, and each does one thing:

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

Another `run` with `"continue": true` goes on from there: with the time, the
knobs and the memory of the chip as they were left. So it reaches what comes
after the 40 seconds, and after the 120 of one call. Only the last run is kept,
of one project and until the server ends, and it is dropped when the project or
its firmware changes: to go on is then refused, and not started over in silence.

With `"picture": true` the answer has a picture of the bench as it ends up,
a PNG of 960 by 600.

`watch` puts an instrument on points of the circuit, eight at most, and each
stretch then says how they moved:

| `watch` has | What is told |
| --- | --- |
| `"D9"`, `"R1.1"`, `"c10"` | A pin, a leg or a hole: how many edges, the frequency, the duty, the shortest and the longest pulse, high and low, and between which voltages. |
| `{"uart": "D1", "baud": 9600}` | The text or the bytes of a serial line. With no `baud` it is the one the chip is set to, on D0 and D1, or is found. |
| `{"i2c": ["A4", "A5"]}` | Each talk on SDA and SCL: `S 0x27 W 3C 38 P` is a start, the address, writing, two bytes and the stop. `NAK` is what nobody answered, `Sr` a start again. |
| `{"spi": ["D13", "D11"], "select": "D10", "mode": 0}` | The bytes on the clock and one or two lines of data. `"first": "lsb"` when the lowest bit goes first. |

```
  watched D9: 1000 edges, 1.000 kHz, high 10.0% of the time, high pulses 100 µs, low pulses 900 µs, 737 µV to 4.99 V
  watched D1 as UART at 9600 baud: "The light is on.\n"
```

It counts every edge in simulated time, to the cycle of the chip, however fast
it is. What a bus said is cut at 700 characters a stretch, with how much more
there was; a shorter `ms` step tells more of it.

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

And a line of `DANGER` for each thing that would burn on a table, with what to
do about it: an LED with no resistor, two outputs on one row, a motor fed by a
pin, a pin, the chip or a part asked for more than it takes, an electrolytic
capacitor the wrong way around, a short. `build` tells the ones that show in the
wiring alone, before anything runs.

A line of `HOT` goes with it for each thing that warmed for that in the stretch,
at the hottest it was: `HOT: D1 glares, 38% of the way to a real one being lost`.
A pin or a wire only says that it glows. The part goes on working here.

### Looking for problems

`check` answers what the button for problems of the window lists, as data. It
looks at the wiring, runs three seconds of the program with nobody touching
anything, and tells what is wrong, the worst first:

```json
{
  "problems": [
    {
      "id": "no-resistor:D1",
      "severity": "breaks",
      "what": "...",
      "why": "...",
      "cure": "...",
      "parts": ["D1"],
      "wires": [],
      "at": ["D9"],
      "fix": "Add a 220 Ω resistor"
    }
  ],
  "ran_ms": 3100,
  "stopped": null
}
```

`severity` is `breaks` for what damages something on a real table, `fails` for
what does not work, and `note` for what is worth knowing and may be meant. The
`id` stays the same for as long as that is wrong. `stopped` says why, when the
program could not go on.

`fix` is there when a change surely cures it, and the tool of that name, given
the `id`, does it. Before it is offered, each change is tried on a copy of the
project and looked at again: what was wrong has to be gone, and nothing else may
have gone wrong. It turns an LED, a diode or an electrolytic capacitor around,
puts 220 Ω in line with an LED, and 10 kΩ from the pin of a button to 5V or to
GND. The window offers the same ones, as a button in its list. Where it is not
certain, such as with no room on the breadboard or with a part that is locked,
`fix` is `null` and the `cure` is only told.

A `fix` writes only the project, and what the person did stays. If they change
it while it is being looked at, nothing is written, and the answer asks to look
again.

### Why a part does not work

`why` takes a `part`, and what is `expected` of it: `lights`, `blinks`,
`sounds`, `turns`, `pulls`, `shows`, `is-heard`, `lets-through`, `charges` or
`outputs`. With no `expected`, it is what such a part is for where it is. `when`
names the button or the sensor that should make it happen.

```json
{ "path": "~/bench/lamp.json", "part": "D1", "expected": "blinks" }
```

The answer has `works`, and `steps`, in the order in which one leads to the next:

- `state` is `passed`, `broken`, or `untried` when nobody pressed or changed what
  would tell. The steps end at the first that did not pass.
- `what` was looked at, in words, and `check`, the same in one that does not
  change. `measured` is what proves it: a voltage, a current, a bit the program
  wrote. `parts` and `at` are where.
- `cure` is what to do, and `fix`, when a change is certain to cure it, has the
  `id` that the tool `fix` takes.

What it says of the program is what the chip did, and not what its text says.
The circuit runs for some three seconds from power-on, and a button that matters
is pressed twice meanwhile. `steps`, as in `run`, says what is done instead; the
last ten seconds count.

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

What `watch` asks for is told of the way there too, and a run with
`"continue": true` goes on from the line the last one stopped at.

A line that is never reached is told as that, with where the program is
instead, which is often the answer. The lines are those of the source `build`
was given, a sketch or plain C. Where the source is not beside the firmware, or
makes another program, the answer says so, and addresses, instructions,
registers and memory still work. A local variable the compiler keeps in a
register has no place to be read from: make it `volatile` and global for as
long as you look.

### On a real Uno

`ports`, `send` and `hear` reach an Arduino Uno on the desk:

```json
{ "path": "~/bench/lamp.json", "port": "/dev/ttyACM0" }
```

```
Sent 924 bytes to the ATmega328P on /dev/ttyACM0, and read all of them back
equal. The board is running the program.
```

`selftest` and `compare` take the same two, and `compare` for how long, `ms`:

```
The board is not wired as the project says.
1. D1 is the wrong way round: its long leg goes in d12.
```

Both put a program of ours on the board for some seconds, or yours with a few
instructions behind it, and leave the program of the project there.

All of them take the name of a port, one that `ports` lists, and no other
is ever opened: opening the port of an Uno starts its program over, and what
else may be plugged in is not known. The assistant is told to do these only
when the person asks. A client that asks before a tool changes something asks
before each. When a port does not open, the answer says what the person can
do, such as the command that lets a Linux account use it. While the serial
monitor of the window hears a board, the port is its own.

A program that ran on the bench can still fail on the desk, for the wiring there
is the person's: `selftest` tells where it is not as the project says. No server
given to strangers with `--hosted` has these tools.

## Compiling

Firmware is an Arduino sketch or plain C, and `build` tells which by what the
code has. A sketch has `setup()` and `loop()` and no `main()`, or includes
`<Arduino.h>`. Anything else is C, with `int main(void)` and the registers of
the chip. The source is kept beside the project, `<name>.ino` for a sketch and
`<name>.c` for C, and goes to GitHub with it.

A sketch is compiled for the Uno by arduino-cli, as the Arduino IDE does it,
with the Arduino core for AVR. The server looks for it in this order:

1. the program named by `PROTOBENCH_ARDUINO_CLI`;
2. `arduino-cli` on the path, after `arduino-cli core install arduino:avr`.
   `protobench doctor` tells the `arduino-cli lib install` that gives it the
   libraries below;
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

The image has both, with the libraries below, and takes some 1.7 GB. The
Arduino core and the largest libraries are already compiled in it: a sketch
takes a second or two, and one with U8g2 four or five. One made before
sketches were accepted has no arduino-cli, and one made before the libraries
lacks most of them: `build` and `protobench doctor` say to make it again.

With none of them, `build` still works for a circuit with firmware already
compiled, or with none: the chip then does nothing.

### What a sketch has

What the Arduino core gives: `pinMode`, `digitalWrite`, `digitalRead`,
`analogRead`, `analogWrite`, `delay`, `millis`, `micros`, `tone`, `pulseIn`,
`shiftOut`, `attachInterrupt`, `Serial`, `String`. And these libraries, each
with the part it drives:

| Library | `#include` | For | On the bench |
| --- | --- | --- | --- |
| Servo | `Servo.h` | `servo` | `attach(9, 500, 2500)` turns it all the way |
| LiquidCrystal I2C | `LiquidCrystal_I2C.h` | `lcd` | `lcd(0x27, 16, 2)` |
| Adafruit SSD1306, with Adafruit GFX | `Adafruit_SSD1306.h` | `oled` | address 0x3C; it keeps the picture in 1024 of the 2048 bytes of memory |
| U8g2 | `U8g2lib.h` | `oled` | `U8G2_SSD1306_128X64_NONAME_1_HW_I2C` keeps an eighth of it |
| Adafruit NeoPixel | `Adafruit_NeoPixel.h` | `ws2812` | `NEO_GRB + NEO_KHZ800` |
| FastLED | `FastLED.h` | `ws2812` | `addLeds<WS2812B, 6, GRB>` |
| DHT sensor library, with Adafruit Unified Sensor | `DHT.h` | `dht11`, `dht22` | the first reading a second after power |
| NewPing | `NewPing.h` | `distance_sensor` | `pulseIn()` does it too |
| Encoder | `Encoder.h` | `encoder` | it counts four for each click |
| Keypad | `Keypad.h` | `keypad` | |
| LiquidCrystal | `LiquidCrystal.h` | | the display with no I²C on its back, which is not on the bench |
| SPI | `SPI.h` | `shift_register` | |
| Wire, EEPROM, SoftwareSerial | `Wire.h`, `EEPROM.h`, `SoftwareSerial.h` | | |

`examples/sketches` has one for each part, on the circuit of an example, and
`read` answers them with the example. Each of them is compiled and run by a
test, which looks at what the part saw or showed.

Which libraries there are, at which version and with which license, is written
in one place, `tools/avr-tools/Dockerfile`. A new one is a line there, and the
program knows it from that.

What of the Arduino world is not there:

- Another board. There is the Uno, and its chip starts the sketch at once,
  with no bootloader before it.
- Another library. The image fetches none when a sketch asks for one, and
  `build` then names it and says which ones there are. With an arduino-cli of
  your own, a sketch has the libraries installed in it; a part that is not on
  the bench is still not there to answer.
- What the chip does not simulate yet, which `parts` lists. A sketch that
  touches it stops the run, as plain C does, and the run says what it was: so
  does a library that needs it.
- `analogReference(EXTERNAL)` measures against nothing: the board has no AREF
  pin here, and every reading above 0 V is then 1023. `DEFAULT` and
  `INTERNAL`, 1.1 V, are there.
- More than the chip has: 32256 bytes of flash and 2048 of memory. `build`
  refuses what is larger, and says which of the two it is.

Two things are as on a table, and may surprise. `Servo.write()` makes pulses
of 544 to 2400 µs, which turn the servo here from 4° to 171°:
`attach(pin, 500, 2500)` turns it all the way. And there are two buzzers, as
in a kit: `passive_buzzer` plays the note `tone()` gives it, which `run` tells
in Hz, and `buzzer` beeps by itself while it has 5 V, always the same.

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
to: the project, and `<name>.ino` or `<name>.c` and `<name>.hex` beside it, and
renames what was in the way of those to `<name>.before.*`. Beside those, it says
that it is there in Protobench's own folder, as [Both at once](#both-at-once)
tells.
