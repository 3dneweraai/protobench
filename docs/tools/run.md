# `run`

Runs it, or `example:<name>`, from power-on, or from where the last run ended,
for a time, pressing buttons, turning knobs and typing to the serial port on
the way, and tells what every part did. Can watch points and buses as a scope
does, and return a picture.

A `run` starts from power-on, unless it says to go on. Its `steps` are done in
order, and each does one thing:

| Step | What it does |
| --- | --- |
| `{"ms": 500}` | Runs for that long, and tells what happened meanwhile. |
| `{"press": "S1"}`, `{"release": "S1"}` | Holds a button down, or the knob of an encoder, and lets go of it. |
| `{"press": "KP1", "key": "5"}`, `{"release": "KP1", "key": "5"}` | Holds a key of a keypad down, and lets go of it. |
| `{"set": "R1", "turn": 0.8}` | Changes settings of a part: a knob, a sensor, a switch. |
| `{"type": "on"}` | Types a line to the serial port, ended by a line feed. |
| `{"open": "/led/on"}` | Opens a page the program serves, as a browser on its network does. `"content"` is a form that is sent, and `method` and `port` are for what is not `GET` or `POST` on 80. |
| `{"publish": "home/light", "content": "on"}` | Says something on the MQTT broker of the bench. `"keep": true` keeps it for who comes later. |
| `{"wifi": false}` | Turns the network off, and on again with `true`. |
| `{"until": 24}`, `{"step": "line"}`, `{"read": "count"}` | Looks inside the program: see [Finding out why](#finding-out-why). |

The last step is an `ms` step, which tells what the ones before it did, or one
that looks inside. All of them are checked before the first one runs. A call
runs 120 seconds of the circuit's time at most, all its steps together. It also
takes 40 seconds at most on the clock of whoever waits: a busy circuit that is
not done by then stops where it is, tells what it saw up to there, and says how
much was left.

Another `run` with `"continue": true` goes on from there: with the time, the
knobs and the memory of the chip as they were left. So it reaches what comes
after the 40 seconds, and after the 120 of one call. Only the last run is kept,
of one project and until the server ends, and it is dropped when the project or
its firmware changes: to go on is then refused, and not started over in silence.

With `"picture": true` the answer has a picture of the bench as it ends up,
a PNG of 960 by 600.

`watch` puts an instrument on points of the circuit, eight at most, and each
stretch then says how they moved:

| `watch` has | What is told |
| --- | --- |
| `"D9"`, `"R1.1"`, `"c10"` | A pin, a leg or a hole: how many edges, the frequency, the duty, the shortest and the longest pulse, high and low, and between which voltages. |
| `{"uart": "D1", "baud": 9600}` | The text or the bytes of a serial line. With no `baud` it is the one the chip is set to, on D0 and D1, or is found. |
| `{"i2c": ["A4", "A5"]}` | Each talk on SDA and SCL: `S 0x27 W 3C 38 P` is a start, the address, writing, two bytes and the stop. `NAK` is what nobody answered, `Sr` a start again. |
| `{"spi": ["D13", "D11"], "select": "D10", "mode": 0}` | The bytes on the clock and one or two lines of data. `"first": "lsb"` when the lowest bit goes first. |

```
  watched D9: 1000 edges, 1.000 kHz, high 10.0% of the time, high pulses 100 µs, low pulses 900 µs, 737 µV to 4.99 V
  watched D1 as UART at 9600 baud: "The light is on.\n"
```

It counts every edge in simulated time, to the cycle of the chip, however fast
it is. What a bus said is cut at 700 characters a stretch, with how much more
there was; a shorter `ms` step tells more of it.

`run` answers with what a meter would read, averaged over each stretch:

```
At 0.300 s, after 300 ms:
  R1 potentiometer ohms=10000.0 turn=0.9: 500 µA, 4.50 V
  R2 resistor ohms=220.0: 7.72 mA, 1.70 V — pulsed too fast to see, on about 89% of the time, peak 8.71 mA
  D1 led color=white: 7.72 mA, 2.54 V — pulsed too fast to see, on about 89% of the time, peak 8.71 mA
  S1 button: 0 A, 5.00 V, not held
  pins now: D2 5.00 V, D9 4.78 V, A0 4.50 V
```

What blinks is told by how many times it came on, and what flickers faster
than an eye follows, as PWM does, by how much of the time it is on. With it
come what the board said on its serial port in that stretch, what a display
shows, the digit a seven-segment ends up with, the outputs of a shift
register, how often a DHT sensor answered and how often it was asked in a way
it does not answer to, the click the knob of an encoder is at, the keys of a
keypad that are held and the ones a scan reads, the color of each light of a
strip and the pulses it heard that were no bit, whether a buzzer sounds and
the note of a passive one, and
the board's own LED on D13 when it was on. A step `{"type": "on"}` types a line
to the board, as a serial monitor does.

On a board with a radio it also tells what went on in the Wi-Fi around it: that
the program joined the network, or which one it looks for, what it asked the web
server for, what was published, and what the pages that were opened answered.
[`network`](network.md) sets that network.

A display of dots tells in each stretch how many of them are lit and where,
and at the end of the call it is drawn once, a `#` for each dot that is lit,
cut to the rows and columns that have any.

And a line of `DANGER` for each thing that would burn on a table, with what to
do about it: an LED with no resistor, two outputs on one row, a motor fed by a
pin, a pin, the chip or a part asked for more than it takes, an electrolytic
capacitor the wrong way around, a short. `build` tells the ones that show in the
wiring alone, before anything runs.

A line of `HOT` goes with it for each thing that warmed for that in the stretch,
at the hottest it was: `HOT: D1 glares, 38% of the way to a real one being lost`.
A pin or a wire only says that it glows. The part goes on working here.

## Finding out why

When a program does not do what it should, a `run` stops it where it matters
and reads what it holds there:

| Step | What it does |
| --- | --- |
| `{"until": 24}` | Runs until it is about to do line 24 of its source, or the next line that does something. Also the name of a function, `"loop"`, or the address of an instruction, `"0x1a4"`. `"times": 3` is the third time it gets there, and `"ms": 5000` waits for longer than the usual second. |
| `{"step": "line"}` | Goes on to the next line, over what this one calls. `"into"` goes into the function it calls, `"out"` out of the one it is in, and `"instruction"` does one instruction. `"times"` does it again. |
| `{"read": ["count", "where.x", "hits[2]"]}` | Tells variables by name, with their types. Also a static one inside a function, `"twice::calls"`; a register, `"PORTB"`, `"TCNT1"`, `"r24"`, `"SP"`; and bytes, `"0x100:16"`, `"eeprom:0:8"`, `"flash:0:32"`. |

`read` takes whole groups too: `variables`, all those of the source;
`registers`; `stack`, with the most it ever held and whether it met the
variables; `pins`, by their Arduino names; `timers`, with the PWM they make in
Hz and percent; `peripherals`, the converter, the serial port and the
interrupts; and `program`, the instructions it is about to do.

```json
[{ "until": 16, "times": 3 }, { "read": ["count", "PORTB"] }, { "step": "line" }]
```

```
At 0.040009 s, stopped at line 16: line 16 in main()
  16: if (count == 5) {
At 0.040009 s, line 16 in main():
  count = 6 (uint8_t)
  PORTB = 0x00 (0b00000000)
At 0.040009 s, line 19 in main()
  19: _delay_ms(20);
```

What `watch` asks for is told of the way there too, and a run with
`"continue": true` goes on from the line the last one stopped at.

A line that is never reached is told as that, with where the program is
instead, which is often the answer. The lines are those of the source `build`
was given, a sketch or plain C. Where the source is not beside the firmware, or
makes another program, the answer says so, and addresses, instructions,
registers and memory still work. A local variable the compiler keeps in a
register has no place to be read from: make it `volatile` and global for as
long as you look.
