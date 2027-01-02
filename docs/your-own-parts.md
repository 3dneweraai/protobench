# Write your own parts

[Em português](your-own-parts.pt-BR.md)

A part that Protobench does not have can come from anybody. You write it in a
folder, keep it in a repository of yours on GitHub, and whoever types the name
of that repository has it on their bench. If the repository is private, only you
and those you give a key to do.

This page writes one from nothing: a touch sensor, the TTP223.

## Start

You need [Protobench on your computer](install.md), in a version after v0.1.0. In
a terminal:

```sh
protobench library new my-parts
protobench library try my-parts
```

The first makes a library that works, with the touch sensor in it. The second
opens the window with the sensor on a breadboard. Press the sensor, put the
finger on it in the panel, and the light of the board comes on.

The first time, the window asks for your GitHub, as it does to build anything.
The project of a trial stays on your computer: nothing of it is published.

What is in the folder:

| | |
| --- | --- |
| `library.json` | What the library is called, its license and which parts it has, in the order they are shown |
| `parts/touch_sensor/` | The part |
| `bench/` | Projects to try it in, with the [scenarios](scenarios.md) that prove it |

## What a part says

Everything about a part is in its folder. Change one of the files, and run
`protobench library try` again to see it.

`part.json` is what it is to the circuit. These are the legs of the sensor, in
the order they are in the row, and what a hand can do with it:

```json
"settings": [
  {"name": "touched", "rest": 0, "unit": "yes_or_no", "new": 0,
   "hand": {"name": ["A finger on it", "Um dedo em cima"],
            "ends": [["Nobody", "Ninguém"], ["A finger on it", "Um dedo em cima"]]}}
],
"legs": [
  {"name": "GND"},
  {"name": "IO", "pushes": true},
  {"name": "VCC"}
],
"branches": [
  {"between": ["VCC", "GND"], "how": "supply", "ohms": 1000000}
]
```

`pushes` says that the leg drives the wire, so the checker warns when a pin that
is an output is joined to it. `"pushes": {"ohms": 220}` says that it does so
through a resistor of its own, and an LED on it needs no other. `branches` is
what there is between two legs: here, what the chip takes from its supply. A
resistance can be a formula of the settings, as `"1e5 * pow(10, -2 * light)"`. A
sensor that only is a resistance needs no more than that, and no code.

Every text a person reads is in English and in Portuguese, always as a pair.

| File | |
| --- | --- |
| `part.json` | Legs, what is between them, how much it takes, how it stands |
| `drawing.json` | How it looks, in millimeters, from the middle of its legs |
| `symbol.json` | How it is drawn in a schematic, and what it is in KiCad: where nothing there is right, name it anything after `Protobench:`, and its symbol and footprint are made for it |
| `guide.json` | What is told of it: what it does, how, what it needs, how it is wired |
| `practice.ino` | The first sketch to try with it |

A footprint that is made has the two rows of a chip 7.62 mm apart, as they are
over the gap of a breadboard. Where the real part is wider, say how many holes:
`"stands": {"holes": "chip", "rows": 6, "placed": 0}`.

The quickest way to a new one is to copy the folder of a part that is like it:
[all of ours](https://github.com/3dneweraai/protobench-parts/tree/main/parts) are
in this form. Give the folder and the `id` the same new name, and add that name
to `library.json`.

## What it does in time

The TTP223 does not answer at once: it looks at the finger every few
milliseconds, and wants a few looks to agree. That takes memory and a clock, so
this part has code, in `code/src/lib.rs`:

```rust
fn wake(&mut self, bench: &mut Bench, at: Time) {
    bench.wake_at(at + EVERY);
    let is_touched = bench.setting(TOUCHED) > 0.5;
    if is_touched == self.is_on {
        self.other = 0;
        return;
    }
    self.other += 1;
    if self.other == LOOKS {
        (self.is_on, self.other) = (is_touched, 0);
        self.tell(bench);
    }
}
```

The bench wakes the part at the time it asked for. The part looks at what the
hand set, and pulls its leg to VCC or to GND. That is all it can reach: its own
legs and its own settings. It has no file, no network and no clock but the one of
the bench, so a run is the same every time.

To change the code you need [Rust](https://rustup.rs); `try`, `pack` and `check`
build it when it changed. Any language that makes WebAssembly will do: then you
put `code.wasm` in the folder of the part yourself. [The code of a
part](part-code.md) has all that the bench and the part say to each other.

Take the numbers from the datasheet of the part, and say where in the code they
are from. A part that answers faster than the real one makes a project that only
works in simulation.

## Prove it

In `bench/` there is a project with the sensor, and `bench/tests/touch.yaml` says
what has to happen:

```yaml
- set: U1
  touched: yes
- expect: { L: dark }
  for: 20 ms
- expect: { L: lit, pin 2: high }
  within: 100 ms
```

```sh
protobench library pack my-parts
protobench library check my-parts
```

`pack` writes `protobench.library`, the one file the library is loaded from.
`check` says whether it is fit for a version: the code starts, the file is made
of what is in the folders, every part is in some project of `bench/`, and every
scenario passes.

In a project of `bench/` the library is called `this/library`, for it may not
have a repository yet.

## Publish it

1. Put the folder in a repository on GitHub, with `protobench.library` in it.
2. Make a release, with a tag such as `v1.0.0`.

Whoever wants the parts opens "Libraries of parts" in Protobench and types
`owner/name`. Their project keeps the commit and the hash of the file, so a new
version of yours changes nothing in it until they ask for it. With no release,
the last commit is what they get.

To change a part: change it, `pack`, `check`, commit, and make another release.
Do not take a part or a setting out of a library that people use: a project that
has it does not go to the new version, and says which part is missing.

**In a private repository**, the library is yours alone. Protobench asks for a
key that reads that one repository and tells you how to make it. In a terminal
and in the GitHub Action, the key goes in `PROTOBENCH_LIBRARY_TOKEN`.

## To be on our list

There is no approval to publish a library. We keep a list, at the end of this
page, of those we looked at. To be on it:

- `protobench library check` passes, and the scenarios try what each part does
  and not only that it is there.
- Each part is one that can be bought, and its numbers are from its datasheet,
  which the README has the link to.
- The texts are right in both languages.
- The repository is public, has a license that lets anybody use it, and has a
  release.

Open [an issue](https://github.com/3dneweraai/protobench/issues) with its name.
Being on the list says it was looked at on that day, and nothing of the versions
after it.

| Library | |
| --- | --- |
| [3dneweraai/protobench-parts](https://github.com/3dneweraai/protobench-parts) | The ones that come with Protobench |
