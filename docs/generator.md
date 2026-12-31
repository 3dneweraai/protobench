# Generators

[Em português](generator.pt-BR.md)

![A square wave on D5, with its frequency and how much of the time it is high](generator.webp)

A generator puts a signal on a pin, a leg or a hole, with no program for it: a
square wave, a train of pulses, a sine, a ramp, a table of times and voltages,
or a message as a serial port, a master of I²C or a master of SPI sends
it.

It is in the circuit as all else is. It gives up to 5 V through 50 Ω, or
through what it is told, so one on a pin that the program also drives fights
it: the current is worked out, and the list of problems tells it.

Generators are kept in the file of the project, as `generators`, and are of the
table and not of the circuit: no shopping list or schematic has them. A
Protobench from before there were any does not open a project that has one. One
with none is the same file as always.

## In the window

They open with the G key, or by the button in the head of the oscilloscope,
which is lit while one is on. A new one asks first where it goes: a click on a
point puts it there.

Each has its wave, chosen by name, and what can be set on it, written as people
do: `2k`, `1.5 kHz`, `20 us`. What is changed plays at once, with everything
running. **Drawn** is a wave made by hand: a drag over the picture draws it.

**On** and **Off** are beside each. All of them are turned off at once by "Turn
all the generators off", in the palette. All of it can be undone.

### Try it

1. Press G, then **New generator**, and choose the point D5.
2. Write `2k` in **Frequency** and `25` in **Time high**.
3. Put the oscilloscope on D5: it reads 2 kHz, high for a quarter of the time.
4. Choose **Drawn** and drag over the picture. What you draw is what is on the
   pin, ten milliseconds of it, again and again.

## `drive`

An assistant asks for it by the tool [`drive`](tools/drive.md):

```json
{"path": "~/bench/lamp.json",
 "generators": [{"wave": "square", "hertz": 1000, "duty": 0.25, "to": ["D2"]}]}
```

| `wave` | What it takes |
| --- | --- |
| `square` | `hertz`, `duty` |
| `pulses` | `count`, and `high` and `low` in seconds |
| `sine` | `hertz`, and `low` and `high` in volts |
| `ramp` | `start` and `end` in volts, `seconds` |
| `serial` | `text`, `baud` |
| `i2c` | `address`, the bytes to `write`, how many to `read`, `hertz`. It goes `to` SDA and SCL |
| `spi` | `bytes`, `hertz`, `mode`, `lowest_first`. It goes `to` SCK, MOSI and SS |
| `table` | `steps`, each a time in seconds and a voltage, or `null` to let go |

What goes once goes again after `every` so many seconds. All of them take
`volts`, `ohms`, and `on`: with `"on": false` it stays there and lets go of
everything. One with the `id` of another takes its place, and `remove` takes
them away. With neither, the tool tells which there are.
