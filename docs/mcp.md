# Building with an assistant

`protobench mcp` speaks the Model Context Protocol on its standard input and
output, one JSON-RPC message a line, in its versions 2025-06-18, 2025-03-26
and 2024-11-05. It is the same program as the window, so what an assistant
builds and measures is what you see when you open the file.

```json
{ "mcpServers": { "protobench": { "command": "protobench", "args": ["mcp"] } } }
```

With Claude Code: `claude mcp add protobench -- protobench mcp`.

The window tells the same, with where the program is on your computer already
filled in and a button to copy it: the star in its title bar, **Build with
AI**.

## Installing

[install.md](install.md) has the line that puts `protobench` on a computer, with a
compiler. `protobench doctor` tells what an assistant needs and whether it is
there:

```
protobench 0.1.0

Firmware: ready. Protobench's own avr-gcc, in /home/ada/.local/share/protobench/avr-gcc/bin, compiled a test program.
Sketches: ready, by arduino-cli in a container of the image protobench-avr-tools. Its libraries, by what a sketch includes: AccelStepper.h, Adafruit_ADS1X15.h, Adafruit_AHTX0.h, Adafruit_BME280.h, Adafruit_BMP280.h, Adafruit_GFX.h, Adafruit_HMC5883_U.h, Adafruit_HTU21DF.h, Adafruit_ILI9341.h, Adafruit_INA219.h, Adafruit_MCP23X17.h, Adafruit_MCP4725.h, Adafruit_MPU6050.h, Adafruit_NeoPixel.h, Adafruit_PCF8574.h, Adafruit_PWMServoDriver.h, Adafruit_Sensor.h, Adafruit_SH110X.h, Adafruit_SHT31.h, Adafruit_SSD1306.h, Adafruit_ST7735.h, Adafruit_TCS34725.h, Adafruit_VL53L0X.h, ADS1X15.h, AHT20.h, BH1750.h, DallasTemperature.h, DHT.h, EEPROM.h, Encoder.h, FastLED.h, GyverBME280.h, HX711.h, INA219_WE.h, IRremote.hpp, Keypad.h, LedControl.h, LiquidCrystal.h, LiquidCrystal_I2C.h, M2M_LM75A.h, MCP23017.h, MCP4725.h, MD_MAX72xx.h, MD_Parola.h, MPU6050.h, NewPing.h, OneWire.h, PCF8574.h, QMC5883LCompass.h, RTClib.h, SD.h, Servo.h, SHT31.h, SoftwareSerial.h, SPI.h, Stepper.h, TM1637Display.h, U8g2lib.h, VL53L0X.h, Wire.h
Window: ready. It is drawn by a graphics card (Vulkan).
GitHub: no account connected. The window asks for one when it opens, to keep your projects; an assistant needs none.

An assistant can build and test here. To give it the bench:
    claude mcp add protobench -- protobench mcp
```

It compiles a small program to know, and does not take the word of a file
being there. It asks arduino-cli which libraries it has, and says how to get
the ones that are missing. It ends in failure when firmware cannot be
compiled, and only then: a computer with nothing to draw the window with still
builds and tests, and gets no pictures.

## What it can do

The tools are made to take few words and few turns. Each has a page of its own
in [tools](tools/), named after it: `build` writes a project, `run` runs it and
reads every current back, `check` tells what is wrong with it, and `show` opens
it in the window.

`path` is the whole path of a project file, and `~/` is the home folder; a path
that is not whole is taken from the folder the server was started in. A tool
that only reads takes `example:<name>` in its place, and says that it changes
nothing (`readOnlyHint`), so a client can let it go without asking each time.

### Both at once

The person and the assistant work on one project at the same time, and neither
waits for the other.

The window that `show` opens follows the project file. Each time `build`
writes it again, the bench changes within about a second to what it holds now,
with its new program: the person watches the circuit being made, and touches
it at any point. The camera stays, and so do what is selected, what is in hand,
the panels that are open and the code being written. The same goes for a file
opened by hand with `protobench my-project.json` and edited in an editor.

It goes the other way too. What the person changes by hand in the window, a
part moved, a value set, a wire taken away, is written to the same file less
than a second after the hand is off it, so the assistant finds it with `read`
and goes on from there.
An example or another project opened in that window is not the file's project,
and is not written over it. With a GitHub
account connected, what is built this way is kept there like any project made
by hand, with the program and the source it was compiled from.

