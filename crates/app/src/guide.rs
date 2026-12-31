//! The guide of each part: what it is, how it works, its numbers, a sketch
//! that uses it, and the parts it goes with.
//!
//! What is told of a part stands by itself: nobody has to know another part
//! to follow it. How one goes with another is in [`RELATIONS`] and nowhere
//! else, and the list, the card and the search all read it from there.

use protobench_project::{Kind, LedColor};

use crate::{EXAMPLES, Example, text::tr};

/// The same words in English and in Portuguese.
pub(crate) type Words = [&'static str; 2];

/// The ones of the language the window speaks.
pub(crate) fn say(words: Words) -> &'static str {
    tr(words[0], words[1])
}

/// What it is and does, and then when to use it: two sentences that stand by
/// themselves, for whoever has never seen one.
pub(crate) fn what(kind: Kind) -> Words {
    match kind {
        Kind::Resistor { .. } => [
            "Limits how much current flows through a circuit. Use it in line with a light so it \
             does not burn out, to hold a pin at a known level, or to divide a voltage.",
            "Limita quanta corrente passa num circuito. Use em série com uma luz pra ela não \
             queimar, pra segurar um pino num nível conhecido ou pra dividir uma tensão.",
        ],
        Kind::Potentiometer { .. } => [
            "A knob that gives a voltage between 0 and 5 V, depending on how far it is turned. \
             Use it to set a volume, a brightness, a speed or an angle by hand.",
            "Um controle de girar que dá uma tensão entre 0 e 5 V, conforme a posição. Use pra \
             ajustar à mão um volume, um brilho, uma velocidade ou um ângulo.",
        ],
        Kind::Capacitor { .. } => [
            "Stores a very small charge and gives it back almost at once. Use it next to a chip, \
             between 5 V and GND, to absorb fast electrical noise, or with a resistor to time \
             something short.",
            "Guarda uma carga bem pequena e devolve quase na hora. Use perto de um chip, entre o \
             5 V e o GND, pra absorver ruído elétrico rápido, ou com um resistor pra marcar um \
             tempo curto.",
        ],
        Kind::Electrolytic { .. } => [
            "Stores electric charge and keeps a voltage steady when the load changes. Use it \
             across the supply of something that pulls a lot of current at once, or to smooth a \
             PWM signal.",
            "Guarda carga elétrica e mantém a tensão firme quando o consumo muda. Use na \
             alimentação de algo que puxa muita corrente de repente, ou pra alisar um sinal PWM.",
        ],
        Kind::Diode => [
            "Lets current pass in one direction and blocks it in the other. Use it to protect a \
             circuit from the voltage spike of a coil, or from a supply connected backwards.",
            "Deixa a corrente passar num sentido e bloqueia no outro. Use pra proteger um \
             circuito do pico de tensão de uma bobina, ou de uma alimentação ligada ao \
             contrário.",
        ],
        Kind::Transistor => [
            "Uses a small current to turn a much larger one on and off. Use it when a pin has to \
             control something that takes more than the 40 mA a pin can give.",
            "Usa uma corrente pequena pra ligar e desligar uma bem maior. Use quando um pino \
             precisa controlar algo que puxa mais do que os 40 mA que ele aguenta.",
        ],
        Kind::Button => [
            "Connects two wires while you press it and separates them when you let go. Use it to \
             start something, to choose an option or to count presses.",
            "Junta dois fios enquanto você aperta e separa quando solta. Use pra iniciar alguma \
             coisa, escolher uma opção ou contar toques.",
        ],
        Kind::Switch { .. } => [
            "Connects or separates two wires and stays in the position you leave it. Use it to \
             turn a circuit on and off, or to pick between two modes.",
            "Junta ou separa dois fios e fica na posição em que você deixar. Use pra ligar e \
             desligar um circuito, ou pra escolher entre dois modos.",
        ],
        Kind::Encoder { .. } => [
            "A knob that turns without end and reports each click, to the right or to the left. \
             Use it to move through a menu or to adjust a value, and press it to confirm.",
            "Um controle giratório sem fim que avisa cada clique, pra direita ou pra esquerda. \
             Use pra andar num menu ou ajustar um valor, e aperte pra confirmar.",
        ],
        Kind::Keypad => [
            "Sixteen keys to type with: the digits 0 to 9, the letters A to D, * and #. Use it \
             for a password, a menu or a calculator.",
            "Dezesseis teclas pra digitar: os números de 0 a 9, as letras de A a D, * e #. Use \
             pra uma senha, um menu ou uma calculadora.",
        ],
        Kind::LightSensor { .. } => [
            "Changes its resistance with the light that falls on it. Use it to turn a lamp on \
             when it gets dark, or to measure how bright a room is.",
            "Muda de resistência conforme a luz que bate nele. Use pra acender uma lâmpada \
             quando escurece, ou pra medir a claridade de um cômodo.",
        ],
        Kind::TemperatureSensor { .. } => [
            "Changes its resistance with the temperature. Use it in a thermometer, a thermostat, \
             or to turn a fan on when it gets hot.",
            "Muda de resistência conforme a temperatura. Use num termômetro, num termostato ou \
             pra ligar um ventilador quando esquenta.",
        ],
        Kind::DistanceSensor { .. } => [
            "Measures how far away an object is, from 2 to 400 cm, with a sound too high to \
             hear. Use it for a parking aid, a robot that avoids walls or the level of a tank.",
            "Mede a que distância está um objeto, de 2 a 400 cm, com um som agudo demais pra \
             gente ouvir. Use num sensor de ré, num robô que desvia de paredes ou pra medir o \
             nível de uma caixa d’água.",
        ],
        Kind::MotionSensor { .. } => [
            "Detects something warm, such as a person or an animal, moving in front of it. Use \
             it for an alarm or a light that turns on by itself.",
            "Detecta algo quente, como uma pessoa ou um bicho, se mexendo na frente dele. Use \
             num alarme ou numa luz que acende sozinha.",
        ],
        Kind::Dht11 { .. } => [
            "Measures the temperature and the humidity of the air, in whole numbers. Use it \
             indoors, in a room thermometer or to turn on a humidifier.",
            "Mede a temperatura e a umidade do ar, em números inteiros. Use dentro de casa, num \
             termômetro de ambiente ou pra ligar um umidificador.",
        ],
        Kind::Dht22 { .. } => [
            "Measures the temperature and the humidity of the air, in tenths of a degree and of \
             a percent. Use it in a weather station, a greenhouse or a freezer, where it can go \
             below zero.",
            "Mede a temperatura e a umidade do ar, em décimos de grau e de por cento. Use numa \
             estação do tempo, numa estufa ou num freezer, onde pode ficar abaixo de zero.",
        ],
        Kind::Led { .. } => [
            "A small light that turns on when current passes through it. Use it to show that \
             something is on, to signal a state, or just to blink.",
            "Uma luz pequena que acende quando passa corrente por ela. Use pra mostrar que algo \
             está ligado, pra sinalizar um estado ou só pra piscar.",
        ],
        Kind::RgbLed => [
            "A single light that can show almost any color, by mixing red, green and blue. Use \
             it to show a state by color: green for fine, red for a problem.",
            "Uma luz só que mostra quase qualquer cor, misturando vermelho, verde e azul. Use \
             pra mostrar um estado pela cor: verde pra tudo certo, vermelho pra problema.",
        ],
        Kind::SevenSegment => [
            "Shows one digit, from 0 to 9, with seven bars that light up, and a decimal point. \
             Use it for a counter, a score or a countdown.",
            "Mostra um algarismo, de 0 a 9, com sete barras que acendem, mais um ponto. Use num \
             contador, num placar ou numa contagem regressiva.",
        ],
        Kind::Lcd => [
            "A screen that shows two lines of 16 characters each. Use it for menus, messages and \
             readings such as the temperature.",
            "Uma tela que mostra duas linhas de 16 caracteres cada. Use pra menus, mensagens e \
             leituras como a temperatura.",
        ],
        Kind::Oled => [
            "A small screen of 128 × 64 dots that shows text, charts and drawings. Use it when \
             you need more than plain lines of text.",
            "Uma tela pequena de 128 × 64 pontos que mostra textos, gráficos e desenhos. Use \
             quando só linhas de texto não bastam.",
        ],
        Kind::Ws2812 => [
            "Eight lights in a row, each able to show its own color, all controlled by one pin. \
             Use it for animations, a level bar or colored lighting.",
            "Oito luzes em fila, cada uma com a cor que você quiser, todas controladas por um \
             pino só. Use pra animações, uma barra de nível ou iluminação colorida.",
        ],
        Kind::Buzzer => [
            "Beeps while it has power, always at the same pitch. Use it for an alarm, a warning \
             or the click of a key.",
            "Apita enquanto recebe energia, sempre no mesmo tom. Use num alarme, num aviso ou no \
             toque de uma tecla.",
        ],
        Kind::PassiveBuzzer => [
            "A tiny speaker that plays the notes a program sends. Use it for melodies, ringtones \
             and warnings with different sounds.",
            "Um alto-falante minúsculo que toca as notas que o programa manda. Use pra melodias, \
             toques e avisos com sons diferentes.",
        ],
        Kind::Servo => [
            "An arm that turns to the angle you ask for, from 0 to 180°, and stays there. Use it \
             to steer, open a latch, or point a sensor.",
            "Um braço que gira até o ângulo pedido, de 0 a 180°, e fica lá. Use pra dar direção, \
             abrir uma trava ou apontar um sensor.",
        ],
        Kind::Motor => [
            "Spins without stopping while it has power; here it carries a propeller. Use it for \
             a fan, or for anything that has to keep turning.",
            "Gira sem parar enquanto recebe energia; aqui, com uma hélice. Use num ventilador ou \
             em qualquer coisa que precise continuar rodando.",
        ],
        Kind::Relay => [
            "Lets a small signal turn a separate circuit on and off, with a contact moved by an \
             electromagnet. Use it for a lamp, a pump or anything with a supply of its own.",
            "Faz um sinal pequeno ligar e desligar um circuito separado, com um contato movido \
             por um eletroímã. Use pra uma lâmpada, uma bomba ou qualquer coisa com alimentação \
             própria.",
        ],
        Kind::ShiftRegister => [
            "A chip that turns 3 pins of the Arduino into 8 outputs. Use it when the pins run \
             out: for a row of lights or the segments of a digit.",
            "Um chip que transforma 3 pinos do Arduino em 8 saídas. Use quando faltam pinos: pra \
             uma fileira de luzes ou os segmentos de um número.",
        ],
    }
}

