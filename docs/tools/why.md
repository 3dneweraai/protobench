# `why`

Tells why a part of a project, or of `example:<name>`, does not do what was
expected of it: each thing it needs, what was measured there, and the first
that is missing.

It takes a `part`, and what is `expected` of it: `lights`, `blinks`, `sounds`,
`turns`, `pulls`, `shows`, `is-heard`, `lets-through`, `charges` or `outputs`.
With no `expected`, it is what such a part is for where it is. `when` names the
button or the sensor that should make it happen.

```json
{ "path": "~/bench/lamp.json", "part": "D1", "expected": "blinks" }
```

The answer has `works`, and `steps`, in the order in which one leads to the next:

- `state` is `passed`, `broken`, or `untried` when nobody pressed or changed what
  would tell. The steps end at the first that did not pass.
- `what` was looked at, in words, and `check`, the same in one that does not
  change. `measured` is what proves it: a voltage, a current, a bit the program
  wrote. `parts` and `at` are where.
- `cure` is what to do, and `fix`, when a change is certain to cure it, has the
  `id` that the tool [`fix`](fix.md) takes.

What it says of the program is what the chip did, and not what its text says.
The circuit runs for some three seconds from power-on, and a button that matters
is pressed twice meanwhile. `steps`, as in [`run`](run.md), says what is done
instead; the last ten seconds count.
