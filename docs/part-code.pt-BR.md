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
  | `i2c` | Uma conversa no barramento, no endereço que está no `i2c` da peça | `called`, `take`, `give`, `released` |
  | `spi` | As palavras num barramento SPI, pelas pernas que estão no `spi` da peça; `volts` ou `share` como acima | `selected`, `swap`, `deselected` |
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
  As pernas de uma peça num barramento SPI são o `spi` do `part.json`, ao lado de
  `code`:

  ```json
  "spi": {"sck": "SCK", "mosi": "SDI", "miso": "SDO", "cs": "CS"}
  ```

  Uma que só ouve não tem `miso`, uma que só fala não tem `mosi`, e com uma sem
  `cs` se fala enquanto ela tiver energia. O ouvido,
  `{"spi": {"bits": 8, "volts": [0.8, 2], "gives": 3.3}}`, diz quantos `bits`
  fazem uma palavra, de 1 a 16, e 8 quando não diz; e em quantos volts ela manda
  um 1: a alimentação dela, quando não diz. Com `bits` em 1 a peça diz cada bit
  que manda sabendo tudo o que veio antes dele, como faz um conversor que ouve o
  que medir na mesma palavra em que responde; e é chamada tantas vezes mais.

  A bancada pega um bit quando o relógio sobe e manda o seguinte quando ele
  desce, o mais alto primeiro, que são os modos 0 e 3 do SPI. Os modos 1 e 2 ela
  não ouve. O que a peça manda muda `after` segundos depois do relógio, então uma
  que recebe um relógio mais rápido do que consegue responder é lida errado, como
  uma de verdade. A bancada segura `miso` enquanto a peça está selecionada e solta
  depois; o código não mexe nessa perna. As pernas que ela ouve não precisam de
  `level`, e um é recusado; outra perna, como a que separa um comando do que vai
  com ele, é um `level` como qualquer outro, dito antes da palavra que vai com ele.
- `passes`: ela faz algo conforme o tempo passa, uma vez por milissegundo. O que
  os ramos dela resistem só muda ali.
- `after`: quantos segundos depois de algo mudar as pernas dela mexem, como um
  chip demora do relógio até a saída.
- `hair`: quão pouco, em volts, pode andar aquilo para que uma perna é puxada sem
  que ela saia do lugar, até 0,1; 0 quando não é dito. Cada vez que uma perna
  anda o circuito é resolvido de novo, e uma peça que alimenta outras mexe com
  isso o próprio terra.
- `told_as`: como a peça é chamada numa simulação que ela interrompe, quando não é
  pelo `id`.
- `shows`: o que ela tem para se ver ou ouvir: `characters`, `dots`, `lights`,
  `tone`, `asked`, `knob`, `steps` ou `hours`, ou uma tela colorida, como
  `{"picture": {"across": 128, "down": 160}}`, com até 320 pontos de lado.
- `slot`: `true` para uma com encaixe de cartão de memória, que a bancada guarda:
  "O cartão no encaixe", mais adiante.

Uma peça com muitas teclas, como um controle remoto, diz quais são no `keys` do
`part.json`, ao lado de `code`:

```json
"keys": {"names": ["1", "2", "3", "OK", "VOL+", "CH-"], "across": 3}
```

São o que está impresso em cada uma, fileira por fileira, e quantas há numa
fileira. Uma mão, um cenário e o assistente apertam uma tecla pelo nome, e o
código a ouve em `pressed`, que então precisa exportar: sempre apertada e depois
solta, por mais curto que seja o toque. Por quanto tempo um toque vale é a peça
que diz. Até 64 teclas, cada nome com até 6 letras e sem espaço, e todos
diferentes, sendo `a` e `A` o mesmo. O desenho tem um `pressed` com `key` para
cada uma, na mesma ordem, ou nenhum: aí elas são apertadas no inspetor. Um
desenho com só algumas é recusado, com quantas há de cada. Nenhum ramo de uma
peça assim é um `contact`: para uma membrana cujas teclas fecham contatos, `keys`
é uma linha com uma letra para cada ramo, e nenhum código as ouve.

## O que ele exporta

`memory`, e `protobench_1`. O número é a versão desta página: um módulo feito
para outra diz isso antes de rodar. O resto pode ficar de fora, menos o que
`code` diz que ele ouve.

