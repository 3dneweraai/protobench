# Instruments

## The oscilloscope

The square wave at the top of the window, or the key O, opens an oscilloscope
under the bench. Put it on up to four points, by their names or by a click on
a pin, a hole or a leg: it draws volts, or high and low where that is all
there is, and reads the frequency, the duty and the extremes of each. It sets
itself; the time base, the trigger, a single shot and two cursors are there
for the rest. Choose UART, I²C or SPI and what the bus says is written under
its traces, byte by byte, and listed.

## The serial monitor

The serial monitor writes what the board says, or draws it: lines of numbers,
such as `512` or `asked:4000,there:2722`, become curves, as in the Arduino
IDE. The example *Filter* shows both: a fast PWM that a capacitor makes into a
steady voltage.

## The logic analyzer

For more than four points, or more than an oscilloscope waits for, there is a
[logic analyzer](analyzer.md): the key C, or its button in the head of the
oscilloscope.

## The generators

To put a wave or a message on a pin with no program for it, there are
[generators](generator.md): the key G, or their button beside the one of the
analyzer.

## The spectrum and the Bode plot

What a signal is made of, and what a filter does to each frequency, are in one
[sheet](spectrum.md): the key Q, or its button beside the others.
