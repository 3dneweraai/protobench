# The board of a project

A project is on an Arduino Uno, an Arduino Nano or an Arduino Mega 2560. The Uno and
the Nano have the same chip, an ATmega328P at 16 MHz, so a program does the same on
either. The Mega has a bigger one, an ATmega2560 at the same 16 MHz.

| | Uno | Nano | Mega |
| --- | --- | --- | --- |
| Where it is | beside the breadboard | standing on it, across the gap | beside the breadboard |
| Pins | D0 to D13, A0 to A5 | the same, with A6 and A7 | D0 to D53, A0 to A15 |
| With PWM | 3, 5, 6, 9, 10, 11 | the same | 2 to 13, 44, 45, 46 |
| I²C: SDA and SCL | A4 and A5 | A4 and A5 | 20 and 21 |
| SPI: SCK, MOSI, MISO, SS | 13, 11, 12, 10 | 13, 11, 12, 10 | 52, 51, 50, 53 |
| Serial ports | 1 | 1 | 4 |
| Room for a program | 32256 bytes | 30720 bytes | 253952 bytes |
| Memory | 2048 bytes | 2048 bytes | 8192 bytes |
| Room for parts | the whole breadboard | columns 17 to 30, and the holes beside it | the whole breadboard |

## Choosing one

- **A new project**: the examples menu has an empty project for each board.
- **The one that is open**: click the board and then **Change the board**, or look
  for *Change the board* with Ctrl+K. The panel shows how the circuit would be on
  the other one before anything changes, and undo brings it back.
- **An assistant**: [`build`](tools/build.md) takes `"board": "nano"` or
  `"board": "mega"`.

A project of before opens on an Uno, and its file is not changed for it.

## What happens to a circuit that changes board

What is joined to each pin stays joined to the pin of the same name. The parts are
placed again and the wires laid again, since the holes are others. Names, colors and
notes stay. A circuit that does not fit, or that uses a pin the other board does not
have, stays where it was, and the panel says why.

Between an Uno or a Nano and a Mega the chip changes too, and with it:

- **The program is compiled again**, from its code, for the other chip. The circuit
  and the program go together, in one step that undo takes back. When the program
  does not compile for the other chip, or came without its code, the circuit stays
  where it was.
- **A display or a clock on the I²C goes along**, from A4 and A5 to 20 and 21, or
  back. If something is on those pins already, it stays, and the checker says where
  to take it.
- **What is on the SPI stays where it is**, since those pins are often used for other
  things. A sketch with the library `SPI` needs its wires taken to 50 to 53.

A sketch that says `digitalWrite(13, HIGH)` is the same on all of them. A program in
plain C that names the ports of the chip, such as `PORTB`, compiles for a Mega and
moves other pins: pin 13 is `PB5` on an Uno and `PB7` on a Mega. You are told when
yours does.

## The 3.3 V of a board

Each of the three has a pin 3V3, for a part that 5 V would burn. It gives up to 50 mA to
all that is on it together, which is what Arduino says of each board. When more than that
is asked of it, you are told, and so you are when it is joined to GND or to 5V.

## A Nano on the breadboard

It covers rows c to g of columns 1 to 16, with the USB socket to the left. Each pin
goes in a hole, so the rest of that half of the column is the pin: a wire or the leg
of a part in it is joined to the pin. In front there are rows a and b, and behind,
rows h, i and j. Nothing can be put under the board, and the columns of the pins
that do nothing here (AREF, RST and VIN) are left alone.

A6 and A7 of a Nano only measure: `analogRead` works on them, and `digitalRead`,
`digitalWrite` and `pinMode` do not, here as on a real one.

A wire that you drag to a pin of a Nano ends in the nearest hole that is free in its
column, as it would on a table.

## On a real one

[Sending to a board](real-board.md) works for the three. The program is compiled for
the one the project is on.

## What is not here yet

- The buttons and lights of a Nano or a Mega, but for the light on D13.
- A6 and A7 of a Nano in [the test of the wiring](wiring-test.md) of a real one: it
  does not feel what is on them.
- The test of the wiring of a real Mega. [Comparing it with the simulated
  one](real-and-simulated.md) looks at what the program prints, and not at the pins.
