# Programas que rodam em placas de verdade

[In English](real-programs.md)

Estes programas foram escritos por outras pessoas e rodam em placas de verdade.
Aqui cada um é buscado como o autor o deixou, compilado sem nenhuma mudança para
um Arduino Uno, um Nano e um Mega 2560, e roda na bancada com o circuito dele.
Conta como um que roda quando se vê o que uma pessoa veria na mesa: o texto na
porta serial, a luz que pisca no seu ritmo, a nota, o ângulo.

Nenhum foi testado por nós em uma placa de verdade: que funcionam lá é o que
dizem os autores e quem os usa. O que o chip em si faz é
[comparado com outros](accuracy.md) à parte.

- **Cada lista é inteira.** Todos os programas do repositório estão nela, e não só
  os que dão certo. Um que não roda aparece com o motivo.
- **Não é para ela** é um que uma placa de verdade daquele tipo também não roda, e
  não entra em número nenhum.
- **Com … no lugar de …** diz uma peça que a bancada não tem, e o que foi ligado
  ali. O programa não sabe.

<!-- told -->
**Uno: 155 de 190, Nano: 155 de 190, Mega 2560: 158 de 193**

40 dos que rodam têm outra peça no lugar de uma que a bancada não tem, o que se diz em cada um.

5 não fazem nada que se veja: deles só se sabe que compilam, rodam e não causam problema.

## Os exemplos do Arduino IDE

