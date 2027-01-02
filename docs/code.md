# The files and the code

The window shows the files of the project too: the sheet in the title bar, or
the key F, puts them beside the bench, open on the code of the program. The
project file is text that can be typed in, and what is typed goes on the bench
as soon as it is a project the bench can build; the code is written and built
there; the program and what publishing adds are there to read.

## The program

Among the files of the project is what the program on the bench was made from:
the C of an example, of a project from GitHub, or the file beside the one the
window follows. You change it and press **Build**, or Ctrl+Enter: what the
compiler refuses is shown at its lines, and what it accepts goes on the bench,
where undo takes it back like any change. A desktop needs the same compiler as
`protobench mcp`. In a browser nothing is installed: the page brings a compiler
of its own, and [compiling in the page](compiling-in-the-page.md) tells how it
works and what it costs. There a `.hex` picked or dropped on the page becomes
the program of the project too. What is built is kept between visits. A new
project starts with a program that does nothing.

## Arduino sketches

What a tutorial tells you to paste runs here, on the simulated chip and
against the simulated parts: a sketch with `setup()` and `loop()`, and the
libraries most of them include. Servo, Wire, SPI, EEPROM, SoftwareSerial,
LiquidCrystal and LiquidCrystal I2C, Adafruit NeoPixel, FastLED, the DHT
sensor library, Adafruit SSD1306 with GFX, U8g2, Keypad, Encoder, NewPing,
Stepper, AccelStepper, RTClib, SD, Adafruit ST7735 and ILI9341, two for the
MPU6050, IRremote and those of some thirty sensors, expanders and drivers more
come in the container `protobench doctor --fix --docker`
makes, each at a fixed version, and compiling reaches no network.
`examples/sketches` has one for each part, and `protobench doctor` tells which
are there. The page has the same ones, each at the same version, and a new one
from the next build of its compiler on.
[What a sketch has](mcp.md#what-a-sketch-has) has the rest.
