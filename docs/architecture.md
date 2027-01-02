# Architecture

Hexagonal, one crate per module. `contracts` defines what an engine is; `core`
only knows that trait. An engine in Rust, a C library behind FFI and a separate
process are adapters, and swapping one does not touch the rest.

## The crates

| Crate | What it does |
| --- | --- |
| `contracts` | Time, signals, units, and the `Engine` and `Circuit` traits. No dependencies. |
| `core` | The bench: event scheduler, a circuit solver, and the power in every part. |
| `conformance` | The checks every engine has to pass. |
| `accuracy` | How close to a reference something comes, as the numbers a run found. |
| `engine-avr` | `ATmega328P` in Rust, exact to the cycle: every instruction, the analog converter and comparator, the three timers with PWM, the serial port, I²C and SPI as a master, the EEPROM, the watchdog, interrupts and every sleep. The `ATmega2560` is made of the same parts, with its eleven ports, six timers, four serial ports and sixteen analog inputs. What a chip has and is not simulated stops the program and says so. |
| `engine-esp` | The ESP32 and the ESP32-C3 in Rust, from the ROM of each and the flash image of a build: the processors, the pins, the usual peripherals and Wi-Fi. By instruction, not by cycle. A project can be on a board with the ESP32-C3, which the window does not offer yet: [ESP32](esp32.md). |
| `engine-simavr` | The same chips run by simavr, in a separate process. Checks the Rust one. |
| `circuit-ngspice` | Circuits with capacitors, solved by ngspice when it is installed. The window does not use it yet. |
| `flash` | Sending a program to a real Uno, Nano or Mega, by what its bootloader understands. It opens no port: whoever has one lends it. |
| `arrange` | Where each part of a circuit goes on the breadboard, and how the wires are laid, for it to be easy to follow. |
| `assembly` | The steps that build a project on a real table, one part or one wire at a time, and what each says. |
| `air` | What is around an antenna: an access point, and behind it a network with addresses, names, the time, a web server and an MQTT broker, all inside the simulation. |
| `parts` | What a part does in time, behind one trait, `Works`: a servo, a relay, a display, a sensor that answers. A supply and a push button on a timer, for tests, and the chip between a board's serial port and its USB cable. |
| `library` | What each part says of itself, from its folder in [`library`](../library/): its legs, what is between them, how much it takes, how a hand sets it, all that is told of it, its symbol and its drawing. See [parts as packages](part-packages.md). |
| `project` | The project file, and the bench it describes. |
| `schematic` | The circuit of a project drawn as an electrical diagram, laid out by itself. |
| `pcb` | A circuit board of a project, placed and routed by itself, and the files a factory takes. |
| `publish` | A project in a public repository on GitHub: putting it there, opening one, and its versions, there and on this computer. |
| `page` | What the public page of a project shows of its file, read by what reads it everywhere else. |
| `scenario` | What a person does on the bench and what must then be true, read from a file and tried. |
| `instruments` | What is measured of the lines, what is found in it, and the files it is saved as. |
| `selftest` | What is wired to a real board, felt from its pins, and the same program on it and on the simulated one. |
| `report` | What a report of a fault says, what is taken out of it, and how it is sent. |
| `view` | The bench in 3D, with wgpu. |
| `app` | The window, on a desktop and in a browser, and the MCP server. |

## Time

An integer count of picoseconds. A `Clock` converts from its cycle count every
time, so 240 MHz, whose period is not a whole number of picoseconds, does not
drift.

## Signals, circuits and power

A pin is a voltage behind a resistance, or lets go of the net. Resistors, LEDs
and contacts sit between nets. A `Circuit` takes all of it and answers every
voltage and current. It is a contract of its own, apart from `Engine`: an engine
is told the voltage of a net, and this is what finds it.

`Resistive`, in `core`, is the one the bench uses: nodal analysis, with Newton's
method for diodes and transistors. A capacitor moves by the trapezoidal rule,
in steps as long as it takes it to go a fiftieth of its way, and the pins hear of
each: what they read is late by no more than that share of its time constant.

`circuit-ngspice` is for circuits that need time. After a change it runs ngspice
ahead and keeps what it saw, so the core knows when a voltage will next move by
20 mV and lets the engines run until then. Tests check a capacitor's charge
against the formula, and an AVR program that waits for one to charge. ngspice is
loaded while running and nothing links it: without it, the rest still works.

The core adds up charge and energy at every pin and part, so power is measured
the same way for all. A watch on a current or a net also counts, at every change
of it, the most there was and how long it was on and over a limit: a look every
millisecond would miss a pulse in step with the looks. Volts, amperes, ohms,
watts and joules are separate types: mixing them does not compile.

## How a run advances

1. Each engine says when it may next do something (`next_event`).
2. The earliest one runs, up to the next event of any other.
3. It stops at the first instant with output. The core solves the circuit it
   changed and tells the pins whose voltage moved.

Engines are never called per cycle. Two processors on one bench take turns at
every instruction, which is correct but slow; that is still to be solved.

None of what makes a run fast may change what comes out of it, to the last bit
of every voltage:

- A circuit falls into pieces with no part between them. The core solves, reads
  and tells only the pieces something changed in, and only the watches on those
  look again.
- The solver keeps the last 16 solutions of each piece that has no capacitor,
  and gives one back when every drive, and the voltage each diode and
  transistor starts from, is the same to the bit. A pin that goes up and down
  is solved a few times, not at every edge.
- An engine is asked for its next event again only after it ran or was told
  something.
- Between two things that can happen, an interrupt, an edge or the deadline,
  the AVR runs its program in one go and looks at nothing else. An instruction
  that writes to the I/O ends that, and so do one a debugger stops before and
  the last few cycles.
- There, the turns of a loop that only counts down are taken off the counter
  at once, and a loop that came back with nothing changed is not gone around
  again until what it reads will be something else. So `_delay_ms()` and a
  wait for a flag cost next to nothing. `delay()`, of Arduino, asks for the
  time at every turn, which is another number each time: it is run.

Tests hold the fast way to the slow one: random programs, with interrupts,
timers and pins that move, are run both ways and compared, cycle and all; and
every example with no capacitor is run twice, once in one go and once in small
steps, and has to be in the same state at the same instant. Only the charge and
the energy added up on the way differ in their last digits, since they are added
in other steps.