/// How it works, how far it goes, and what it needs to work.
pub(crate) fn how(kind: Kind) -> Words {
    match kind {
        Kind::Resistor { .. } => [
            "The more ohms (Ω), the less current: current is voltage divided by resistance. What \
             it holds back turns into heat. It has no polarity, so it works either way around.",
            "Quanto mais ohms (Ω), menos corrente: a corrente é a tensão dividida pela \
             resistência. O que ele segura vira calor. Não tem polaridade: funciona dos dois \
             lados.",
        ],
        Kind::Potentiometer { .. } => [
            "Inside, a contact slides along a resistance of 10 kΩ. With one end on 5 V and the \
             other on GND, the middle leg, OUT, gives a voltage in between. An analog pin reads \
             it as a number from 0 to 1023.",
            "Por dentro, um contato desliza sobre uma resistência de 10 kΩ. Com uma ponta no 5 V \
             e a outra no GND, a perna do meio, OUT, dá uma tensão entre as duas. Um pino \
             analógico lê isso como um número de 0 a 1023.",
        ],
        Kind::Capacitor { .. } => [
            "Through a resistor, it fills to about 63% in a time equal to resistance times \
             capacitance: 10 kΩ and 100 nF take 1 ms. It has no polarity, so it works either way \
             around.",
            "Através de um resistor, ele enche até uns 63% num tempo igual à resistência vezes a \
             capacitância: 10 kΩ e 100 nF levam 1 ms. Não tem polaridade: funciona dos dois \
             lados.",
        ],
        Kind::Electrolytic { .. } => [
            "It fills while the voltage around it is higher and gives charge back when it drops. \
             The larger the value in µF, the longer it lasts. It has polarity: the leg on the \
             side of the stripe is the negative, and connected backwards it bursts.",
            "Ele enche enquanto a tensão em volta está mais alta e devolve carga quando ela cai. \
             Quanto maior o valor em µF, mais tempo dura. Tem polaridade: a perna do lado da \
             faixa é o negativo e, ligado ao contrário, ele estoura.",
        ],
        Kind::Diode => [
            "Current goes in by the plain side, + (anode), and out by the side with the band, − \
             (cathode). It keeps about 0.7 V for itself while it conducts. This one, a 1N4148, \
             takes up to 200 mA.",
            "A corrente entra pelo lado liso, + (anodo), e sai pelo lado da faixa, − (catodo). \
             Ele fica com uns 0,7 V enquanto conduz. Este, um 1N4148, aguenta até 200 mA.",
        ],
        Kind::Transistor => [
            "A little current into the base (B) lets up to 600 mA flow from the collector (C) to \
             the emitter (E). The load goes between 5 V and C, and E goes to GND. A 1 kΩ \
             resistor between the pin and B protects both. The part is an NPN, a 2N2222.",
            "Um pouco de corrente na base (B) deixa passar até 600 mA do coletor (C) pro emissor \
             (E). A carga vai entre o 5 V e o C, e o E vai no GND. Um resistor de 1 kΩ entre o \
             pino e a B protege os dois. É um NPN, o 2N2222.",
        ],
        Kind::Button => [
            "Connect one leg to a pin and the other to GND, and set the pin as INPUT_PULLUP: a \
             resistor inside the chip holds it HIGH. Pressed, it reads LOW; released, it reads \
             HIGH. No other part is needed. It has four legs: the two that face each other across \
             the gap are always joined, so wire opposite corners.",
            "Ligue uma perna num pino e a outra no GND, e configure o pino como INPUT_PULLUP: um \
             resistor dentro do chip segura ele em HIGH. Apertado, lê LOW; solto, lê HIGH. Não \
             precisa de mais nada. São quatro pernas: as duas de frente uma pra outra, por cima \
             do vão, estão sempre juntas, então use cantos opostos.",
        ],
        Kind::Switch { .. } => [
            "In line with a circuit, it cuts the current or lets it pass. A program can read it \
             too: one leg on a pin set as INPUT_PULLUP, the other on GND. On reads LOW, off \
             reads HIGH.",
            "Em série com um circuito, corta ou deixa passar a corrente. Um programa também pode \
             ler: uma perna num pino em INPUT_PULLUP, a outra no GND. Ligada lê LOW, desligada \
             lê HIGH.",
        ],
        Kind::Encoder { .. } => [
            "One turn has 20 clicks. At each one, CLK and DT go to GND one after the other, and \
             which goes first tells the direction. It reports movement, not position: the \
             program does the counting. SW goes to GND while the knob is pressed. The module, a \
             KY-040, has the pull-ups of CLK and DT; SW uses the one of the pin.",
            "Uma volta tem 20 cliques. Em cada um, CLK e DT vão pro GND um depois do outro, e \
             qual vai primeiro diz o sentido. Ele avisa o movimento, não a posição: quem conta é \
             o programa. O SW vai pro GND enquanto o eixo está apertado. O módulo, um KY-040, já \
             tem os pull-ups do CLK e do DT; o SW usa o do pino.",
        ],
        Kind::Keypad => [
            "The keys are in 4 rows and 4 columns, so 8 wires are enough for 16 keys. A pressed \
             key joins its row to its column, and the program checks one row at a time to find \
             it. The Keypad library does that. Three keys held at the corners of a rectangle can \
             read as four.",
            "As teclas ficam em 4 linhas e 4 colunas, por isso 8 fios bastam pra 16 teclas. A \
             tecla apertada junta a linha dela com a coluna, e o programa testa uma linha por \
             vez pra achar qual é. A biblioteca Keypad faz isso. Três teclas apertadas nos \
             cantos de um retângulo podem ser lidas como quatro.",
        ],
        Kind::LightSensor { .. } => [
            "Also called LDR: about 100 kΩ in the dark and 1 kΩ in strong light. With a 10 kΩ \
             resistor to GND, it gives a voltage that rises with the light, and an analog pin \
             reads it from 0 to 1023. It has no polarity.",
            "Também chamado de LDR: uns 100 kΩ no escuro e 1 kΩ com luz forte. Com um resistor \
             de 10 kΩ pro GND, dá uma tensão que sobe com a luz, e um pino analógico lê de 0 a \
             1023. Não tem polaridade.",
        ],
        Kind::TemperatureSensor { .. } => [
            "It is an NTC thermistor: 10 kΩ at 25 °C, less when it is warmer and more when it is \
             colder. With a 10 kΩ resistor to GND, it gives a voltage that rises with the heat. \
             An analog pin reads it, and the program works out the degrees with a formula. It \
             has no polarity.",
            "É um termistor NTC: 10 kΩ a 25 °C, menos quando esquenta e mais quando esfria. Com \
             um resistor de 10 kΩ pro GND, dá uma tensão que sobe com o calor. Um pino analógico \
             lê, e o programa calcula os graus com uma fórmula. Não tem polaridade.",
        ],
        Kind::DistanceSensor { .. } => [
            "A 10 µs pulse on TRIG makes it send the sound. ECHO then stays high for as long as \
             the sound takes to go and come back: about 58 µs for each centimeter. The model is \
             the HC-SR04, and it runs on 5 V.",
            "Um pulso de 10 µs no TRIG faz ele emitir o som. O ECHO fica ligado pelo tempo que o \
             som leva pra ir e voltar: uns 58 µs por centímetro. O modelo é o HC-SR04, e \
             funciona com 5 V.",
        ],
        Kind::MotionSensor { .. } => [
            "It is a PIR sensor, which sees the heat a body gives off. OUT goes high, at 3.3 V, \
             when something moves, and stays high for 2.5 s after the last movement. It says \
             that something moved, not what or how far. The model is the HC-SR501, and it runs \
             on 5 V.",
            "É um sensor PIR, que enxerga o calor que um corpo emite. O OUT liga, em 3,3 V, \
             quando algo se mexe, e fica ligado por 2,5 s depois do último movimento. Ele diz \
             que algo se mexeu, não o quê nem a que distância. O modelo é o HC-SR501, e funciona \
             com 5 V.",
        ],
        Kind::Dht11 { .. } => [
            "It measures from 0 to 50 °C and from 20 to 90% of humidity, once a second. The two \
             values come over a single wire, DATA, which needs a 10 kΩ resistor to 5 V. In a \
             sketch, the DHT library reads it. It answers only one second after it gets power.",
            "Mede de 0 a 50 °C e de 20 a 90% de umidade, uma vez por segundo. Os dois valores \
             vêm por um fio só, o DATA, que precisa de um resistor de 10 kΩ pro 5 V. No sketch, \
             a biblioteca DHT faz a leitura. Só responde um segundo depois de receber energia.",
        ],
        Kind::Dht22 { .. } => [
            "It measures from -40 to 80 °C and from 0 to 100% of humidity, once every 2 seconds; \
             asked sooner, it repeats the last reading. The two values come over a single wire, \
             DATA, which needs a 10 kΩ resistor to 5 V. In a sketch, the DHT library reads it.",
            "Mede de -40 a 80 °C e de 0 a 100% de umidade, uma vez a cada 2 segundos; se o \
             programa pedir antes, repete a última leitura. Os dois valores vêm por um fio só, o \
             DATA, que precisa de um resistor de 10 kΩ pro 5 V. No sketch, a biblioteca DHT faz \
             a leitura.",
        ],
        Kind::Led { .. } => [
            "Current goes in by the longer leg, + (anode), and out by the shorter one, − \
             (cathode); backwards, it does not light. It keeps from 1.8 V (red) to 3 V (blue and \
             white) and burns above 30 mA, so it always needs a resistor in line: 220 Ω works \
             for all five colors at 5 V.",
            "A corrente entra pela perna mais comprida, + (anodo), e sai pela mais curta, − \
             (catodo); ao contrário, não acende. Fica com 1,8 V (vermelho) a 3 V (azul e branco) \
             e queima acima de 30 mA, por isso sempre precisa de um resistor em série: 220 Ω \
             serve pras cinco cores em 5 V.",
        ],
        Kind::RgbLed => [
            "Each color has its own leg, R, G and B, and the three share the negative, −, which \
             goes to GND. How bright each one is sets the mix, so use pins with PWM (~) and \
             analogWrite(). Each color needs its own resistor and burns above 30 mA.",
            "Cada cor tem a sua perna, R, G e B, e as três dividem o negativo, −, que vai no \
             GND. O brilho de cada uma faz a mistura, então use pinos com PWM (~) e \
             analogWrite(). Cada cor precisa do seu resistor e queima acima de 30 mA.",
        ],
        Kind::SevenSegment => [
            "Each bar, A to G, has its own leg, and the program chooses which ones to light. The \
             two middle legs, −, are the shared negative and go to GND. Each bar is a small LED, \
             so each needs its own resistor.",
            "Cada barra, de A a G, tem a sua perna, e o programa escolhe quais acender. As duas \
             pernas do meio, −, são o negativo comum e vão no GND. Cada barra é um LED pequeno, \
             então cada uma precisa do seu resistor.",
        ],
        Kind::Lcd => [
            "It is connected by I²C, a bus of two wires that several devices can share: SDA on \
             A4 and SCL on A5. Its address is 0x27. The LiquidCrystal I2C library writes the \
             text, with print(). It has a backlight and room for eight characters you draw \
             yourself.",
            "É ligada por I²C, um barramento de dois fios que vários aparelhos podem dividir: \
             SDA no A4 e SCL no A5. O endereço é 0x27. A biblioteca LiquidCrystal I2C escreve o \
             texto, com print(). Tem luz de fundo e espaço pra oito caracteres desenhados por \
             você.",
        ],
        Kind::Oled => [
            "Each dot gives its own light, so there is no backlight, and black takes no power. \
             It is connected by I²C, a bus of two wires: SDA on A4 and SCL on A5. Its address is \
             0x3C and its chip is the SSD1306. The Adafruit SSD1306 library keeps the picture in \
             1024 of the 2048 bytes of memory of the chip; U8g2 can use less.",
            "Cada ponto tem luz própria, então não há luz de fundo e o preto não gasta energia. \
             É ligada por I²C, um barramento de dois fios: SDA no A4 e SCL no A5. O endereço é \
             0x3C e o chip é o SSD1306. A biblioteca Adafruit SSD1306 guarda a imagem em 1024 \
             dos 2048 bytes de memória do chip; a U8g2 pode usar menos.",
        ],
        Kind::Ws2812 => [
            "Each light has a WS2812B chip that takes its own color from DIN and passes the rest \
             on to the next light. The timing is strict, so use a library: Adafruit NeoPixel or \
             FastLED. Each light takes up to 60 mA in full white, almost half an ampere for the \
             eight: keep the brightness low.",
            "Cada luz tem um chip WS2812B, que pega a própria cor no DIN e passa o resto pra luz \
             seguinte. O tempo dos sinais é exato, então use uma biblioteca: Adafruit NeoPixel \
             ou FastLED. Cada luz puxa até 60 mA no branco total, quase meio ampere nas oito: \
             mantenha o brilho baixo.",
        ],
        Kind::Buzzer => [
            "It is the active kind: the circuit that makes the sound is inside, so \
             digitalWrite() is enough to turn it on and off. It takes about 25 mA at 5 V, which \
             a pin can give. The leg marked + goes to the pin.",
            "É do tipo ativo: o circuito que faz o som já vem dentro, então basta digitalWrite() \
             pra ligar e desligar. Puxa uns 25 mA em 5 V, o que um pino consegue dar. A perna \
             marcada com + vai no pino.",
        ],
        Kind::PassiveBuzzer => [
            "It sounds only when the voltage goes up and down, and how many times a second is \
             the note: 440 is an A. The tone() function does that on any pin. With a steady \
             voltage it stays silent. Its coil is only 16 Ω, so put a 100 Ω resistor in line to \
             protect the pin.",
            "Só soa quando a tensão sobe e desce, e quantas vezes por segundo é a nota: 440 é um \
             lá. A função tone() faz isso em qualquer pino. Com tensão parada, fica mudo. A \
             bobina tem só 16 Ω, então ponha um resistor de 100 Ω em série pra proteger o pino.",
        ],
        Kind::Servo => [
            "The angle is the length of a pulse on SIG, repeated every 20 ms: 0.5 ms is 0° and \
             2.5 ms is 180°. The Servo library does this with write(angle), on any digital pin. \
             It turns 60° in 0.12 s and takes about 180 mA while it moves, from 5 V and not from \
             a pin.",
            "O ângulo é a duração de um pulso no SIG, repetido a cada 20 ms: 0,5 ms é 0° e 2,5 \
             ms é 180°. A biblioteca Servo faz isso com write(ângulo), em qualquer pino digital. \
             Gira 60° em 0,12 s e puxa uns 180 mA enquanto se mexe, do 5 V e não de um pino.",
        ],
        Kind::Motor => [
            "With the two wires swapped, it spins the other way. It takes about 250 mA to start \
             and 70 mA to keep going at 5 V, and a pin gives 40 mA at most. So the pin controls \
             a transistor, and the transistor feeds the motor. A diode across it absorbs the \
             voltage spike when it stops.",
            "Com os dois fios trocados, gira ao contrário. Puxa uns 250 mA pra arrancar e 70 mA \
             pra continuar girando em 5 V, e um pino dá no máximo 40 mA. Por isso o pino \
             controla um transistor, e o transistor alimenta o motor. Um diodo entre as pernas \
             absorve o pico de tensão quando ele para.",
        ],
        Kind::Relay => [
            "With 5 V between S1 and S2, the coil pulls the contact: COM leaves NC and joins NO. \
             Without power, COM goes back to NC. The two circuits never touch. The coil takes \
             about 70 mA, more than a pin gives, so it needs a transistor, with a diode across \
             the coil.",
            "Com 5 V entre S1 e S2, a bobina puxa o contato: o COM solta do NC e encosta no NO. \
             Sem energia, o COM volta pro NC. Os dois circuitos nunca se encostam. A bobina puxa \
             uns 70 mA, mais do que um pino dá, então precisa de um transistor, com um diodo \
             entre as pernas da bobina.",
        ],
        Kind::ShiftRegister => [
            "The program sends 8 bits, one at a time, on DS, with a pulse on SHCP for each. A \
             pulse on STCP then shows all of them on Q0 to Q7 together. MR goes to 5 V and OE to \
             GND, or nothing comes out. Each output gives up to 35 mA, and all of them 70 mA. \
             The model is the 74HC595, and Q7S feeds a second chip.",
            "O programa manda 8 bits, um por vez, no DS, com um pulso no SHCP pra cada um. Um \
             pulso no STCP mostra todos juntos em Q0 a Q7. O MR vai no 5 V e o OE no GND, senão \
             nada sai. Cada saída dá até 35 mA, e todas juntas 70 mA. O modelo é o 74HC595, e o \
             Q7S alimenta um segundo chip.",
        ],
    }
}

