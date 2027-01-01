# Amplifiers, regulators and what answers in volts

[Em português](part-amplifiers.pt-BR.md)

The output of an amplifier goes where its two inputs say, and the inputs are
often where that output brings them. So it is not worked out after the circuit:
it is part of it, and is solved with the rest. A part says so in data, with no
code. This is one more thing that a branch of `part.json` may be, beside those in
[Parts as packages](part-packages.md).

## A leg that is steered

```json
"branches": [
  {"between": ["VCC", "GND"], "how": "supply", "ohms": 5000},
  {"between": ["VCC", "OUT"], "how": "pushes", "drop": 1.5, "amperes": 0.04,
   "steered": {"from": "GND", "of": ["+", "-"], "gain": 1e5, "hertz": 1e6, "slew": 5e5, "ohms": 50}},
  {"between": ["OUT", "GND"], "how": "pushes", "drop": 0.005, "amperes": 0.02}
]
```

The leg aims at `gain * (volts + plus - minus)` above `from`. What it gives is how
far it still is from there, over `ohms`.

| In `steered` | What it is |
| --- | --- |
| `from` | What its aim is told from: the ground, or the leg that a pair of resistors sets, as in an LM317 |
| `of` | The input that brings it up, and the one that brings it down. Without it, it aims at `volts` |
| `volts` | What is added to what is between those, and a formula of the settings: the 3.3 V of a regulator, or `"0.01 * celsius"` |
| `gain` | How many times, 1 without it |
| `hertz` | Where that gain has come down to one. Without it, it is there at once |
| `slew` | The fastest it goes, in volts a second. It goes with `hertz` |
| `ohms` | What it has in line with it, inside |
| `leg` | Which end of the branch it is, where neither of them, or both, have `"pushes": true` |

| In the branch | What it is |
| --- | --- |
| `drop` | How near it gets to what feeds that side, in volts: what it takes to work, or the dropout of a regulator |
| `amperes` | The most it gives or takes there. Past that it holds no voltage |

- **What it gives comes out of its supply**, and what it takes goes to its ground:
  the current of a battery is the sum of what is fed by it.
- **Two sides are two branches**, what it gives first. The second says only its
  `drop` and its `amperes`. An output that only takes, such as that of an LM393 or
  a TL431, has only the one to ground, with its own `steered`. A regulator has only
  the one from its input.
- **With less than both drops together it does nothing**, as with no power.
- **A leg that something else holds farther out than it gets lets go of it**: it
  does not pull back what a resistor to a higher voltage brings up.
- An output that only takes and needs power is told with both branches, and
  `"amperes": 0` in the first.

## What is inside

Some chips have resistors, comparators or a memory of their own that reach no leg.

```json
"inside": {
  "points": ["third", "set"],
  "branches": [
    {"between": ["CTRL", "third"], "how": "resists", "ohms": 5000},
    {"between": ["third", "GND"], "how": "resists", "ohms": 5000},
    {"between": ["VCC", "set"], "how": "pushes", "amperes": 1e-4,
     "steered": {"from": "GND", "of": ["third", "TRIG"], "gain": 1e5, "ohms": 1000}},
    {"between": ["set", "GND"], "how": "pushes", "amperes": 1e-4}
  ]
}
```

A point is named as a leg is, in any branch and in the [code](part-code.md), which
numbers them after the legs. What goes between them may be `resists`, `metal`,
`holds`, `diode`, `channel` or a leg that is steered. Nothing that a hand, an eye
or the supply reaches is inside: the checker, the schematic and the assembly never
see it. A part has up to 16 points, and 40 with its legs.

## What is right about it, and what is not

Held by tests against what is on paper (`crates/core/tests/steered.rs`): the gain
of followers, inverting and instrumentation amplifiers; the ends of the output;
the slew and the bandwidth, which for a gain of 11 is the eleventh part of
`hertz`; the thresholds of a Schmitt trigger; the period of an oscillator; the
slope of an integrator; the dropout and the current limit of a regulator.

It has one pole, and the same gain whatever the output. It has no noise, no offset
but what `volts` is given, and its inputs take nothing: a resistor between them, or
to ground, says what they take.

## Heat

`"limits": {"watts": 1.5}` is the most the part turns into heat all the time, as
it stands on a breadboard: with no heat sink. It is what all its branches take in
together, those inside too, over about half a second: what fills a capacitor does
not count, and what goes on does. Past that the bench says that it is too hot, and
what to do about it. Nothing burns and nothing turns itself off: a real regulator
does.
