# `check`

Tells everything that is wrong with the circuit, as data: what, why, what to
do, and where. Also of `example:<name>`.

It answers what the button for problems of the window lists, as data. It
looks at the wiring, runs three seconds of the program with nobody touching
anything, and tells what is wrong, the worst first:

```json
{
  "problems": [
    {
      "id": "no-resistor:D1",
      "severity": "breaks",
      "what": "...",
      "why": "...",
      "cure": "...",
      "parts": ["D1"],
      "wires": [],
      "at": ["D9"],
      "fix": "Add a 220 Ω resistor"
    }
  ],
  "ran_ms": 3100,
  "stopped": null
}
```

`severity` is `breaks` for what damages something on a real table, `fails` for
what does not work, and `note` for what is worth knowing and may be meant. The
`id` stays the same for as long as that is wrong. `stopped` says why, when the
program could not go on.

`fix` says what a change that surely cures it does, for the tool of that name:
see [`fix`](fix.md). Where none is certain it is `null`, and the `cure` is only
told.
