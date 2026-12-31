# `sweep`

Measures what a filter of a project, or of `example:<name>`, does to each
frequency, as on a real table.

```json
{"path": "example:filter", "into": "D9", "out": "C1.+", "from": 0.1, "to": 100}
```

A generator puts a sine on one point and goes through the frequencies, and what
is at the other is compared with it. It answers the gain in dB and the phase at
each, and the corners, where the gain is 3 dB below the top. The program does
not run meanwhile, and nothing is written.
[What a filter does](../spectrum.md) has the rest.