| Exportação | Quando é chamada |
| --- | --- |
| `protobench_1() -> i32` | Uma vez, a primeira: onde está o bloco dele |
| `slot() -> i32` | Uma vez, logo depois, quando `code` tem um `slot`: onde ele está na memória dela |
| `set()` | Em seguida, e cada vez que uma mão muda um ajuste |
| `fed(at: i64, is_fed: i32)` | A energia chegou ou foi embora |
| `heard(at: i64, changed: i64)` | Mudaram pernas de que ele ouve o `level`: uma máscara de quais |
| `stepped(at: i64, volts: f64)` | A tensão de que ele ouve o `step` andou, até esta |
| `held(at: i64, leg: i32, is_held: i32)` | Algo segura uma perna de que ele ouve isso, ou nada segura mais |
| `moved(at: i64, leg: i32)` | Mudou a tensão de uma perna de que ele ouve os `volts` |
| `burst(at: i64, count: i32, rests: i32)` | Tantos pulsos estão onde ele disse; `rests` é 0 quando vieram só porque não cabiam mais |
| `called(at: i64, reads: i32)` | Alguém chamou o endereço dele no barramento |
| `take(at: i64, byte: i32) -> i32` | Chegou um byte; 0 recusa |
| `give(at: i64) -> i32` | O próximo byte para quem lê |
| `released(at: i64)` | Quem o chamou terminou |
| `selected(at: i64) -> i32` | O `cs` dela desceu: a primeira palavra que ela manda. Sem isto, manda uns. |
| `swap(at: i64, word: i32) -> i32` | Veio uma palavra: a próxima que ela manda |
| `deselected(at: i64)` | O `cs` dela subiu. Uma palavra cortada no meio é esquecida. |
| `pressed(at: i64, key: i32, is_down: i32)` | Uma mão aperta uma das teclas dela, `keys`, ou solta; dita pelo lugar que tem entre elas, a partir do 0 |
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
| `characters` | 40 `u32`, um bit para cada um de 80 por 16 pontos; 32 bytes, o caractere de cada lugar; um byte, se a luz de trás está acesa |
| `dots` | 256 `u32`, um bit para cada um de 128 por 64 pontos; um `u32`, o brilho, até 256, ou 0 para apagado |
| `picture` | Um `u32`, o brilho da luz de trás, até 256; outro, como ela é mostrada; depois um `u16` para cada ponto |
| `lights` | 8 `u32`, `0xRRGGBB`; três `u32`, quantas vezes foram mostradas, quantos pulsos não eram bit nenhum, e quanto durou o último desses, em nanossegundos |
| `tone` | Três `u64`, quantas vezes a tensão subiu, quando subiu por último e quanto depois da vez anterior; um `u32`, em quantos milivolts |
| `asked` | Três `u32`: quantas vezes respondeu, foi perguntada rápido demais, e cedo demais |
| `knob` | Dois `i64`, onde está em quartos de clique e o clique para onde é girado; um `u64`, há quanto tempo espera |
| `steps` | Um `f64`, quantos passos mandaram um motor dar e ele não deu, menos que zero quando era para voltar; um `u32`, se bobinas dele que se anulam estão ligadas juntas |
| `hours` | Um `f64`, a hora que um relógio marca, em segundos desde 2000, ou abaixo de 0 enquanto está parado; depois os três `u32` de `asked` |

Os pontos de uma `picture` vão linha por linha a partir do alto à esquerda, como a
tela é vista: cinco bits de vermelho, seis de verde e cinco de azul. Como ela é
mostrada é uma soma de bits: 1 para os pontos aparecerem, sem o que a tela fica
toda branca; 2 para o oposto de cada cor; 4 para vermelho e azul trocados; 8
para tudo ou nada de cada uma das três. Ela é lida quando alguém olha, e não quando o código diz que mostra algo novo: depois de
dizer isso a primeira vez, ele só mantém a memória certa, e um byte que chega não
custa cópia nenhuma.

## O cartão no encaixe

Um cartão tem 32 MB, o que não cabe em peça nenhuma: a bancada o guarda, e a peça
pede um bloco de 512 bytes por vez. O `slot` dela são 528 bytes, nesta ordem:

| Bytes | O que há ali |
| --- | --- |
| `u32` | Quantas vezes o cartão foi tirado e posto, que a bancada escreve antes de cada chamada: com um número ímpar não há cartão |
| `u32` | O que a peça pede: 1 para ler um bloco, 2 para escrever um, 3 para encher alguns de zeros |
| `u32` | Qual bloco, de 0 a 65.535 |
| `u32` | No 3, o último deles |
| 512 | Os bytes do bloco que foi lido, ou que vai ser escrito |

Ela pede uma coisa em cada chamada, feita quando a chamada termina: o que foi lido
está lá na seguinte. Um bloco depois do último para a simulação. Quanto tempo um
cartão demora é a peça que diz.

O cartão vem formatado como um computador formata, em FAT16, e os arquivos nele são
do projeto, no `card` da peça:

```json
{"id": "SD1", "kind": "sd_card", "legs": ["..."], "card": {"LOGS/DAY1.TXT": "21.5\n"}}
```

Um nome tem até oito letras, um ponto e até mais três, que é o que a biblioteca
`SD` do Arduino conhece. O que o programa escreve é da simulação: volta no tempo com
ela, e some quando a placa é ligada de novo.

## Até onde ele vai

Um milhão de instruções para cada milissegundo da bancada, dez milhões ao ligar,
1 MiB de memória, 256 KiB de módulo. Um que vá além para a simulação, na mesma
instrução em qualquer computador.
