# The parts

All of them work, not only look right: what each does is measured by the same
circuit that runs the board. They come from
[`protobench-parts`](https://github.com/3dneweraai/protobench-parts), and
[anyone can make others](your-own-parts.md).

<!-- The list is written by `library/update.sh`. -->

- **Basics**: Resistor; Potentiometer; Trimmer; Ceramic capacitor; Electrolytic capacitor; Diode 1N4148; Rectifier diode 1N4007; Schottky diode 1N5819; Zener diode 1N4733A, 5.1 V, 1 W; NPN transistor 2N2222.
- **Inputs and sensors**: Slide potentiometer; Push button; Slide switch; Slide switch with three legs, SS12D00; DIP switch of 4 ways; DIP switch of 8 ways; Limit switch with a roller, KW12-3; Tilt switch SW-520D; Reed switch of glass, normally open, 14 mm; Hall sensor A3144, digital; Rotary encoder KY-040; Joystick module KY-023, two axes and a button; Force sensor FSR 402, round, 18 mm; Flex sensor of 2.2 inches, 56 mm; Hall sensor 49E, analog; Membrane keypad 4 × 4; Light sensor (LDR); Temperature sensor (NTC, 10 kΩ); Distance sensor HC-SR04; Motion sensor HC-SR501; Sound sensor module with LM393, 3 pins; Flame sensor module, 4 pins, with LM393; Gas and smoke sensor module MQ-2; Soil moisture sensor, resistive, with its fork (LM393, YL-69); Rain sensor with its plate (LM393, MH-RD); Water level sensor, 3 pins, 40 mm; Temperature and humidity sensor DHT11; Temperature and humidity sensor DHT22; Temperature sensor DS18B20; Real-time clock DS1307, with battery holder; Real-time clock DS3231, with battery holder; Motion and tilt sensor MPU6050 (GY-521); Load cell amplifier HX711, on its board; Load cell, a 5 kg bar; Temperature, humidity and air pressure sensor BME280 (GY-BME280, 5 V, 4 pins); Temperature and humidity sensor AHT20, board with 4 pins; Temperature and humidity sensor SHT31 (GY-SHT31-D); Temperature sensor LM75A (CJMCU-75); Light sensor BH1750 (GY-302); Analog to digital converter ADS1115, 16 bits, 4 inputs; Current and voltage sensor INA219 (CJMCU-219), 26 V, 3.2 A.
- **Light and sound**: RGB LED, common cathode; LED bar graph; Infrared LED, 5 mm, 940 nm; Laser module KY-008, red, 650 nm; 7-segment display, 1 digit, common cathode; LCD display 16 × 2, with I²C adapter; OLED display 128 × 64, I²C (SSD1306); Light stick, 8 × WS2812B; Active buzzer, 5 V; Passive buzzer; Vibration motor, coin of 10 mm, 3 V; Fan, 40 × 40 × 10 mm, 5 V, two wires; Push-pull solenoid JF-0530B, 6 V, 0.3 A; LED.
- **Movement and power**: Servo motor SG90; Stepper motor 28BYJ-48 with its ULN2003 board; Stepper motor NEMA 17, 1.7 A, 4 wires; Stepper driver A4988, with its heat sink; Power supply; 9 V alkaline battery (6LR61), with a clip with wires; Holder of 4 AA cells with wires, and 4 alkaline AA cells; Holder of 2 AA cells with wires, and 2 alkaline AA cells; Coin cell CR2032, with a holder with wires; LiPo cell 3.7 V, 1000 mAh (503450), with protection; Fuse; Small DC motor, 5 V; Relay, 5 V coil.
- **Chips**: Shift register 74HC595; Digital to analog converter MCP4725, 12 bits.

<!-- And this is its end. -->

The chip has its digital pins, its analog converter, its three timers with PWM,
its interrupts, I²C and SPI as a master, and its serial port, with a monitor in
the window to read what it says and type to it. What it does not do yet, such as
being a slave on a bus, stops the program and says so.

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