`cargo run --release -p protobench-project --example pace` measures how fast
it all is, and `scripts/pace.sh` the same in a headless Chrome. Simulated
seconds for each real one, on one core of a desktop that was busy with other
work, the best of several runs:

| Case | Desktop | Chrome |
| --- | ---: | ---: |
| a jump to itself | 110,000 | 49,000 |
| the blink, which waits in `_delay_ms()` | 2,900 | 2,100 |
| the blink of Arduino, which waits in `delay()` | 9.8 | 7.2 |
| PWM of timer 1, asleep between ticks | 270 | 180 |
| the serial port at 115200 baud with no rest | 17 | 12 |
| a display of dots over I²C at 400 kHz | 7.5 | 5.2 |
| a shift register over SPI at 4 MHz | 270 | 190 |
| a DHT told by time | 720 | 560 |
| 30 pictures a second to a WS2812 strip | 130 | 91 |
| the same, only while the bits go out | 1.2 | 0.7 |

The window asks for no more than the pace that was picked, and takes 11 ms of
each of its pictures for it. What does not fit is owed to the pictures after,
up to a fifth of a second of the clock, and the more is owed the more of a
picture goes to the bench, up to 30 ms: a slow computer draws fewer pictures
before the bench falls behind. When that is not enough it says the pace it does
reach: simulated time over the time that went by on the clock.

## Going back

An engine, a circuit and the whole bench give their state at an instant as
bytes, `snapshot`, and go back to it, `rewind`, whether it is before or after
where they are, or in another bench built the same way. The bytes are all that
decides what comes next and all that was added up, and nothing else: what is
only there to be fast, such as the solutions the solver knows, is left out and
found again. From there the same runs, with the same done to it in between, go
the same way to the last bit.

A struct names every field it has in `state!`, those it keeps and those it
leaves, so one that is added later does not compile until somebody says which
it is. The conformance checks hold every engine that gives its state to going
back to it exactly, and tests do the same with every example and every kind of
part. The state is of a bench in memory and is no format for a file.

A project on the bench remembers its run once it is told how much memory that
may take, `Built::remember`. What is done to it is written down: each run and
where it ended, a button, a knob, a line typed, what a generator is told to play. Ten times a second of simulated
time the state is kept too, as what is not the same as in another a little
before. `Built::seek` goes to the state before an instant and does the rest
again, so the instant is what it was, to the last bit. Only where a debugger
stopped the chip is there a difference, and none that can be seen: what it
remembers of a loop, to go through it fast, is another. What came after stays,
to go forward again, until something is done to the bench. When there is no room
left the oldest goes, and what is old is kept further apart: a second between
two states when they are ten minutes old. A test says what each example takes,
in bytes for each second.

What was last done to something, a variable, a pin, the program itself, is not
written down as it happens. `Built::find_back` does the run again from one kept
state to the next, the last first, with the chip told what to look for. So it
costs a run nothing, and anything can be asked about once it has happened.

Where a run is cut is part of what it did: a capacitor ends a step there, and
what moves is looked at every millisecond from there on. So to do a run again
is to cut it at the same instants. A run that a debugger stopped is one that
was cut there.

It is the same run on Linux, on Windows and in a browser. A sum, a product and
a square root are exact everywhere; an exponential or a sine is not, for each
system has its own last digits. So the crates that simulate take those from
`libm`, and Clippy refuses the ones of the system there, by the `clippy.toml`
beside each. `scripts/same.sh` holds a browser to it with every example.

## Fidelity

Each engine declares how close to the chip it is (`Behaviour`, `Instruction` or
`Cycle`) and what it simulates. A test states what it needs, and
`Descriptor::satisfies` says what is missing.

An engine that meets something it does not simulate stops with an error. It
never guesses.

## Instruments

`instruments` is what a bench has beside the board, with no window: it takes
what the probes of the core saw and says what is in it. A real logic analyzer
looks at a line so many times a second, and what comes and goes between two
looks it never sees. Here nothing is sampled: a line is the list of instants at
which it changed, in picoseconds, and a glitch of one cycle is as sure to be
there as a pulse of a second. What is found, a trigger or a frame, is the same
however the run was cut.

A recording is written as CSV, with every instant exact, and as VCD, which
GTKWave and PulseView open. A VCD file is exact too, but for a long one:
PulseView makes a sample of every step of the file, so past a thousand million
of them the times are rounded, a comment in the file says so, and two edges
that round to the same step are kept apart.

A decoder reads those instants as a device on the bus reads the wires: a serial
port, I²C, SPI, 1-Wire, the frame of a DHT, the colors of a WS2812, a duty and
the angle of a servo. It answers with what was said, from when to when, and with
what is wrong with it, in words that say what that usually means. It also says
how much of the answer nothing that comes later can change, so a recording that
grows is read once: what is read a little at a time is what is read of the whole
at once, and the tests hold every decoder to that. The rate of a serial port is
found from its shortest pulse. When no bit is alone, as in a row of 0xF0, that
pulse is several bits long, and the rate is the usual one that breaks the fewest
frames. Who answers at an address of I²C comes from the project, by the parts
that are on those two wires.

When a run goes back in time, the recording goes with it: it is shown up to that
instant, and what came after is set aside. Going forward to an instant that is
known, without doing again what is in between, brings it back. A bench that
remembers its run says when it went another way, `Past::dropped`, and what was
set aside is dropped then. Of a bench that does not, the two runs are compared.
At an instant of which nothing is known the recording begins again: no line is
drawn over a time nobody saw.

A generator is an engine like any other, a `Player`, that drives up to three
points by a `Wave`: a square wave, a train of pulses, a sine, a ramp, a table of
instants and voltages, or a message as a serial port, a master of I²C or one of
SPI sends it. Each output is a voltage behind a resistance, 50 Ω unless told
otherwise, and goes through the solver, so one that drives the same line as a pin
ends up between the two, and `findings` says so. A sine and a ramp go in steps, up
to 256 in each turn. The master of I²C has pull-ups of its own, takes the answers
for granted and does not wait for a device that holds the clock.

