# Testing the wiring of a real board

With an Uno or a Nano on the cable and the circuit built on a real breadboard, a small
program of ours feels what is wired to each pin, and Protobench tells where it
is not what the project says. The engine is `crates/selftest`; nothing in it
opens a port, and it runs in the desktop app and in a browser alike. There is no
test for a Mega yet: the program that feels the pins is for the chip of the other two.

To ask for it, press **U** for the panel of the real board, pick the port, and
press **Test the wiring**. The board gets the program of the project at the end.
What it finds is
marked on the bench with the sign of USB, and stays there with the panel put
away: a click on the mark tells what the board said, a click on what it said
goes to the place, and **Clear the marks** takes them off. They also go when the
project changes. An assistant has the tool `selftest`. While a project is
[built one step at a time](assembly.md), it is asked of what is built so far.

## How it works

1. **What may be done.** `Plan` works out from the project which pins may be
   pulled up and which held low, or refuses the circuit and says why.
2. **What the board says.** The test program
   (`crates/selftest/firmware/selftest.c`) goes to the board and does one thing
   at a time, as it is asked. It lets go of every pin and tells which have a
   way to 5V. It pulls each pin up through the 20 to 50 kΩ the chip has inside,
   tells how long it took to go up, which pins are high, and the voltage on A0
   to A5. It holds each pin low, with the others pulled up, and tells the same.
3. **What it should say.** The same program runs on the simulated chip, wired
   as the project, and again with the pull-ups, switches, knobs and sensors at
   one end and at the other. What comes out either way is expected to be
   either; the rest has to be as it was.
4. **What is wrong.** When a reading is not what it should be, every single
   thing a hand gets wrong is tried on the simulated circuit: a part the wrong
   way round, a leg or the end of a wire one place over, a wire or a part that
   is not there, two rows that touch. What makes the simulated board say what
   the real one said is what the person is told to look at. Several often do,
   and then all are told, the likeliest first. Up to three things are found,
   one after the other.

The test program takes the place of the person's on the board for some three
seconds. Then theirs goes back, also when the test broke off half way; if that
fails, they are told, and sending it again is all it takes.

## What is safe

A test must not harm a circuit, whatever is wrong on the table. So:

- A pin gives current only through its pull-up, 0.25 mA at most. It lights an
  LED so little that it is hardly seen, and burns nothing.
- A pin held low takes what the other pull-ups give, under 5 mA all together,
  and what the circuit gives it.
- Before a pin is held low it is asked whether 5V gets to it, with four pulses
  of 62 ns. If it does, it is not held.
- A pin that is held low and reads high is let go of within 12 µs: a button to
  5V was pressed just then.
- Every pin is let go of when the board starts and 0.2 s after the last thing
  it was asked for. A cable that is pulled out leaves nothing driven.
- Pins 0 and 1 carry the talk with the board, and are never touched.

These are kept by the program on the board, and not only by who asks. What the
project adds, for each kind of part:

| On the pin | Pulled up | Held low |
| --- | --- | --- |
| Resistor of 200 Ω or more, light or temperature sensor | yes | yes |
| LED, digit, diode or buzzer to GND | yes | yes |
| LED, digit, diode, buzzer, motor or coil from 5V, with no resistor | yes | no: it would take too much |
| Button, switch or key to GND, or to another pin | yes | yes |
| Button, switch or contact of a relay to 5V | yes | no: pressed, it is a short |
| Middle of a knob whose end is on 5V | yes | no: turned all the way, it is a short |
| Capacitor | yes | yes: the pull-up barely fills it |
| Base of a transistor, through its resistor | yes | yes |
| Output of a motion or distance sensor, or of a shift register | yes | no: the two would push against each other |
| Input of one of those, a display, a servo, a strip of lights | yes | yes |

A circuit is refused when the project joins 5V to GND, or has something on
pins 0 or 1.

## What it cannot tell

A board feels only what is on its pins.

- A wire between two holes that no pin reaches, a motor on its own supply, or
  anything else with no way to a pin.
- A button that nobody presses. The parts and the wires that would change
  nothing if they were missing are listed with the result, and not passed over.
- A resistor of the wrong value, unless an analog pin sees what it does, and
  then only when it is far off. An LED with no resistor lights the same, to a
  pull-up.
- A blue or white LED on a digital pin: its voltage is where a pin may read
  either way. On an analog pin it is seen.
- Much of what is on pin 13: some boards have an LED of their own on it that
  pulls it down, and some have not.
- What a shift register, a display or a servo makes of what it is told.
- Which of several things it is, when all of them open the same way.

What is left of risk: two mistakes at once, such as an LED with no resistor
that also goes to 5V instead of GND, may take more than a pin should for some
10 ms.

## What was checked, and what was not

The tests run the program that goes to the board in the simulated chip, wired
to circuits with faults put in on purpose: each has to be told as what it is,
and the examples have to pass, also with other resistors and with their knobs
and switches elsewhere. One test goes through every single fault of four
circuits and sees that no pin ever gives or takes 5 mA for longer than a
microsecond.

Nobody has a physical board in the CI. That a real chip, a real breadboard and
real LEDs stay within what is expected is for a person with a board to see.

## The program

It is compiled by hand and kept next to its source:

```sh
cd crates/selftest/firmware
avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o selftest.elf selftest.c
avr-objcopy -O ihex selftest.elf selftest.hex
```

Its source tells what it is asked and what it answers.