The program goes both ways as well. The files of the window show the
source beside the file, and what the person builds there is written as the
server writes it: `<name>.hex` and its source beside the project, which then
names that program. `read` gives the assistant the code as the person left
it.

**Who is there.** While an assistant is connected, the window says so beside
its title: a green light, the name the assistant gave itself when it connected,
what it is doing now, and for how long it has been quiet. It goes away when the
assistant does, however its server ended. A hollow light is an assistant that is
connected and is on another project, or on none; a click offers to go to its
project. Each server tells this in small files in Protobench's own folder,
`~/.local/share/protobench/live` on Linux, and nothing of it leaves the
computer. A server over HTTP is not told when an assistant leaves: there, one is
taken for gone after ten minutes with no call. A `--hosted` server tells
nothing, and a page in a browser shows nothing of this.

**What it did.** Under the name, the last things it did show for some seconds:
parts it added, changed or took away, wires, a new program, a run, a build that
was refused. A click shows more of them, each with its time. On the bench, the
parts and the wires it changed are outlined in green for six seconds.

**Who wins.** Changes to different things all stay, whoever made them. Of the
same thing, a value of a part, its place, a wire, the last change stays. A part
that both call `D2` is two parts, and the person's gets another name. When both
want a hole, it is the last one's: a wire of the other goes to a hole beside it
that is the same point, a part goes back to where it was, and one that was new
is dropped, which the window or the answer says.

A `build` tells the whole circuit, as the assistant knows it. So the server
remembers what the assistant last read or told of each project, and puts what
the person did since in what it builds: a part the person added, moved, set or
took away stays so, unless the assistant changed that very part. The answer says
what was kept. It goes on being kept until the assistant calls `read`: from then
on it knows, and a part it leaves out is a part it takes away. A `run` also says
when the person changed the circuit since. The code goes the same way: `code`
told again as it was before the person built another does not replace theirs.
A server that just started knows nothing yet, and a `build` with `parts` over a
project it did not read replaces the circuit.

**What it is called, and what is locked.** A part has an `id`, and may have a
`name` of the person's own, 40 letters at most, which is what the window shows
first. It may also be `locked`: then it stays where it is. `read` tells both,
and `build` takes both with each part. Left out, they stay as they are in the
file, so a circuit told again loses no name and opens no lock; `"name": ""`
takes a name away. Nets and wires still go by the `id`.

**Notes.** A person leaves notes on the bench, with an arrow to a pin or a hole
when they are about it, and on the parts. `read` tells them, the ones of the
bench in `notes` and the others with their part, and `build` writes them the
same way. Left out, they stay; `[]` takes them away. What a person wrote after
the assistant last read the project stays too, when the same is told again.

A `build` that moves a locked part, takes it away or puts something in its
holes is refused, writes nothing and says which part it is. Told with no
`legs`, a locked part stays where it is, and its settings can change. To move
it, the assistant tells it with `"locked": false`; to take it away, it does
that in one `build` and leaves the part out of the next. The answer asks it to
do so only if the person wants it.

**Undo.** Undo and redo in the window are of what the person did there. What an
assistant did stays through them. To take that back, open the panel with the name
of the assistant: **Take back its last change** does it, one change at a time,
and keeps what was done since; undo brings it again. When a file is changed by
anything that is not an assistant connected by MCP, such as an editor, undo
brings back what was on the bench before.

## Compiling

Firmware is an Arduino sketch or plain C, and `build` tells which by what the
code has. A sketch has `setup()` and `loop()` and no `main()`, or includes
`<Arduino.h>`. Anything else is C, with `int main(void)` and the registers of
the chip. The source is kept beside the project, `<name>.ino` for a sketch and
`<name>.c` for C, and goes to GitHub with it.

A sketch is compiled for the board of the project by arduino-cli, as the Arduino IDE does it,
with the Arduino core for AVR. The server looks for it in this order:

1. the program named by `PROTOBENCH_ARDUINO_CLI`;
2. `arduino-cli` on the path, after `arduino-cli core install arduino:avr`.
   `protobench doctor` tells the `arduino-cli lib install` that gives it the
   libraries below;