Generators are in the project file, under `generators`, and in no list of parts:
an instrument is on the table, and not in the circuit. A file with none is written
as it always was. The versions before generators refuse a file with one, for they
refused every name they did not know; from there on a name at the top of the file
that a version does not know is kept as it came and written back.

A `Spectrum` is worked out from the straight lines a probe wrote down, and not from
samples of them: each of the numbers that go into the Fourier transform is the
average of a stretch of the signal, with nothing between one and the next, so a
glitch counts for what it is. The transform goes to eight times the frequencies
that are told, and what is above comes back as less than a thousandth of them. The
fundamental is the highest frequency that all that stands out is a multiple of,
which is not always the largest, nor always there.

A `Sweep` measures what a filter does. It takes the project to a bench of its own,
with a chip that does nothing, puts a generator at one point, and steps a sine
through the frequencies. At each it waits until two turns in a row come out the
same, and compares what is at the two points: the steps the sine is made of are in
both, and so are in neither. The corner is measured too, and not only read between
two others. With resistors and capacitors, which are what the solver knows, that is
low-pass, high-pass and band-pass; there are no inductors yet.

## A bus on two wires

I²C needed nothing new from the contracts. A device on the bus only ever pulls
a wire to ground or lets it go, which is what `Drive::Source` and `Drive::HighZ`
already say, and the resistors that pull the two wires up are resistors. The
chip puts every bit on SDA and SCL as levels, at the cycle the bit rate gives,
and reads the wires back as any pin reads its net: an answer is a device holding
SDA low through the ninth clock, a slow device holds SCL, and two masters that
talk at once find out when one reads a zero where it let go. A bus with no
pull-ups stays low, and the chip waits for it for ever, as the real one does.

A device is an engine like any other: `I2c`, in `parts`, follows the two wires
bit by bit and hands whole bytes to what is behind it. The display of characters
is a PCF8574 with an HD44780 on its eight pins. The display of dots is an
SSD1306: it takes the commands the usual libraries send, scrolls by itself when
told to, and stops the run at what it does not do, such as a glass of 32 rows.

What it costs is events. Each bit is two or three changes of a wire, and after
each the core solves the circuit and tells every pin on that net: between 20
and 30 for a byte, where a bus told by the byte would take one. A program that
writes to a display now and then does not notice. The plotter, which draws on
its display of dots at 400 kHz, runs 7.5 times as fast as the chip on a desktop.
One that never lets the bus rest ran there 2.3 times as fast as the chip at
100 kHz, and at 400 kHz at 0.8 of its pace: that is the one case known to be
too slow on a desktop.

## Told by time

The sensors of temperature and humidity talk on one wire, and by time alone.
`Dht`, in `parts`, is an engine that holds the wire low and lets it go at the
times of its datasheet, and a program reads a bit by how long the wire stays
up. Asked before it woke, or with the wire held low for too short, it stays
quiet, and counts it for whoever asks why.

The knob of an encoder is no engine. Its two contacts and its button are
resistors, open or closed, between its own legs, so it works whichever way it
is wired. `Knob`, in `parts`, says which are closed as a hand turns it, a
quarter of a click every 4 ms, and the bench looks at it every millisecond
with everything else that moves.

The lights of a strip, WS2812, are told by time too, and much faster: a bit
is 1.25 µs, high for 0.4 µs for a 0 and for 0.8 µs for a 1. `Strip`, in
`parts`, is an engine that measures how long its wire is high, to the 62.5 ns
of a tick of the chip's clock, takes 24 bits for each of its eight lights, and
shows them when the wire has rested for 50 µs. A pulse outside the times of the
datasheet still counts, as a 0 if it is short and a 1 if it is long, as the
real chip takes it, and is counted for whoever asks why the colors are wrong.

Each bit is two changes of a wire, and each one is an event for the whole
bench: 384 of them in the 240 µs that the bits of a picture for eight lights
take. No example asks more of it: those 240 µs take 0.20 ms on a desktop, a
little less than on the real chip, and 0.33 ms in Chrome. A program that sends
30 pictures a second and sleeps between them runs 130 times as fast as the chip
on a desktop, and 91 times in Chrome.

## What is heard

A buzzer with no oscillator of its own is watched across its two legs: each
time the voltage there goes up after having come down is one turn of its note,
and the time between two turns is the note. Fewer than 20 turns a second is
ticking, not a note. A buzzer that beeps by itself sounds at 2.3 kHz while it
has current.

The bench is not turned into sound sample by sample. At each picture the
window says which buzzers sound, at what note and how loud, and a square wave
is made for each, four at most. So a note is heard as it is however slowly
time is made to go, and one shorter than a picture, a sixtieth of a second,
may be missed. A window or a page that is not seen draws nothing, and is
silent meanwhile.

On a desktop the samples are made here and handed to the sound card by `cpal`,
the one dependency taken for it: ALSA on Linux, WASAPI on Windows, CoreAudio
on macOS, with nothing in C to compile. In a browser each wave is an
oscillator of the browser's own, and the page starts muted: a browser lets a
page be heard only after a person has clicked on it.

## Checking the AVR

The nightly build runs 1,000 random programs on the Rust engine and on simavr,
and compares the voltage on every pin at each of 1,500 cycles. The programs mix
every kind of instruction but calls and returns, and end by showing all the
registers and flags on a port. Where simavr 1.6 strays from the datasheet, the
test leaves the case out and says why.

Neither engine models the input synchronizer yet. On the chip, a pin written by
one instruction is not seen by an `IN` right after it.

Timers and interrupts are checked twice. First by programs written by hand,
short enough to count every cycle from the datasheet: when an overflow
interrupts, when a PWM pin goes up and down, how long it takes to get into a
handler and to wake up. Then against simavr, also nightly: 600 timers, in any
mode and on any clock, interrupting a program that sleeps, with a handler made
at random; 300 programs interrupted by pins that move at random; and 200 square
waves a timer puts on its pins.

