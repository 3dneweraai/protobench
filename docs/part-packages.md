# Parts as packages

[Em português](part-packages.pt-BR.md)

A part is a folder that says everything about it, and a library is a repository
of such folders. Protobench comes with one,
`3dneweraai/protobench-parts`, and opens any other from the name of its
repository. This is how that is designed, and why.

**It is being built, and not all of it is in the program yet.** [The order](#the-order)
says what comes first, and [where it stands](#where-it-stands) what is in place.

## What a package has to say

Everything the program knows about a part today. A fact that the format cannot
say is a fault of the format, and the format is what changes.

| Fact | Where it is said |
| --- | --- |
| Name, short name, name on a wire, in English and Portuguese; with a value or a color in it | `guide.json`, `name`, `short` and `tag` |
| What it is, how it works, its numbers, what a hand can do; what it needs, goes with or stands in for | `guide.json` |
| Words it is found by, and the group it is in | `guide.json`, `search` and `shelf` |
| What it is called in a shop, by value; packs; what its cable ends in; how a leg is told from the others | `part.json`, `shopping` |
| Settings: range, value out of the box and at rest, unit, how it is written; whether a hand moves it while it runs, how far and in what words, or the values it is chosen from | `part.json`, `settings` |
| Legs: name, what each is for, its place on the KiCad symbol and footprint, which have to be joined, to the rest of the circuit or to each other | `part.json`, `legs` |
| What is between the legs: resistance, capacitor, diode, [transistor](#a-transistor), contact, by formulas of the settings; and the output of [an amplifier or a regulator](part-amplifiers.md), which goes by what is around it | `part.json`, `branches` and `inside` |
| The most it takes, how that is averaged, what happens to it past that, the most volts a module stands, and [the most heat](part-amplifiers.md#heat) | `part.json`, `limits` |
| What the checker, "why does it not work" and the wiring test need: which way conducts, which leg pushes, listens, answers, or is of a bus, and the deeds it is there to do | `part.json`, `legs`, `branches` and `deeds` |
| What it does in time | `code.wasm`, and what it hears and shows in `part.json`, `code` |
| What a scenario can see of it: light, color, text, dots, angle, speed, note, outputs | `part.json`, `shows` |
| What is read off it while it runs, in the window and by an assistant | `guide.json`, `now` and `reading` |
| How it looks, what moves, shines or is pressed | `drawing.json` |
| Its symbol, how big it is, which way it reads | `symbol.json` |
| How it stands: across the gap, on its own cable, which side is the front, in what order it is placed | `part.json`, `stands` |
| What the assembly guide warns of, by how it was placed | `part.json`, `assembly` |
| The first circuit to try, and its sketch | `guide.json`, `wiring`, and `practice.ino` |
| What an assistant is told of it | `guide.json`, `note` |
| Proof that it works | `tests/`, projects with [scenarios](scenarios.md) |

What belongs to no part stays in the program: the rules of the checker, the
solver, how a value is written, the search for a place on the breadboard, the
instruments. They ask a part for its properties and never for its name. A rule
about two parts is said by a role on each: a diode is "often there the other
way around", a motor's legs 1 and 2 are "a coil".

## Data, and only then code

`part.json`, `guide.json`, `drawing.json` and `symbol.json` are data. A number in them may be
a formula of the settings, such as `"1e5 * pow(10, -2 * light)"`, with a small
fixed set of functions, the same ones and in the same order on every computer.
There is no loop in a formula, nor anything that can fail to end. Resistors,
LEDs, buttons, potentiometers and sensors that are a resistance need nothing
else, and whoever writes one needs no compiler.

### A transistor

One of the two kinds, by what it says, and right after it the leg that opens it,
to the same emitter or source:

```json
{"between": ["C", "E"], "how": "channel", "transistor": {"saturation": 1e-14, "gain": 200, "reverse_gain": 3}},
{"between": ["B", "E"], "how": "diode"}
```

```json
{"between": ["D", "S"], "how": "channel", "transistor": {"threshold": 1.5, "ohms": 0.04, "at": 5}},
{"between": ["G", "S"], "how": "holds", "farads": 1e-9},
{"between": ["S", "D"], "how": "diode", "junction": {"saturation": 1e-12, "emission": 1, "ohms": 0.02}}
```

The first is an NPN. The second is a MOSFET of the N kind, by three numbers of its
datasheet: the voltage at which it begins to open, and its resistance, `ohms`,
with the gate `at` so many volts. In between it is the square law of textbooks, so
5 V on one that asks for 10 open it halfway, and it drops volts and heats up. Its
gate takes no current. `farads` is what has to be filled for it to open, and may
be left out: with it each edge of a pin is solved in some tens of steps, and a
gate that nothing holds stays for a while where it was. The diode every power MOSFET has
inside is a branch of its own. There is none of the P kind yet.

### A coil

A wire that is wound resists, and what goes through it does not change at once:

```json
{"between": [1, 2], "how": "resists", "ohms": 20, "henries": 0.01}
```

`ohms` is that of its wire, and at rest it is nothing else. Its current grows and
falls as in textbooks, by its `henries` over all the ohms around it. Cut all at
once, it pushes as many volts as it takes to go on: that is what the diode beside
a relay is for. A real one also lets a little through from turn to turn, and a
branch beside it of some tens of kΩ says so.

Code is for what has a memory or a clock: a display, a servo, a sensor that
answers a question. The code is one WebAssembly module, run by an interpreter
written in Rust, [wasmi](https://github.com/wasmi-labs/wasmi), which is the same
code in the page and on the desktop.

### What the code sees

The module imports nothing. A module that asks for anything is refused before
it runs, so there is no call by which it could reach a file, the network, a
clock or another part. It has one memory, and exports, besides it:

- `protobench_1`, which says where the block is by which both sides talk:
  settings, voltages, what each leg does, what it shows. The number is the
  version of the interface: a module for another is refused, by its name;
- what it wants to be called for, such as `fed`, `heard`, `take`, `wake`, `pass`.

Times are in picoseconds. A leg is pulled to another leg, by so many ohms, and
the bench tells the circuit only what changed. [The code of a part](part-code.md)
has all of it.

### What it hears

`hears` says, in data, what is worth a call. The bench listens, in Rust, and
calls the module with something whole:

| Ear | What it is called with |
| --- | --- |
| `level` | A leg went high or low, by thresholds in volts or as a share of the supply |
| `step` | The voltage between two legs moved by so much |
| `held` | Something began to hold a leg, or let go of it |
| `leaves` | A voltage went out of where the part said it is nothing to it |
| `volts` | Every change: the raw ear, for what the others cannot say |
| `i2c` | A byte of a talk at its address, and its start and end |
| `pulses` | All the pulses of a burst, once the wire rests |

Power that comes and goes is always told. A new protocol is a new ear, in the
program. Until there is one, a part can follow the wire edge by edge.

### The number of the interface, and what it promises

A module says by the name of one export, `protobench_1`, which interface it was
written for, and a file says its `format`. **Every number that was published
keeps working for good.** A library that nobody has touched for years runs as it
did.

- **What is new is added to the number there is**: an ear, an export, something
  to show, room after the end of the block. A module that does not use it does
  not change, and nothing about it does. One that asks for something a program
  does not have yet is refused before it runs, with the name of what it lacks and
  the advice to update.
- **A new number is only for what cannot be added**, when something that is there
  has to mean something else. The old number stays beside it, with its own way to
  the bench.
- What an instruction costs is part of the promise, for the limit is counted in
  them: a newer interpreter comes in only if it counts the same.

The tests hold it. They keep one packed library of each number, as the bytes that
were published and never built again, with a part that uses all there is and one
that stops at an exact instruction, and compare what each run gives with what was
written down when it was kept. An addition brings one more. A pull request that
changes one of those files is the one to refuse.

### Why this, in numbers

The same Rust, called directly as it is today, and as WebAssembly in wasmi. The
showcase is `3dneweraai/maestro-2kb`: a display, a strip of lights, a buzzer and
a keypad playing for 20 s. Every run gave the same 902,164 events. On a machine
with other work on it, the best of the runs, 2026-12-31:

| Times faster than real | Directly | Every edge into the module | With the ears |
| --- | --- | --- | --- |
| Showcase, desktop | 9.7 | 5.3 | 10.0 |
| Showcase, V8, the engine of Chrome | 6.8 | 1.8 | 5.2 |
| Display at 400 kHz, V8 | 6.2 | 1.6 | 4.2 |
| Strip, V8 | 85 | 34 | 81 |

- On the desktop the difference between the first and the last is less than that
  between two runs of the same one.
- **An edge at a time is too dear in a page**: 1.8 times real time on this
  machine is less than real time on a slower one. That is what the ears are for.
- The longest of the 1,200 pictures of the showcase in V8, but for one in a
  hundred, took 49 ms directly and 51 ms with the ears.
- Counting what each call spends costs nothing that could be measured, so it is
  always on.
- **On a slower computer it is still to be measured**: the page with the processor
  held back 4 and 6 times, on the showcase and on the display alone, in the CI. If
  it does not reach real time there, what gives is how many pictures a second are
  drawn, and then the speed of the run, which the window says. The result never
  gives.
- The interpreter adds 1.7 MB to the page, 350 KB as it travels.
- Two of our own engines did work nobody noticed while it was compiled: the
  display drew its 8,192 dots one by one after every 16 bytes, and the buzzer
  was told 1.5 million times of ripples it then ignored. Written with care, code
  in a package is fast enough; `protobench part check` will say what a part
  costs.

What was left aside:

- **wasmtime** is faster, but compiles to machine code, which a page does not
  let a program do. Two engines would be two behaviours to keep equal.
- **The browser's own WebAssembly** in the page: fast, but it cannot be stopped
  at an exact count, so a run could end differently there, and a part that
  never returns would freeze the window.
- **A scripting language**: slower than wasmi, and one more language, when the
  parts we have are in Rust and move almost as they are.

### When a part is dear

The raw ear is a way out, and it is slow: following every edge took the showcase
from 5.2 times real time to 1.8 in V8, in the table above. So a part that hears
it is told, from a count and not from a guess. How many times a part is called and
how many instructions it spends are the same on every computer, and
`protobench part check` says both, by ear, for each millisecond of its own tests.
It calls dear a part that is called more than 100 times in a millisecond, or
spends more than a tenth of the limit, and says which ear does it. While a
project runs slower than real, the window names the part that spends the most.

A new ear comes later as an addition: the program learns to hear the protocol,
and whoever wrote a part for the raw ear changes to it in a new version, or not:
the old one goes on as it was.

### Room for what comes next

But for the date and the time of a clock, none of this is built. It is here so that interface 1 has where to put it, and
each is an addition.

| What | How it goes in |
| --- | --- |
| SPI | An ear, `spi`: the part is chosen, a byte came with the level of the leg that tells a command from data, and the byte that goes back; it is let go. Bytes that need no answer come many at a time, as pulses do. |
| A color screen, 240 by 320, drawn fast | A picture in the part's own memory, 150 KiB of the 1 MiB, two bytes a dot. The block says where it is and how many times it changed, and the window reads it once for each picture it draws, never for each byte. |
| What lasts with no power, such as the time of a clock | Built: the memory of a part is not wiped when power goes, and the part wipes in `fed` what it forgets. It is part of the run and goes back in time with it. |
| The date | Built: a setting of the part with `"unit": "date"`, kept in the project, whole seconds since 2000 for who reads it in a formula or in code. The clock of the computer never enters, or a run would not be the same twice. |
| A memory card | Its image is a file of the project. The part asks the block for a sector by its number and is called when it is there; what it writes is kept by the run, and becomes a file only when somebody asks for it. |

### The same run every time

No clock, no chance and no thread reach the module. A result that is not a
number is always the same one. What a call spends is counted in instructions, so
a part that goes too far stops at the same point on every computer. Going back in
time keeps the whole memory of the module, so it asks nothing of whoever wrote
it.

## Limits

They are part of the format: the same everywhere, so that a project that runs
on one computer runs on the next.

| What | At most |
| --- | --- |
| Instructions of a part in each millisecond of the bench | 1,000,000 |
| Instructions at power-on | 10,000,000 |
| Memory of a part | 1 MiB |
| Module | 256 KiB |
| Legs | 40 |
| Parts in a library | 256 |
| Library, as one file | 8 MiB |

A part that goes over one stops the run, and the message says which part, of
which library, and what it did. It never takes the window down.

## A library

```text
library.json          name, license, what it is, the format it is in
parts/servo/          a folder for each part
protobench.library    all of it in one file, made by `protobench library pack`
```

`protobench.library` is what is loaded: one file, always the same bytes from the
same folders. One request gets it, one SHA-256 names it, and it cannot arrive
half done. `protobench library check` refuses one that does not match its folders.

### In a project

```json
"libraries": [
  {
    "from": "ada/thermocouples",
    "version": "v1.2.0",
    "commit": "9f2c…",
    "sha256": "41b7…"
  }
],
"parts": [{ "id": "U1", "kind": "ada/thermocouples:max6675", … }]
```

- **Ours keep the names they have**, `"kind": "servo"`, and a project that uses
  only them does not change by a byte.
- A file that names libraries is of `"format": 4`. A program from before there were
  any says it needs a newer one, and not that the file is broken.
- The commit and the hash are what count; the version is for people. A tag that
  was moved does not change a project. Going to a newer version is asked for,
  shows what changes, and can be undone.
- What was loaded is kept on the computer or in the browser, by its hash, and
  used from there with no network. Any copy with that hash is as good as the
  original. A project does not carry one yet: with the repository of a library
  gone, who never opened the project before has its blocks and not its parts.
- **When a library cannot be had**, the project still opens. Its parts are
  drawn as plain blocks with their legs and wires, the bench says which library
  is missing and why, and does not run: a run without a part would be another
  circuit. Saving loses nothing.

### Ours

`3dneweraai/protobench-parts` is built like any other, with no privilege in the
format. The program carries a copy, fixed by its hash, so neither the page nor
the desktop asks GitHub for anything to show our parts. A new version of it
comes in as a pull request that changes that copy, and every test runs on it.

## Trust

What a stranger's part **cannot** do is not up to anybody's review: it has no
way to read a file, reach the network, see another part or another session, or
run on without end. What it **can** do is be wrong, be slow within the limits,
or say something false. So:

- Before a library that is not ours is loaded for the first time, the window
  says whose it is, which version, how many parts it has and how many carry
  code, that nobody at Protobench checked it, and what it cannot reach. Opening
  a project that names one asks the same. The answer is kept on that computer,
  by the name of the library and the hash of its file: a project that names
  another file of the same library asks again, and a newer version that the
  person asked for does not.
- Its parts carry the name of their library wherever they are listed.
- Words are plain text with a length: no links and no formatting. Its shapes
  and pictures have a limit of points and of size.
- What it tells an assistant is passed on as a quotation, with the name of the
  library, and never as an instruction from Protobench: a part's note is the one
  place where a stranger could write to somebody's assistant.
- What people do is reported without the names of parts that are not ours.

### The hosted server

It accepts public libraries that a project names by commit and hash, in the same
sandbox, with a limit for the whole session as well: 16 parts with code and 4
libraries. It asks GitHub, `api.github.com` and where it serves files, and no other host, for a name that has to
look like `owner/name`, with a limit of size and of time. The choice is a switch,
`--libraries`, and it stays off until the tests that attack it pass. Ours only
would be simpler, but then a project that works in the window would not work for
the assistant, which is the kind of difference this project does not accept.

### Private libraries

The program fetches the file with the person's own GitHub sign-in and hands on
its bytes. The key never goes into a project, a library's code or the hosted
server, which refuses a private library and says why.

Whoever adds a private library gives **a key for this library only**. It lets
Protobench read that one repository. It cannot write to it, nor see any other.
The window opens the page of GitHub where it is made and says what to mark
there: only this repository, and *Contents: read-only*.

The sign-in that everybody has goes on asking only for `public_repo`. Signing in
again with more would be quicker, but GitHub does not separate reading from
writing there: Protobench could then change every private repository of that
person, only to read a library. So it is not offered.

The key is kept where the one of the sign-in is, on that computer or in that
browser, by the name of the library, and goes nowhere but to `api.github.com`.
Signing out of GitHub forgets every one of them, and the next time the library is
needed it is asked for again; what was already loaded stays, by its hash, until it
is removed. `protobench` on the command line and the GitHub Action take the key
from `PROTOBENCH_LIBRARY_TOKEN` and keep it nowhere.

## Boards

A folder in `library/boards` is a board, and its `board.json` says `"is":
"board"`. The Uno is one, and is loaded from there. A board has no code: the chip
stays in the program, for at 16 million instructions a second it cannot be
interpreted twice.

| What a board says | Where |
| --- | --- |
| Which chip it carries, by a name from a list the program has, and how fast its crystal goes | `chip`, `clock` |
| Its pins, header by header: the name a project has each by, what is printed beside it, the pin of the chip behind it, or what it feeds, and where it is | `headers` |
| How what is joined to it is fed: the voltage and what is between it and a pin | `supply` |
| The light soldered to it: which pin, which color, which resistor | `light` |
| How it is flashed and heard: the pins its USB chip is on | `usb` |
| Its size, and whether it is beside the breadboard or across its gap | `size`, `stands` |

**Which pins do PWM, serial, I²C, SPI or analog is not said by the board**: it
follows from the pin of the chip behind each one, and the program knows the chip.
Said twice, one day it would be said differently.

Still in the program and on its way to the folder: how a board is drawn, how the
program for it is compiled and sent (the name `arduino-cli` has for it and the
speed of its bootloader), and how else it can be fed. A board of a library that is
not ours is loaded as a part is, with the chips the program has.

## Where it stands

The folders of our parts are in a repository of their own,
[`protobench-parts`](https://github.com/3dneweraai/protobench-parts). Here there is
the file they pack to, [`library/protobench.library`](../library/), with the commit
and the hash it came by in `ours.json`; `library/update.sh` brings another version.
The crate `library` reads it. In each folder there:

- `part.json`: its settings and how a hand reaches each, its legs, what is
  between them and how much that takes, how it stands on the table, what it has
  to have to do its job, what the guide of assembly warns of, and how it is
  called in the shopping list. What shines comes first of what is between its
  legs. A module has its `supply` there, and its lights right after it: they
  shine on the bench, and the part is still no lamp for the checker.
- `guide.json` and `practice.ino`: everything that is told of it to whoever
  builds with it, how it is wired for its first sketch, that sketch, what is read
  off it while it runs, and which parts it goes with.
- `symbol.json`: how it is drawn in a schematic, and what it is in KiCad.
- `drawing.json`: what it looks like on the bench, with what is printed on it
  and what turns, shines or is pressed, and what it is from above on the pages of
  the guide.
- `code/`: what it does in time, in Rust, for the 19 that have a memory or a clock.

The checker, the wiring test, the assembly, the schematic, the bench and the
window ask a part what it has and never which one it is. What its code does goes
through the interpreter, which is in the crate `parts`, behind one trait, `Works`.
Still Rust in there, until each has a folder: the engines of the accelerometer,
the memory card, the color display and the infrared receiver.

## The order

1. **A part adds itself, inside the main repository.** Each part becomes a folder
   in this format, and the crates stop naming parts, one kind of fact at a time.
   The old answer and the new one are compared for every part before the old one
   goes.
2. **The library outside**: the repository, the packed file, the interpreter, and
   every part moved.
3. **Any repository**: in the window, in a project, on the command line, in the
   Action and for an assistant.
4. **For whoever writes one**: a template, a way to try a part on the bench before
   it is published, and what a library needs to be listed by us.
