# `capture`

Runs a project, or `example:<name>`, from power-on, and records some of its
points: every change, at its exact time.

```json
{"path": "example:thermometer", "decode": [{"i2c": ["A4", "A5"]}],
 "trigger": "address 0x27", "ms": 5}
```

It waits for the `trigger`, when one is given, records for as long as `ms`
says, and answers how each of the `lines` moved, and then every change, as a
table. With `decode` it tells what was said on them in place of the table, with
what is wrong with a frame in words. With `"vcd": true` the recording comes too
as a file that GTKWave and PulseView open.

[The logic analyzer](../analyzer.md) has the protocols it reads and all it can
wait for.