There simavr 1.6 is not exact to the cycle. It gets to a handler in no time,
where the chip takes 4 cycles; it writes a register when the instruction begins,
not when it ends; its prescaler starts over with each timer. So these compare
how often an interrupt comes, from which vector, in what order and with the chip
in what state, give or take a few cycles, and not every cycle. simavr has no
phase correct PWM and puts no PWM on the pins, only square waves: the PWM of the
Rust engine is checked against the datasheet alone. No chip was on the desk for
any of it.

A timer does not count cycle by cycle. It works out when it will next have
something to say, a flag or a pin, and the engine goes straight there: a chip
asleep between two interrupts costs nothing.

The serial port is checked the same two ways. By hand: each bit of a frame on
`TXD` at its cycle, in every format and at any divisor; the three interrupts,
when each comes and what clears it; a wire from `TXD` to `RXD` that brings every
byte back; a frame whose stop bit is low, and bytes that come with nobody
reading. Then against simavr, nightly: 400 programs that send, by polling or
from either interrupt, and 400 that are sent frames at any instant, some of them
sending each byte back.

simavr 1.6 has no wire there. It hands a byte over whole when `UDR0` is written
and takes one whole: nothing shows on `TXD` and nothing is read from `RXD`. It
counts every frame as having a parity bit, and counts it when the rate is
written, not when the format is. It keeps `UDRE` down for a whole frame, and
asks for that interrupt once a frame, where the chip asks for as long as there
is room. It has no frame or parity errors, and an overrun only after 64 bytes.
So what is compared is the bytes, their order, the flags read with each and the
vector each interrupt comes from; and the cycle a frame ends at, give or take
two, only where simavr counts a frame as the chip does. The wave on the pin, the
sampling of what comes, the errors and the overrun are checked against the
datasheet alone. One thing the datasheet does not say was decided: the clock of
the transmitter is never started over, so a frame begins on its next tick, up to
a bit after `UDR0` is written.

I²C is checked the same two ways. By hand, the two wires are compared cycle by
cycle through a START, an address, data both ways, each answer, a repeated
START and a STOP, at several bit rates, with every status code. The datasheet
gives the period of SCL and the order of things, not the cycle of each edge:
where in the period SDA moves, and how long after a write the first edge comes,
were chosen to keep its setup and hold times and are written down in
`engine-avr/src/twi.rs`. No chip was measured.

Against simavr, nightly, 300 programs talk to a small memory on the bus, as
master, at random bit rates, polling, interrupted or asleep, and what they see
is compared: each status code and each byte read, in order. Nothing else can
be. simavr 1.6 does not put I²C on the pins: it hands whole bytes to whatever
is hooked to it, and takes 9 µs for each step whatever the bit rate, so bit
times, the wires, a held clock and two masters are checked against the
datasheet alone. And it strays in three places, left out of the comparison:
after an address sent to write it gives the status of data, 0x28 and 0x30, for
the chip's 0x18 and 0x20; its data register starts at 0 where the chip's starts
at 0xFF; and its flag stays up once the program has written it down, so a
program that polls it too soon reads an old status.

The SPI is a master only, and its bits are levels on the pins at exact cycles:
a part on the bus reads MOSI and SCK as it would read any pin, and answers on
MISO. The datasheet draws the edges of a byte but gives no cycle for them, so
the cycles come from what people measured. At the clock divided by two, the
tests hold the flags, the byte read and a second write to what an `ATmega32U4`,
which has the same SPI, showed 16, 17 and 18 cycles after a write, and to the 18
cycles from byte to byte a scope shows on a 328P. Taken to hold, with nobody's
measure found: the same rule at the slower rates and with the second edge
sampling; MOSI high before the first byte; and SS, as an input, taking the chip
out of master mode for as long as it is low, with the byte under way lost.

Against simavr, nightly, 300 masters in any mode, bit order and rate send a few
bytes, waiting for the flag or from the interrupt, asleep or awake, to a slave
whose every answer depends on all it was sent. simavr 1.6 has the SPI byte by
byte: a byte takes it 100 µs whatever the rate, and nothing moves on MOSI or
SCK. So on the Rust side the slave is on the bench and reads the pins, in
simavr it is handed whole bytes, and what is compared is the bytes that came
back, the vector, how often it interrupted and the flags left, not the cycles.
Left out, because simavr does not do as the datasheet says: a byte written over
another, which it lets through with no `WCOL`; the flags going down only after
`SPSR` was read with them up; and SS pulling the chip out of master mode. Those
are checked against the datasheet and the measures alone.

The EEPROM, the watchdog, the converter that starts by itself, the sleeps deeper
than idle, the comparator and a timer that counts its pin are checked the same
two ways: by hand in `engine-avr/tests/chip.rs`, and nightly against simavr in
`engine-simavr/tests/simavr/chip.rs`, which says at each test what simavr 1.6
has not or has wrong. Against simavr: 150 programs read back what they wrote to
the EEPROM, and 100 wait for it to be ready; 90 are interrupted or reset by the
watchdog; 200 measure eight inputs each, against the supply and the 1.1 V, and
120 let the converter run free; 120 sleep in any of the six ways and are woken
by a pin or by the watchdog; 200 follow the comparator through 40 moves of its
voltages; and 200 timers count 40 edges of their pin.

Against the datasheet alone, because simavr does otherwise: the modes of an
EEPROM write, how long `EEPE` stays up and the cycles the processor stops for,
simavr copying the byte at once; `WDIE` staying up after an interrupt without
`WDE`, and the rate changed under a running watchdog; a flag of a timer starting
the converter, which simavr has not; `AREF` with nothing on it, which simavr
measures against 3.3 V; what does not wake a sleep and how long the crystal
takes, every sleep being the idle one to simavr; a match of a timer that counts
its pin, which simavr tells of a count late; and BREAK, which simavr steps over.

What was decided where the datasheet leaves room. A reset, by the watchdog or
by the pin, takes one cycle, with no start-up time, and the watchdog's leaves it
on at 16 ms. A program starts at address 0, with no bootloader before it, unless
the engine is told there is one. SPM takes one cycle, and a page 4.5 ms to erase
and as long to write, the most the datasheet gives. Going to the part of the
flash that was written, or reading it, before it is let in again stops the run:
the chip reads something there, and nobody says what. Waking from power-down or power-save takes 16 384 cycles, the start-up
of the crystal as an Uno is fused, and 6 from standby; a wake once begun goes to
its end, and if the level that began it is gone by then the program goes on
with no interrupt. An edge of INT0 or INT1 does not wake a sleep deeper than
idle, as the datasheet says, though chips have been seen to wake. `AREF` with
nothing on it gives the highest number for any voltage above ground. The output
of the comparator follows its inputs two cycles later, and a timer counts an
edge of its pin three cycles after it. BREAK stops the run, saying what it is:
with no debugger the chip would go on, but a program gets there by mistake.

