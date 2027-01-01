# A placa de um projeto

Um projeto está em um Arduino Uno ou em um Arduino Nano. As duas placas têm o mesmo
chip, um ATmega328P a 16 MHz, então um sketch faz a mesma coisa em qualquer uma. O
que muda é onde a placa fica.

| | Uno | Nano |
| --- | --- | --- |
| Onde fica | ao lado da protoboard | em pé nela, por cima do vão |
| Pinos | D0 a D13, A0 a A5, 5V, GND | os mesmos, com A6, A7 e 3V3 |
| Espaço pro sketch | 32256 bytes | 30720 bytes |
| Espaço pros componentes | a protoboard inteira | colunas 17 a 30, e os furos ao lado dela |

## Escolher a placa

- **Um projeto novo**: o menu de exemplos tem um projeto vazio pra cada placa.
- **O que está aberto**: clique na placa e depois em **Trocar a placa**, ou procure
  *Trocar a placa* com Ctrl+K. O painel mostra como o circuito ficaria na outra antes
  de mudar qualquer coisa, e desfazer traz de volta.
- **Um assistente**: o [`build`](tools/build.md) aceita `"board": "nano"`.

Um projeto de antes abre em um Uno, e o arquivo dele não muda por isso.

## O que acontece com um circuito que troca de placa

O que está ligado a cada pino continua ligado ao pino de mesmo nome. Os componentes
são colocados de novo e os fios refeitos, porque os furos são outros. Nomes, cores,
anotações e o programa ficam. Um circuito que não cabe, ou que usa um pino que a
outra placa não tem, fica onde estava, e o painel diz por quê.

## Um Nano na protoboard

Ele cobre as linhas c a g das colunas 1 a 16, com o conector USB à esquerda. Cada
pino entra em um furo, então o resto daquela metade da coluna é o pino: um fio ou a
perna de um componente nela está ligado ao pino. Na frente sobram as linhas a e b, e
atrás, as linhas h, i e j. Nada pode ficar debaixo da placa, e as colunas dos pinos
que não fazem nada aqui (AREF, RST e VIN) ficam livres.

A6 e A7 só medem: `analogRead` funciona neles, e `digitalRead`, `digitalWrite` e
`pinMode` não, aqui como em um de verdade.

Um fio que você arrasta até um pino do Nano termina no furo livre mais próximo da
coluna dele, como seria na mesa.

## Em uma placa de verdade

[Enviar pra uma placa](real-board.md) funciona com as duas. O programa é compilado
pra placa em que o projeto está.

## O que o Nano ainda não tem aqui

- Os botões e as luzes da placa, fora a do D13.
- A6 e A7 no [teste da montagem](wiring-test.md) de um de verdade: ele não sente o que
  está neles.
