# The logic analyzer

[Em português](analyzer.pt-BR.md)

![Two lines of I²C, with what was said on them under each pulse](analyzer.webp)

It records points of the circuit: pins, legs and holes, 16 at once. This is a
simulation, so there is no sampling rate: every change is kept, at the
picosecond it happened, and no glitch is short enough to be missed.

It waits for what is asked: an edge, several levels at once, a pulse narrower
or wider than a time, or something said on a bus. And it reads what is said:

| Protocol | What is told |
| --- | --- |
| UART | the text, or the bytes. With no rate given, it is found by the shortest pulse |
| I²C | the address with the name of the part there, the bytes, and each ACK and NAK |
| SPI | the bytes both ways, in the four modes, either bit first |
| 1-Wire | the reset, the presence and the bytes, with the names of the commands |
| DHT11 and DHT22 | the humidity and the temperature |
| WS2812 | the color of each light |
| PWM | the frequency and how much of the time it is high |
| Servo | the angle the pulse asks for |

A frame that is broken says what is wrong with it: no ACK from an address where
no part answers, no stop bit, a check sum that is another.

## In the window

It opens with the C key, or by its button in the head of the oscilloscope, and
records at once the pins in use. When parts are on the pins of I²C, that bus is
read from the start.

- **Points** says what is recorded, and **Read as** how it is read: which line is
  which, the rate, the mode.
- **Trigger** holds the picture when something happens: an edge, levels, a pulse,
  or a frame.
- The wheel, or two fingers, change how much time is on the screen, from a
  nanosecond to minutes. A drag slides it.
- **Cursors** measure between two instants, and take hold of the edges: the time
  from one to the other, and how many edges, how often and how long high on each
  line.
- Under the traces is all that was said, to search and to copy. A click on a row
  shows it.
- **Save** writes a VCD file or a CSV, of all of it or of what is between the
  cursors.

It goes on recording while it is closed, for the buttons of the bench to be
pressed meanwhile, and says when what it waits for came.

### Try it

1. Open the example *Thermometer*, and press C. What the board writes on its
   display is under the two lines, and in the list.
2. In **Trigger**, choose **Frame**, then **Address**, and leave `0x27`, which is
   the display. The program writes only when the temperature changes, so
   nothing comes yet.
3. Close it, and press **Start over**. The window says that it caught
   I²C 0x27, at 51.2 ms: the first thing the program ever says.
4. Open it again. The picture is held there, with what came before and after.

## `capture`

An assistant asks for it by the tool [`capture`](tools/capture.md):

```json
{"path": "example:thermometer", "decode": [{"i2c": ["A4", "A5"]}],
 "trigger": "address 0x27", "ms": 5}
```

It runs the project from power-on, waits for the trigger, records for as long
as `ms` says, and answers how each line moved, and what was said. With no
`decode` it answers each change in a table, with its time. With `"vcd": true`
the recording comes too as a VCD file, which GTKWave and PulseView open.

What was said is told whole: a talk that was going on when the trigger came is
there from its beginning.

| `trigger` | What it waits for |
| --- | --- |
| `D9 rises`, `D9 falls`, `D9 changes` | an edge |
| `D2 high, D3 low` | all of those at once |
| `D9 high < 10 us`, `D9 low > 2 ms` | a pulse narrower, or wider, than that |
| `frame` | anything said, by the first `decode` |
| `address 0x3C`, `byte 0x41` | that address, or that byte |
| `fault` | something that is wrong |