## The serial port and its monitor

On an Uno, pins 0 and 1 go to a second chip, which turns the serial port into
USB. On the bench that chip is a part like any other, `UsbSerial` in `parts`. It
reads the wave the microcontroller puts on pin 1, bit by bit, and puts on pin 0
the bits of what is typed, through the 1 kΩ the board has there. Anything else
wired to those pins sees the same bits, and wins over it, as on the board.

No contract changed for it: an engine still only drives pins and is told
voltages. Two things go around the bench, held by whoever built it. A `Line`,
where the bytes that were decoded come out and the ones typed go in. And how the
chip is set, rate, bits, parity and stop bits, which the AVR engine tells aside,
so the monitor follows the program and has no rate to choose. The real converter
has to be told the rate, and shows garbage at the wrong one; this one does not.

With nothing typed and nothing said it has no next event, so a program that does
not use the serial port does not pay for it.

`plot.rs` reads the same characters for the plotter of the monitor. A line
counts when all it says are numbers, each with a name before a colon or none,
and at most a short unit after; any other is text and draws nothing. A curve
goes by its name, or by its place among those with none. There are eight at
most, over the last 2000 lines, and the line, not the time, is across: what a
program says at each turn is evenly spaced, as in the Arduino IDE.

## A real board

An Uno has a small program in the last 512 bytes of its flash, optiboot. A line
of the serial port resets the board, through a capacitor, and after an external
reset optiboot listens for a second at 115200 baud, to a part of STK500, the
protocol of a programmer of Atmel's. `flash` speaks it: it resets the board, sees
that the chip is the one of an Uno, writes page by page, reads everything back,
and lets the program run. What was not read back equal is not called sent.

A Nano has optiboot too, or the bootloader from before it, ATmegaBOOT, which takes
2048 bytes and listens at 57600 baud. Nothing tells which before one answers, so
the speed of the port is changed and the other is tried when the first is silent.
A Mega has a bootloader of 8 KB that speaks the second version of the protocol, at
115200 baud. How each board is spoken to is a `Way`.

It opens no port. Whoever has one lends it as a `Transport`: write, read for so
long at most, move the lines, tell the time. It is `async`, as a browser needs;
on a desktop nothing in it ever has to be waited for twice.

optiboot forgives little. A command that does not end where it takes it to end
makes it give up and start the old program, and before it listens it blinks the
LED for 0.4 s, in which the chip keeps three bytes. So there is never more than
one command on its way, and the first is asked again only after the blinking.

It is tested against two boards. `Fake` answers as optiboot does, with time that
is counted and not waited for, and can be made to lose any byte, stop, be
unplugged, or have a page that is worn out. And the real optiboot runs in
`engine-avr`, with each bit put on its pins: the blink is sent to it, the page is
written by its own SPM, and the chip then blinks. The largest program
goes the same way. What only a board on the desk can say is what is around the
chip: the capacitor, how long the crystal takes, what the chip on the USB side
does with the lines, and what each system does with the port.

In `app`, `ports.rs` has the ports of a desktop, through `serialport`,
`webports.rs` those a browser lets a page use, through Web Serial, and
`board.rs` the panel. The panel knows only the trait `Ports`: a list, and
sending to one of them by its name, each of which posts what comes of it. So its
tests plug in what they like, and what is sent arrives at `Fake`. On a desktop
listing and sending go on a thread each, and the listing opens nothing: opening
the port of an Uno resets it. A page is told of no port until the person picks
it, and has to ask for that in the click itself. `scripts/web-test.mjs` gives the
page a `navigator.serial` with a bootloader behind it, `scripts/web-tests/fake-uno.js`, and
compares its flash with the program. It runs no program, so for the test of the
wiring it says what `scripts/web-tests/crossing-table.json` has: what the simulated
table of `crates/selftest` answered, with an LED the wrong way round.

The serial monitor listens to the real board through the same trait. A port has
one use at a time, so `Board::attend` owns it: it opens the port when the monitor
wants it, lets go of it when a program is to be sent, sends once it is closed,
and opens it again after. Opening resets whatever is on the port, so it is never
done on a guess: with several things plugged in and no Uno among them, the person
picks. On
Linux the way through the system is tested too, with `Fake` at the other end of
a pseudo-terminal. The words of the panel for what went wrong are its own, in
both languages, and those of `flash` are for a terminal.

`selftest` feels what is wired to a real board. A small program of ours goes to
it, pulls each pin up or holds it low, and tells which others felt it; the same
program in the simulated chip, wired as the project, tells what that should have
been. Where the two part, faults are put into the project one at a time until
the simulated board says the same. `docs/wiring-test.md` has what is safe to do
to which part, and what an Uno alone cannot tell.

Its `compare` runs the same program on both boards and tells where they part:
what they say, line against line, or, when the program says nothing, the levels
of the pins, which a few instructions put behind the program send as it runs.
`docs/real-and-simulated.md` has how, and what it cannot see.

Both are in the panel of the real board, in `selftest/panel.rs` of `app`, and an
assistant asks for them in `selftest/tools.rs`. What is done on the port is an
`Errand`, the same for a desktop and a page, and each of the two only opens the
port for it: `Ports::visit`. `Board` keeps the port to one use at a time here too.
What the board said is worked out in the window, one step in each frame, and the
simulated board runs a little ahead of the real one meanwhile, so nothing waits
on a thread that a page does not have.

## The oscilloscope

Samples would be a compromise: at one a microsecond a bit of a WS2812 is lost,
and a second of them is a million. The bench goes from event to event, so it
notes the moves instead. `Bench::watch` puts a probe on a net, and
`Built::watch` on a pin, a hole or a leg. A probe changes nothing in the
circuit; it keeps a `Moment` each time its voltage moved, with the instant in
picoseconds and the voltage before and after. Between two of them the voltage
goes in a straight line, and the curve of a capacitor is as many as the bench
takes to follow it. What is seen does not depend on the pace of the window.

