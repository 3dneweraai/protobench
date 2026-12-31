# O analisador lógico

[In English](analyzer.md)

![Duas linhas de I²C, com o que foi dito nelas embaixo de cada pulso](analyzer.pt-BR.webp)

Ele grava pontos do circuito: pinos, pernas e furos, até 16 de uma vez. Isto é
uma simulação, então não existe taxa de amostragem: cada mudança fica guardada,
no picossegundo em que aconteceu, e nenhum glitch é curto demais para escapar.

Ele espera pelo que você pedir: uma borda, vários níveis ao mesmo tempo, um
pulso mais estreito ou mais largo que um tempo, ou algo dito num barramento. E
lê o que é dito:

| Protocolo | O que aparece |
| --- | --- |
| UART | o texto, ou os bytes. Sem a velocidade, ele a descobre pelo pulso mais curto |
| I²C | o endereço com o nome da peça que está nele, os bytes, e cada ACK e NAK |
| SPI | os bytes nos dois sentidos, nos quatro modos, por qualquer ponta |
| 1-Wire | o reset, a presença e os bytes, com o nome dos comandos |
| DHT11 e DHT22 | a umidade e a temperatura |
| WS2812 | a cor de cada luz |
| PWM | a frequência e quanto do tempo fica em alto |
| Servo | o ângulo que o pulso pede |

Um frame com defeito diz qual é o defeito: um endereço em que nenhuma peça deu
ACK, a falta do stop bit, uma soma de verificação que não bate.

## Na janela

Ele abre com a tecla C, ou pelo botão dele no alto do osciloscópio, e já começa
a gravar os pinos em uso. Se há peças nos pinos do I²C, esse barramento é lido
desde o início.

- **Pontos** diz o que é gravado, e **Ler como**, de que jeito é lido: qual
  linha é qual, a velocidade, o modo.
- **Gatilho** prende a imagem quando algo acontece: uma borda, níveis, um pulso
  ou um frame.
- A roda do mouse, ou dois dedos, mudam quanto tempo cabe na tela, de um
  nanossegundo a minutos. Arrastar desliza a imagem.
- **Cursores** medem entre dois instantes e grudam nas bordas: o tempo de um ao
  outro e, em cada linha, quantas bordas, com que frequência e por quanto tempo
  em alto.
- Embaixo das linhas está tudo o que foi dito, para procurar e copiar. Um clique
  numa linha da lista mostra onde foi.
- **Salvar** escreve um arquivo VCD ou CSV, de tudo ou só do que está entre os
  cursores.

Fechado, ele continua gravando, para você apertar os botões da bancada nesse
meio-tempo, e avisa quando chega o que ele esperava.

### Experimente

1. Abra o exemplo *Termômetro* e aperte C. O que a placa escreve no display
   aparece embaixo das duas linhas, e na lista.
2. Em **Gatilho**, escolha **Frame**, depois **Endereço**, e deixe `0x27`, que é
   o display. O programa só escreve quando a temperatura muda, então nada chega
   ainda.
3. Feche e aperte **Recomeçar**. A janela avisa que pegou I²C 0x27, em 51.2 ms: a
   primeira coisa que o programa diz.
4. Abra de novo. A imagem está presa ali, com o que veio antes e depois.

## Com um assistente

Ele pede o mesmo pela ferramenta `capture`: [a página em inglês](analyzer.md#capture)
diz tudo o que ela aceita.
