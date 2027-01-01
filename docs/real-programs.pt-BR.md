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
**Uno: 63 de 71, Nano: 61 de 71, Mega 2560: 66 de 74**

8 dos que rodam têm outra peça no lugar de uma que a bancada não tem, o que se diz em cada um.

## Os exemplos do Arduino IDE

[arduino/arduino-examples](https://github.com/arduino/arduino-examples/tree/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a), CC0-1.0. Uno: 63 de 71, Nano: 61 de 71, Mega 2560: 66 de 74.

| Programa | Uno | Nano | Mega 2560 |  |
| --- | --- | --- | --- | --- |
| [toneKeyboard.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/02.Digital/toneKeyboard/toneKeyboard.ino) | **não** | **não** | **não** | com botões de girar no lugar dos sensores de força; tem um segundo arquivo ao lado, `pitches.h`, e aqui um programa é um arquivo só |
| [toneMelody.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/02.Digital/toneMelody/toneMelody.ino) | **não** | **não** | **não** | tem um segundo arquivo ao lado, `pitches.h`, e aqui um programa é um arquivo só |
| [AnalogWriteMega.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/03.Analog/AnalogWriteMega/AnalogWriteMega.ino) | não é para ela | não é para ela | sim | é para o Mega, que tem PWM nesses doze pinos |
| [MultiSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/MultiSerial/MultiSerial.ino) | não é para ela | não é para ela | sim | só tem uma porta serial, e este precisa de duas |
| [ReadASCIIString.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/ReadASCIIString/ReadASCIIString.ino) | sim | sim | sim | com três LEDs no lugar de um de três cores com o positivo em comum |
| [SerialPassthrough.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/04.Communication/SerialPassthrough/SerialPassthrough.ino) | não é para ela | não é para ela | sim | só tem uma porta serial, e este precisa de duas |
| [ADXL3xx.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/ADXL3xx/ADXL3xx.ino) | sim | sim | sim | com um botão de girar no lugar de cada eixo do acelerômetro |
| [Knock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Knock/Knock.ino) | sim | sim | sim | com um botão de girar no lugar do piezo |
| [Memsic2125.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Memsic2125/Memsic2125.ino) | sim | sim | sim | com os dois pulsos do acelerômetro feitos por geradores |
| [Ping.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/06.Sensors/Ping/Ping.ino) | **não** | **não** | **não** | a bancada não tem o Ping))), o sensor de distância de três pinos |
| [barGraph.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/07.Display/barGraph/barGraph.ino) | sim | **não** | sim | a única protoboard que há não tem lugar para ele ao lado do Nano |
| [RowColumnScanning.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/07.Display/RowColumnScanning/RowColumnScanning.ino) | **não** | **não** | **não** | a bancada não tem matriz de 8 × 8 LEDs |
| [KeyboardAndMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/KeyboardAndMouseControl/KeyboardAndMouseControl.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardLogout.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardLogout/KeyboardLogout.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardMessage.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardMessage/KeyboardMessage.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardReprogram.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardReprogram/KeyboardReprogram.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [KeyboardSerial.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Keyboard/KeyboardSerial/KeyboardSerial.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [ButtonMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/ButtonMouseControl/ButtonMouseControl.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [JoystickMouseControl.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/09.USB/Mouse/JoystickMouseControl/JoystickMouseControl.ino) | não é para ela | não é para ela | não é para ela | precisa de um chip com USB próprio, como o do Leonardo |
| [p03_LoveOMeter.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p03_LoveOMeter/p03_LoveOMeter.ino) | sim | sim | sim | com um botão de girar no lugar do TMP36 |
| [p07_Keyboard.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p07_Keyboard/p07_Keyboard.ino) | sim | **não** | sim | a única protoboard que há não tem lugar para ele ao lado do Nano |
| [p09_MotorizedPinwheel.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p09_MotorizedPinwheel/p09_MotorizedPinwheel.ino) | sim | sim | sim | com um transistor bipolar no lugar do MOSFET, e o motor em 5 V |
| [p10_Zoetrope.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p10_Zoetrope/p10_Zoetrope.ino) | **não** | **não** | **não** | a bancada não tem ponte H, o L293D |
| [p11_CrystalBall.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p11_CrystalBall/p11_CrystalBall.ino) | **não** | **não** | **não** | a bancada não tem LCD ligado pelos dezesseis pinos, só por I²C |
| [p12_KnockLock.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p12_KnockLock/p12_KnockLock.ino) | sim | sim | sim | com um botão de girar no lugar do piezo |
| [p13_TouchSensorLamp.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p13_TouchSensorLamp/p13_TouchSensorLamp.ino) | **não** | **não** | **não** | a biblioteca dele, CapacitiveSensor, não está entre as da bancada |
| [p15_HackingButtons.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/10.StarterKit_BasicKit/p15_HackingButtons/p15_HackingButtons.ino) | sim | sim | sim | com um LED no lugar do que há dentro do optoacoplador |
| [ArduinoISP.ino](https://github.com/arduino/arduino-examples/blob/50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a/examples/11.ArduinoISP/ArduinoISP/ArduinoISP.ino) | **não** | **não** | **não** | a bancada não tem um segundo chip para ser gravado |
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
