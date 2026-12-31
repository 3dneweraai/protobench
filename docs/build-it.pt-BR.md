# Monte seu projeto numa protoboard de verdade

[In English](build-it.md)

Seu projeto funciona na tela. Este guia leva as suas mãos a montar o mesmo na
mesa: um componente ou um fio de cada vez, com o furo de cada perna. É pra quem
nunca fez isso.

## Antes de começar

- **O que precisa.** O carrinho na barra do título, ou a tecla **B**, tem a
  lista: a placa, a protoboard, cada componente com o seu valor, e os fios.
- **O projeto funciona na bancada.** O que se monta é o que está lá, com os
  erros junto. Se a barra do título mostra um aviso, resolva antes.
- **O cabo USB está fora.** Ele só entra no último passo, e até lá nada na mesa
  tem energia.

## Comece

Clique na bancada vazia e depois em **Montar de verdade**, no painel ao lado.
Ou aperte **D**. No celular, fica na barra ou no menu no fim dela.

A bancada fica só com o Arduino, e o painel diz o que fazer com ele. Um Arduino
Nano entra na protoboard: nesse caso você começa pela protoboard, e o Nano é o
passo seguinte. Quando terminar, aperte **Próximo**, ou a tecla **→**.

## Um passo

Cada passo é uma coisa só: um componente ou um fio.

1. **Pegue.** O painel tem a figura e o nome. Um resistor aparece com as cores
   das faixas, pra você não trocar por outro.
2. **Ache os furos.** Eles têm um anel em volta na bancada, com o nome: `c4` é a
   linha c, coluna 4, como está impresso na protoboard. A tecla **T** mostra a
   bancada de cima, onde é mais fácil de achar.
3. **Encaixe.** Quando importa qual perna vai onde, o painel diz: a perna
   comprida do LED é o +. Leia o que tem o sinal de aviso do lado antes de
   empurrar.
4. **Próximo.** O que você encaixou fica na bancada, e aparece a próxima coisa.

**Voltar**, ou **←**, mostra o passo anterior. Você pode fechar e voltar outro
dia: ele continua de onde estava.

A ordem não é por acaso. Os componentes vão primeiro, enquanto tem espaço pros
dedos. Depois os fios de sinal, depois o GND, e por último o 5V.

## Está certo até aqui?

Com a placa no cabo USB deste computador, o Protobench consegue sentir o que
está ligado nos pinos dela. A partir do primeiro fio, o painel tem **Está certo
até aqui?**. Faça o passo que está na tela, ligue o cabo e teste. Ele diz o que
está certo ou qual fio olhar, e marca o lugar na bancada. Tire o cabo antes de
continuar.

Ele só sente o que chega num pino da placa, e diz o que não conseguiu saber. O
resto está em [como ele faz isso](wiring-test.md), em inglês. No navegador,
precisa do Chrome ou do Edge, num computador. Sem placa, os passos são os
mesmos.

## No papel ou no celular

**Página para imprimir**, no painel, no primeiro passo e no fim, faz um arquivo
com todos os passos e as figuras. Imprima, ou mande pro celular e deixe do lado
da protoboard. Não precisa de rede, e dá pra marcar cada passo.

A página pública de um projeto publicado tem os mesmos passos, pra quem achar.

## O último passo

Confira: nenhuma perna encostada em outra, e nada entre o 5V e o GND. Aí ligue o
cabo. Se algo esquentar ou cheirar, tire na hora.

Envie o programa pelo painel da placa de verdade, com a tecla **U**. Ela deve
fazer o que a bancada do lado do painel está fazendo.

Se não fizer, tire o cabo e confira os passos de novo. Quase sempre é um fio ou
uma perna um furo pro lado, um LED ao contrário, ou um trilho trocado pelo
outro.

## O que não é como na tela

- **Um botão num projeto antigo** pode aparecer com duas pernas, uma de cada lado
  do vão. Quase todo botão de verdade tem quatro, e essas duas estariam sempre
  juntas. Nos passos ele fica nas quatro pernas, com os fios em cantos opostos.
- **Um display, um servo ou um teclado fica na mesa**, com um fio pra cada pino.
- **Um transistor** tem as pernas numa ordem que muda com o fabricante. Procure
  a folha de dados do seu.
- **Os trilhos** de uma protoboard têm menos furos que colunas. Os passos dizem
  perto de qual coluna, e qualquer furo daquele trilho serve.

Por que cada passo é assim está em [como os passos são feitos](assembly.md), em
inglês.