/// What can be done to it on the bench, for one that is there.
fn on_the_bench(kind: Kind) -> Option<Words> {
    Some(match kind {
        Kind::Button => [
            "Here, hold it down to press it.",
            "Aqui, segure nele pra apertar.",
        ],
        Kind::Switch { .. } => ["Here, click it to flip it.", "Aqui, clique nela pra virar."],
        Kind::Keypad => [
            "Here, hold a key down to press it.",
            "Aqui, segure uma tecla pra apertar.",
        ],
        Kind::Encoder { .. } => [
            "Here, turn it a click at a time above, and hold it down to press it.",
            "Aqui, gire um clique por vez ali em cima, e segure nele pra apertar.",
        ],
        Kind::LightSensor { .. } => [
            "Here, change the light above and watch the current.",
            "Aqui, mude a luz ali em cima e veja a corrente.",
        ],
        Kind::TemperatureSensor { .. } => [
            "Here, change the temperature above.",
            "Aqui, mude a temperatura ali em cima.",
        ],
        Kind::Dht11 { .. } | Kind::Dht22 { .. } => [
            "Here, change the temperature and the humidity above.",
            "Aqui, mude a temperatura e a umidade ali em cima.",
        ],
        Kind::Buzzer | Kind::PassiveBuzzer => [
            "Here, the loudspeaker at the top turns the sound off.",
            "Aqui, o alto-falante lá em cima desliga o som.",
        ],
        _ => return None,
    })
}

