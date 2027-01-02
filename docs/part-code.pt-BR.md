# O código de uma peça

[In English](part-code.md)

Uma peça cujas pernas não fazem mais do que um resistor, um diodo, um transistor
ou um contato fazem não precisa de código: o `part.json` dela diz tudo, por
fórmulas dos ajustes. Código é para o que tem memória ou relógio. É um módulo
WebAssembly, `code.wasm`, na pasta da peça, e esta página é o que ele e a bancada
dizem um ao outro. Em Rust, a crate `protobench-part` do
[protobench-parts](https://github.com/3dneweraai/protobench-parts) diz tudo por
você, e nada do que vem abaixo você precisa saber; qualquer outra linguagem que
faça WebAssembly também serve.

## No `part.json`

```json
"code": {
  "interface": 1,
  "fed": {"by": "VCC", "against": "GND", "volts": 4},
  "hears": [{"level": {"leg": "TRIG", "volts": 2.5}}],
  "passes": true,
  "after": 2e-8,
  "shows": "dots"
}
```

Só `interface` é obrigatório.

- `fed`: as pernas de onde ela tira energia, e o mínimo com que funciona. Sem
  energia, a bancada solta as pernas dela e só chama `pass` e o `wake` que ela
  pediu: um relógio segue com a bateria. A memória dela fica como está, e o que
  esquece sem energia esquece por conta própria, em `fed`. Todas as tensões
  abaixo são contadas a partir da perna `against`. Uma peça que não diz `fed`
  está sempre acordada.
- `hears`: o que merece uma chamada, um ou mais destes:

  | Ouvido | O que diz | O que chama |
  | --- | --- | --- |
  | `level` | Uma perna, `leg`, vai para alto ou baixo, por `volts` ou por uma parte da alimentação, `share`. Um número, acima do qual é alta, ou dois: alta do segundo para cima, e daí até descer ao primeiro. Quantos quiser. | `heard` |
  | `step` | A tensão entre duas pernas, `between`, andou tantos `volts` | `stepped` |
  | `pulses` | Quanto durou cada pulso numa perna, todos de uma vez quando o fio fica baixo por `rests` segundos; `volts` ou `share` como acima | `burst` |
  | `i2c` | Uma conversa no barramento, no endereço que está no `i2c` da peça | `answers`, `called`, `take`, `give`, `released` |
  | `held` | Algo passou a segurar uma perna, `leg`, ou soltou. Uma que nada segura não está em tensão nenhuma, o que o bloco diz como 0. Quantos quiser; todas começam soltas, e são ditas de novo quando a energia chega. | `held` |
  | `leaves` | Uma tensão não está entre as duas que a peça disse por último, onde ela não é nada pra peça: a de uma perna, `leg`; a que há entre duas, `between`; ou a de um `pull`, quanto aquela perna fica abaixo de onde a peça a puxa, que pelos ohms disso é quanto sai por ela. Quem compara é a bancada, e a peça não é chamada, por mais que a tensão ande. Até 8 deles; uma chamada só para tudo o que andou junto. | `wake` |
  | `volts` | A tensão de uma perna mudou, por pouco que seja | `moved` |

  O último é a saída para o que os outros não dizem: com ele uma peça acompanha
  qualquer fio, borda a borda. É caro, ainda mais numa página.

  Quem ela é no barramento está no `i2c` do `part.json`, ao lado de `code`:

  ```json
  "i2c": {"address": "0x68", "sda": "SDA", "scl": "SCL", "adds": {"AD0": 1}}
  ```

  `adds` é para uma peça com pernas que mudam o endereço dela: quanto cada uma
  soma a ele quando está acima da metade da alimentação no começo da conversa, o
  START. Uma que nada segura fica onde o circuito da peça a deixa, então uma
  placa que a puxa para o terra diz isso em `branches`. A bancada faz a soma, e o
  código só é chamado no endereço dele. Até 6 pernas; uma peça é recusada se dois
  jeitos de ligá-las dão o mesmo endereço, ou se um deles dá um endereço fora de
  0x08 a 0x77.
- `passes`: ela faz algo conforme o tempo passa, uma vez por milissegundo. O que
  os ramos dela resistem só muda ali, menos o contato de um chip: um ramo cujo
  `how` é `contact` e que diz `"at_once": true` muda na hora em que qualquer
  chamada disser. Um relé demora milissegundos e não precisa disso.
- `after`: quantos segundos depois de algo mudar as pernas dela mexem, como um
  chip demora do relógio até a saída.
- `hair`: quão pouco, em volts, pode andar aquilo para que uma perna é puxada sem
  que ela saia do lugar, até 0,1; 0 quando não é dito. Cada vez que uma perna
  anda o circuito é resolvido de novo, e uma peça que alimenta outras mexe com
  isso o próprio terra.
- `told_as`: como a peça é chamada numa simulação que ela interrompe, quando não é
  pelo `id`.
- `shows`: o que ela tem para se ver ou ouvir: `characters`, `dots`, `lights`,
  `tone`, `asked`, `knob`, `steps` ou `hours`.
- `size`: quantos `characters` são, ou `dots`, na largura e na altura, como em
  `"size": [20, 4]`. Sem ele são 16 por 2, e 128 por 64. São no máximo 40
  caracteres por linha, 4 linhas e 80 ao todo, e 128 pontos por 64.
- `lights`: quantas são, numa que tem `lights` em `shows`: até 256, e 8 quando
  não é dito. No `drawing.json`, uma tinta com `"shine": {"light": 0}` é acesa
  pela primeira delas. Num `each` isso vale para o primeiro lugar, e em cada
  lugar depois dele é a luz seguinte: uma fileira de 64 é uma forma só. Uma
  `lamp` que é `"of": [0, 64]` joga no que está em volta o que essas dão juntas.
  Cabem 64 lâmpadas numa bancada inteira, então uma peça tem uma ou duas dessas,
  e não uma para cada luz.

## O que ele exporta

`memory`, e `protobench_1`. O número é a versão desta página: um módulo feito
para outra diz isso antes de rodar. O resto pode ficar de fora, menos o que
`code` diz que ele ouve.

| Exportação | Quando é chamada |
| --- | --- |
| `protobench_1() -> i32` | Uma vez, a primeira: onde está o bloco dele |
| `set()` | Em seguida, e cada vez que uma mão muda um ajuste |
| `fed(at: i64, is_fed: i32)` | A energia chegou ou foi embora |
| `heard(at: i64, changed: i64)` | Mudaram pernas de que ele ouve o `level`: uma máscara de quais |
| `stepped(at: i64, volts: f64)` | A tensão de que ele ouve o `step` andou, até esta |
| `held(at: i64, leg: i32, is_held: i32)` | Algo segura uma perna de que ele ouve isso, ou nada segura mais |
| `moved(at: i64, leg: i32)` | Mudou a tensão de uma perna de que ele ouve os `volts` |
| `burst(at: i64, count: i32, rests: i32)` | Tantos pulsos estão onde ele disse; `rests` é 0 quando vieram só porque não cabiam mais |
| `answers(at: i64, reads: i32) -> i32` | Antes de `called`: se ele responde agora no próprio endereço. Para quem chama, 0 é como se ele não estivesse lá, igual a uma memória enquanto grava. Sem ela, ele sempre responde. Só para quem ouve `i2c`. |
| `called(at: i64, reads: i32)` | Alguém chamou o endereço dele no barramento |
| `take(at: i64, byte: i32) -> i32` | Chegou um byte; 0 recusa |
| `give(at: i64) -> i32` | O próximo byte para quem lê |
| `released(at: i64)` | Quem o chamou terminou |
| `wake(at: i64)` | Chegou a hora que ele pediu, ou uma tensão de que ele ouve o `leaves` saiu de onde estava antes dela. O que ele pediu já não vale: ele pede de novo. |
| `pass(span: i64, volts: f64)` | Passou tanto tempo, com tantos volts sobre o primeiro dos ramos dele |

Os tempos são em picossegundos desde que a bancada começou. Ele não importa nada:
um módulo que peça qualquer coisa é recusado. Também é recusado um com função que
roda sozinha, `start`, e um com mais de uma global que muda, que seria uma memória
que não volta no tempo com o resto.

## O bloco

1.952 bytes da memória dele, ou mais, pela última linha desta tabela, onde ele
quiser, num múltiplo de 8. Os números são
little endian. Uma perna e um ramo são ditos pelo lugar deles no `part.json`; uma
máscara tem o bit de cada um, o primeiro no mais baixo.

| Em | O quê | Quem escreve |
| --- | --- | --- |
| 0 | 40 `f64`: a tensão de cada perna | a bancada |
| 320 | 8 `f64`: em quanto está cada um dos `settings` | a bancada |
| 384 | 4 `i32`: qual de cada um dos `choices` foi escolhido, a partir de 0 | a bancada |
| 400 | `u64`: as pernas que estão altas, entre as de que ele ouve o `level` | a bancada |
| 408 | `i64`: quando deve ser acordado, ou abaixo de 0 para nunca. Ele pede de novo a cada vez. | a peça |
| 416 | 3 `f64`: onde está o que gira nela, em graus; a que velocidade gira, de 0 a 1; 1 se a bobina está puxada | a peça |
| 440 | `u64`: as pernas de que ele diz algo novo abaixo. A bancada zera. | os dois |
| 448 | `u64`: os ramos de que ele diz algo novo abaixo. A bancada zera. | os dois |
| 456 | Para cada uma de 40 pernas, 24 bytes: um `i32`, a perna para a qual é puxada, a partir de 1, ou 0 para soltar; em 8 um `f64`, quantos volts acima daquela perna; em 16 um `f64`, por quantos ohms | a peça |
| 1416 | 64 `f64`: quanto cada ramo resiste, em ohms | a peça |
| 1928 | `i32`, onde está o que ela mostra; `u32`, um a mais cada vez que mostra algo novo | a peça |
| 1936 | `i32` e `i32`: onde está um texto e o comprimento dele, para dizer por que não vai adiante. Com qualquer comprimento a simulação para e diz. | a peça |
| 1944 | `i32` e `i32`: onde vão os pulsos de uma rajada, e lugar para quantos. Cada um é um `u64`, em picossegundos. | a peça |
| 1952 | Só em quem ouve `leaves`: para cada um, na ordem deles, 24 bytes de três `f64`. O primeiro é onde a tensão está agora, e quem escreve é a bancada; depois, de onde até onde ela não é nada pra peça, e quem escreve é a peça. Enquanto ela não diz, isso só vale em 0. | os dois |

Uma perna é puxada para outra perna, e não para uma tensão: aonde a alimentação
vai, ela vai, sem ninguém perguntar à peça. Os ohms ficam acima de 0: com
qualquer outra coisa a simulação para.

## O que ela mostra

| `shows` | Bytes |
| --- | --- |
| `characters` | 40 `u32`, um bit para cada um de 80 por 16 pontos; 32 bytes, o caractere de cada lugar; um byte, se a luz de trás está acesa. De outro `size`, cada caractere toma 40 pontos e um byte, e as duas partes acabam em um `u32` inteiro |
| `dots` | 256 `u32`, um bit para cada um de 128 por 64 pontos; um `u32`, o brilho, até 256, ou 0 para apagado. De outro `size` são tantos quantos, e uma linha ainda começa 128 depois da de cima |
| `lights` | Um `u32` para cada uma, `0xRRGGBB`, 8 quando `lights` não diz quantas; três `u32`, quantas vezes foram mostradas, quantos pulsos não eram bit nenhum, e quanto durou o último desses, em nanossegundos |
| `tone` | Três `u64`, quantas vezes a tensão subiu, quando subiu por último e quanto depois da vez anterior; um `u32`, em quantos milivolts |
| `asked` | Três `u32`: quantas vezes respondeu, foi perguntada rápido demais, e cedo demais |
| `knob` | Dois `i64`, onde está em quartos de clique e o clique para onde é girado; um `u64`, há quanto tempo espera |
| `steps` | Um `f64`, quantos passos mandaram um motor dar e ele não deu, menos que zero quando era para voltar; um `u32`, se bobinas dele que se anulam estão ligadas juntas |
| `hours` | Um `f64`, a hora que um relógio marca, em segundos desde 2000, ou abaixo de 0 enquanto está parado; depois os três `u32` de `asked` |

### Dígitos que são lidos

O que está em dígitos de sete barras é lido como um texto só quando o `part.json`
diz qual luz é qual barra, da esquerda para a direita:

```json
"shows": ["text"],
"digits": [[0, 1, 2, 3, 4, 5, 6, null], [8, 9, 10, 11, 12, 13, 14, 15], 32]
```

Um dígito são as luzes dele de A a G e depois o ponto, com `null` no que ele não
tem, e um número sozinho são os dois-pontos. As luzes contam do 0: são as que o
código mostra, ou os ramos que brilham de uma peça sem um código desses. Um
cenário diz `shows: "12:34"`, e o assistente lê o mesmo. As letras que sete
barras desenham são lidas como maiúsculas, e o que não é marca nenhuma é um `?`.

## Até onde ele vai

Um milhão de instruções para cada milissegundo da bancada, dez milhões ao ligar,
1 MiB de memória, 256 KiB de módulo. Um que vá além para a simulação, na mesma
instrução em qualquer computador.