[arduino/arduino-examples](https://github.com/arduino/arduino-examples/tree/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a), CC0-1.0. Uno: 65 de 71, Nano: 65 de 71, Mega 2560: 68 de 74.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [toneKeyboard.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/02.Digital/toneKeyboard/toneKeyboard.ino) | sim | sim | sim | com botões de girar no lugar dos sensores de força |
| [AnalogWriteMega.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/03.Analog/AnalogWriteMega/AnalogWriteMega.ino) | não é para ela | não é para ela | sim | é para o Mega, que tem PWM nesses doze pinos |
| [MultiSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/MultiSerial/MultiSerial.ino) | não é para ela | não é para ela | sim | só tem uma porta serial, e este precisa de duas |
| [ReadASCIIString.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/ReadASCIIString/ReadASCIIString.ino) | sim | sim | sim | com três LEDs no lugar de um de três cores com o positivo em comum |
| [SerialPassthrough.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/SerialPassthrough/SerialPassthrough.ino) | não é para ela | não é para ela | sim | só tem uma porta serial, e este precisa de duas |
| [ADXL3xx.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/ADXL3xx/ADXL3xx.ino) | sim | sim | sim | com um botão de girar no lugar de cada eixo do acelerômetro |
| [Knock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Knock/Knock.ino) | sim | sim | sim | com um botão de girar no lugar do piezo |
| [Memsic2125.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Memsic2125/Memsic2125.ino) | sim | sim | sim | com os dois pulsos do acelerômetro feitos por geradores |
| [Ping.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Ping/Ping.ino) | **não** | **não** | **não** | a bancada não tem o Ping))), o sensor de distância de três pinos |
| [RowColumnScanning.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/07.Display/RowColumnScanning/RowColumnScanning.ino) | **não** | **não** | **não** | a bancada não tem matriz de 8 × 8 LEDs |
| [KeyboardAndMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/KeyboardAndMouseControl/KeyboardAndMouseControl.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardLogout.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardLogout/KeyboardLogout.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardMessage.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardMessage/KeyboardMessage.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardReprogram.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardReprogram/KeyboardReprogram.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardSerial/KeyboardSerial.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [ButtonMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/ButtonMouseControl/ButtonMouseControl.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [JoystickMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/JoystickMouseControl/JoystickMouseControl.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [p03_LoveOMeter.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p03_LoveOMeter/p03_LoveOMeter.ino) | sim | sim | sim | com um botão de girar no lugar do TMP36 |
| [p09_MotorizedPinwheel.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p09_MotorizedPinwheel/p09_MotorizedPinwheel.ino) | sim | sim | sim | com um transistor bipolar no lugar do MOSFET, e o motor em 5 V |
| [p10_Zoetrope.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p10_Zoetrope/p10_Zoetrope.ino) | **não** | **não** | **não** | a bancada não tem ponte H, o L293D |
| [p11_CrystalBall.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p11_CrystalBall/p11_CrystalBall.ino) | **não** | **não** | **não** | a bancada não tem LCD ligado pelos dezesseis pinos, só por I²C |
| [p12_KnockLock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p12_KnockLock/p12_KnockLock.ino) | sim | sim | sim | com um botão de girar no lugar do piezo |
| [p13_TouchSensorLamp.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p13_TouchSensorLamp/p13_TouchSensorLamp.ino) | **não** | **não** | **não** | a biblioteca dele, CapacitiveSensor, não está entre as da bancada |
| [p15_HackingButtons.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p15_HackingButtons/p15_HackingButtons.ino) | sim | sim | sim | com um LED no lugar do que há dentro do optoacoplador |
| [ArduinoISP.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/11.ArduinoISP/ArduinoISP/ArduinoISP.ino) | **não** | **não** | **não** | a bancada não tem um segundo chip para ser gravado |

## FastLED

[FastLED/FastLED](https://github.com/FastLED/FastLED/tree/de02bc1829df15a13babe88f457e2316fb3e2e39), MIT. Uno: 23 de 27, Nano: 23 de 27, Mega 2560: 23 de 27.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [Apa102HD.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Apa102HD/Apa102HD.ino) | **não** | **não** | **não** | a bancada não tem luzes com fio de relógio, como as APA102 |
| [Apa102HDOverride.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Apa102HDOverride/Apa102HDOverride.ino) | **não** | **não** | **não** | a bancada não tem luzes com fio de relógio, como as APA102 |
| [1653_S3_Apa102_Hardware_Pins.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/_bugs/1653_S3_Apa102_Hardware_Pins/1653_S3_Apa102_Hardware_Pins.ino) | não é para ela | não é para ela | não é para ela | é para um ESP32-S3 |
| [ColorPalette.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/ColorPalette/ColorPalette.ino) | sim | sim | sim | com oito luzes no lugar de 50 |
| [ColorTemperature.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/ColorTemperature/ColorTemperature.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [Cylon.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Cylon/Cylon.ino) | sim | sim | sim | com oito luzes no lugar de 64 |
| [DemoReel100.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/DemoReel100/DemoReel100.ino) | sim | sim | sim | com oito luzes no lugar de 64 |
| [Esp32Rmt51.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Esp32Rmt51/Esp32Rmt51.ino) | não é para ela | não é para ela | não é para ela | é para um ESP32 |
| [EspI2SDemo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/EspI2SDemo/EspI2SDemo.ino) | não é para ela | não é para ela | não é para ela | é para um ESP32 |
| [Fire2012.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Fire2012/Fire2012.ino) | sim | sim | sim | com oito luzes no lugar de 30 |
| [Fire2012WithPalette.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Fire2012WithPalette/Fire2012WithPalette.ino) | sim | sim | sim | com oito luzes no lugar de 30 |
| [FirstLight.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/FirstLight/FirstLight.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [ArrayOfLedArrays.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/ArrayOfLedArrays/ArrayOfLedArrays.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [MirroringSample.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/MirroringSample/MirroringSample.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [MultiArrays.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/MultiArrays/MultiArrays.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [MultipleStripsInOneArray.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/MultipleStripsInOneArray/MultipleStripsInOneArray.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [OctoWS2811Demo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/OctoWS2811Demo/OctoWS2811Demo.ino) | não é para ela | não é para ela | não é para ela | é para um Teensy |
| [OctoWS2811.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/OctoWS2811/OctoWS2811.ino) | não é para ela | não é para ela | não é para ela | é para um Teensy |
| [PJRCSpectrumAnalyzer.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Ports/PJRCSpectrumAnalyzer/PJRCSpectrumAnalyzer.ino) | não é para ela | não é para ela | não é para ela | é para um Teensy |
| [SmartMatrix.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/SmartMatrix/SmartMatrix.ino) | não é para ela | não é para ela | não é para ela | é para um Teensy |
| [ParallelOutputDemo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Multiple/ParallelOutputDemo/ParallelOutputDemo.ino) | não é para ela | não é para ela | não é para ela | é para um Arduino Due ou um Teensy |
| [Noise.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Noise/Noise.ino) | sim | sim | sim | com oito luzes no lugar de 256 |
| [NoisePlayground.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/NoisePlayground/NoisePlayground.ino) | sim | sim | sim | com oito luzes no lugar de 256 |
| [NoisePlusPalette.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/NoisePlusPalette/NoisePlusPalette.ino) | sim | sim | sim | com oito luzes no lugar de 256 |
| [Pacifica.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Pacifica/Pacifica.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [Pride2015.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/Pride2015/Pride2015.ino) | sim | sim | sim | com oito luzes no lugar de 200 |
| [RGBSetDemo.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/RGBSetDemo/RGBSetDemo.ino) | sim | sim | sim | com oito luzes no lugar de 40 |
| [RGBWEmulated.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/RGBWEmulated/RGBWEmulated.ino) | **não** | **não** | **não** | a bancada não tem luzes com branco próprio |
| [RGBW.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/RGBW/RGBW.ino) | **não** | **não** | **não** | a bancada não tem luzes com branco próprio |
| [TwinkleFox.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/TwinkleFox/TwinkleFox.ino) | sim | sim | sim | com oito luzes no lugar de 100 |
| [XYMatrix.ino](https://github.com/FastLED/FastLED/blob/de02bc1829df15a13babe88f457e2316fb3e2e39/examples/XYMatrix/XYMatrix.ino) | sim | sim | sim | com oito luzes no lugar de 256 |

## EEPROM, SoftwareSerial, SPI, Wire

[arduino/ArduinoCore-avr](https://github.com/arduino/ArduinoCore-avr/tree/86df345b3cf46754a5db38fb983ec2808ce31303), LGPL-2.1. Uno: 11 de 19, Nano: 11 de 19, Mega 2560: 10 de 18.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [SoftwareSerialExample.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SoftwareSerial/examples/SoftwareSerialExample/SoftwareSerialExample.ino) | sim | sim | sim | com um gerador que envia o que o outro aparelho enviaria |
| [TwoPortReceive.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SoftwareSerial/examples/TwoPortReceive/TwoPortReceive.ino) | sim | sim | não é para ela | com um gerador que envia o que o outro aparelho enviaria; pede outros pinos em um Mega, cujo D8 não recebe |
| [BarometricPressureSensor.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SPI/examples/BarometricPressureSensor/BarometricPressureSensor.ino) | **não** | **não** | **não** | a bancada não tem o SCP1000 |
| [DigitalPotControl.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/SPI/examples/DigitalPotControl/DigitalPotControl.ino) | **não** | **não** | **não** | a bancada não tem o AD5206 |
| [digital_potentiometer.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/digital_potentiometer/digital_potentiometer.ino) | **não** | **não** | **não** | a bancada não tem o AD5171 |
| [master_reader.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/master_reader/master_reader.ino) | **não** | **não** | **não** | precisa de um segundo Arduino, e na bancada há um |
| [master_writer.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/master_writer/master_writer.ino) | **não** | **não** | **não** | precisa de um segundo Arduino, e na bancada há um |
| [SFRRanger_reader.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/SFRRanger_reader/SFRRanger_reader.ino) | **não** | **não** | **não** | a bancada não tem o SRF10 |
| [slave_receiver.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/slave_receiver/slave_receiver.ino) | **não** | **não** | **não** | é chamado por outro mestre, e esse lado do I²C do chip não é simulado |
| [slave_sender.ino](https://github.com/arduino/ArduinoCore-avr/blob/86df345b3cf46754a5db38fb983ec2808ce31303/libraries/Wire/examples/slave_sender/slave_sender.ino) | **não** | **não** | **não** | precisa de um segundo Arduino, e na bancada há um |

## Servo

[arduino-libraries/Servo](https://github.com/arduino-libraries/Servo/tree/2862ad9864d0dda5669b264857deafbba624940d), LGPL-2.1. Uno: 2 de 2, Nano: 2 de 2, Mega 2560: 2 de 2.

## DHT sensor library

[adafruit/DHT-sensor-library](https://github.com/adafruit/DHT-sensor-library/tree/f7d625462e6033f373e51f8c67f88fc429535b47), MIT. Uno: 2 de 2, Nano: 2 de 2, Mega 2560: 2 de 2.

## Encoder

[PaulStoffregen/Encoder](https://github.com/PaulStoffregen/Encoder/tree/c7627dd2fea62b3585154e430f3c036653a5c745), MIT. Uno: 4 de 4, Nano: 4 de 4, Mega 2560: 4 de 4.

## Keypad

[Chris--A/Keypad](https://github.com/Chris--A/Keypad/tree/801285059681542c43d35fb56c3847c11ce0023f), GPL-3.0. Uno: 7 de 7, Nano: 7 de 7, Mega 2560: 7 de 7.

## LiquidCrystal I2C

[johnrickman/LiquidCrystal_I2C](https://github.com/johnrickman/LiquidCrystal_I2C/tree/738765e388816fb2a687d40436cd2604febce1b1), que não diz a licença. Uno: 3 de 3, Nano: 3 de 3, Mega 2560: 3 de 3.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [CustomChars.pde](https://github.com/johnrickman/LiquidCrystal_I2C/blob/738765e388816fb2a687d40436cd2604febce1b1/examples/CustomChars/CustomChars.pde) | sim | sim | sim | com um display de duas linhas de 16 no lugar de um de quatro de 20 |
| [HelloWorld.pde](https://github.com/johnrickman/LiquidCrystal_I2C/blob/738765e388816fb2a687d40436cd2604febce1b1/examples/HelloWorld/HelloWorld.pde) | sim | sim | sim | com um display de duas linhas de 16 no lugar de um de quatro de 20 |
| [SerialDisplay.pde](https://github.com/johnrickman/LiquidCrystal_I2C/blob/738765e388816fb2a687d40436cd2604febce1b1/examples/SerialDisplay/SerialDisplay.pde) | sim | sim | sim | com um display de duas linhas de 16 no lugar de um de quatro de 20 |

## NewPing

[https://bitbucket.org/teckel12/arduino-new-ping](https://bitbucket.org/teckel12/arduino-new-ping/tree/8619f2b1fcfe4c28b239c7b65b744a8f49cd2d3e), para usar como está. Uno: 5 de 5, Nano: 5 de 5, Mega 2560: 6 de 6.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [NewPing15SensorsTimer.ino](https://bitbucket.org/teckel12/arduino-new-ping/blob/8619f2b1fcfe4c28b239c7b65b744a8f49cd2d3e/examples/NewPing15SensorsTimer/NewPing15SensorsTimer.ino) | não é para ela | não é para ela | sim | é para o Mega, que tem trinta pinos para isso |

## Adafruit NeoPixel

[adafruit/Adafruit_NeoPixel](https://github.com/adafruit/Adafruit_NeoPixel/tree/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45), LGPL-3.0. Uno: 6 de 7, Nano: 6 de 7, Mega 2560: 6 de 7.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [buttoncycler.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/buttoncycler/buttoncycler.ino) | sim | sim | sim | com oito luzes no lugar de 16 |
| [RGBWstrandtest.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/RGBWstrandtest/RGBWstrandtest.ino) | **não** | **não** | **não** | a bancada não tem luzes com branco próprio |
| [simple_new_operator.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/simple_new_operator/simple_new_operator.ino) | sim | sim | sim | com oito luzes no lugar de 16 |
| [simple.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/simple/simple.ino) | sim | sim | sim | com oito luzes no lugar de 16 |
| [StrandtestArduinoBLECallback.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestArduinoBLECallback/StrandtestArduinoBLECallback.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com Bluetooth |
| [StrandtestArduinoBLE.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestArduinoBLE/StrandtestArduinoBLE.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com Bluetooth |
| [StrandtestBLE_nodelay.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestBLE_nodelay/StrandtestBLE_nodelay.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com Bluetooth |
| [StrandtestBLE.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/StrandtestBLE/StrandtestBLE.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com Bluetooth |
| [strandtest_nodelay.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/strandtest_nodelay/strandtest_nodelay.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [strandtest.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/strandtest/strandtest.ino) | sim | sim | sim | com oito luzes no lugar de 60 |
| [strandtest_wheel.ino](https://github.com/adafruit/Adafruit_NeoPixel/blob/3a8bb927cfe1106f7c66856b18a5fbd7fedffa45/examples/strandtest_wheel/strandtest_wheel.ino) | sim | sim | sim | com oito luzes no lugar de 60 |

## Adafruit SSD1306

[adafruit/Adafruit_SSD1306](https://github.com/adafruit/Adafruit_SSD1306/tree/67dee7c809a9b1442362f1ba331cf4105e222526), BSD-3-Clause. Uno: 0 de 6, Nano: 0 de 6, Mega 2560: 0 de 6.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [OLED_featherwing.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/OLED_featherwing/OLED_featherwing.ino) | **não** | **não** | **não** | a bancada não tem OLED de 128 × 32, e o de 64 linhas não é simulado quando comandado como um de 32 |
| [ssd1306_128x32_i2c.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x32_i2c/ssd1306_128x32_i2c.ino) | **não** | **não** | **não** | a bancada não tem OLED de 128 × 32, e o de 64 linhas não é simulado quando comandado como um de 32 |
| [ssd1306_128x32_spi.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x32_spi/ssd1306_128x32_spi.ino) | **não** | **não** | **não** | o OLED da bancada é de I²C |
| [ssd1306_128x64_i2c.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x64_i2c/ssd1306_128x64_i2c.ino) | **não** | **não** | **não** | pede um OLED no endereço 0x3D, e o da bancada fica no 0x3C |
| [ssd1306_128x64_spi.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_128x64_spi/ssd1306_128x64_spi.ino) | **não** | **não** | **não** | o OLED da bancada é de I²C |
| [ssd1306_64x32_i2c.ino](https://github.com/adafruit/Adafruit_SSD1306/blob/67dee7c809a9b1442362f1ba331cf4105e222526/examples/ssd1306_64x32_i2c/ssd1306_64x32_i2c.ino) | **não** | **não** | **não** | a bancada não tem OLED de 64 × 32 |

## Stepper

[arduino-libraries/Stepper](https://github.com/arduino-libraries/Stepper/tree/cee62bb4de4519f05b68f2a5732cd20e2f324568), LGPL-2.1. Uno: 4 de 4, Nano: 4 de 4, Mega 2560: 4 de 4.

## AccelStepper

[waspinator/AccelStepper](https://github.com/waspinator/AccelStepper/tree/1255ab56820746137aba3d5d788f5d0b9baf6d4a), GPL-3.0. Uno: 10 de 13, Nano: 10 de 13, Mega 2560: 10 de 13.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [AFMotor_ConstantSpeed.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/AFMotor_ConstantSpeed/AFMotor_ConstantSpeed.pde) | **não** | **não** | **não** | pede a biblioteca AFMotor, de um shield que a bancada não tem |
| [AFMotor_MultiStepper.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/AFMotor_MultiStepper/AFMotor_MultiStepper.pde) | **não** | **não** | **não** | pede a biblioteca AFMotor, de um shield que a bancada não tem |
| [MotorShield.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/MotorShield/MotorShield.pde) | **não** | **não** | **não** | pede o shield de motores da Adafruit, com um motor de três fios |
| [MultipleSteppers.pde](https://github.com/waspinator/AccelStepper/blob/1255ab56820746137aba3d5d788f5d0b9baf6d4a/examples/MultipleSteppers/MultipleSteppers.pde) | sim | sim | sim | com dois dos três motores: o terceiro é de dois fios só |

## RTClib

[adafruit/RTClib](https://github.com/adafruit/RTClib/tree/5298434167b770c4602661d682e3b340d565073f), MIT. Uno: 9 de 14, Nano: 9 de 14, Mega 2560: 9 de 14.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [customWire_DS3231onSAMD21.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/customWire_DS3231onSAMD21/customWire_DS3231onSAMD21.ino) | não é para ela | não é para ela | não é para ela | é para outro chip, o SAMD21 |
| [interrupts1Hz.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/interrupts1Hz/interrupts1Hz.ino) | **não** | **não** | **não** | a bancada não tem o PCF8523 |
| [pcf8523Countdown.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8523Countdown/pcf8523Countdown.ino) | **não** | **não** | **não** | a bancada não tem o PCF8523 |
| [pcf8523.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8523/pcf8523.ino) | **não** | **não** | **não** | a bancada não tem o PCF8523 |
| [pcf8563_interrupt.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8563_interrupt/pcf8563_interrupt.ino) | **não** | **não** | **não** | a bancada não tem o PCF8563 |
| [pcf8563.ino](https://github.com/adafruit/RTClib/blob/5298434167b770c4602661d682e3b340d565073f/examples/pcf8563/pcf8563.ino) | **não** | **não** | **não** | a bancada não tem o PCF8563 |

## Adafruit MPU6050

[adafruit/Adafruit_MPU6050](https://github.com/adafruit/Adafruit_MPU6050/tree/502a7caccda630a151dfb03ecbdd4b8452809ef7), BSD-3-Clause. Uno: 4 de 6, Nano: 4 de 6, Mega 2560: 4 de 6.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [MPU6050_oled.ino](https://github.com/adafruit/Adafruit_MPU6050/blob/502a7caccda630a151dfb03ecbdd4b8452809ef7/examples/MPU6050_oled/MPU6050_oled.ino) | **não** | **não** | **não** | a bancada não tem OLED de 128 × 32 |
| [sleep_demo.ino](https://github.com/adafruit/Adafruit_MPU6050/blob/502a7caccda630a151dfb03ecbdd4b8452809ef7/examples/sleep_demo/sleep_demo.ino) | **não** | **não** | **não** | pede para o sensor dormir e acordar sozinho, o que ele faz a partir da próxima versão das peças |
<!-- /told -->

## Para experimentar

Com o `protobench` compilado e algo que compile sketches, o que o
[`protobench doctor`](install.pt-BR.md) diz se há:

```sh
cargo build --release -p protobench
node scripts/real-programs.mjs --only Blink
```

Os programas vêm dos repositórios acima para `target/real-programs`, no commit
citado, e nenhum deles está no nosso. Cada circuito fica lá também, como um
projeto que abre na janela. `--blank` põe em cada circuito um programa que não
faz nada, e ali nada do esperado pode ser visto.

Para acrescentar outros, escreva uma lista como
[a do Arduino IDE](../scripts/real-programs/arduino-ide.mjs).