/// What it is, and what can be done to it on the bench.
pub(crate) fn here(kind: Kind) -> String {
    let what = say(what(kind));
    match on_the_bench(kind) {
        Some(tip) => format!("{what} {}", say(tip)),
        None => what.to_owned(),
    }
}

/// All there is to tell of a part that is on the bench.
pub(crate) fn about(kind: Kind) -> String {
    format!("{}\n\n{}", here(kind), say(how(kind)))
}

/// What it measures, takes and needs, in numbers: a few words each.
pub(crate) fn facts(kind: Kind) -> Vec<Words> {
    // What is written alike in both languages.
    let same = |words| [words, words];
    match kind {
        Kind::Resistor { .. } => vec![
            same("220 Ω"),
            ["Any value in ohms", "Qualquer valor em ohms"],
            ["No polarity", "Sem polaridade"],
            ["2 legs", "2 pernas"],
        ],
        Kind::Potentiometer { .. } => vec![
            same("10 kΩ"),
            same("0–5 V"),
            ["Reads 0–1023", "Lê de 0 a 1023"],
            ["3 legs", "3 pernas"],
        ],
        Kind::Capacitor { .. } => vec![
            same("100 nF"),
            ["22 pF to 1 µF", "22 pF a 1 µF"],
            ["No polarity", "Sem polaridade"],
            ["2 legs", "2 pernas"],
        ],
        Kind::Electrolytic { .. } => vec![
            same("100 µF"),
            ["1 to 1000 µF", "1 a 1000 µF"],
            ["Has polarity", "Tem polaridade"],
            ["2 legs", "2 pernas"],
        ],
        Kind::Diode => vec![
            same("1N4148"),
            ["Keeps 0.7 V", "Fica com 0,7 V"],
            ["200 mA at most", "Até 200 mA"],
            ["Has polarity", "Tem polaridade"],
        ],
        Kind::Transistor => vec![
            same("NPN 2N2222"),
            ["600 mA at most", "Até 600 mA"],
            ["Gain of 200", "Ganho de 200"],
            ["3 legs", "3 pernas"],
        ],
        Kind::Button => vec![
            ["Pressed: LOW", "Apertado: LOW"],
            ["4 legs, 2 contacts", "4 pernas, 2 contatos"],
            ["No polarity", "Sem polaridade"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Switch { .. } => vec![
            ["On: LOW", "Ligada: LOW"],
            ["No polarity", "Sem polaridade"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Encoder { .. } => vec![
            same("KY-040"),
            ["20 clicks a turn", "20 cliques por volta"],
            ["With a button", "Com botão"],
            same("5 V"),
            ["3 digital pins", "3 pinos digitais"],
        ],
        Kind::Keypad => vec![
            ["16 keys", "16 teclas"],
            same("4 × 4"),
            ["8 digital pins", "8 pinos digitais"],
        ],
        Kind::LightSensor { .. } => vec![
            same("LDR"),
            ["Dark: 100 kΩ", "Escuro: 100 kΩ"],
            ["Bright: 1 kΩ", "Claro: 1 kΩ"],
            ["1 analog pin", "1 pino analógico"],
        ],
        Kind::TemperatureSensor { .. } => vec![
            same("NTC"),
            ["10 kΩ at 25 °C", "10 kΩ a 25 °C"],
            ["-55 to 150 °C", "-55 a 150 °C"],
            ["1 analog pin", "1 pino analógico"],
        ],
        Kind::DistanceSensor { .. } => vec![
            same("HC-SR04"),
            same("2–400 cm"),
            same("5 V"),
            ["2 digital pins", "2 pinos digitais"],
        ],
        Kind::MotionSensor { .. } => vec![
            same("HC-SR501"),
            ["Stays on 2.5 s", "Fica ligado 2,5 s"],
            same("5 V"),
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Dht11 { .. } => vec![
            same("0–50 °C"),
            ["20–90% humidity", "20–90% de umidade"],
            ["Whole numbers", "Números inteiros"],
            ["1 reading a second", "1 leitura por segundo"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Dht22 { .. } => vec![
            ["-40 to 80 °C", "-40 a 80 °C"],
            ["0–100% humidity", "0–100% de umidade"],
            ["Tenths", "Décimos"],
            ["1 reading every 2 s", "1 leitura a cada 2 s"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Led { .. } => vec![
            ["5 colors", "5 cores"],
            ["1.8 to 3 V", "1,8 a 3 V"],
            ["30 mA at most", "Até 30 mA"],
            ["Has polarity", "Tem polaridade"],
        ],
        Kind::RgbLed => vec![
            ["Common negative", "Negativo comum"],
            ["30 mA a color at most", "Até 30 mA por cor"],
            ["3 PWM pins", "3 pinos PWM"],
        ],
        Kind::SevenSegment => vec![
            ["1 digit and a point", "1 algarismo e ponto"],
            ["Common negative", "Negativo comum"],
            ["30 mA a bar at most", "Até 30 mA por barra"],
            ["7 digital pins", "7 pinos digitais"],
        ],
        Kind::Lcd => vec![
            same("16 × 2"),
            same("I²C 0x27"),
            same("5 V"),
            ["22 mA with the backlight", "22 mA com a luz acesa"],
        ],
        Kind::Oled => vec![
            same("128 × 64"),
            same("I²C 0x3C"),
            same("5 V"),
            ["One color", "Uma cor"],
            same("SSD1306"),
        ],
        Kind::Ws2812 => vec![
            ["8 lights", "8 luzes"],
            same("WS2812B"),
            same("5 V"),
            ["60 mA a light at most", "Até 60 mA por luz"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Buzzer => vec![
            same("5 V"),
            same("25 mA"),
            ["One pitch: 2300 Hz", "Um tom só: 2300 Hz"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::PassiveBuzzer => vec![
            same("16 Ω"),
            ["Any note", "Qualquer nota"],
            ["Needs tone()", "Precisa de tone()"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Servo => vec![
            same("0–180°"),
            same("5 V"),
            ["60° in 0.12 s", "60° em 0,12 s"],
            ["180 mA moving", "180 mA em movimento"],
            ["1 digital pin", "1 pino digital"],
        ],
        Kind::Motor => vec![
            same("5 V"),
            ["250 mA to start", "250 mA pra arrancar"],
            ["70 mA running", "70 mA girando"],
            ["Turns both ways", "Gira pros dois lados"],
        ],
        Kind::Relay => vec![
            ["5 V coil", "Bobina de 5 V"],
            same("70 mA"),
            ["Contacts: COM, NO, NC", "Contatos: COM, NO, NC"],
        ],
        Kind::ShiftRegister => vec![
            same("74HC595"),
            ["8 outputs", "8 saídas"],
            ["35 mA each at most", "Até 35 mA em cada"],
            ["2 to 6 V", "2 a 6 V"],
            ["3 digital pins", "3 pinos digitais"],
        ],
    }
}

/// A sketch that makes a part do what it is for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Practice {
    /// What happens when it runs.
    pub(crate) does: Words,
    /// The whole sketch, for the wiring that `wiring` draws.
    pub(crate) code: &'static str,
    /// The example that has the part in it, by its English name.
    example: Option<&'static str>,
}

impl Practice {
    /// The example that comes with Protobench and has the part in it.
    pub(crate) fn example(&self) -> Option<&'static Example> {
        let all: &'static [Example] = &EXAMPLES;
        all.iter()
            .find(|example| Some(example.name[0]) == self.example)
    }
}

/// The sketch of each part. All of them only use what the simulator has:
/// a test compiles them.
pub(crate) fn practice(kind: Kind) -> Practice {
    match kind {
        Kind::Resistor { .. } => Practice {
            does: [
                "Keeps an LED lit, with the current held to what it takes.",
                "Mantém um LED aceso, com a corrente que ele aguenta.",
            ],
            code: "\
void setup() {
  pinMode(8, OUTPUT);
  digitalWrite(8, HIGH);
}

void loop() {}
",
            example: Some("Blink with a button"),
        },
        Kind::Potentiometer { .. } => Practice {
            does: [
                "Shows how far it is turned, from 0 to 1023, on the serial monitor.",
                "Mostra o quanto girou, de 0 a 1023, no monitor serial.",
            ],
            code: "\
void setup() {
  Serial.begin(9600);
}

void loop() {
  Serial.println(analogRead(A0));
  delay(100);
}
",
            example: Some("Dimmer"),
        },
        Kind::Capacitor { .. } => Practice {
            does: [
                "Times how long it takes to fill: about 1000 µs for 100 nF.",
                "Mede quanto tempo ele leva pra encher: uns 1000 µs com 100 nF.",
            ],
            code: "\
void setup() {
  Serial.begin(9600);
  pinMode(8, OUTPUT);
}

void loop() {
  unsigned long start = micros();
  digitalWrite(8, HIGH);
  while (analogRead(A0) < 647) {}
  Serial.println(micros() - start);
  digitalWrite(8, LOW);
  delay(500);
}
",
            example: None,
        },
        Kind::Electrolytic { .. } => Practice {
            does: [
                "Turns the pulses of a PWM pin into a steady voltage, and shows it in volts.",
                "Transforma os pulsos de um pino PWM numa tensão firme e mostra em volts.",
            ],
            code: "\
void setup() {
  Serial.begin(9600);
  analogWrite(9, 128);
}

void loop() {
  Serial.println(analogRead(A1) * 5.0 / 1023);
  delay(200);
}
",
            example: Some("Stored energy"),
        },
        Kind::Diode => Practice {
            does: [
                "Turns a motor on and off every second. Each time it stops, the diode takes the spike.",
                "Liga e desliga um motor a cada segundo. Quando ele para, o diodo absorve o pico.",
            ],
            code: "\
void setup() {
  pinMode(3, OUTPUT);
}

void loop() {
  digitalWrite(3, HIGH);
  delay(1000);
  digitalWrite(3, LOW);
  delay(1000);
}
",
            example: Some("Automatic light"),
        },
        Kind::Transistor => Practice {
            does: [
                "Runs a motor for 2 seconds and stops it for 2, from a pin that could not feed it.",
                "Liga um motor por 2 segundos e para por 2, com um pino que não daria conta dele.",
            ],
            code: "\
void setup() {
  pinMode(3, OUTPUT);
}

void loop() {
  digitalWrite(3, HIGH);
  delay(2000);
  digitalWrite(3, LOW);
  delay(2000);
}
",
            example: Some("Automatic fan"),
        },
        Kind::Button => Practice {
            does: [
                "The light of the board is on while the button is pressed.",
                "A luz da placa fica acesa enquanto o botão está apertado.",
            ],
            code: "\
void setup() {
  pinMode(2, INPUT_PULLUP);
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  bool pressed = digitalRead(2) == LOW;
  digitalWrite(LED_BUILTIN, pressed);
}
",
            example: Some("Blink with a button"),
        },
        Kind::Switch { .. } => Practice {
            does: [
                "Says on the serial monitor whether it is on or off.",
                "Diz no monitor serial se ela está ligada ou desligada.",
            ],
            code: "\
void setup() {
  Serial.begin(9600);
  pinMode(2, INPUT_PULLUP);
}

void loop() {
  bool on = digitalRead(2) == LOW;
  Serial.println(on ? \"on\" : \"off\");
  delay(500);
}
",
            example: None,
        },
        Kind::Encoder { .. } => Practice {
            does: [
                "Counts the clicks on the serial monitor: up to the right, down to the left.",
                "Conta os cliques no monitor serial: sobe pra direita, desce pra esquerda.",
            ],
            code: "\
#include <Encoder.h>
Encoder knob(3, 2);

void setup() {
  Serial.begin(9600);
}

void loop() {
  Serial.println(knob.read() / 4);
  delay(100);
}
",
            example: Some("Volume"),
        },
        Kind::Keypad => Practice {
            does: [
                "Writes each key that is pressed on the serial monitor.",
                "Escreve no monitor serial cada tecla apertada.",
            ],
            code: "\
#include <Keypad.h>
char keys[] = \"123A456B789C*0#D\";
byte rows[] = {9, 8, 7, 6};
byte columns[] = {5, 4, 3, 2};
Keypad pad(keys, rows, columns, 4, 4);

void setup() { Serial.begin(9600); }

void loop() {
  char key = pad.getKey();
  if (key) Serial.println(key);
}
",
            example: Some("Safe"),
        },
        Kind::LightSensor { .. } => Practice {
            does: [
                "Turns the light of the board on when it gets dark.",
                "Acende a luz da placa quando escurece.",
            ],
            code: "\
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  bool dark = analogRead(A0) < 300;
  digitalWrite(LED_BUILTIN, dark);
  delay(100);
}
",
            example: Some("Crossing"),
        },
        Kind::TemperatureSensor { .. } => Practice {
            does: [
                "Works out the temperature and shows it on the serial monitor, in °C.",
                "Calcula a temperatura e mostra no monitor serial, em °C.",
            ],
            code: "\
void setup() {
  Serial.begin(9600);
}

void loop() {
  int raw = analogRead(A0);
  raw = constrain(raw, 1, 1022);
  float r = (1023.0 - raw) / raw;
  float kelvin = 3950 / (13.248 + log(r));
  Serial.println(kelvin - 273.15);
  delay(500);
}
",
            example: Some("Thermometer"),
        },
        Kind::DistanceSensor { .. } => Practice {
            does: [
                "Shows the distance on the serial monitor, in centimeters.",
                "Mostra a distância no monitor serial, em centímetros.",
            ],
            code: "\
#include <NewPing.h>
NewPing sonar(2, 3, 400);

void setup() {
  Serial.begin(9600);
}

void loop() {
  Serial.println(sonar.ping_cm());
  delay(100);
}
",
            example: Some("Parking sensor"),
        },
        Kind::MotionSensor { .. } => Practice {
            does: [
                "Lights up the board while someone moves in front of it.",
                "Acende a luz da placa enquanto alguém se mexe na frente dele.",
            ],
            code: "\
void setup() {
  pinMode(2, INPUT);
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  digitalWrite(LED_BUILTIN, digitalRead(2));
}
",
            example: Some("Automatic light"),
        },
        Kind::Dht11 { .. } => Practice {
            does: [
                "Shows the temperature, in °C, every 2 seconds. For the humidity, use readHumidity().",
                "Mostra a temperatura, em °C, a cada 2 segundos. Pra umidade, use readHumidity().",
            ],
            code: "\
#include <DHT.h>
DHT sensor(2, DHT11);

void setup() {
  Serial.begin(9600);
  sensor.begin();
}

void loop() {
  delay(2000);
  Serial.println(sensor.readTemperature());
}
",
            example: Some("Weather"),
        },
        Kind::Dht22 { .. } => Practice {
            does: [
                "Shows the humidity, in %, every 2 seconds. For the temperature, use readTemperature().",
                "Mostra a umidade, em %, a cada 2 segundos. Pra temperatura, use readTemperature().",
            ],
            code: "\
#include <DHT.h>
DHT sensor(2, DHT22);

void setup() {
  Serial.begin(9600);
  sensor.begin();
}

void loop() {
  delay(2000);
  Serial.println(sensor.readHumidity());
}
",
            example: None,
        },
        Kind::RgbLed => Practice {
            does: [
                "Shows another color every second, by chance.",
                "Mostra outra cor a cada segundo, ao acaso.",
            ],
            code: "\
void setup() {}

void loop() {
  analogWrite(9, random(256));
  analogWrite(10, random(256));
  analogWrite(11, random(256));
  delay(1000);
}
",
            example: Some("Parking sensor"),
        },
        Kind::SevenSegment => Practice {
            does: [
                "Counts from 0 to 9, one each second. Each number in the list is a drawing of bars.",
                "Conta de 0 a 9, um por segundo. Cada número da lista é um desenho de barras.",
            ],
            code: "\
byte d[] = {63,6,91,79,102,109,125,7,127,111};

void setup() {
  for (int n = 2; n < 9; n++)
    pinMode(n, OUTPUT);
}

void loop() {
  int digit = millis() / 1000 % 10;
  for (int n = 0; n < 7; n++)
    digitalWrite(n + 2, bitRead(d[digit], n));
}
",
            example: Some("Parking sensor"),
        },
        Kind::Lcd => Practice {
            does: [
                "Writes a word on the first line.",
                "Escreve uma palavra na primeira linha.",
            ],
            code: "\
#include <LiquidCrystal_I2C.h>
LiquidCrystal_I2C lcd(0x27, 16, 2);

void setup() {
  lcd.init();
  lcd.backlight();
  lcd.print(\"Hello!\");
}

void loop() {}
",
            example: Some("Thermometer"),
        },
        Kind::Oled => Practice {
            does: [
                "Writes a word at the top left of the screen.",
                "Escreve uma palavra no canto de cima da tela.",
            ],
            code: "\
#include <Adafruit_SSD1306.h>
Adafruit_SSD1306 oled(128, 64, &Wire, -1);

void setup() {
  oled.begin(SSD1306_SWITCHCAPVCC, 0x3C);
  oled.clearDisplay();
  oled.setTextColor(SSD1306_WHITE);
  oled.print(\"Hello!\");
  oled.display();
}

void loop() {}
",
            example: Some("Plotter"),
        },
        Kind::Ws2812 => Practice {
            does: [
                "A blue light runs along the strip.",
                "Uma luz azul corre pela fita.",
            ],
            code: "\
#include <Adafruit_NeoPixel.h>
Adafruit_NeoPixel strip(8, 6);

void setup() { strip.begin(); }

void loop() {
  strip.clear();
  int n = millis() / 100 % 8;
  strip.setPixelColor(n, 0, 20, 80);
  strip.show();
}
",
            example: Some("Rainbow"),
        },
        Kind::Buzzer => Practice {
            does: [
                "A short beep every second.",
                "Um apito curto a cada segundo.",
            ],
            code: "\
void setup() {
  pinMode(4, OUTPUT);
}

void loop() {
  digitalWrite(4, HIGH);
  delay(100);
  digitalWrite(4, LOW);
  delay(900);
}
",
            example: Some("Crossing"),
        },
        Kind::PassiveBuzzer => Practice {
            does: [
                "Plays three notes, C, E and G, and rests for a second.",
                "Toca três notas, dó, mi e sol, e descansa um segundo.",
            ],
            code: "\
void setup() {}

void loop() {
  tone(9, 262, 250);
  delay(300);
  tone(9, 330, 250);
  delay(300);
  tone(9, 392, 250);
  delay(1300);
}
",
            example: Some("Melody"),
        },
        Kind::Servo => Practice {
            does: [
                "Goes to one end and to the other, a second in each.",
                "Vai até uma ponta e até a outra, um segundo em cada.",
            ],
            code: "\
#include <Servo.h>
Servo arm;

void setup() { arm.attach(9, 500, 2500); }

void loop() {
  arm.write(0);
  delay(1000);
  arm.write(180);
  delay(1000);
}
",
            example: Some("Automatic fan"),
        },
        Kind::Motor => Practice {
            does: [
                "Runs for 3 seconds and rests for 1, over and over.",
                "Gira por 3 segundos e descansa 1, sem parar.",
            ],
            code: "\
void setup() {
  pinMode(3, OUTPUT);
}

void loop() {
  digitalWrite(3, HIGH);
  delay(3000);
  digitalWrite(3, LOW);
  delay(1000);
}
",
            example: Some("Automatic fan"),
        },
        Kind::Relay => Practice {
            does: [
                "Turns the light on its contact on and off, every 2 seconds.",
                "Acende e apaga a luz do contato dele, a cada 2 segundos.",
            ],
            code: "\
void setup() {
  pinMode(3, OUTPUT);
}

void loop() {
  digitalWrite(3, HIGH);
  delay(2000);
  digitalWrite(3, LOW);
  delay(2000);
}
",
            example: Some("Automatic light"),
        },
        Kind::ShiftRegister => Practice {
            does: [
                "Lights the eight outputs, one after the other.",
                "Acende as oito saídas, uma depois da outra.",
            ],
            code: "\
#include <SPI.h>

void setup() {
  pinMode(10, OUTPUT);
  SPI.begin();
}

void loop() {
  SPI.transfer(1 << (millis() / 100 % 8));
  digitalWrite(10, HIGH);
  digitalWrite(10, LOW);
}
",
            example: Some("Running light"),
        },
        Kind::Led { .. } => Practice {
            does: [
                "Blinks: half a second on, half a second off.",
                "Pisca: meio segundo aceso, meio segundo apagado.",
            ],
            code: "\
void setup() {
  pinMode(8, OUTPUT);
}

void loop() {
  digitalWrite(8, HIGH);
  delay(500);
  digitalWrite(8, LOW);
  delay(500);
}
",
            example: Some("Blink with a button"),
        },
    }
}

/// How one part goes with another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tie {
    /// It does not work without the other, or not for long.
    Needs,
    /// The other does the same job in another way.
    Instead,
    /// They make something together.
    With,
}

