# `drive`

Puts generators on the bench of a project, changes them, or takes them away,
and writes the project: each puts a signal on a point, with no program for it.

```json
{"path": "~/bench/lamp.json",
 "generators": [{"wave": "square", "hertz": 1000, "duty": 0.25, "to": ["D2"]}]}
```

One with the `id` of another takes its place, and `remove` takes them away. With
neither `generators` nor `remove`, it tells which there are. [`run`](run.md) and
[`capture`](capture.md) then show what comes of it. [Generators](../generator.md)
has each `wave` and what it takes.
