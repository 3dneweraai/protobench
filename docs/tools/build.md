# `build`

Writes a project: the parts, what is joined, and the firmware, as an Arduino
sketch or in plain C. With no `parts`, the circuit stays and only what is given
changes.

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
`"layout": "loose"` leaves out the breadboard, but for a Nano, which needs it.

`"board": "nano"` puts it on an Arduino Nano, which stands on the breadboard,
across the gap, with each of its pins in a column. Pins are named as on the
Uno, and what goes to one is wired to a hole of its column that is free. Left
out, the board is the one the project has, or an Uno.

`"board": "mega"` puts it on an Arduino Mega 2560, beside the breadboard, with
pins D0 to D53 and A0 to A15. Its I²C is on D20 and D21 and its SPI on D50 to D53.
It has another chip: a circuit that goes to it, or comes from it, needs its `code`
in the same call, to be compiled for that one.

With a `board` and no
`parts`, the circuit in the file goes to that board as it is joined: every
part is placed and every wire laid again.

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

A part of somebody's library is `owner/name:kind`, as `parts` tells it with
`library`. The project then names that library, at the version it had that day,
and the answer says so: whoever opens the project gets the same parts.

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

What the person did in the meantime stays, and what they locked is not moved:
see [Both at once](../mcp.md#both-at-once). A version is kept before and after
each, to [go back](history.md) to. What is needed to compile, and what a sketch
may use, is in [Compiling](../mcp.md#compiling).