3. Docker, with the image `protobench-avr-tools`, or the one named by
   `PROTOBENCH_AVR_IMAGE`. It runs with no network.

Plain C is compiled by avr-gcc, with avr-libc. The server looks for it in this
order:

1. the program named by `PROTOBENCH_AVR_GCC`;
2. `avr-gcc` on the path (`gcc-avr` and `avr-libc` on Debian and Ubuntu,
   `brew install osx-cross/avr/avr-gcc` on macOS);
3. the one `protobench doctor --fix` got, in Protobench's own folder;
4. Docker, with the same image.

On a computer with none of them, one command gets one, with nothing else to
install and no password:

```sh
protobench doctor --fix
```

It fetches avr-gcc 7.3.0 with avr-libc as Arduino builds them for its own
boards, about 40 MB from `downloads.arduino.cc`, and unpacks it, some 215 MB,
in `~/.local/share/protobench` (`~/Library/Application Support/protobench` on
macOS, `%LOCALAPPDATA%\protobench` on Windows). The file has to have the
SHA-256 that Arduino's index of packages gives for it, which is written in
the program: another file is thrown away, and nothing is installed. The
compiler is GPL software that Protobench runs and does not carry. Unpacking
it needs the `tar` of the system, and `bzip2` on Linux. On a Mac with Apple
silicon it runs with Rosetta, since Arduino builds it for Intel alone.

With Docker, `protobench doctor --fix --docker` makes the image instead, from
the Dockerfile that comes inside the program. From a checkout it is the same
as:

```sh
docker build -t protobench-avr-tools tools/avr-tools
```

The image has both, with the libraries below, and takes some 1.7 GB. The
Arduino core and the largest libraries are already compiled in it: a sketch
takes a second or two, and one with U8g2 four or five. One made before
sketches were accepted has no arduino-cli, and one made before the libraries
lacks most of them: `build` and `protobench doctor` say to make it again.

With none of them, `build` still works for a circuit with firmware already
compiled, or with none: the chip then does nothing.

### What a sketch has

What the Arduino core gives: `pinMode`, `digitalWrite`, `digitalRead`,
`analogRead`, `analogWrite`, `delay`, `millis`, `micros`, `tone`, `pulseIn`,
`shiftOut`, `attachInterrupt`, `Serial`, `String`. And these libraries, each
with the part it drives:

| Library | `#include` | For | On the bench |
| --- | --- | --- | --- |
| Servo | `Servo.h` | `servo` | `attach(9, 500, 2500)` turns it all the way |
| LiquidCrystal I2C | `LiquidCrystal_I2C.h` | `lcd` | `lcd(0x27, 16, 2)` |
| Adafruit SSD1306, with Adafruit GFX | `Adafruit_SSD1306.h` | `oled` | address 0x3C; it keeps the picture in 1024 of the 2048 bytes of memory |
| U8g2 | `U8g2lib.h` | `oled` | `U8G2_SSD1306_128X64_NONAME_1_HW_I2C` keeps an eighth of it |
| Adafruit NeoPixel | `Adafruit_NeoPixel.h` | `ws2812` | `NEO_GRB + NEO_KHZ800` |
| FastLED | `FastLED.h` | `ws2812` | `addLeds<WS2812B, 6, GRB>` |
| DHT sensor library, with Adafruit Unified Sensor | `DHT.h` | `dht11`, `dht22` | the first reading a second after power |
| NewPing | `NewPing.h` | `distance_sensor` | `pulseIn()` does it too |
| Encoder | `Encoder.h` | `encoder` | it counts four for each click |
| Keypad | `Keypad.h` | `keypad` | |
| LiquidCrystal | `LiquidCrystal.h` | | the display with no I²C on its back, which is not on the bench |
| SPI | `SPI.h` | `shift_register` | |
| Adafruit MPU6050, with Adafruit Unified Sensor | `Adafruit_MPU6050.h` | `mpu6050` | address 0x68; `begin()` wakes it |
| MPU6050 | `MPU6050.h` | `mpu6050` | `initialize()` wakes it; its motion processor (DMP) is not simulated |
| Stepper | `Stepper.h` | `stepper` | `Stepper(2048, IN1, IN3, IN2, IN4)`: the two in the middle swapped, and `setSpeed(15)` at most |
| AccelStepper | `AccelStepper.h` | `stepper`, or `nema17` on an `a4988` | `AccelStepper(AccelStepper::FULL4WIRE, IN1, IN3, IN2, IN4)`, or `AccelStepper(AccelStepper::DRIVER, STEP, DIR)` |
| RTClib | `RTClib.h` | `ds3231`, `ds1307` | `RTC_DS3231`, `RTC_DS1307`. The bench sets it to its `time`, never to that of the computer |
| Wire, EEPROM, SoftwareSerial | `Wire.h`, `EEPROM.h`, `SoftwareSerial.h` | | |
| IRremote | `IRremote.hpp` | `infrared` | `IrReceiver.begin(2)`; the 21 buttons send NEC, and say they are still held each 108 ms. On a Mega it takes the timer of pins 9 and 10 |