The app takes the moments after every step of at most 1 ms, into a `Trace` for
each point: the last 131 072 moves, and for what is older how low and how high
it went in each millisecond of the last minute. A trace that only ever is at a
logic level, by the thresholds of the chip, is drawn as one. Edges come from
the same thresholds, or from the middle of the swing where it is smaller than
that, and readings, triggers and cursors go by edges.

`decode.rs` reads a bus off the edges as a device on it would: UART in the
middle of each bit, I²C by its starts, stops and rising clocks, SPI at the
edge its mode says. The rate of a serial line is the one its chip was set to
on pins 0 and 1, and elsewhere the one of its shortest pulses.

`run` of the assistant goes by the same probes, in `mcp/watch.rs`. It keeps no
samples: a `Count` for each point adds up edges and pulses as they come, so
its numbers are exact for any length, and only for a bus are the edges kept,
until what they say was told.

## The program and its source

A bench holds a project and a program, and undo keeps both: a step back
brings the circuit and the program it ran. What a program was made from is
not on the bench. One place knows it, the driver of GitHub in `app`, which
has to publish it: the source a project came with, the one a followed file
has beside it, and the one built in the window. The code shows among the
files of the project, as what that place answers for the program running, and
so follows undo, an example opened, and a file an assistant wrote again.

The compiler is `firmware` in `app`, and the window and the server have the
same. On a computer, `firmware::here` runs avr-gcc or arduino-cli, on a thread
of its own so the window goes on drawing. In a page, `firmware::page` asks the
script in `web/compiler`, which runs avr-gcc built to WebAssembly in a worker:
one module for the compiler, one for the assembler and one for the linker, each
made anew for its step, because a program there cannot start another. Both
answer with a HEX and what was said, and leave the way back to the lines.
[Compiling in the page](compiling-in-the-page.md) has the rest.

## Two hands on one project

A window and `protobench mcp` are two processes, and what they share is the
project file. Each remembers the project as it and the file last agreed, so it
can tell what it changed from what the other did. `Project::merge`, in
`project`, puts the two together part by part and wire by wire, by name and by
ends. The window does it when the file was written again; the server does it
before it lays a circuit, in what the assistant told, so that wires and places
are found around what the person did. A lock on a file in Protobench's own
folder keeps the two from writing at the same moment, and is held only for that.

The same merge makes undo of one hand only: when an assistant changes the
project, its change goes in every version undo keeps, and what is left between
two of them is the person's.

Who is connected is told in that folder too, a file for each server and a lock
it holds while it runs. The system lets go of the lock of a process that was
killed, so nobody is said to be there who is not, with no heartbeat to miss.

## Looking inside

`engine-avr` lets anyone look at the chip and changes nothing by being looked
at: reading a register that way does not do what reading it does to a program.

A place to stop is an instruction taken out of the table of decoded ones. The
engine already had to look whether there is one, for what lies past the end of
a program, and only when there is none does it ask whether it is to stop. So a
program with no place to stop pays nothing, and one with some pays only there.
It stops before the instruction, with `Paused`, and does it when it goes on.

The way from an instruction to a line is the debug information the compiler
leaves in the ELF, DWARF, which `app::debug` reads by itself: lines, functions
put inside others, where the way back is on the stack, and the variables with
their types. It is read rather than asked of `avr-objdump` because it is then
the same whichever compiler was found, it has the types, which the text of
those tools does not, and there is nothing to run at each stop. `-g` changes no
byte of the program. A sketch comes mapped to the lines the person wrote,
since what is generated from it says so.

A step by a line puts a place to stop at every other line and runs to the first
it meets; over a call, the ones met deeper in the stack do not count. What the
compiler moved, joined or kept in registers is told as it is: a variable with
no place in the memory is named among those that have none.

`firmware` keeps the way back of the last programs it built, in memory. It is
believed only for the very program that is on the bench: a source beside a
`.hex` that no longer makes it says so instead of showing wrong lines. A
project carries no debug information, so the source is compiled again to have
it. A page would fetch its compiler for that, so it waits for a line to be
marked, and until then the chip is gone through by instructions.

## Features

What the window has is made of features, each in its own file with a
`pub(crate) const FEATURE`, and `app::features` is the one list of them. The
palette, the keys and what a report calls things are read from there, and
nothing else names a feature. How to add one is in
[adding-a-feature.md](adding-a-feature.md).

A key that does something on the bench is the shortcut of an action, and all of
those are read in one place, `app::keys`, which hears none of them while a sheet
or the palette is over the bench. Of the actions whose shortcut a press is, the
one with more keys held is meant; one that means nothing now leaves the key
where it is.

What else reads a key does it for what has the keyboard then, and nothing else:
a field that is typed in, a list or a menu that is gone through with the arrows,
what is in the hand, which turns with R and is given up with Escape, and the
clipboard, which a system tells of as such and not as keys.

## The palette

What Ctrl+K finds is every `Action` of every feature: its names in both
languages, other words for it, its sign, the key that does the same, why it
cannot be done now, and the function that does it, which is the one its button
or key calls. The parts come from the same catalog as the list of parts, and are
found by the same words and by what the guide says of them. What is on the
bench, the examples, one's own projects and the guides are in
`app::palette::places`. While the palette is open it takes every key before
anything else sees one.

A new thing the window can do is one more action of its feature, and nothing
else: [adding-a-feature.md](adding-a-feature.md) tells how. What a phone or a
browser does not have says so in `unless`, and stays in the list, dimmed.

An assistant has no use for it: what it can do is told by the tools of the MCP
server.

## In a browser

The same window compiles to WebAssembly, and CI opens it in Chrome and watches
it blink. That holds because the path a project takes, from file to picture, is
all Rust, with no threads, processes or C.

What stays out: simavr is only for checking, and ngspice is a C library. In a
browser ngspice would have to be compiled to WebAssembly by itself and called
through the same `Circuit` trait. Until then a browser has the built-in solver.

## GitHub