impl Tie {
    pub(crate) const ALL: [Self; 3] = [Self::Needs, Self::Instead, Self::With];

    /// What the parts of a card that go with it this way are under.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Needs => tr("It needs", "Precisa de"),
            Self::Instead => tr("Does a similar job", "Faz um trabalho parecido"),
            Self::With => tr("Goes well with", "Combina com"),
        }
    }
}

/// Two parts that go together.
struct Relation {
    one: Kind,
    tie: Tie,
    other: Kind,
    /// What is said of the other on the card of the one.
    of_other: Words,
    /// And of the one on the card of the other. None where that card would
    /// say the same of half the parts there are.
    of_one: Option<Words>,
}

const fn relation(one: Kind, tie: Tie, other: Kind, of_other: Words, of_one: Words) -> Relation {
    Relation {
        one,
        tie,
        other,
        of_other,
        of_one: Some(of_one),
    }
}

/// One that is told on the card of the first only.
const fn one_way(one: Kind, tie: Tie, other: Kind, of_other: Words) -> Relation {
    Relation {
        one,
        tie,
        other,
        of_other,
        of_one: None,
    }
}

const fn resistor(ohms: f64) -> Kind {
    Kind::Resistor { ohms }
}

const LED: Kind = Kind::Led {
    color: LedColor::Red,
};
const POTENTIOMETER: Kind = Kind::Potentiometer {
    ohms: 10e3,
    turn: 0.5,
};
const CERAMIC: Kind = Kind::Capacitor { farads: 100e-9 };
const ELECTROLYTIC: Kind = Kind::Electrolytic { farads: 100e-6 };
const SWITCH: Kind = Kind::Switch { closed: false };
const ENCODER: Kind = Kind::Encoder { position: 0 };
const LIGHT: Kind = Kind::LightSensor { light: 0.5 };
const WARMTH: Kind = Kind::TemperatureSensor { celsius: 25.0 };
const DISTANCE: Kind = Kind::DistanceSensor { cm: 30.0 };
const MOTION: Kind = Kind::MotionSensor { moving: false };
const DHT11: Kind = Kind::Dht11 {
    celsius: 24.0,
    humidity: 50.0,
};
const DHT22: Kind = Kind::Dht22 {
    celsius: 24.0,
    humidity: 50.0,
};

