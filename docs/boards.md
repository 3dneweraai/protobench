# The board of a project

A project is on an Arduino Uno or on an Arduino Nano. Both have the same chip, an
ATmega328P at 16 MHz, so a sketch does the same on either. What changes is where
the board is.

| | Uno | Nano |
| --- | --- | --- |
| Where it is | beside the breadboard | standing on it, across the gap |
| Pins | D0 to D13, A0 to A5, 5V, GND | the same, with A6, A7 and 3V3 |
| Room for a sketch | 32256 bytes | 30720 bytes |
| Room for parts | the whole breadboard | columns 17 to 30, and the holes beside it |

## Choosing one

- **A new project**: the examples menu has an empty project for each board.
- **The one that is open**: click the board and then **Change the board**, or look
  for *Change the board* with Ctrl+K. The panel shows how the circuit would be on
  the other one before anything changes, and undo brings it back.
- **An assistant**: [`build`](tools/build.md) takes `"board": "nano"`.

A project of before opens on an Uno, and its file is not changed for it.

## What happens to a circuit that changes board

What is joined to each pin stays joined to the pin of the same name. The parts are
placed again and the wires laid again, since the holes are others. Names, colors,
notes and the program stay. A circuit that does not fit, or that uses a pin the
other board does not have, stays where it was, and the panel says why.

## A Nano on the breadboard

It covers rows c to g of columns 1 to 16, with the USB socket to the left. Each pin
goes in a hole, so the rest of that half of the column is the pin: a wire or the leg
of a part in it is joined to the pin. In front there are rows a and b, and behind,
rows h, i and j. Nothing can be put under the board, and the columns of the pins
that do nothing here (AREF, RST and VIN) are left alone.

A6 and A7 only measure: `analogRead` works on them, and `digitalRead`, `digitalWrite`
and `pinMode` do not, here as on a real one.

A wire that you drag to a pin of a Nano ends in the nearest hole that is free in its
column, as it would on a table.

## On a real one

[Sending to a board](real-board.md) works for both. The program is compiled for the
one the project is on.

## What a Nano does not have here yet

- The buttons and lights of the board, but for the one on D13.
- A6 and A7 in [the test of the wiring](wiring-test.md) of a real one: it does not
  feel what is on them.