A project is published to a public repository on GitHub and opened from one.
`publish` says what to ask of GitHub and what its answers mean, and sends
nothing: a flow hands out a request and is given the answer. So the same code
is driven by a thread on a desktop, by `fetch` in a browser, and by a GitHub in
memory in the tests, where nothing leaves the machine. The window is told the
time and what is on the bench on every frame, and decides from that alone when
a project is sent. [open-projects.md](open-projects.md) says what the rules
are.

The versions of a project come the same way. Those on GitHub are its commits.
Those of a project that is on no repository are kept by `publish` too, in
whatever drawer it is handed: a folder on a desktop, the storage of the page in
a browser, memory in a test. Both are listed, opened and gone back to with the
same types, so whoever shows them does not ask where they are. What changed
between two is worked out in `project`, from the projects.

In the window, `history.rs` reads them, a few at a time and by lines of its
own, so a long list does not hold up what is being sent. The files of a version
never change and are public: they are read as they are, which counts nothing
against what GitHub answers in an hour. `versions.rs` is the list, and `past.rs`
the bench of the version that is looked at. That bench takes the place of the
person's only while it is drawn, and `marks.rs` draws over it what is different
on the person's: each thing where it was, or where it is when it came after.
What saves, sends, follows a file or talks to
an assistant runs before, and never sees it.

One thing a browser cannot ask GitHub itself: to connect an account with a
code. `services/github-relay` passes those two requests on, and nothing else.
It is the only part of Protobench that runs on a server, and it holds nothing.

## When it breaks

`report` makes a report of a fault out of three things: what the app runs on,
the last things the person did, and the fault itself. The window compares what
it is like on each frame with what it was like on the one before, and tells
what changed by names written in the code; a click and a key are told before
anything is done with them, since that may be what breaks. No other part of the
window has to say what it does.

Whoever catches a fault hands it over raw, and the only way to make a report of
it takes out what is private. A report is sent only as something a person agreed
to, by a line the app gives: a test has one that keeps what it is given. The
person is shown the event of Sentry itself, to the letter, and not a text that
stands for it. [privacy.md](privacy.md) says what is in it.

`faults.rs` of the app catches what breaks. A panic leaves nobody to ask, so
the report is made inside of the panic hook, out of what the window left ready
on the frames before, and it touches no lock that whatever broke could be
holding. A desktop writes it to a file for the next start. A page hands it to
`protobenchStopped`, in `web/index.html`, which asks with plain HTML since
nothing drawn by the bench moves any more. `reports.rs` asks everywhere else,
and is the only one that calls a report agreed to.

Reports go to the address in `PROTOBENCH_REPORTS_DSN` when it is built, which
is what Sentry calls a DSN. The CI gives it to the page that a push to main
builds, which is the site, and to the commands of a release. Without it, as in
a pull request and in a build of your own, nothing is ever sent, and the window
does not offer to. The test of the page in a browser lets it reach nothing
outside, and fails if it tries.

## The schematic

`Netlist`, in `project`, says which legs and pins are joined and what each of
those joints is called: `GND`, `5V`, the pin of the board it is on, or `N1` and
on. It asks `Paths`, which already tells a person where a current goes, so there
is one answer to what joins what. A list of connections, or a file for a tool
that draws boards, starts from it too.

`schematic` draws it, with nobody arranging anything. The board is in the
middle with only the pins that are used, what tells it something is on the left
and what it drives on the right. The supply is always up and ground down, each
with its sign, so no wire runs to them. Parts that wires hold together make a
cluster: its columns are how far each part is from the board, and its rows
leave as many wires straight as there can be. The wires are then drawn at right
angles, where a step, a corner and a crossing each have a price. A net with no
way under a certain price is told by its name at each end, and the drawing
starts again.

It is all whole numbers on a grid, in an order only the project decides, so the
same project gives the same drawing on any computer, and a part put down last
leaves the others where they were unless they are joined to it. The symbols are
those of the IEC. The tests read each drawing back as a person does, by where
its lines meet, and what they find has to be the netlist: for every example,
and for circuits made at random.

The window paints the same shapes with its own colors, and draws again only
when what is joined, or what a part is or is called, has changed: a part that
moves on the desk changes nothing. It marks one thing at a time in both views,
through the netlist: a wire, a hole and a pin of the bench are all a net of the
drawing. What is written of a net is its average voltage, as the inspector
tells it, found from ground up through the parts whose voltage is known.
`Schematic::notes` finds the empty places for it.

It leaves the window as an SVG, which `schematic` writes, or as a PNG. For that
one egui is asked for the same painting in a context of its own, and its
triangles are filled in by the processor: with no graphics card in it, a
drawing gives the same bytes anywhere, a browser too.

## Putting a circuit in order

`arrange` takes a project and answers the same circuit with fewer wires, on a
breadboard or without one, or why it cannot. It is a function of the project
alone: no window, no clock and the same dice every time. The nets of what comes
out are compared with those of what went in, and a different one is never given
to anybody. How it decides is in [arrange.md](arrange.md), in words for whoever
uses it.

Places come from `view`: the holes a hand would find under a part, the body it
has there and where its legs end on the desk. So a part that is drawn another
way is arranged by what is drawn, with nothing to change here.

In the window what was found is a second bench, with a simulation of its own. It
takes the place of the person's while it is drawn, as an older version does, and
nothing of it is saved. Only using it changes the project, by the same way as any
other change.

## What is wrong with a circuit

`findings` in `protobench-project` looks at a project and lists what is wrong
with it. It is the only place that decides that: the window and an assistant
both tell what it found. Each finding has what is wrong and how much it
matters: it breaks something, it does not work, or it is worth knowing. It also
has the parts, the wires and the pins it is about, and `Finding::words` puts it
in words: what is wrong, why it matters and what to do.

Most of it is in the wiring. Wires make nets, and each way through a part is
metal, a contact, a transistor, a diode, an LED or something that resists. What
is wrong is then what can be reached from where: an LED is bare when there is a
way from something that feeds it, through it, to something that takes the
current, with nothing on it that resists. Nothing is simulated for this, so it
holds for a button nobody pressed yet.