/// Every relation there is between two kinds of part, each written once.
const RELATIONS: &[Relation] = &[
    relation(
        LED,
        Tie::Needs,
        resistor(220.0),
        [
            "In line, so it does not burn out",
            "Em série, pra ele não queimar",
        ],
        ["Always needs one in line", "Sempre precisa de um em série"],
    ),
    relation(
        Kind::RgbLed,
        Tie::Needs,
        resistor(220.0),
        ["One for each color", "Um pra cada cor"],
        ["Needs one for each color", "Precisa de um pra cada cor"],
    ),
    one_way(
        Kind::SevenSegment,
        Tie::Needs,
        resistor(220.0),
        ["One for each bar", "Um pra cada barra"],
    ),
    relation(
        LIGHT,
        Tie::Needs,
        resistor(10e3),
        [
            "Lets an analog pin read it",
            "Permite que um pino analógico leia",
        ],
        ["Is read with one of 10 kΩ", "É lido com um de 10 kΩ"],
    ),
    relation(
        WARMTH,
        Tie::Needs,
        resistor(10e3),
        [
            "Lets an analog pin read it",
            "Permite que um pino analógico leia",
        ],
        ["Is read with one of 10 kΩ", "É lido com um de 10 kΩ"],
    ),
    one_way(
        DHT11,
        Tie::Needs,
        resistor(10e3),
        [
            "From DATA to 5 V, as a pull-up",
            "Do DATA pro 5 V, como pull-up",
        ],
    ),
    one_way(
        DHT22,
        Tie::Needs,
        resistor(10e3),
        [
            "From DATA to 5 V, as a pull-up",
            "Do DATA pro 5 V, como pull-up",
        ],
    ),
    relation(
        Kind::Transistor,
        Tie::Needs,
        resistor(1e3),
        ["Between the pin and the base", "Entre o pino e a base"],
        ["Needs one on its base", "Precisa de um na base"],
    ),
    relation(
        Kind::PassiveBuzzer,
        Tie::Needs,
        resistor(100.0),
        [
            "In line, to protect the pin",
            "Em série, pra proteger o pino",
        ],
        [
            "Needs one of 100 Ω in line",
            "Precisa de um de 100 Ω em série",
        ],
    ),
    one_way(
        Kind::Ws2812,
        Tie::With,
        resistor(470.0),
        [
            "In line with DIN, to protect it",
            "Em série com o DIN, pra proteger",
        ],
    ),
    one_way(
        Kind::ShiftRegister,
        Tie::Needs,
        resistor(470.0),
        [
            "One for each LED on its outputs",
            "Um pra cada LED nas saídas",
        ],
    ),
    relation(
        Kind::Motor,
        Tie::Needs,
        Kind::Transistor,
        [
            "Gives the current a pin cannot",
            "Dá a corrente que um pino não dá",
        ],
        [
            "Runs from a pin through one",
            "Um pino liga o motor através dele",
        ],
    ),
    relation(
        Kind::Relay,
        Tie::Needs,
        Kind::Transistor,
        [
            "Feeds the coil: a pin cannot",
            "Alimenta a bobina: um pino não dá conta",
        ],
        ["Its coil needs one", "A bobina precisa de um"],
    ),
    relation(
        Kind::Motor,
        Tie::Needs,
        Kind::Diode,
        [
            "Absorbs the spike when it stops",
            "Absorve o pico quando ele para",
        ],
        [
            "Needs one to stop safely",
            "Precisa de um pra parar sem estrago",
        ],
    ),
    relation(
        Kind::Relay,
        Tie::Needs,
        Kind::Diode,
        ["Absorbs the spike of the coil", "Absorve o pico da bobina"],
        ["Needs one across its coil", "Precisa de um na bobina"],
    ),
    relation(
        Kind::Motor,
        Tie::With,
        ELECTROLYTIC,
        [
            "Holds the voltage when it starts",
            "Segura a tensão quando ele arranca",
        ],
        [
            "The voltage drops when it starts",
            "A tensão cai quando ele arranca",
        ],
    ),
    relation(
        Kind::Servo,
        Tie::With,
        ELECTROLYTIC,
        [
            "Holds the voltage when it moves",
            "Segura a tensão quando ele se mexe",
        ],
        ["Pulls a lot when it moves", "Puxa muito quando se mexe"],
    ),
    relation(
        Kind::Servo,
        Tie::With,
        POTENTIOMETER,
        ["Sets the angle by hand", "Escolhe o ângulo com a mão"],
        [
            "Turns as far as the knob does",
            "Gira o tanto que você girar",
        ],
    ),
    relation(
        Kind::Servo,
        Tie::Instead,
        Kind::Motor,
        ["Spins without stopping", "Gira sem parar"],
        ["Goes to an angle and stays", "Vai até um ângulo e fica"],
    ),
    relation(
        POTENTIOMETER,
        Tie::Instead,
        ENCODER,
        ["Turns without end, in clicks", "Gira sem fim, em cliques"],
        [
            "Has two ends and keeps its place",
            "Tem começo e fim, e guarda a posição",
        ],
    ),
    relation(
        POTENTIOMETER,
        Tie::Instead,
        resistor(10e3),
        ["Has a fixed value", "Tem um valor fixo"],
        [
            "Changes value as you turn it",
            "Muda de valor quando você gira",
        ],
    ),
    relation(
        POTENTIOMETER,
        Tie::With,
        LED,
        [
            "Has its brightness set by the knob",
            "Tem o brilho regulado por ele",
        ],
        ["Sets the brightness", "Regula o brilho"],
    ),
    relation(
        Kind::Button,
        Tie::Instead,
        SWITCH,
        [
            "Stays on after you let go",
            "Continua ligada depois que solta",
        ],
        ["Is on only while pressed", "Liga só enquanto está apertado"],
    ),
    relation(
        Kind::Button,
        Tie::Instead,
        Kind::Keypad,
        ["16 keys on 8 pins", "16 teclas em 8 pinos"],
        ["A single key on one pin", "Uma tecla só, num pino"],
    ),
    relation(
        Kind::Relay,
        Tie::Instead,
        SWITCH,
        [
            "A contact you move by hand",
            "Um contato que você move com a mão",
        ],
        [
            "A contact the program moves",
            "Um contato que o programa move",
        ],
    ),
    relation(
        MOTION,
        Tie::With,
        Kind::Relay,
        [
            "Turns a lamp on when someone passes",
            "Acende uma lâmpada quando alguém passa",
        ],
        [
            "Says when to turn the lamp on",
            "Avisa a hora de acender a lâmpada",
        ],
    ),
    relation(
        MOTION,
        Tie::With,
        LIGHT,
        [
            "So a lamp only turns on in the dark",
            "Pra lâmpada só acender no escuro",
        ],
        [
            "So a lamp waits for someone to pass",
            "Pra lâmpada esperar alguém passar",
        ],
    ),
    relation(
        MOTION,
        Tie::Instead,
        DISTANCE,
        ["Also says how far away", "Também diz a que distância"],
        ["Only says that something moved", "Só diz que algo se mexeu"],
    ),
    relation(
        DISTANCE,
        Tie::With,
        Kind::Buzzer,
        [
            "Beeps when something gets close",
            "Apita quando algo chega perto",
        ],
        ["Says when to beep", "Diz a hora de apitar"],
    ),
    relation(
        WARMTH,
        Tie::Instead,
        DHT11,
        ["Also measures humidity", "Também mede umidade"],
        [
            "Only temperature, on an analog pin",
            "Só temperatura, num pino analógico",
        ],
    ),
    relation(
        WARMTH,
        Tie::Instead,
        DHT22,
        [
            "Also humidity, both in tenths",
            "Também umidade, as duas em décimos",
        ],
        [
            "Only temperature, on an analog pin",
            "Só temperatura, num pino analógico",
        ],
    ),
    relation(
        DHT11,
        Tie::Instead,
        DHT22,
        [
            "More precise, and below zero too",
            "Mais preciso, e mede abaixo de zero",
        ],
        [
            "Simpler: whole numbers, 0 to 50 °C",
            "Mais simples: inteiros, de 0 a 50 °C",
        ],
    ),
    relation(
        DHT11,
        Tie::With,
        Kind::Lcd,
        ["Shows the reading", "Mostra a leitura"],
        ["Gives it something to show", "Dá uma leitura pra mostrar"],
    ),
    relation(
        WARMTH,
        Tie::With,
        Kind::Lcd,
        ["Shows the reading", "Mostra a leitura"],
        ["Makes a thermometer with it", "Faz um termômetro com ele"],
    ),
    relation(
        DHT22,
        Tie::With,
        Kind::Oled,
        [
            "Draws the reading as a chart",
            "Desenha a leitura num gráfico",
        ],
        ["Gives it something to draw", "Dá uma leitura pra desenhar"],
    ),
    relation(
        Kind::Lcd,
        Tie::Instead,
        Kind::Oled,
        [
            "Same I²C wires, and it draws too",
            "Mesmos fios I²C, e também desenha",
        ],
        [
            "Same I²C wires, simpler, text only",
            "Mesmos fios I²C, mais simples, só texto",
        ],
    ),
    relation(
        Kind::Lcd,
        Tie::Instead,
        Kind::SevenSegment,
        ["A single digit, without I²C", "Um algarismo só, sem I²C"],
        [
            "Two lines of text on two pins",
            "Duas linhas de texto em dois pinos",
        ],
    ),
    relation(
        Kind::Keypad,
        Tie::With,
        Kind::Lcd,
        ["Shows what is typed", "Mostra o que é digitado"],
        ["Types what it shows", "Digita o que ele mostra"],
    ),
    relation(
        ENCODER,
        Tie::With,
        Kind::Oled,
        [
            "Shows a menu to move through",
            "Mostra um menu pra percorrer",
        ],
        ["Moves through a menu on it", "Percorre um menu na tela"],
    ),
    relation(
        Kind::Buzzer,
        Tie::Instead,
        Kind::PassiveBuzzer,
        [
            "Plays notes, not a single beep",
            "Toca notas, e não um apito só",
        ],
        [
            "Beeps with no tone(), in one pitch",
            "Apita sem tone(), num tom só",
        ],
    ),
    relation(
        LED,
        Tie::Instead,
        Kind::RgbLed,
        ["Any color in a single light", "Qualquer cor numa luz só"],
        ["One color, on one pin", "Uma cor, num pino só"],
    ),
    relation(
        Kind::RgbLed,
        Tie::Instead,
        Kind::Ws2812,
        ["Eight lights on a single pin", "Oito luzes num pino só"],
        ["A single light, on three pins", "Uma luz só, em três pinos"],
    ),
    relation(
        LED,
        Tie::Instead,
        Kind::Diode,
        [
            "Also one way only, without light",
            "Também só num sentido, sem luz",
        ],
        [
            "Also one way only, and lights up",
            "Também só num sentido, e acende",
        ],
    ),
    relation(
        CERAMIC,
        Tie::Instead,
        ELECTROLYTIC,
        [
            "Stores much more, for slow changes",
            "Guarda bem mais, pra variações lentas",
        ],
        ["Smaller, for fast noise", "Menor, pra ruído rápido"],
    ),
    relation(
        CERAMIC,
        Tie::With,
        Kind::ShiftRegister,
        [
            "A chip whose supply it cleans",
            "Um chip com a alimentação limpa por ele",
        ],
        [
            "Next to VCC, cleans its supply",
            "Perto do VCC, limpa a alimentação",
        ],
    ),
    relation(
        Kind::ShiftRegister,
        Tie::With,
        LED,
        ["Lights eight with 3 pins", "Acende oito com 3 pinos"],
        ["Controls eight with 3 pins", "Controla oito com 3 pinos"],
    ),
    relation(
        Kind::ShiftRegister,
        Tie::With,
        Kind::SevenSegment,
        [
            "Lights its bars with 3 pins",
            "Acende as barras com 3 pinos",
        ],
        [
            "Lights the bars with 3 pins",
            "Acende as barras com 3 pinos",
        ],
    ),
];