These are there too, and a sketch with them builds, but what they talk to is not
on the bench yet: SD (`SD.h`), Adafruit ST7735 (`Adafruit_ST7735.h`) and Adafruit
ILI9341 (`Adafruit_ILI9341.h`).

So are those for what parts of a library bring, each under the name of its chip:
Adafruit's for the BME280, BMP280, AHT10 and AHT20, SHT31, HTU21D, ADS1115,
INA219, MCP4725, MCP23017, PCF8574, PCA9685, TCS34725, VL53L0X, HMC5883L and
SH1106; BH1750, QMC5883LCompass, VL53L0X of Pololu, LM75A, GyverBME280, and
AHT20, SHT31, ADS1X15, INA219_WE, MCP4725, MCP23017 and PCF8574 of others;
OneWire and DallasTemperature, HX711, TM1637, LedControl, MD_MAX72XX and
MD_Parola. The page has them from the next build of its compiler on.

`examples/sketches` has one for each part, on the circuit of an example, and
`read` answers them with the example. Each of them is compiled and run by a
test, which looks at what the part saw or showed.

Which libraries there are, at which version and with which license, is written
in one place, `tools/avr-tools/Dockerfile`. A new one is a line there, and the
program knows it from that.

What of the Arduino world is not there:

- A board that is not an Uno, a Nano or a Mega 2560. The chip of each starts the sketch at
  once, with no bootloader before it.
- Another library. The image fetches none when a sketch asks for one, and
  `build` then names it and says which ones there are. With an arduino-cli of
  your own, a sketch has the libraries installed in it; a part that is not on
  the bench is still not there to answer.
- What the chip does not simulate yet, which `parts` lists. A sketch that
  touches it stops the run, as plain C does, and the run says what it was: so
  does a library that needs it.
- `analogReference(EXTERNAL)` measures against nothing: the board has no AREF
  pin here, and every reading above 0 V is then 1023. `DEFAULT` and
  `INTERNAL`, 1.1 V, are there.
- More than the chip has: 32256 bytes of flash and 2048 of memory on an Uno,
  [and on the others](boards.md) as much as they have. `build` refuses what is larger, and says which of the two it is.

Two things are as on a table, and may surprise. `Servo.write()` makes pulses
of 544 to 2400 µs, which turn the servo here from 4° to 171°:
`attach(pin, 500, 2500)` turns it all the way. And there are two buzzers, as
in a kit: `passive_buzzer` plays the note `tone()` gives it, which `run` tells
in Hz, and `buzzer` beeps by itself while it has 5 V, always the same.

## Over HTTP

`protobench mcp --http 127.0.0.1:8787` gives the same tools at
`http://127.0.0.1:8787/mcp`, by the Streamable HTTP transport. With `--hosted`
it is for people it does not know: `path` is then the name of a project the
server keeps for the session, firmware is compiled shut in a container, and
`show` answers a link that opens the project in the page. All of it, with what
it defends against and what it does not, is in
[mcp-hosting.md](mcp-hosting.md).

## What it does not do

It does not ask the model anything, and it does not need a network: it is a
bench for an assistant, not an assistant. It writes only the files it is told
to: the project, and `<name>.ino` or `<name>.c` and `<name>.hex` beside it, and
renames what was in the way of those to `<name>.before.*`. Beside those, it says
that it is there in Protobench's own folder, as [Both at once](#both-at-once)
tells.
