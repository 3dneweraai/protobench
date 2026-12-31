# O espectro, e o que um filtro faz

[In English](spectrum.md)

![O diagrama de Bode de um filtro, com o corte marcado em 1,6 Hz](spectrum.pt-BR.webp)

## Na janela

**Espectro** abre com a tecla Q, ou pelo botão dele no alto do osciloscópio. Ele
escuta um ponto, ou uma curva do plotter, e desenha quanto há ali de cada
frequência, com a fundamental e as harmônicas marcadas e listadas. Uma curva do
plotter não tem um tempo próprio: ela é contada em quantas linhas leva para se
repetir.

**Diagrama de Bode**, ao lado, mede um filtro. Ele já começa no resistor e no
capacitor que estão na bancada, e as duas pontas podem ser outras. **Medir**
desenha o ganho e, embaixo, a fase, com o corte marcado. A bancada continua
andando enquanto isso: o que é medido é outra, igual a ela.

Um sinal precisa se repetir cinco vezes no tempo escutado para a fundamental
aparecer. Para um sinal lento, escolha um tempo maior.

### Experimente

1. Abra o exemplo *Filtro* e aperte Q. O pino D9 liga e desliga mil vezes por
   segundo: a fundamental é 1 kHz, e as harmônicas são as de um pulso estreito.
2. Escolha **Diagrama de Bode**, de 0.1 Hz a 1 kHz, e **Medir**. Com 10 kΩ e
   10 µF, o corte fica em 1,6 Hz, onde o que sai está 45° atrasado. O 1 kHz do
   pino está muito à direita disso, mais de 50 dB abaixo: é por isso que a
   tensão no capacitor é estável.

Não há indutor entre as peças, então os filtros que dá para medir são de
resistores e capacitores.

## Com um assistente

Ele pede o mesmo pelas ferramentas `spectrum` e `sweep`:
[a página em inglês](spectrum.md#spectrum) diz tudo o que elas aceitam.
