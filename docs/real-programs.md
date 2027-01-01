# Programs that run on real boards

[Em português](real-programs.pt-BR.md)

These programs were written by other people and run on real boards. Here each
one is fetched as its author left it, compiled with no change for an Arduino
Uno, a Nano and a Mega 2560, and run on the bench with its circuit. It counts
as one that runs when what a person would see on the table is seen: the text on
the serial port, the light that blinks at its rate, the note, the angle.

None was tried on a real board by us: that they work there is what their authors
and those who use them say. What the chip itself does is
[compared with others](accuracy.md) apart.

- **Each list is whole.** Every program of the repository is in it, and not only
  those that go well. One that does not run is told with why.
- **Not for it** is one that a real board of that kind does not run either, and it
  is in no number.
- **With … in the place of …** tells a part the bench has not, and what was wired
  there. The program does not know.

<!-- told -->
**Uno: 63 of 71, Nano: 61 of 71, Mega 2560: 66 of 74**

8 of those that run do it with another part in the place of one the bench has not, which is told of each.

## The examples of the Arduino IDE

[arduino/arduino-examples](https://github.com/arduino/arduino-examples/tree/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a), CC0-1.0. Uno: 63 of 71, Nano: 61 of 71, Mega 2560: 66 of 74.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [toneKeyboard.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/02.Digital/toneKeyboard/toneKeyboard.ino) | **no** | **no** | **no** | with knobs in the place of its force sensors; has a second file beside it, `pitches.h`, and a program here is one file |
| [toneMelody.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/02.Digital/toneMelody/toneMelody.ino) | **no** | **no** | **no** | has a second file beside it, `pitches.h`, and a program here is one file |
| [AnalogWriteMega.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/03.Analog/AnalogWriteMega/AnalogWriteMega.ino) | not for it | not for it | yes | is for the Mega, which has PWM on those twelve pins |
| [MultiSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/MultiSerial/MultiSerial.ino) | not for it | not for it | yes | has one serial port, and this one needs two |
| [ReadASCIIString.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/ReadASCIIString/ReadASCIIString.ino) | yes | yes | yes | with three LEDs in the place of one of three colors with its positive in common |
| [SerialPassthrough.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/SerialPassthrough/SerialPassthrough.ino) | not for it | not for it | yes | has one serial port, and this one needs two |
| [ADXL3xx.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/ADXL3xx/ADXL3xx.ino) | yes | yes | yes | with a knob in the place of each axis of the accelerometer |
| [Knock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Knock/Knock.ino) | yes | yes | yes | with a knob in the place of the piezo |
| [Memsic2125.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Memsic2125/Memsic2125.ino) | yes | yes | yes | with the two pulses of the accelerometer made by generators |
| [Ping.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Ping/Ping.ino) | **no** | **no** | **no** | the bench has no Ping))), the distance sensor of three pins |
| [barGraph.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/07.Display/barGraph/barGraph.ino) | yes | **no** | yes | the one breadboard there is has no room for it beside the Nano |
| [RowColumnScanning.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/07.Display/RowColumnScanning/RowColumnScanning.ino) | **no** | **no** | **no** | the bench has no matrix of 8 × 8 LEDs |
| [KeyboardAndMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/KeyboardAndMouseControl/KeyboardAndMouseControl.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardLogout.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardLogout/KeyboardLogout.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardMessage.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardMessage/KeyboardMessage.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardReprogram.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardReprogram/KeyboardReprogram.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardSerial/KeyboardSerial.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [ButtonMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/ButtonMouseControl/ButtonMouseControl.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [JoystickMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/JoystickMouseControl/JoystickMouseControl.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [p03_LoveOMeter.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p03_LoveOMeter/p03_LoveOMeter.ino) | yes | yes | yes | with a knob in the place of the TMP36 |
| [p07_Keyboard.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p07_Keyboard/p07_Keyboard.ino) | yes | **no** | yes | the one breadboard there is has no room for it beside the Nano |
| [p09_MotorizedPinwheel.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p09_MotorizedPinwheel/p09_MotorizedPinwheel.ino) | yes | yes | yes | with a bipolar transistor in the place of the MOSFET, and the motor at 5 V |
| [p10_Zoetrope.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p10_Zoetrope/p10_Zoetrope.ino) | **no** | **no** | **no** | the bench has no H-bridge, the L293D |
| [p11_CrystalBall.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p11_CrystalBall/p11_CrystalBall.ino) | **no** | **no** | **no** | the bench has no LCD wired by its sixteen pins, only by I²C |
| [p12_KnockLock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p12_KnockLock/p12_KnockLock.ino) | yes | yes | yes | with a knob in the place of the piezo |
| [p13_TouchSensorLamp.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p13_TouchSensorLamp/p13_TouchSensorLamp.ino) | **no** | **no** | **no** | its library, CapacitiveSensor, is not among those of the bench |
| [p15_HackingButtons.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p15_HackingButtons/p15_HackingButtons.ino) | yes | yes | yes | with an LED in the place of the one inside the optocoupler |
| [ArduinoISP.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/11.ArduinoISP/ArduinoISP/ArduinoISP.ino) | **no** | **no** | **no** | the bench has no second chip to be programmed |
<!-- /told -->

## Try them

With `protobench` built and something to compile with, which
[`protobench doctor`](install.md) tells:

```sh
cargo build --release -p protobench
node scripts/real-programs.mjs --only Blink
```

The programs come from the repositories above to `target/real-programs`, at the
commit that is named, and none of them is in ours. Each circuit is there too, as
a project that opens in the window. `--blank` puts a program that does nothing in
each circuit, where nothing of it may be seen.

To add some, write a list like
[the one of the Arduino IDE](../scripts/real-programs/arduino-ide.mjs).
