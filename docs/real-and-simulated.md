# The real board against the simulated one

The same program runs on a real Uno, Nano or Mega and on the simulated one, and Protobench
shows where they part. Where they do is either something on the table that is
not on the bench, or something the simulator gets wrong, and both are worth
knowing. The engine is `crates/selftest/src/compare.rs`; it opens no port.

To ask for it, press **U** for the panel of the real board, pick the port, and
press **Compare with the simulated one**: five seconds of the pins, or eight of
what is printed. The board is left with the program of the project. A pin
that does something else is marked on the bench too, as in
[the test of the wiring](wiring-test.md). Of a Mega only what is printed is
compared. An assistant has the tool `compare`.
When all is right on the table and the two still part, the fault may be ours:
**Report this** opens a report with what both boards did, which you read before
you send it. [What goes](privacy.md) is written down.

## A program that talks

What each board says is broken in lines and put side by side. Two lines are the
same when they are so to the letter, or when their numbers are within one
percent, or two of the last digit: no two boards measure the same. A line that
only one of them said stands alone, and those after it meet again. The first
pair that is not the same is the one to look at.

## A program that does not

Its pins are compared, and the program does not know of it. A few instructions
(`crates/selftest/firmware/shadow.S`) are put after it in the free flash, and
two of its vectors lead there: that of the reset, and that of a timer it does
not use. Every 768 µs they look at all the pins at once and send the levels
over the cable. The simulated board runs the very same bytes, so what the
shadow takes of the time, about one part in seventy, it takes of both.

Each look is counted by the clock of the chip, so nothing the cable or the
computer does shows as a difference, and looks that are lost are known to be.

It cannot be done, and the person is told why, when

- the program uses the serial port, for then what it says is compared;
- something is wired to pins 0 and 1, which the levels go out by;
- both timer 1 and timer 2 are in use;
- there is no room in the flash, or the program was not made by avr-gcc.

What a program uses is seen by running it for a second on the simulated board.
One that begins to use the timer later stops being told of from then on.

Not seen: what goes up and down between two looks, but for how much of the time
it is high; the pins of I²C and SPI, which change with every bit; voltages.

## What makes them part

| What is seen | What is told |
| --- | --- |
| A pin the program reads is not the same | The button, the sensor or the wire on it, or a pin nothing holds. It is told first: the rest comes of it. |
| A pin the program drives never moves | It touches 5V or GND, or has too much on it |
| Everything the same, only slower or faster | Timing, and by how much |
| Numbers all off by as much | An offset, and how much |
| Numbers all off by the same share | A resistor of another value, or another supply |
| Other numbers with no rule | The sensors feel something else than is set on the bench |
| Nothing said, or no text | Another program on the board, or another speed |
| Anything else | The moment they part |

These are the likeliest causes and not proofs.

## What was checked, and what was not

The tests run the shadow in the simulated chip behind a program of the
examples, on two boards that are the same and on boards with a pin that touches
GND and a button that is held down; and compare levels and lines made to drift,
stop, slip and scale on purpose. Nobody has a physical board in the CI: that a
real one agrees with the simulated one is what this is for a person to see.
