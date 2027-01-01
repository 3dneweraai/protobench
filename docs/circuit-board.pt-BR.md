# Uma placa sua

*Also in [English](circuit-board.md).*

O que funciona na bancada pode virar uma placa de circuito impresso sem ninguém
desenhar nada. Ela está na barra de cima e na paleta (Ctrl+K), como *Placa de
circuito*. Leva alguns segundos: o Protobench posiciona as peças, traça o cobre
em duas camadas, confere tudo de novo e mostra os dois lados. Um assistente pede
o mesmo com a ferramenta [`board`](tools/board.md).

A placa encaixa em cima de um Arduino Uno de verdade, como um shield. O programa
é o mesmo, e os pinos também.

## O que você salva

Um ZIP só:

| Arquivo | Para que serve |
| --- | --- |
| `<nome>-gerbers.zip` | O que a fábrica quer, do jeito que está: não abra, só envie |
| `front.svg`, `back.svg` | Os dois lados. Impressos no tamanho real, viram um papel para comparar com as suas peças |
| `kicad/` | O projeto do [KiCad](kicad.md), versão 8 ou mais nova, já com a placa, para mudar o que quiser |
| `<nome>-bom-jlcpcb.csv`, `<nome>-bom-pcbway.csv`, `<nome>-placement.csv` | Para quem paga a fábrica para soldar. Fora isso, toda peça é soldada à mão |
| `READ-ME.txt`, `LEIA-ME.txt` | O que fazer com tudo isso |

## Antes de pedir

1. **Compare suas peças com o `front.svg`.** Módulos do mesmo nome vêm com os
   pinos em outra ordem, e o mesmo vale para alguns buzzers e potenciômetros. É
   esse o erro que custa uma placa.
   Abra as quatro pernas de um LED RGB: os furos delas ficam a 2,2 mm um do
   outro, para haver cobre suficiente em volta de cada um.
2. *Onde pedir* abre uma página nossa com algumas fábricas. Ela não envia nada a
   elas: você leva o arquivo, e elas dizem o preço. Escolha duas camadas, 1,6 mm
   e cobre de 1 oz, que é o que já vem escolhido na maioria.
3. Confira o desenho que a fábrica faz do arquivo antes de pagar.

Uma placa de até 100 × 100 mm entra no serviço mais barato da maioria das
fábricas. O Protobench fica nesse tamanho quando dá, e avisa quando não dá. Ele
não diz preço: isso é de cada fábrica, e o frete e os impostos costumam custar
mais que a placa.

## Quando falta uma ligação

Um circuito pode ter mais do que cabe. Nesse caso o Protobench diz quais
ligações faltam, de qual pino a qual pino, e **não dá nenhum arquivo para a
fábrica**. O que ele dá é o projeto do KiCad com as peças no lugar e o resto do
cobre desenhado, para terminar à mão.

## Motores, relés e o que mais puxa corrente

- **Uma fonte só para eles.** Um Uno não alimenta um motor por muito tempo. Uma
  placa com motor, servo, relé ou fita de LED tem um borne, `J1`, para uma fonte
  de 5 V, e um jumper, `JP1`. Com o jumper no lugar, o Uno alimenta tudo, como na
  bancada. Para usar o borne, tire o jumper antes: **nunca os dois ao mesmo
  tempo**.
- **Cerca de 2 A no máximo.** As trilhas deles têm 0,8 mm de largura. Mais que
  isso pede trilhas mais largas, no KiCad.
- **Nunca a tensão da rede elétrica.** Os contatos do relé ficam perto demais do
  resto da placa para isso. Nenhuma tomada e nenhuma lâmpada da casa pode ser
  ligada a esta placa.

## O que ela ainda não faz

- Uma placa com um chip próprio no lugar do Arduino.
- Uma placa para um projeto com Arduino Nano ou com um Mega. Esta fica em cima de um Uno.
- Peças soldadas na superfície ou pela fábrica: todas atravessam a placa.
- Um plano de cobre para o terra e o que sinais rápidos ou rádio pedem.
- Um tamanho, um formato ou um lugar para uma peça que você escolha: isso se faz
  no KiCad.

## Como se sabe que está certa

- Um código traça o cobre e outro, que não compartilha nada com ele, confere:
  descobre só pelas formas o que encosta em quê e o que está perto demais.
- Na [CI](ci.md), o KiCad 9 abre a placa de cada exemplo. A verificação de regras
  dele não pode achar nada, nem um aviso, nenhuma ligação faltando e nada que
  não esteja no esquema.
- O KiCad também gera os arquivos de cada placa, e um terceiro programa faz
  imagens dos arquivos dele e dos nossos: elas têm de ser iguais.

**Ainda não pedimos nem soldamos nenhuma placa feita assim.** O que se sabe é o
que os programas acima dizem.

As regras, em milímetros: cobre a 0,2 de outro cobre e a 0,5 da borda, trilhas de
0,3, furos de 0,4 ou mais com 0,2 de cobre em volta e 0,45 entre furos. As
fábricas comuns aceitam menos que isso sem cobrar a mais.

O código está em `crates/pcb`.