The rest takes a run. A `Record` takes note of each step of a run, and its
`Facts` tell what went over a limit in the last second: a part, a pin, all the
pins together or the supply. They also tell what the program does with each pin.
The simulated chip is asked for that, not the source, so it is the same for C,
for a sketch and for a file somebody compiled elsewhere. A port is read whole,
all eight pins of it, so the bit a program is after is found in the mask that
follows the read. Where there is none that can be told, the pin counts as used
and is not said to be read. A pin is said not to be used only after three
simulated seconds, because some programs wait before they get to all of theirs.

What was measured and what the wiring shows can be the same thing: an LED with
no resistor also takes too much from its pin. It is told once, by its cause,
with the current that was measured. It is all looked at again only when the
project or the facts change, and not at every frame.

The window shows it in three places, all in `problems.rs` of the app: the
button that counts it, the list, and the marks over the bench. A mark stands
over the parts a finding is about, or over its wires or pins when it is about no
part, and there is one for each place, of the worst that is wrong there. What is
only worth knowing is marked while the list is open: a part that was just put
down is not a mistake yet.

`cures.rs` in the app makes the changes that put a finding right, for the button
in the list and for the `fix` of an assistant. It is not trusted to know that
they do: each one is made on a copy, `findings` looks at the copy with what is
known of the program, and the change is offered only when the finding is gone and
nothing that matters is new.

## Why a part does not work

`why` in `protobench-project` answers a question a person asks of one part: this
light should blink, this motor should turn when that button is pressed. It
follows what the part needs, from what drives it to what it shows, and stops at
the first thing that is missing. Each `Step` says what was looked at, whether it
passed, and what was measured that tells: a voltage, a current, how often a
second, or the bit of the register that makes a pin an output. `Step::words`
puts it in words, and a step that broke on something `findings` knows of carries
that finding, so that its fix is one click away here too.

What each part is there to do and what it needs for that is in its folder, under
`deeds`: a servo wants its legs joined, 4 V, a pin that sends it pulses of the
right length, and to have moved. A folder that says nothing it is there to do is
no part, so one that is added cannot be without it.

Where the current of a part comes from and where it goes is found in the wiring,
through resistors, contacts, transistors and relays, and each of those that is on
the way has to do its share: a transistor its base fed, a relay its coil. What
the pins do is asked of the chip, never of the source. What was measured comes
before what was reasoned: when enough current goes through a light, nothing that
is not understood of the way there is told as a fault.

A `Record` keeps the last ten simulated seconds for this, in pieces of a fifth
of a second that also end when something is pressed or let go. So a light that
was lit an hour ago does not count as working, and what the circuit does with a
button held can be told from what it does without. When what is missing is only
that nobody pressed the button, the step says that, and not that something is
wrong.

Ten seconds do not say when something stopped. Where the step that broke is a pin
that stands still, `Answer::sought` is what to look for with `Built::search`, in a
bench that remembers its run: the last change of that pin.
`Answer::worked_until` says of what was found whether the pin was until then as it
has to be, or never was.

Of an instant the bench went back to, nothing may be left of the ten seconds
before it. `Record::recall` knows them again: the bench does them once more, and
what each step counted is noted as it was the first time.

## The scenarios

`scenario` reads what a person does on the bench and what must then be true,
and tries it: [scenarios.md](scenarios.md) says how it is written. A file is
read against the project it is about, so a part nobody has is told by its line
before anything runs.

A `Player` is what goes through one. It has no bench: at each millisecond it
says what is to be done, and is told what the bench counted in it, the same
tallies the findings are made of. So whoever has a bench plays it, a window
with one that is running or `run()` with one of its own, and both judge alike.
What came of it has nothing of the computer it was tried on: two goes are
compared for being equal, and a test does so for each example.

## What too much current does

`Built::did` counts what each part did in a step, and by it `Built::harms` says how
hot each part, pin and wire got, from 0 to 1. An LED warms by how many times over
its limit it is, a resistor by the power of a quarter-watt one, on average; a
capacitor the wrong way around takes three seconds; a pin over 40 mA and the
wires of a short circuit glow at once. All of it cools when it stops.

Nothing of it changes the circuit. Who wants parts to burn asks for those that
are `lost` and calls `Built::burn`, which opens the branches of a part in the
solver (`Change::Open`); `Built::replace` closes them again. The heat and what
burnt are part of the state of the bench: gone back to before it burnt, a part is
whole, and as warm as it was.

`Built::burnt_by` says what burned a part: the most it took while it warmed. A
current is over its limit only while it flows, and nothing flows through what is
burnt, so by the currents alone the circuit would look right again. `Record` takes
note of it with each step, and it is a finding of its own, `burnt`, until the part
is replaced. An edit makes another bench, and `Built::burn_by` takes to it both
what burned and by how much.

`view::Suffering` is how the bench is told of it. What it adds to a picture are a
color for each thing that is hot, and one draw of at most 256 instances that face
the eye: smoke, glows and marks. With nothing hot there is no draw, no buffer and
no mesh, and a test counts them. `is_calm` puts a mark and a color in the place of
all that moves. Portraits and snapshots never show any of it.

## What is done of the first phase

- [x] Contracts, scheduler, nets and power
- [x] Conformance checks
- [x] An AVR engine in Rust that passes them
- [x] simavr, a separate process, behind the same trait
- [x] A contract for circuit solvers, and one in Rust for resistors, diodes,
      transistors and capacitors
- [x] ngspice, a C library, behind that contract
- [ ] Contracts 1.0

The contracts stay open to change until all three kinds of engine pass.

## Not decided yet

- When the window should reach for ngspice, and how it gets installed.
- What freezes contracts 1.0. All three kinds of engine now pass, and timers,
  interrupts, the serial port, SPI and a bus of two wires, I²C, fit with no
  change to them. What a bus told bit by bit costs is events: one that is much
  faster, or two processors on one, may want whole bytes to cross the bench,
  which the contracts cannot say yet.
- Whether a line of bytes, such as a serial port, belongs in the contracts. For
  now it is a handle beside the bench, and only the window holds it.
- How a separate process exchanges data in batches. One round trip took about
  25 µs in a prototype, too slow for one per pin change.
- Radio is planned by packet. The wave will not be simulated.
