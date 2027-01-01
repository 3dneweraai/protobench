<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/protobench-logo-dark.svg">
    <img src="assets/brand/protobench-logo.svg" alt="Protobench" width="360">
  </picture>
</h1>

**English** · [Português](README.pt-BR.md)

Prototype electronics with AI: it builds the circuit, writes the firmware and
tests everything in an emulator, in 3D, before any board exists. A native app in
Rust, running on your machine, and
[a page in a browser](https://protobench.3dneweraai.com/).

![A board and a breadboard on a desk, a red LED lit](docs/bench.png)

> **Status: early.** You can build a circuit by hand: drag parts from the list
> onto the breadboard, pull wires from hole to hole, and watch it run with every
> current measured. What you build is kept in a public repository on your
> GitHub, by itself. The window shows the program in C or as a sketch and
> builds what you change in it: on a desktop with avr-gcc or Docker, and in a
> browser with nothing installed. All of it runs on an emulated ATmega328P,
> or on the ATmega2560 of a Mega. An assistant
> builds, programs and tests a project through `protobench mcp`; there is no
> assistant inside the window yet.

## How accurate it is

It is compared, over and over, with the datasheet of the chip, with
[simavr](https://github.com/buserror/simavr) and with
[ngspice](https://ngspice.sourceforge.io).
[A page has the numbers](https://protobench.3dneweraai.com/accuracy/):
what was compared, how much of it came out the same, what differs and why, and
what is not simulated. They are written by a run, never by hand, and one command
makes them again on your computer: [docs/accuracy.md](docs/accuracy.md).

## Made with it

[![An Arduino Uno wired to a breadboard, a keypad, a strip of lights and a display that draws a melody](docs/maestro-2kb.webp)](https://github.com/3dneweraai/maestro-2kb)

**[Maestro 2KB](https://github.com/3dneweraai/maestro-2kb)** is an Arduino Uno
that composes music with a transformer, note by note, inside its 2 KB of
memory. [Run it in the browser](https://protobench.3dneweraai.com/?open=3dneweraai/maestro-2kb),
with no account and nothing to install. Its tests play it here and compare
every note with a reference in Python.

## Install it

On Linux and macOS, in a terminal:

```sh
curl -fsSL https://github.com/3dneweraai/protobench/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/3dneweraai/protobench/releases/latest/download/install.ps1 | iex
```

It asks for no password, checks what it fetched, and gets a compiler for firmware
when the computer has none. The same line updates it, and `protobench doctor`
tells what is there at any time. Nobody signed it yet, and the systems say so:
[docs/install.md](docs/install.md) tells what you may meet, what it runs on, how
to do it by hand, how to take it away and how to build it from here.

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
off.

In a browser, with WebGPU or WebGL 2: `scripts/web.sh` builds `web/`, ready to
be served as it is.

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
built and can touch it at any point: you both work on it at once. The star in
the title bar of the window, **Build with AI**, has all of this ready to copy.
[docs/mcp.md](docs/mcp.md) tells how you two share a project and what compiling
needs, [docs/tools](docs/tools/) has a page for each thing an assistant can ask
for, and [docs/mcp-hosting.md](docs/mcp-hosting.md) gives the same over HTTP,
also to people it does not know.

## Every project is open

A project made with Protobench names an open license, or it does not open. The
window asks for a GitHub account, and keeps each project of yours in a public
repository there, where anyone can open it by its address. A link opens it in
a browser for whoever has it, to look at and run, with no account and nothing
to install: [docs/open-projects.md](docs/open-projects.md). Each has
[a public page](docs/project-page.md) too, that tells what it takes. And
[the gallery](https://protobench.3dneweraai.com/gallery/) shows the ones whose
authors said yes to it: [docs/gallery.md](docs/gallery.md).

## What it does

Each thing Protobench does has a page in [docs](docs/). To begin with:

- [The parts](docs/parts.md) that are there, and all of them work.
- [The board](docs/boards.md) of a project: an Arduino Uno, a Nano or a Mega 2560.
- [The files and the code](docs/code.md), in C or as an Arduino sketch, written
  and built in the page too, [with nothing installed](docs/compiling-in-the-page.md).
- [What is wrong with a circuit](docs/problems.md), and what to do about it.
- [Instruments](docs/instruments.md): the oscilloscope, the serial monitor,
  [a logic analyzer](docs/analyzer.md) that reads eight protocols,
  [generators](docs/generator.md) of signals, and
  [a spectrum and a Bode plot](docs/spectrum.md).
- [Inside the chip](docs/inside.md), line by line or instruction by instruction.
- [On a real table](docs/build-it.md): led one step at a time, each part and each
  wire to its hole, from [what there is to buy](docs/shopping-list.md) on.
- [The kit in one click](docs/buy-the-kit.md): a store opens with the parts of
  the project in the cart, in the right quantities, where the store allows it.
- [On a real Uno, Nano or Mega](docs/real-board.md), by its USB cable.
- [A board of your own](docs/circuit-board.md) to order from a factory, with nobody
  drawing it, or [from KiCad](docs/kicad.md).
- [Try a project by itself](docs/scenarios.md), in the window, from a terminal
  or on GitHub.
- [Parts of your own](docs/your-own-parts.md), or anybody's, from a repository on
  GitHub.
- [Programs that run on real boards](docs/real-programs.md), by other people, run
  here with no change: how many, and which do not.
- [Ask for anything](docs/palette.md): one field, with Ctrl+K, for all the rest.

Protobench tells its makers nothing unless you say yes:
[docs/privacy.md](docs/privacy.md) says what a report of a fault has in it and
what it never has.

## Work on it

[docs/architecture.md](docs/architecture.md) explains the crates and how they
fit together, [docs/adding-a-feature.md](docs/adding-a-feature.md) how the
window gains something new, [docs/testing.md](docs/testing.md) how to test it,
and [docs/ci.md](docs/ci.md) what is checked of a change.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The exception is
`tools/simavr-bridge`, a separate program under the GPL-3.0-or-later because it
links simavr.

An Arduino sketch is compiled by arduino-cli (GPL-3.0), a separate program,
with the Arduino core for AVR (LGPL-2.1) and libraries, each with a license of
its own. None of them is in this repository: `tools/avr-tools/Dockerfile`
names them with their licenses, and fetches them when its image is made. A
firmware compiled from a sketch has their code in it. In a browser, both are
compiled by avr-gcc and binutils (GPL-3.0-or-later) built to WebAssembly, which
`tools/avr-web/Dockerfile` makes from their sources and names.

The serial ports of a computer are reached by
[serialport](https://github.com/serialport/serialport-rs), under the MPL-2.0 and
used as it is published.

optiboot, the bootloader of an Uno, is under the GPL-2.0-or-later. It is not in
this repository, nor in anything built from it:
[the tests](docs/testing.md) fetch it, and `crates/flash` was written from what
it answers.
