# The parts

All of them work, not only look right: resistor, potentiometer, ceramic and
electrolytic capacitors, diode, NPN transistor, push button, switch, rotary
encoder with its button (KY-040), membrane keypad of 4 × 4 keys, infrared
receiver with its remote control of 21 buttons (VS1838B, NEC), light,
temperature, distance (HC-SR04) and motion (HC-SR501) sensors, a sensor of tilt,
turning and pushes (MPU6050) on I²C, temperature and humidity on one wire (DHT11
and DHT22), a clock with its battery and its alarms (DS3231), an older one
(DS1307) on I²C, LEDs, RGB LED, a strip of eight lights
of any color (WS2812, sold as NeoPixel), 7-segment display, a 16 × 2 LCD and a
128 × 64 OLED (SSD1306) on I²C, a buzzer that beeps by itself and a passive
one that plays the note it is given, servo, DC motor, stepper motor
with its driver (28BYJ-48 and ULN2003), a larger one of four wires (NEMA 17) and
the driver it needs (A4988), a supply of its own for what the board
cannot feed (5 to 24 V), relay and a shift register (74HC595). The chip has its digital pins, its analog converter, its
three timers with PWM, its interrupts, I²C and SPI as a master, and its serial
port, with a monitor in the window to read what it says and type to it. What it
does not do yet, such as being a slave on a bus, stops the program and says so.

[`examples`](../examples/) has a project for most of them, each with its firmware in C, and
`examples/sketches` the same as Arduino sketches.

## The push button

It is the common one, of 6 or 12 mm, with four legs. They are two contacts of
two legs each:

```text
        10    12
   f    o      o
   gap  |      |     each contact is one piece of metal across the gap
   e    o      o
        10    12
```

The legs that face each other across the gap, `e10` and `f10`, are always
joined. A press joins `10` and `12`, which are two columns apart. That is how the
Omron B3F and the E-Switch TL3300 are made, by their datasheets, and how KiCad
draws both sizes.

A project names one leg of each contact, at opposite corners: `"legs": ["e10",
"f12"]`. The other two are where the part puts them. They take their holes, and a
wire on their column is joined to the button, as on the table.

**Older projects** have both legs in one column, `["e10", "f10"]`. That is read as
a button with two legs, and it works as it always did: it opens, simulates and
checks the same, and nobody's file is changed. Dragging it to another place, or
arranging the circuit, puts it on four legs. The [guided assembly](assembly.md)
does so by itself, in the steps and not on the bench. A button anywhere else that
is not two opposite corners has two legs too. One that was written by hand at two
opposite corners now has the other two legs.

Buttons with two legs exist (Omron B3F-6000), and so may others with four that
are joined another way. If yours is always pressed, turn it a quarter.
