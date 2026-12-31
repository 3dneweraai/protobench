# `spectrum`

Runs a project, or `example:<name>`, from power-on, and tells what the voltage
of a point is made of: its average, how often it repeats, its harmonics, and
its distortion.

```json
{"path": "example:filter", "at": "D9"}
```

It looks for 100 `ms`, or as long as it is told, after letting the circuit run
for `after_ms`. A signal has to repeat five times in that time.
[The spectrum](../spectrum.md) tells how it is worked out.
