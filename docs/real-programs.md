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
**Uno: 155 of 190, Nano: 155 of 190, Mega 2560: 158 of 193**

40 of those that run do it with another part in the place of one the bench has not, which is told of each.

5 do nothing that is seen: of those it is only known that they compile, run and raise no problem.

## The examples of the Arduino IDE

[arduino/arduino-examples](https://github.com/arduino/arduino-examples/tree/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a), CC0-1.0. Uno: 65 of 71, Nano: 65 of 71, Mega 2560: 68 of 74.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [toneKeyboard.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/02.Digital/toneKeyboard/toneKeyboard.ino) | yes | yes | yes | with knobs in the place of its force sensors |
| [AnalogWriteMega.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/03.Analog/AnalogWriteMega/AnalogWriteMega.ino) | not for it | not for it | yes | is for the Mega, which has PWM on those twelve pins |
| [MultiSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/MultiSerial/MultiSerial.ino) | not for it | not for it | yes | has one serial port, and this one needs two |
| [ReadASCIIString.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/ReadASCIIString/ReadASCIIString.ino) | yes | yes | yes | with three LEDs in the place of one of three colors with its positive in common |
| [SerialPassthrough.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/SerialPassthrough/SerialPassthrough.ino) | not for it | not for it | yes | has one serial port, and this one needs two |
| [ADXL3xx.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/ADXL3xx/ADXL3xx.ino) | yes | yes | yes | with a knob in the place of each axis of the accelerometer |
| [Knock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Knock/Knock.ino) | yes | yes | yes | with a knob in the place of the piezo |
| [Memsic2125.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Memsic2125/Memsic2125.ino) | yes | yes | yes | with the two pulses of the accelerometer made by generators |
| [Ping.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Ping/Ping.ino) | **no** | **no** | **no** | the bench has no Ping))), the distance sensor of three pins |
| [RowColumnScanning.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/07.Display/RowColumnScanning/RowColumnScanning.ino) | **no** | **no** | **no** | the bench has no matrix of 8 × 8 LEDs |
| [KeyboardAndMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/KeyboardAndMouseControl/KeyboardAndMouseControl.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardLogout.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardLogout/KeyboardLogout.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardMessage.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardMessage/KeyboardMessage.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardReprogram.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardReprogram/KeyboardReprogram.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [KeyboardSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardSerial/KeyboardSerial.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [ButtonMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/ButtonMouseControl/ButtonMouseControl.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [JoystickMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/JoystickMouseControl/JoystickMouseControl.ino) | not for it | not for it | not for it | needs a chip with USB of its own, such as that of a Leonardo |
| [p03_LoveOMeter.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p03_LoveOMeter/p03_LoveOMeter.ino) | yes | yes | yes | with a knob in the place of the TMP36 |
| [p09_MotorizedPinwheel.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p09_MotorizedPinwheel/p09_MotorizedPinwheel.ino) | yes | yes | yes | with a bipolar transistor in the place of the MOSFET, and the motor at 5 V |
| [p10_Zoetrope.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p10_Zoetrope/p10_Zoetrope.ino) | **no** | **no** | **no** | the bench has no H-bridge, the L293D |
| [p11_CrystalBall.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p11_CrystalBall/p11_CrystalBall.ino) | **no** | **no** | **no** | the bench has no LCD wired by its sixteen pins, only by I²C |
| [p12_KnockLock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p12_KnockLock/p12_KnockLock.ino) | yes | yes | yes | with a knob in the place of the piezo |
| [p13_TouchSensorLamp.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p13_TouchSensorLamp/p13_TouchSensorLamp.ino) | **no** | **no** | **no** | its library, CapacitiveSensor, is not among those of the bench |
| [p15_HackingButtons.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p15_HackingButtons/p15_HackingButtons.ino) | yes | yes | yes | with an LED in the place of the one inside the optocoupler |
| [ArduinoISP.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/11.ArduinoISP/ArduinoISP/ArduinoISP.ino) | **no** | **no** | **no** | the bench has no second chip to be programmed |

## FastLED

[FastLED/FastLED](https://github.com/FastLED/FastLED/tree/de02bc1829df15a13babe88f457e2316fb3e2e39), MIT. Uno: 23 of 27, Nano: 23 of 27, Mega 2560: 23 of 27.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [Apa102HD.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Apa102HD/Apa102HD.ino) | **no** | **no** | **no** | the bench has no lights with a wire for the clock, as the APA102 |
| [Apa102HDOverride.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Apa102HDOverride/Apa102HDOverride.ino) | **no** | **no** | **no** | the bench has no lights with a wire for the clock, as the APA102 |
| [1653_S3_Apa102_Hardware_Pins.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/_bugs/1653_S3_Apa102_Hardware_Pins/1653_S3_Apa102_Hardware_Pins.ino) | not for it | not for it | not for it | is for an ESP32-S3 |
| [ColorPalette.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/ColorPalette/ColorPalette.ino) | yes | yes | yes | with eight lights in the place of 50 |
| [ColorTemperature.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/ColorTemperature/ColorTemperature.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [Cylon.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Cylon/Cylon.ino) | yes | yes | yes | with eight lights in the place of 64 |
| [DemoReel100.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/DemoReel100/DemoReel100.ino) | yes | yes | yes | with eight lights in the place of 64 |
| [Esp32Rmt51.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Esp32Rmt51/Esp32Rmt51.ino) | not for it | not for it | not for it | is for an ESP32 |
| [EspI2SDemo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/EspI2SDemo/EspI2SDemo.ino) | not for it | not for it | not for it | is for an ESP32 |
| [Fire2012.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Fire2012/Fire2012.ino) | yes | yes | yes | with eight lights in the place of 30 |
| [Fire2012WithPalette.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Fire2012WithPalette/Fire2012WithPalette.ino) | yes | yes | yes | with eight lights in the place of 30 |
| [FirstLight.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/FirstLight/FirstLight.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [ArrayOfLedArrays.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/ArrayOfLedArrays/ArrayOfLedArrays.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [MirroringSample.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/MirroringSample/MirroringSample.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [MultiArrays.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/MultiArrays/MultiArrays.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [MultipleStripsInOneArray.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/MultipleStripsInOneArray/MultipleStripsInOneArray.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [OctoWS2811Demo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/OctoWS2811Demo/OctoWS2811Demo.ino) | not for it | not for it | not for it | is for a Teensy |
| [OctoWS2811.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/OctoWS2811/OctoWS2811.ino) | not for it | not for it | not for it | is for a Teensy |
| [PJRCSpectrumAnalyzer.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Ports/PJRCSpectrumAnalyzer/PJRCSpectrumAnalyzer.ino) | not for it | not for it | not for it | is for a Teensy |
| [SmartMatrix.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/SmartMatrix/SmartMatrix.ino) | not for it | not for it | not for it | is for a Teensy |
| [ParallelOutputDemo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/ParallelOutputDemo/ParallelOutputDemo.ino) | not for it | not for it | not for it | is for an Arduino Due or a Teensy |
| [Noise.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Noise/Noise.ino) | yes | yes | yes | with eight lights in the place of 256 |
| [NoisePlayground.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/NoisePlayground/NoisePlayground.ino) | yes | yes | yes | with eight lights in the place of 256 |
| [NoisePlusPalette.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/NoisePlusPalette/NoisePlusPalette.ino) | yes | yes | yes | with eight lights in the place of 256 |
| [Pacifica.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Pacifica/Pacifica.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [Pride2015.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Pride2015/Pride2015.ino) | yes | yes | yes | with eight lights in the place of 200 |
| [RGBSetDemo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/RGBSetDemo/RGBSetDemo.ino) | yes | yes | yes | with eight lights in the place of 40 |
| [RGBWEmulated.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/RGBWEmulated/RGBWEmulated.ino) | **no** | **no** | **no** | the bench has no lights with a white of their own |
| [RGBW.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/RGBW/RGBW.ino) | **no** | **no** | **no** | the bench has no lights with a white of their own |
| [TwinkleFox.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/TwinkleFox/TwinkleFox.ino) | yes | yes | yes | with eight lights in the place of 100 |
| [XYMatrix.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/XYMatrix/XYMatrix.ino) | yes | yes | yes | with eight lights in the place of 256 |

## EEPROM, SoftwareSerial, SPI, Wire

[arduino/ArduinoCore-avr](https://github.com/arduino/ArduinoCore-avr/tree/86df345b3cf46754a5db38fb983ec2808ce31303), LGPL-2.1. Uno: 11 of 19, Nano: 11 of 19, Mega 2560: 10 of 18.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [SoftwareSerialExample.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SoftwareSerial/examples/SoftwareSerialExample/SoftwareSerialExample.ino) | yes | yes | yes | with a generator that sends what the other device would |
| [TwoPortReceive.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SoftwareSerial/examples/TwoPortReceive/TwoPortReceive.ino) | yes | yes | not for it | with a generator that sends what the other device would; asks for other pins on a Mega, whose D8 cannot receive |
| [BarometricPressureSensor.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SPI/examples/BarometricPressureSensor/BarometricPressureSensor.ino) | **no** | **no** | **no** | the bench has no SCP1000 |
| [DigitalPotControl.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SPI/examples/DigitalPotControl/DigitalPotControl.ino) | **no** | **no** | **no** | the bench has no AD5206 |
| [digital_potentiometer.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/digital_potentiometer/digital_potentiometer.ino) | **no** | **no** | **no** | the bench has no AD5171 |
| [master_reader.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/master_reader/master_reader.ino) | **no** | **no** | **no** | needs a second Arduino, and there is one on the bench |
| [master_writer.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/master_writer/master_writer.ino) | **no** | **no** | **no** | needs a second Arduino, and there is one on the bench |
| [SFRRanger_reader.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/SFRRanger_reader/SFRRanger_reader.ino) | **no** | **no** | **no** | the bench has no SRF10 |
| [slave_receiver.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/slave_receiver/slave_receiver.ino) | **no** | **no** | **no** | is called by another master, and that side of the I²C of the chip is not simulated |
| [slave_sender.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/slave_sender/slave_sender.ino) | **no** | **no** | **no** | needs a second Arduino, and there is one on the bench |

## Servo

[arduino-libraries/Servo](https://github.com/arduino-libraries/Servo/tree/2862ad9864d0dda5669b264857deafbba624940d), LGPL-2.1. Uno: 2 of 2, Nano: 2 of 2, Mega 2560: 2 of 2.

## DHT sensor library

[adafruit/DHT-sensor-library](https://github.com/adafruit/DHT-sensor-library/tree/f7d625462e6033f373e51f8c67f88fc429535b47), MIT. Uno: 2 of 2, Nano: 2 of 2, Mega 2560: 2 of 2.

## Encoder

[PaulStoffregen/Encoder](https://github.com/PaulStoffregen/Encoder/tree/c7627dd2fea62b3585154e430f3c036653a5c745), MIT. Uno: 4 of 4, Nano: 4 of 4, Mega 2560: 4 of 4.

## Keypad

[Chris--A/Keypad](https://github.com/Chris--A/Keypad/tree/801285059681542c43d35fb56c3847c11ce0023f), GPL-3.0. Uno: 7 of 7, Nano: 7 of 7, Mega 2560: 7 of 7.

## LiquidCrystal I2C

[johnrickman/LiquidCrystal_I2C](https://github.com/johnrickman/LiquidCrystal_I2C/tree/738765e388816fb2a687d40436cd2604febce1b1), which tells no license. Uno: 3 of 3, Nano: 3 of 3, Mega 2560: 3 of 3.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [CustomChars.pde](https://github.com/johnrickman/LiquidCrystal_I2C/blob/738765e388816fb2a687d40436cd2604febce1b1/examples/CustomChars/CustomChars.pde) | yes | yes | yes | with a display of two lines of 16 in the place of one of four of 20 |
| [HelloWorld.pde](https://github.com/johnrickman/LiquidCrystal_I2C/blob/738765e388816fb2a687d40436cd2604febce1b1/examples/HelloWorld/HelloWorld.pde) | yes | yes | yes | with a display of two lines of 16 in the place of one of four of 20 |
| [SerialDisplay.pde](https://github.com/johnrickman/LiquidCrystal_I2C/blob/738765e388816fb2a687d40436cd2604febce1b1/examples/SerialDisplay/SerialDisplay.pde) | yes | yes | yes | with a display of two lines of 16 in the place of one of four of 20 |

## NewPing

[https://bitbucket.org/teckel12/arduino-new-ping](https://bitbucket.org/teckel12/arduino-new-ping/tree/8619f2b1fcfe4c28b239c7b65b744a8f49cd2d3e), to be used as it is. Uno: 5 of 5, Nano: 5 of 5, Mega 2560: 6 of 6.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [NewPing15SensorsTimer.ino](https://bitbucket.org/teckel12/arduino-new-ping/blob/8619f2b1fcfe4c28b239c7b65b744a8f49cd2d3e/examples/NewPing15SensorsTimer/NewPing15SensorsTimer.ino) | not for it | not for it | yes | is for the Mega, which has thirty pins for it |

## Adafruit NeoPixel

[adafruit/Adafruit_NeoPixel](https://github.com/adafruit/Adafruit_NeoPixel/tree/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45), LGPL-3.0. Uno: 6 of 7, Nano: 6 of 7, Mega 2560: 6 of 7.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [buttoncycler.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/buttoncycler/buttoncycler.ino) | yes | yes | yes | with eight lights in the place of 16 |
| [RGBWstrandtest.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/RGBWstrandtest/RGBWstrandtest.ino) | **no** | **no** | **no** | the bench has no lights with a white of their own |
| [simple_new_operator.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/simple_new_operator/simple_new_operator.ino) | yes | yes | yes | with eight lights in the place of 16 |
| [simple.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/simple/simple.ino) | yes | yes | yes | with eight lights in the place of 16 |
| [StrandtestArduinoBLECallback.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestArduinoBLECallback/StrandtestArduinoBLECallback.ino) | not for it | not for it | not for it | needs a chip with Bluetooth |
| [StrandtestArduinoBLE.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestArduinoBLE/StrandtestArduinoBLE.ino) | not for it | not for it | not for it | needs a chip with Bluetooth |
| [StrandtestBLE_nodelay.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestBLE_nodelay/StrandtestBLE_nodelay.ino) | not for it | not for it | not for it | needs a chip with Bluetooth |
| [StrandtestBLE.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestBLE/StrandtestBLE.ino) | not for it | not for it | not for it | needs a chip with Bluetooth |
| [strandtest_nodelay.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/strandtest_nodelay/strandtest_nodelay.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [strandtest.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/strandtest/strandtest.ino) | yes | yes | yes | with eight lights in the place of 60 |
| [strandtest_wheel.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/strandtest_wheel/strandtest_wheel.ino) | yes | yes | yes | with eight lights in the place of 60 |

## Adafruit SSD1306

[adafruit/Adafruit_SSD1306](https://github.com/adafruit/Adafruit_SSD1306/tree/67dee7c809a9b1442362f1ba331cf4105e222526), BSD-3-Clause. Uno: 0 of 6, Nano: 0 of 6, Mega 2560: 0 of 6.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [OLED_featherwing.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/OLED_featherwing/OLED_featherwing.ino) | **no** | **no** | **no** | the bench has no OLED of 128 × 32, and the one of 64 rows is not simulated driven as one of 32 |
| [ssd1306_128x32_i2c.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x32_i2c/ssd1306_128x32_i2c.ino) | **no** | **no** | **no** | the bench has no OLED of 128 × 32, and the one of 64 rows is not simulated driven as one of 32 |
| [ssd1306_128x32_spi.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x32_spi/ssd1306_128x32_spi.ino) | **no** | **no** | **no** | the OLED of the bench is one of I²C |
| [ssd1306_128x64_i2c.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x64_i2c/ssd1306_128x64_i2c.ino) | **no** | **no** | **no** | asks for an OLED at the address 0x3D, and the one of the bench is at 0x3C |
| [ssd1306_128x64_spi.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x64_spi/ssd1306_128x64_spi.ino) | **no** | **no** | **no** | the OLED of the bench is one of I²C |
| [ssd1306_64x32_i2c.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_64x32_i2c/ssd1306_64x32_i2c.ino) | **no** | **no** | **no** | the bench has no OLED of 64 × 32 |

## Stepper

[arduino-libraries/Stepper](https://github.com/arduino-libraries/Stepper/tree/cee62bb4de4519f05b68f2a5732cd20e2f324568), LGPL-2.1. Uno: 4 of 4, Nano: 4 of 4, Mega 2560: 4 of 4.

## AccelStepper

[waspinator/AccelStepper](https://github.com/waspinator/AccelStepper/tree/1255ab56820746137aba3d5d788f5d0b9baf6d4a), GPL-3.0. Uno: 10 of 13, Nano: 10 of 13, Mega 2560: 10 of 13.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [AFMotor_ConstantSpeed.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/AFMotor_ConstantSpeed/AFMotor_ConstantSpeed.pde) | **no** | **no** | **no** | asks for the library AFMotor, of a shield the bench has not |
| [AFMotor_MultiStepper.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/AFMotor_MultiStepper/AFMotor_MultiStepper.pde) | **no** | **no** | **no** | asks for the library AFMotor, of a shield the bench has not |
| [MotorShield.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/MotorShield/MotorShield.pde) | **no** | **no** | **no** | asks for the motor shield of Adafruit, with a motor of three wires |
| [MultipleSteppers.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/MultipleSteppers/MultipleSteppers.pde) | yes | yes | yes | with two of its three motors: the third has two wires only |

## RTClib

[adafruit/RTClib](https://github.com/adafruit/RTClib/tree/5298434167b770c4602661d682e3b340d565073f), MIT. Uno: 9 of 14, Nano: 9 of 14, Mega 2560: 9 of 14.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [customWire_DS3231onSAMD21.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/customWire_DS3231onSAMD21/customWire_DS3231onSAMD21.ino) | not for it | not for it | not for it | is for another chip, the SAMD21 |
| [interrupts1Hz.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/interrupts1Hz/interrupts1Hz.ino) | **no** | **no** | **no** | the bench has no PCF8523 |
| [pcf8523Countdown.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8523Countdown/pcf8523Countdown.ino) | **no** | **no** | **no** | the bench has no PCF8523 |
| [pcf8523.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8523/pcf8523.ino) | **no** | **no** | **no** | the bench has no PCF8523 |
| [pcf8563_interrupt.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8563_interrupt/pcf8563_interrupt.ino) | **no** | **no** | **no** | the bench has no PCF8563 |
| [pcf8563.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8563/pcf8563.ino) | **no** | **no** | **no** | the bench has no PCF8563 |

## Adafruit MPU6050

[adafruit/Adafruit_MPU6050](https://github.com/adafruit/Adafruit_MPU6050/tree/502a7caccda630a151dfb03ecbdd4b8452809ef7), BSD-3-Clause. Uno: 4 of 6, Nano: 4 of 6, Mega 2560: 4 of 6.

| Program | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [MPU6050_oled.ino](https://github.com/adafruit/Adafruit_MPU6050/blob/502a7caccda630a151dfb03ecbdd4b8452809ef7/examples/MPU6050_oled/MPU6050_oled.ino) | **no** | **no** | **no** | the bench has no OLED of 128 × 32 |
| [sleep_demo.ino](https://github.com/adafruit/Adafruit_MPU6050/blob/502a7caccda630a151dfb03ecbdd4b8452809ef7/examples/sleep_demo/sleep_demo.ino) | **no** | **no** | **no** | asks the sensor to sleep and wake by itself, which it does from the next version of the parts on |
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