/// A part that goes with another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Related {
    pub(crate) kind: Kind,
    pub(crate) tie: Tie,
    /// Why, in a few words.
    pub(crate) why: Words,
}

/// Whether two are the same part, whatever each is set to.
pub(crate) fn alike(one: Kind, other: Kind) -> bool {
    std::mem::discriminant(&one) == std::mem::discriminant(&other)
}

/// The parts a kind goes with: what it needs first, then what does its job
/// another way, then what it makes something with.
pub(crate) fn related(kind: Kind) -> Vec<Related> {
    let mut all: Vec<Related> = RELATIONS
        .iter()
        .filter_map(|relation| {
            if alike(relation.one, kind) {
                return Some(Related {
                    kind: relation.other,
                    tie: relation.tie,
                    why: relation.of_other,
                });
            }
            let why = relation.of_one.filter(|_| alike(relation.other, kind))?;
            // What is needed by another does not need it back.
            let tie = match relation.tie {
                Tie::Needs => Tie::With,
                tie => tie,
            };
            Some(Related {
                kind: relation.one,
                tie,
                why,
            })
        })
        .collect();
    all.sort_by_key(|related| related.tie);
    all
}

#[cfg(test)]
mod tests {
    use protobench_project::Project;

    use super::*;
    use crate::{firmware::Written, library};

