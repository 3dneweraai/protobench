# The spectrum, and what a filter does

An assistant asks for them, by the tools [`spectrum`](tools/spectrum.md) and
[`sweep`](tools/sweep.md). The window does not draw them yet.

## `spectrum`

```json
{"path": "example:filter", "at": "D9"}
```

It tells what the voltage of a point is made of: its average, how often it
repeats, how large each of its harmonics is, and how much of it they are, its
distortion. The solver gives the voltage as straight lines between two
instants. Each sample is the exact average of those lines over its stretch of
time, so that a short pulse counts for what it is, and what is faster than the
spectrum goes hardly folds back into it. A signal has to repeat five times in
the time it is looked at for its fundamental to be told: ask for more `ms` for
a slow one.

## `sweep`

```json
{"path": "example:filter", "into": "D9", "out": "C1.+", "from": 0.1, "to": 100}
```

It measures a filter as on a real table. A generator puts a sine on one point,
goes through the frequencies, ten for each ten times, and waits at each until
what comes out is the same turn after turn. It answers the gain and the phase
at each, and the corners: where the gain is 3 dB below the most that gets
through. For a resistor and a capacitor that is at 1/(2πRC). The program does
not run meanwhile, and the project stays as it is.

There is no inductor among the parts, so the filters there are to measure are
of resistors and capacitors.
