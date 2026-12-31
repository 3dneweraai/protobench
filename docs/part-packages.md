# Parts as packages

[Em português](part-packages.pt-BR.md)

A part is a folder that says everything about it, and a library is a repository
of such folders. Protobench comes with one,
`3dneweraai/protobench-parts`, and opens any other from the name of its
repository. This is how that is designed, and why.

**It is a design, and little of it is in the program yet.** [The order](#the-order)
says what comes first, and [where it stands](#where-it-stands) what is in place.

## What a package has to say

Everything the program knows about a part today. A fact that the format cannot
say is a fault of the format, and the format is what changes.

| Fact | Where it is said |
| --- | --- |
| Name, short name, name on a wire, in English and Portuguese; with a value or a color in it | `part.json`, `names` |
| What it is, how it works, its numbers, what a hand can do; what it needs, goes with or stands in for | `part.json`, `guide` |
| Words it is found by, group and place in the list, usual values, picture | `part.json`, `shelf` |
| What it is called in a shop, by value; packs; what its cable ends in; how a leg is told from the others | `part.json`, `shopping` |
| Settings: range, value at rest, unit, how it is written; whether a hand moves it while it runs, by which control and how far; how it varies between two real ones | `part.json`, `settings` |
| Legs: name, what each is for, its place on the KiCad symbol and footprint, which have to be joined | `part.json`, `legs` |
| What is between the legs: resistance, capacitor, diode, transistor, contact, by formulas of the settings | `part.json`, `branches` |
| The most it takes, how that is averaged, and what happens to it past that | `part.json`, `limits` |
| What the checker, "why does it not work" and the wiring test need: which way conducts, which leg pushes, listens, answers, or is of a bus, and the deeds it is there to do | `part.json`, `legs`, `branches` and `deeds` |
| What it does in time | `behaviour.wasm`, and what it hears in `part.json`, `hears` |
| What it shows: light, colors, dots, characters, angle, speed, note, counters, state | `part.json`, `shows` |
| What is said of it while it runs, in the window, to an assistant and by a scenario | `part.json`, `says` |
| How it looks, what moves, shines or is pressed | `drawing.json` |
| Its symbol, how big it is, which way it reads | `symbol.json` |
| How it stands: across the gap, on its own cable, which side is the front, in what order it is placed | `part.json`, `stands` |
| What the assembly guide warns of, by how it was placed | `part.json`, `assembly` |
| The first circuit to try, and its sketch | `part.json`, `wiring`, and `practice.ino` |
| What an assistant is told of it | `part.json`, `note` |
| Proof that it works | `tests/`, projects with [scenarios](scenarios.md) |

What belongs to no part stays in the program: the rules of the checker, the
solver, how a value is written, the search for a place on the breadboard, the
instruments. They ask a part for its properties and never for its name. A rule
about two parts is said by a role on each: a diode is "often there the other
way around", a motor's legs 1 and 2 are "a coil".

## Data, and only then code

`part.json`, `drawing.json` and `symbol.json` are data. A number in them may be
a formula of the settings, such as `"1e5 * pow(10, -2 * light)"`, with a small
fixed set of functions, the same ones and in the same order on every computer.
There is no loop in a formula, nor anything that can fail to end. Resistors,
LEDs, buttons, potentiometers and sensors that are a resistance need nothing
else, and whoever writes one needs no compiler.

Code is for what has a memory or a clock: a display, a servo, a sensor that
answers a question. The code is one WebAssembly module, run by an interpreter
written in Rust, [wasmi](https://github.com/wasmi-labs/wasmi), which is the same
code in the page and on the desktop.

### What the code sees

The module imports nothing. A module that asks for anything is refused before
it runs, so there is no call by which it could reach a file, the network, a
clock or another part. It has one memory, and exports:

| Export | When it is called |
| --- | --- |
| `exchange() -> i32` | Once: where the block is by which both sides talk: settings, voltages, drives, what it shows. |
| `start()` | At power-on, and when the run starts over. |
| `heard(at, leg)` | What it asked to hear happened. |
| `wake(at)` | The moment it asked for came. |

`at` is in picoseconds. The last two answer when it next wants to be woken. It
writes what each leg does into the block, and the bench tells the circuit only
what changed.

### What it hears

`hears` says, in data, what is worth a call. The bench listens, in Rust, and
calls the module with something whole:

| Ear | What it is called with |
| --- | --- |
| `level` | A leg went high or low, by thresholds in volts or as a share of the supply |
| `step` | The voltage between two legs moved by so much |
| `volts` | Every change: the raw ear, for what the others cannot say |
| `i2c` | A byte of a talk at its address, and its start and end |
| `pulses` | All the pulses of a burst, once the wire rests |
| `supply` | Power came or went |

A new protocol is a new ear, in the program. Until there is one, a part can
follow the wire edge by edge.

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
half done. The CI that comes with the template refuses one that does not match
its folders.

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
- The commit and the hash are what count; the version is for people. A tag that
  was moved does not change a project. Going to a newer version is asked for,
  shows what changes, and can be undone.
- What was loaded is kept on the computer or in the browser, by its hash, and
  used from there with no network. Any copy with that hash is as good as the
  original, so a project's own folder may carry it, in `libraries/`, and
  publishing a project puts it there when the library is public.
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
  a project that names one asks the same.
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
libraries. It asks `api.github.com` and no other host, for a name that has to
look like `owner/name`, with a limit of size and of time. The choice is a switch,
`--libraries`, and it stays off until the tests that attack it pass. Ours only
would be simpler, but then a project that works in the window would not work for
the assistant, which is the kind of difference this project does not accept.

### Private libraries

The program fetches the file with the person's own GitHub sign-in and hands on
its bytes. The key never goes into a project, a library's code or the hosted
server, which refuses a private library and says why.

GitHub's sign-in does not separate reading from writing private repositories,
and Protobench asks today only for `public_repo`. It will go on doing so. Whoever
adds a private library chooses then: to sign in again allowing private
repositories, or to paste a key that only reads that one repository, which is
what we recommend. `protobench` on the command line and the GitHub Action take
that key from `PROTOBENCH_LIBRARY_TOKEN`.

## Boards, later

A package says `"is": "part"`. One that says `"is": "board"` will have what a
board adds: the names of its pins and where they are, what is already soldered
to them, its limits, and which chip it carries, by a name from a list the program
has. The chip itself stays in the program: at 16 million instructions a second it
cannot be interpreted twice. Nothing of this is built, and nothing above is in
its way.

## Where it stands

The folders of our parts are in [`library/parts`](../library/parts/), inside the
main repository, and the crate `library` reads them. A `part.json` has the legs of
a part and which of them push, what is between them, the current it takes, and
how it stands on the table; what it has to have to do its job, what is said of it
where that is its own, what the guide of assembly warns of, and how it is called
in the shopping list. A `symbol.json` is how it is drawn in a schematic and what
it is in KiCad. A `drawing.json` is what it looks like on the bench, with what is
printed on it and what turns, shines or is pressed, and what it is from above on
the pages of the guide.

What a part does, which is its circuit and its code, is still in the crates
`project` and `parts`, and so is what the window has of its own for each part.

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
