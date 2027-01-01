# A placa de um projeto

Um projeto está em um Arduino Uno, em um Arduino Nano ou em um Arduino Mega 2560. O
Uno e o Nano têm o mesmo chip, um ATmega328P a 16 MHz, então um programa faz a mesma
coisa em qualquer um dos dois. O Mega tem um maior, um ATmega2560 nos mesmos 16 MHz.

| | Uno | Nano | Mega |
| --- | --- | --- | --- |
| Onde fica | ao lado da protoboard | em pé nela, por cima do vão | ao lado da protoboard |
| Pinos | D0 a D13, A0 a A5 | os mesmos, com A6 e A7 | D0 a D53, A0 a A15 |
| Com PWM | 3, 5, 6, 9, 10, 11 | os mesmos | 2 a 13, 44, 45, 46 |
| I²C: SDA e SCL | A4 e A5 | A4 e A5 | 20 e 21 |
| SPI: SCK, MOSI, MISO, SS | 13, 11, 12, 10 | 13, 11, 12, 10 | 52, 51, 50, 53 |
| Portas seriais | 1 | 1 | 4 |
| Espaço pro programa | 32256 bytes | 30720 bytes | 253952 bytes |
| Memória | 2048 bytes | 2048 bytes | 8192 bytes |
| Espaço pros componentes | a protoboard inteira | colunas 17 a 30, e os furos ao lado dela | a protoboard inteira |

## Escolher a placa

- **Um projeto novo**: o menu de exemplos tem um projeto vazio pra cada placa.
- **O que está aberto**: clique na placa e depois em **Trocar a placa**, ou procure
  *Trocar a placa* com Ctrl+K. O painel mostra como o circuito ficaria na outra antes
  de mudar qualquer coisa, e desfazer traz de volta.
- **Um assistente**: o [`build`](tools/build.md) aceita `"board": "nano"` ou
  `"board": "mega"`.

Um projeto de antes abre em um Uno, e o arquivo dele não muda por isso.

## O que acontece com um circuito que troca de placa

O que está ligado a cada pino continua ligado ao pino de mesmo nome. Os componentes
são colocados de novo e os fios refeitos, porque os furos são outros. Nomes, cores e
anotações ficam. Um circuito que não cabe, ou que usa um pino que a outra placa não
tem, fica onde estava, e o painel diz por quê.

Entre um Uno ou um Nano e um Mega o chip também muda, e com ele:

- **O programa é compilado de novo**, a partir do código, pro outro chip. O circuito e
  o programa vão juntos, em um passo só, que o desfazer traz de volta. Quando o
  programa não compila pro outro chip, ou veio sem o código, o circuito fica onde
  estava.
- **Um display ou um relógio no I²C vai junto**, do A4 e do A5 pro 20 e pro 21, ou de
  volta. Se já há algo nesses pinos, ele fica, e o verificador diz pra onde levar.
- **O que está no SPI fica onde está**, porque esses pinos costumam servir pra outras
  coisas. Um sketch com a biblioteca `SPI` precisa dos fios levados pro 50 ao 53.

Um sketch que diz `digitalWrite(13, HIGH)` é o mesmo nas três. Um programa em C puro
que chama as portas do chip pelo nome, como `PORTB`, compila pro Mega e mexe em outros
pinos: o pino 13 é o `PB5` no Uno e o `PB7` no Mega. O programa avisa quando o seu faz
isso.

## Os 3,3 V de uma placa

Cada uma das três tem um pino 3V3, pra peça que o 5 V queimaria. Ele dá até 50 mA pra
tudo o que está nele junto, que é o que a Arduino diz de cada placa. Se pedirem mais do
que isso, você fica sabendo, e também se ele for ligado no GND ou no 5V.

## Um Nano na protoboard

Ele cobre as linhas c a g das colunas 1 a 16, com o conector USB à esquerda. Cada
pino entra em um furo, então o resto daquela metade da coluna é o pino: um fio ou a
perna de um componente nela está ligado ao pino. Na frente sobram as linhas a e b, e
atrás, as linhas h, i e j. Nada pode ficar debaixo da placa, e as colunas dos pinos
que não fazem nada aqui (AREF, RST e VIN) ficam livres.

O A6 e o A7 de um Nano só medem: `analogRead` funciona neles, e `digitalRead`,
`digitalWrite` e `pinMode` não, aqui como em um de verdade.

Um fio que você arrasta até um pino do Nano termina no furo livre mais próximo da
coluna dele, como seria na mesa.

## Em uma placa de verdade

[Enviar pra uma placa](real-board.md) funciona com as três. O programa é compilado
pra placa em que o projeto está.

## O que ainda não há aqui

- Os botões e as luzes do Nano e do Mega, fora a do D13.
- O A6 e o A7 de um Nano no [teste da montagem](wiring-test.md) de um de verdade: ele
  não sente o que está neles.
- O teste da montagem de um Mega de verdade. [Comparar com o
  simulado](real-and-simulated.md) olha o que o programa imprime, e não os pinos.
