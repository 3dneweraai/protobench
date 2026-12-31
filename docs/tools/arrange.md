# `arrange`

Moves the parts of a project and lays every wire again, for the circuit to take
fewer and shorter wires and be easy to read. What the circuit does stays the
same, and so does a mistake in it.

```json
{ "path": "~/bench/lamp.json", "way": "breadboard" }
```

The `way` is `breadboard`, with everything in one and power by its rails, or
`direct`, with the parts on the desk and wires from leg to leg. It answers how
many wires and crossings there were and there are, or why it was not done, and
then nothing is written. Locked parts are not moved.

It comes last: a [`build`](build.md) that tells the parts again places anew the
ones it gives no `legs`. How it was is kept as a version, to
[go back](history.md) to. [How a circuit is put in order](../arrange.md) has the
rest.
