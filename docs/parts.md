# The parts

All of them work, not only look right: resistor, potentiometer, ceramic and
electrolytic capacitors, diode, NPN transistor, push button, switch, rotary
encoder with its button (KY-040), membrane keypad of 4 × 4 keys, light,
temperature, distance (HC-SR04) and motion (HC-SR501) sensors, temperature and
humidity on one wire (DHT11 and DHT22), LEDs, RGB LED, a strip of eight lights
of any color (WS2812, sold as NeoPixel), 7-segment display, a 16 × 2 LCD and a
128 × 64 OLED (SSD1306) on I²C, a buzzer that beeps by itself and a passive
one that plays the note it is given, servo, DC motor, relay and a shift
register (74HC595). The chip has its digital pins, its analog converter, its
three timers with PWM, its interrupts, I²C and SPI as a master, and its serial
port, with a monitor in the window to read what it says and type to it. What it
does not do yet, such as being a slave on a bus, stops the program and says so.

[`examples`](../examples/) has a project for most of them, each with its firmware in C, and
`examples/sketches` the same as Arduino sketches.
