# From the bench to a board, with KiCad

**Protobench can make the whole board by itself**: see
[a board of your own](circuit-board.md). This page is for whoever draws it.

A project that works on the bench can go on to [KiCad](https://www.kicad.org),
where a circuit becomes a board that a factory makes. *Export to KiCad* is in
the menu that saves the schematic, and in the palette (Ctrl+K). On a computer
it writes a folder among the downloads, and in a browser it gives a ZIP of it.
Nothing that is there is written over: the second one is `-2`. An assistant
gets the same files as text, from the tool
[`schematic`](tools/schematic.md). It is a project of KiCad 8 or later:

| File | What it is |
| --- | --- |
| `<name>.kicad_pro` | The project: the file to open |
| `<name>.kicad_sch` | The schematic, laid out as Protobench draws it |
| `<name>.net` | The same connections as a netlist, for other programs |
| `<name>-bom.csv` | What to buy for the board, from the same list as the [shopping list](shopping-list.md) |
| `fp-lib-table`, `protobench.pretty/` | The footprints of what KiCad has none for: the Arduino Uno as a shield stands on it, and some modules, when there is one in the project |
| `sym-lib-table`, `protobench.kicad_sym` | The symbols of the modules KiCad has none for, when there is one in the project |

Every part is a symbol of KiCad's own libraries, where it has one, with a
footprint, its value and the reference it has here: `R1` is still `R1`. The
name a person gave a part goes in a field called `Name`. A part that is neither
there nor among ours, such as most of those in a [library](your-own-parts.md) of
somebody, gets a symbol that is the one of the schematic here, and a footprint
with its holes where its legs go in a breadboard, or a row of pins when it stands
beside it. A wire that Protobench
tells by name is a label, and so is each pin of the Arduino.

## What is not exported

- The breadboard and the jumper wires: the tracks of the board take their place.
- The program. The board stands on a whole Arduino Uno or Mega, or has the whole
  Nano of the project on it, which runs the same one.
- What a part is set to on the bench, such as how far a knob is turned.

## What to do next in KiCad

1. Open `<name>.kicad_pro`, and then the schematic, and see that all is there.
2. Check that each footprint is the part you have: they are common ones, and a
   buzzer or a knob may have its legs elsewhere.
3. Open the board, and press F8, *Update PCB from Schematic*: every part comes
   with its connections.
4. Place the parts, draw the edge of the board and the tracks, and run the
   design rules check.
5. Plot the Gerber files, and send them to whoever makes the board.

KiCad 9 and later say that the file was made by an older version. Saving it
there is all it takes. The electrical rules check of KiCad 8 warns that the
symbol of an LED, a 2N2222, a thermistor or a servo is not the one in its
library: they were drawn again in KiCad 9, with the same pins. KiCad 10 says it
of a potentiometer, which it describes in other words.

## How it is known to work

The tests of `crates/schematic/src/kicad` read each file again and compare what
is joined, for every example, every part on the shelf and circuits thrown by
dice. KiCad 9 itself opens them in the whole of the [CI](ci.md), and KiCad 8, 9
and 10 every night (`scripts/kicad-check.sh`): what each says is joined has to
be what Protobench says, pin by pin, each footprint has to have a pad for every
pin, and the electrical rules check of the examples has to have nothing to say,
not even a warning, but for those of the five symbols above.

The ZIP is saved from the page by a real Chrome in every pull request
(`scripts/saves-test.mjs`), and opened by another program.

What is made for a part that has none is in `crates/schematic/src/kicad/made.rs`.
The tests take every part of ours as if it had none, and ask the same of it.

What a part is in KiCad is told by its `symbol.json`. The symbols
come from the libraries of KiCad, under
[their own license](../crates/schematic/src/kicad/README.md).