    /// The first sentence of a text.
    fn first(text: &str) -> &str {
        text.split_once(". ").map_or(text, |(first, _)| first)
    }

    #[test]
    fn every_part_is_told_in_both_languages() {
        for kind in library::kinds() {
            for text in what(kind) {
                assert!(text.ends_with('.') && text.contains(". "), "{text}");
                let long = text.chars().count();
                assert!((60..=230).contains(&long), "{long}: {text}");
            }
            for text in how(kind) {
                assert!(text.ends_with('.'), "{text}");
                let long = text.chars().count();
                assert!((60..=460).contains(&long), "{long}: {text}");
            }
            let facts = facts(kind);
            assert!((3..=6).contains(&facts.len()), "{kind:?}");
            for fact in facts.into_iter().flatten() {
                assert!((2..=30).contains(&fact.chars().count()), "{fact}");
            }
            let [english, portuguese] = what(kind);
            assert!(english != portuguese && about(kind).contains("\n\n"));
        }
    }

    #[test]
    fn no_part_is_told_by_the_name_of_another() {
        // What the parts are called, in both languages.
        let names = [
            "dht11",
            "dht22",
            "hc-sr04",
            "hc-sr501",
            "ws2812",
            "ssd1306",
            "74hc595",
            "potentiometer",
            "potenciômetro",
            "capacitor",
            "diode",
            "diodo",
            "transistor",
            "button",
            "botão",
            "switch",
            "chave",
            "encoder",
            "keypad",
            "teclado",
            "buzzer",
            "servo",
            "relay",
            "relé",
            "motor",
            "lcd",
            "oled",
            "led",
            "resistor",
        ];
        for kind in library::kinds() {
            for text in what(kind) {
                let text = first(text).to_lowercase();
                let split = |c: char| !c.is_alphanumeric() && c != '-';
                for word in text.split(split) {
                    assert!(!names.contains(&word), "{word}: {text}");
                }
            }
        }
    }

    #[test]
    fn every_part_goes_with_another_and_each_says_why() {
        for kind in library::kinds() {
            let all = related(kind);
            assert!(!all.is_empty(), "{kind:?}");
            assert!(all.is_sorted_by_key(|related| related.tie), "{kind:?}");
            for (n, one) in all.iter().enumerate() {
                assert!(!alike(one.kind, kind), "{kind:?} goes with itself");
                let again = all[..n].iter().any(|other| alike(other.kind, one.kind));
                assert!(!again, "{kind:?} has {:?} twice", one.kind);
                for why in one.why {
                    let long = why.chars().count();
                    assert!((4..=46).contains(&long), "{long}: {why}");
                }
                // The part it leads to is one of the list.
                let listed = library::kinds();
                assert!(listed.iter().any(|other| alike(*other, one.kind)));
            }
        }
        // What one needs, the other goes with.
        let of = |kind, other| {
            let all = related(kind);
            all.into_iter().find(|related| alike(related.kind, other))
        };
        assert_eq!(of(LED, resistor(220.0)).unwrap().tie, Tie::Needs);
        assert_eq!(of(resistor(220.0), LED).unwrap().tie, Tie::With);
        assert_eq!(of(DHT11, DHT22).unwrap().tie, Tie::Instead);
        assert_eq!(of(DHT22, DHT11).unwrap().tie, Tie::Instead);
    }

    #[test]
    fn every_part_has_a_short_sketch_and_the_example_it_names_has_the_part() {
        for kind in library::kinds() {
            let practice = practice(kind);
            assert_eq!(Written::of(practice.code), Written::Sketch, "{kind:?}");
            for line in practice.code.lines() {
                assert!(line.chars().count() <= 46, "{line}");
            }
            let says = |line: &&str| !matches!(line.trim(), "" | "}" | "void loop() {}");
            let lines = practice.code.lines().filter(says).count();
            assert!(lines <= 11, "{kind:?}: {lines}");
            let Some(example) = practice.example() else {
                assert_eq!(practice.example, None, "{kind:?}");
                continue;
            };
            let project = Project::read(example.project).unwrap();
            let has = project.parts.iter().any(|part| alike(part.kind, kind));
            assert!(has, "{} has no {kind:?}", example.name[0]);
        }
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn every_sketch_of_the_guide_compiles_and_nothing_is_said_of_it() {
        for kind in library::kinds() {
            let (_, said) =
                crate::firmware::compile(protobench_project::Board::default(), practice(kind).code)
                    .unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            assert_eq!(said, "", "{kind:?}");
        }
    }
}
