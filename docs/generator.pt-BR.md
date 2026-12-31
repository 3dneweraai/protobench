# Geradores

[In English](generator.md)

![Uma onda quadrada no D5, com a frequência e quanto do tempo fica em alto](generator.pt-BR.webp)

Um gerador põe um sinal num pino, numa perna ou num furo, sem programa para
isso: uma onda quadrada, um trem de pulsos, uma senoide, uma rampa, uma tabela
de tempos e tensões, ou uma mensagem como a mandaria uma porta serial, um mestre
de I²C ou um mestre de SPI.

Ele faz parte do circuito, como todo o resto. Dá até 5 V através de 50 Ω, ou da
resistência que você disser. Num pino que o programa também aciona, os dois
brigam: a corrente é calculada, e a lista de problemas avisa.

Os geradores ficam no arquivo do projeto, em `generators`, e são da mesa, não do
circuito: nenhuma lista de compras ou esquemático os mostra. Um Protobench
anterior a eles não abre um projeto que tenha um.

## Na janela

Eles abrem com a tecla G, ou pelo botão no alto do osciloscópio, que fica aceso
enquanto houver um ligado. Um gerador novo pergunta primeiro aonde vai: um
clique num ponto o põe ali.

Cada um tem a sua onda, escolhida pelo nome, e o que dá para ajustar nela,
escrito como a gente escreve: `2k`, `1,5 kHz`, `20 us`. O que você muda toca na
hora, com tudo andando. **Desenhada** é uma onda feita à mão: arraste sobre a
imagem para desenhar.

**Ligado** e **Desligado** ficam ao lado de cada um. Ctrl+K e "gerador" acham
também a ação que desliga todos de uma vez. Tudo isso pode ser desfeito.

### Experimente

1. Aperte G, depois **Gerador novo**, e escolha o ponto D5.
2. Escreva `2k` em **Frequência** e `25` em **Tempo em alto**.
3. Ponha o osciloscópio no D5: ele lê 2 kHz, em alto por um quarto do tempo.
4. Escolha **Desenhada** e arraste sobre a imagem. O que você desenha é o que
   está no pino, dez milissegundos, de novo e de novo.

## Com um assistente

Ele pede o mesmo pela ferramenta `drive`: [a página em inglês](generator.md#drive)
diz tudo o que ela aceita.
