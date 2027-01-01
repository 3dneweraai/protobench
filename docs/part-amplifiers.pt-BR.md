# Amplificadores, reguladores e o que responde em volts

[In English](part-amplifiers.md)

A saída de um amplificador vai aonde as duas entradas dizem, e as entradas
costumam estar onde essa saída as põe. Por isso ela não é calculada depois do
circuito: faz parte dele, e é resolvida com o resto. A peça diz isso em dados, sem
código. É mais uma coisa que um ramo do `part.json` pode ser, ao lado das de
[Peças como pacotes](part-packages.pt-BR.md).

## Uma perna guiada

```json
"branches": [
  {"between": ["VCC", "GND"], "how": "supply", "ohms": 5000},
  {"between": ["VCC", "OUT"], "how": "pushes", "drop": 1.5, "amperes": 0.04,
   "steered": {"from": "GND", "of": ["+", "-"], "gain": 1e5, "hertz": 1e6, "slew": 5e5, "ohms": 50}},
  {"between": ["OUT", "GND"], "how": "pushes", "drop": 0.005, "amperes": 0.02}
]
```

A perna mira `gain * (volts + mais - menos)` acima de `from`. O que ela dá é quanto
ainda falta para chegar lá, dividido por `ohms`.

| Em `steered` | O que é |
| --- | --- |
| `from` | De onde se conta a mira: o terra, ou a perna que um par de resistores define, como num LM317 |
| `of` | A entrada que a leva para cima e a que a leva para baixo. Sem isso, ela mira `volts` |
| `volts` | O que se soma ao que há entre essas duas, e uma fórmula dos ajustes: os 3,3 V de um regulador, ou `"0.01 * celsius"` |
| `gain` | Quantas vezes, 1 se não for dito |
| `hertz` | Onde esse ganho já caiu para um. Sem isso, ela chega na hora |
| `slew` | O mais rápido que ela anda, em volts por segundo. Só existe com `hertz` |
| `ohms` | O que ela tem em série, por dentro |
| `leg` | Qual ponta do ramo ela é, quando nenhuma das duas, ou as duas, têm `"pushes": true` |

| No ramo | O que é |
| --- | --- |
| `drop` | Até que distância ela chega do que alimenta aquele lado, em volts: o que ela gasta para funcionar, ou a queda mínima de um regulador |
| `amperes` | O máximo que ela dá ou recebe ali. Passando disso, ela não segura mais a tensão |

- **O que ela dá sai da alimentação**, e o que ela recebe vai para o terra: a
  corrente de uma bateria é a soma do que ela alimenta.
- **Dois lados são dois ramos**, primeiro o que ela dá. O segundo só diz `drop` e
  `amperes`. Uma saída que só recebe, como a de um LM393 ou de um TL431, tem só o
  ramo do terra, com o próprio `steered`. Um regulador tem só o que vem da entrada.
- **Com menos do que as duas quedas juntas ela não faz nada**, como sem energia.
- **Uma perna que outra coisa segura além de onde ela chega é solta**: ela não puxa
  de volta o que um resistor para uma tensão maior levou para cima.
- Uma saída que só recebe e precisa de energia é dita com os dois ramos, e
  `"amperes": 0` no primeiro.

## O que há por dentro

Alguns chips têm resistores, comparadores ou uma memória que não chegam a perna
nenhuma.

```json
"inside": {
  "points": ["third", "set"],
  "branches": [
    {"between": ["CTRL", "third"], "how": "resists", "ohms": 5000},
    {"between": ["third", "GND"], "how": "resists", "ohms": 5000},
    {"between": ["VCC", "set"], "how": "pushes", "amperes": 1e-4,
     "steered": {"from": "GND", "of": ["third", "TRIG"], "gain": 1e5, "ohms": 1000}},
    {"between": ["set", "GND"], "how": "pushes", "amperes": 1e-4}
  ]
}
```

Um ponto é chamado pelo nome, como uma perna, em qualquer ramo e no
[código](part-code.pt-BR.md), que os numera depois das pernas. Entre eles pode haver
`resists`, `metal`, `holds`, `diode`, `channel` ou uma perna guiada. Nada que a mão,
o olho ou a alimentação alcança fica por dentro: o verificador, o esquema e a
montagem nunca veem isso. Uma peça tem até 16 pontos, e 40 com as pernas.

## O que está certo, e o que falta

Seguro por testes contra o que está no papel (`crates/core/tests/steered.rs`): o
ganho de seguidores, inversores e amplificadores de instrumentação; os extremos da
saída; a velocidade máxima e a banda, que para um ganho de 11 é a décima primeira
parte de `hertz`; os limiares de um disparador Schmitt; o período de um oscilador;
a rampa de um integrador; a queda mínima e o limite de corrente de um regulador.

Ela tem um polo só, e o mesmo ganho seja qual for a saída. Não tem ruído, nem desvio
além do que se puser em `volts`, e as entradas não recebem nada: um resistor entre
elas, ou para o terra, diz o que recebem.

## Calor

`"limits": {"watts": 1.5}` é o máximo que a peça transforma em calor o tempo todo,
do jeito que fica na protoboard: sem dissipador. É o que todos os ramos dela
recebem juntos, os de dentro também, ao longo de mais ou menos meio segundo: o que
enche um capacitor não conta, e o que continua conta. Além disso a bancada diz que
ela está quente demais, e o que fazer. Nada queima e nada se desliga: um regulador
de verdade se desliga.
