# Peças como pacotes

[In English](part-packages.md)

Uma peça é uma pasta que diz tudo sobre ela, e uma biblioteca é um repositório
dessas pastas. O Protobench vem com uma, `3dneweraai/protobench-parts`, e abre
qualquer outra pelo nome do repositório. Aqui está como isso foi desenhado, e por
quê.

**Está sendo construído, e nem tudo está no programa ainda.** [A ordem](#a-ordem) diz o
que vem primeiro, e [em que pé está](#em-que-pé-está), o que já está no lugar.

## O que um pacote tem de dizer

Tudo o que o programa sabe hoje sobre uma peça. Um fato que o formato não
consegue dizer é defeito do formato, e é o formato que muda.

| Fato | Onde é dito |
| --- | --- |
| Nome, nome curto, nome num fio, em inglês e português; com valor ou cor no meio | `guide.json`, `name`, `short` e `tag` |
| O que é, como funciona, seus números, o que a mão pode fazer; do que precisa, com o que combina ou o que substitui | `guide.json` |
| Palavras que a encontram, e o grupo em que fica | `guide.json`, `search` e `shelf` |
| Como se chama numa loja, por valor; pacotes; em que termina o cabo dela; como se reconhece cada perna | `part.json`, `shopping` |
| Ajustes: faixa, valor de fábrica e em repouso, unidade, como se escreve; se a mão mexe nele com tudo andando, até onde e com que palavras, ou os valores entre os quais se escolhe | `part.json`, `settings` |
| Pernas: nome, para que serve cada uma, seu lugar no símbolo e na pegada do KiCad, quais têm de estar ligadas, ao resto do circuito ou uma na outra | `part.json`, `legs` |
| O que há entre as pernas: resistência, capacitor, diodo, [transistor](#um-transistor), contato, por fórmulas dos ajustes; e a saída de [um amplificador ou regulador](part-amplifiers.pt-BR.md), que vai pelo que está em volta | `part.json`, `branches` e `inside` |
| O máximo que aguenta, como se tira a média disso, o que acontece com ela além disso, a maior tensão que um módulo aguenta, e [o máximo de calor](part-amplifiers.pt-BR.md#calor) | `part.json`, `limits` |
| O que precisam o verificador, o "por que não funciona" e o teste de ligação: por onde conduz, que perna empurra, escuta, responde ou é de um barramento, e o que ela está ali para fazer | `part.json`, `legs`, `branches` e `deeds` |
| O que faz no tempo | `code.wasm`, e o que ela ouve e mostra em `part.json`, `code` |
| O que um cenário enxerga dela: luz, cor, texto, pontos, ângulo, velocidade, nota, saídas | `part.json`, `shows` |
| O que se lê dela com tudo andando, na janela e por um assistente | `guide.json`, `now` e `reading` |
| Como ela é, o que se move, brilha ou se aperta | `drawing.json` |
| O símbolo, o tamanho dele, para que lado se lê | `symbol.json` |
| Como fica: atravessando o vão, no próprio cabo, qual lado é a frente, em que ordem se coloca | `part.json`, `stands` |
| O que o guia de montagem avisa, conforme ela foi posta | `part.json`, `assembly` |
| O primeiro circuito a tentar, e o sketch dele | `guide.json`, `wiring`, e `practice.ino` |
| O que se conta dela a um assistente | `guide.json`, `note` |
| A prova de que funciona | `tests/`, projetos com [cenários](scenarios.md) |

O que não é de peça nenhuma fica no programa: as regras do verificador, o
cálculo do circuito, como se escreve um valor, a busca de lugar na protoboard, os
instrumentos. Eles perguntam à peça pelas propriedades dela, nunca pelo nome. Uma
regra sobre duas peças é dita por um papel em cada uma: um diodo "costuma estar
ali ao contrário", as pernas 1 e 2 de um motor são "uma bobina".

## Dados, e só então código

`part.json`, `guide.json`, `drawing.json` e `symbol.json` são dados. Um número neles pode ser
uma fórmula dos ajustes, como `"1e5 * pow(10, -2 * light)"`, com um conjunto
pequeno e fixo de funções, as mesmas e na mesma ordem em todo computador. Não há
repetição numa fórmula, nem nada que possa não terminar. Resistores, LEDs,
botões, potenciômetros e sensores que são uma resistência não precisam de mais
nada, e quem escreve um deles não precisa de compilador.

### Um transistor

É de um dos dois tipos, pelo que diz, e logo depois dele vem a perna que o abre,
para o mesmo emissor ou a mesma fonte:

```json
{"between": ["C", "E"], "how": "channel", "transistor": {"saturation": 1e-14, "gain": 200, "reverse_gain": 3}},
{"between": ["B", "E"], "how": "diode"}
```

```json
{"between": ["D", "S"], "how": "channel", "transistor": {"threshold": 1.5, "ohms": 0.04, "at": 5}},
{"between": ["G", "S"], "how": "holds", "farads": 1e-9},
{"between": ["S", "D"], "how": "diode", "junction": {"saturation": 1e-12, "emission": 1, "ohms": 0.02}}
```

O primeiro é um NPN. O segundo é um MOSFET de canal N, por três números da folha
de dados: a tensão em que começa a abrir, e a resistência, `ohms`, com a porta em
`at` volts. No meio vale a lei quadrática dos livros: 5 V num que pede 10 abrem só
pela metade, e ele fica com parte da tensão e esquenta. A porta não puxa corrente.
`farads` é o que precisa encher para ele abrir, e pode faltar: com ele, cada subida
e descida de um pino é resolvida em algumas dezenas de passos, e uma porta que
ninguém segura fica um tempo como estava. O diodo que todo MOSFET de potência tem por
dentro é um ramo à parte. Ainda não há o de canal P.

### Uma bobina

Um fio enrolado resiste, e o que passa por ele não muda de uma vez:

```json
{"between": [1, 2], "how": "resists", "ohms": 20, "henries": 0.01}
```

`ohms` é a resistência do fio, e em repouso ela é só isso. A corrente cresce e cai
como nos livros, pelos `henries` sobre todos os ohms em volta. Cortada de uma vez,
ela empurra quantos volts precisar para continuar: é para isso o diodo ao lado de
um relé. Uma de verdade também deixa passar um pouco de uma volta do fio à outra,
e um ramo ao lado dela, de algumas dezenas de kΩ, diz isso.

Código é para o que tem memória ou relógio: um display, um servo, um sensor que
responde a uma pergunta. O código é um módulo WebAssembly, rodado por um
interpretador escrito em Rust, o [wasmi](https://github.com/wasmi-labs/wasmi),
que é o mesmo código na página e no computador.

### O que o código enxerga

O módulo não importa nada. Um que peça qualquer coisa é recusado antes de rodar,
então não existe chamada pela qual ele alcance um arquivo, a rede, um relógio ou
outra peça. Ele tem uma memória, e exporta, além dela:

- `protobench_1`, que diz onde está o bloco pelo qual os dois lados conversam:
  ajustes, tensões, o que cada perna faz, o que se mostra. O número é a versão da
  interface: um módulo feito para outra é recusado, pelo nome;
- aquilo por que ele quer ser chamado, como `fed`, `heard`, `take`, `wake`, `pass`.

Os tempos são em picossegundos. Uma perna é puxada para outra perna, por tantos
ohms, e a bancada conta ao circuito só o que mudou. Tudo isso está em
[O código de uma peça](part-code.pt-BR.md).

### O que ele ouve

`hears` diz, em dados, o que merece uma chamada. A bancada escuta, em Rust, e
chama o módulo com algo inteiro:

| Ouvido | Com o que chama |
| --- | --- |
| `level` | Uma perna foi para alto ou baixo, por limites em volts ou como parte da alimentação |
| `step` | A tensão entre duas pernas andou tanto |
| `held` | Algo passou a segurar uma perna, ou soltou |
| `leaves` | Uma tensão saiu de onde a peça disse que ela não é nada |
| `volts` | Toda mudança: o ouvido cru, para o que os outros não dizem |
| `i2c` | Um byte de uma conversa no endereço dele, e o começo e o fim dela |
| `pulses` | Todos os pulsos de uma rajada, quando o fio descansa |

Energia que chega ou vai embora é sempre avisada. Um protocolo novo é um ouvido
novo, no programa. Enquanto não houver um, a peça pode acompanhar o fio borda a
borda.

### O número da interface, e o que ele promete

Um módulo diz, pelo nome de uma exportação, `protobench_1`, para qual interface
foi escrito, e um arquivo diz o `format` dele. **Todo número publicado continua
funcionando para sempre.** Uma biblioteca em que ninguém mexe há anos roda como
rodava.

- **O que é novo se soma ao número que existe**: um ouvido, uma exportação, algo a
  mostrar, espaço depois do fim do bloco. Um módulo que não usa não muda, e nada
  muda para ele. Um que pede algo que o programa ainda não tem é recusado antes de
  rodar, com o nome do que falta e o conselho de atualizar.
- **Um número novo é só para o que não dá para somar**, quando algo que já existe
  tem de passar a significar outra coisa. O número antigo fica ao lado, com o
  próprio caminho até a bancada.
- Quanto custa uma instrução faz parte da promessa, porque o limite é contado
  nelas: um interpretador mais novo só entra se contar igual.

Os testes garantem isso. Eles guardam uma biblioteca empacotada de cada número,
nos bytes em que foi publicada e nunca mais construída, com uma peça que usa tudo o
que há e uma que para numa instrução exata, e comparam o que cada execução dá com o
que foi anotado quando ela foi guardada. Uma soma traz mais uma. Um pull request
que mude um desses arquivos é o que se recusa.

### Por que assim, em números

O mesmo Rust, chamado diretamente como hoje, e como WebAssembly no wasmi. O
showcase é o `3dneweraai/maestro-2kb`: um display, uma fita de luzes, um buzzer e
um teclado tocando por 20 s. Toda rodada deu os mesmos 902.164 eventos. Numa
máquina com outros trabalhos em andamento, a melhor das rodadas, 31/12/2026:

| Vezes mais rápido que o real | Direto | Toda borda no módulo | Com os ouvidos |
| --- | --- | --- | --- |
| Showcase, no computador | 9,7 | 5,3 | 10,0 |
| Showcase, no V8, o motor do Chrome | 6,8 | 1,8 | 5,2 |
| Display a 400 kHz, no V8 | 6,2 | 1,6 | 4,2 |
| Fita, no V8 | 85 | 34 | 81 |

- No computador, a diferença entre a primeira e a última é menor que a de duas
  rodadas da mesma.
- **Uma borda por vez sai cara demais numa página**: 1,8 vez o tempo real nesta
  máquina é menos que o tempo real numa mais lenta. É para isso que há ouvidos.
- A mais longa das 1.200 imagens do showcase no V8, fora uma em cada cem, levou
  49 ms direto e 51 ms com os ouvidos.
- Contar o que cada chamada gasta não custou nada que se conseguisse medir, então
  fica sempre ligado.
- **Num computador mais lento ainda falta medir**: a página com o processador
  segurado 4 e 6 vezes, no showcase e no display sozinho, na CI. Se não chegar ao
  tempo real ali, o que cede é quantas imagens por segundo se desenham, e depois a
  velocidade da execução, que a janela mostra. O resultado nunca cede.
- O interpretador põe 1,7 MB na página, 350 KB na viagem.
- Dois dos nossos próprios motores faziam trabalho que ninguém notava enquanto
  era compilado: o display desenhava os 8.192 pontos um a um a cada 16 bytes, e o
  buzzer era avisado 1,5 milhão de vezes de ondinhas que depois ignorava. Escrito
  com cuidado, o código num pacote é rápido o bastante; `protobench part check`
  vai dizer quanto uma peça custa.

O que ficou de lado:

- **O wasmtime** é mais rápido, mas gera código de máquina, o que uma página não
  deixa um programa fazer. Dois motores seriam dois comportamentos a manter
  iguais.
- **O WebAssembly do próprio navegador**, na página: rápido, mas não dá para
  pará-lo numa contagem exata, então uma execução poderia terminar diferente ali,
  e uma peça que nunca volta congelaria a janela.
- **Uma linguagem de script**: mais lenta que o wasmi, e mais uma linguagem, quando
  as peças que temos são em Rust e mudam de lugar quase como estão.

### Quando uma peça sai cara

O ouvido cru é uma saída, e é lento: acompanhar toda borda levou o showcase de 5,2
vezes o tempo real para 1,8 no V8, na tabela acima. Então quem usa é avisado, por
uma contagem e não por um palpite. Quantas vezes uma peça é chamada e quantas
instruções gasta são iguais em todo computador, e `protobench part check` diz as
duas coisas, por ouvido, a cada milissegundo dos testes dela. Ele chama de cara uma
peça chamada mais de 100 vezes num milissegundo, ou que gasta mais de um décimo do
limite, e diz qual ouvido faz isso. Enquanto um projeto roda mais devagar que o
real, a janela diz qual peça gasta mais.

Um ouvido novo chega depois como uma soma: o programa aprende a ouvir o protocolo,
e quem escreveu uma peça com o ouvido cru passa para ele numa versão nova, ou não:
a antiga continua como era.

### Lugar para o que vem depois

Fora a data e a hora de um relógio, nada disto está feito. Está aqui para que a interface 1 tenha onde pôr, e cada um é
uma soma.

| O quê | Como entra |
| --- | --- |
| SPI | Um ouvido, `spi`: a peça é escolhida, chegou um byte com o nível da perna que separa comando de dado, e o byte que volta; ela é solta. Bytes que não pedem resposta chegam muitos de uma vez, como os pulsos. |
| Uma tela colorida, de 240 por 320, desenhada depressa | Uma imagem na memória da própria peça, 150 KiB do 1 MiB, dois bytes por ponto. O bloco diz onde ela está e quantas vezes mudou, e a janela a lê uma vez por imagem que desenha, nunca a cada byte. |
| O que dura sem energia, como a hora de um relógio | Feito: a memória de uma peça não se apaga quando a energia vai embora, e a peça apaga em `fed` o que ela esquece. Faz parte da execução e volta no tempo com ela. |
| A data | Feito: um ajuste da peça com `"unit": "date"`, guardado no projeto, em segundos inteiros desde 2000 pra quem o lê numa fórmula ou no código. O relógio do computador nunca entra, ou a execução não seria a mesma duas vezes. |
| Um cartão de memória | A imagem dele é um arquivo do projeto. A peça pede ao bloco um setor pelo número e é chamada quando ele está lá; o que ela grava fica com a execução, e só vira arquivo quando alguém pede. |

### A mesma execução toda vez

Nem relógio, nem acaso, nem linha paralela chegam ao módulo. Um resultado que não
é número é sempre o mesmo. O que uma chamada gasta é contado em instruções, então
uma peça que passa da conta para no mesmo ponto em todo computador. Voltar no
tempo guarda a memória inteira do módulo, e por isso não pede nada a quem o
escreveu.

## Limites

Fazem parte do formato: iguais em todo lugar, para que um projeto que roda num
computador rode no próximo.

| O quê | No máximo |
| --- | --- |
| Instruções de uma peça em cada milissegundo da bancada | 1.000.000 |
| Instruções ao ligar | 10.000.000 |
| Memória de uma peça | 1 MiB |
| Módulo | 256 KiB |
| Pernas | 40 |
| Peças numa biblioteca | 256 |
| Biblioteca, num arquivo só | 8 MiB |

Uma peça que passa de um deles para a execução, e a mensagem diz qual peça, de
qual biblioteca, e o que fez. A janela nunca cai junto.

## Uma biblioteca

```text
library.json          nome, licença, o que é, o formato em que está
parts/servo/          uma pasta para cada peça
protobench.library    tudo num arquivo só, feito por `protobench library pack`
```

`protobench.library` é o que se carrega: um arquivo só, sempre os mesmos bytes a
partir das mesmas pastas. Um pedido o traz, um SHA-256 o identifica, e ele não
tem como chegar pela metade. O `protobench library check` recusa um que não bata
com as pastas.

### Num projeto

```json
"libraries": [
  {
    "from": "ada/thermocouples",
    "version": "v1.2.0",
    "commit": "9f2c…",
    "sha256": "41b7…"
  }
],
"parts": [{ "id": "U1", "kind": "ada/thermocouples:max6675", … }]
```

- **As nossas mantêm os nomes que têm**, `"kind": "servo"`, e um projeto que só
  usa essas não muda um byte.
- Um arquivo que cita bibliotecas é de `"format": 4`. Um programa de antes de elas
  existirem diz que precisa de um mais novo, e não que o arquivo está quebrado.
- O que vale é o commit e o hash; a versão é para as pessoas. Uma tag que mudou de
  lugar não muda um projeto. Passar a uma versão mais nova é pedido, mostra o que
  muda, e dá para desfazer.
- O que foi carregado fica guardado no computador ou no navegador, pelo hash, e é
  usado dali sem rede. Qualquer cópia com aquele hash vale o mesmo que o original.
  Um projeto ainda não leva uma: se o repositório de uma biblioteca some, quem
  nunca tinha aberto o projeto vê os blocos, e não as peças.
- **Quando não dá para obter uma biblioteca**, o projeto abre mesmo assim. As
  peças dela aparecem como blocos simples, com pernas e fios, a bancada diz qual
  biblioteca falta e por quê, e não roda: rodar sem uma peça seria outro circuito.
  Salvar não perde nada.

### A nossa

`3dneweraai/protobench-parts` é feita como qualquer outra, sem privilégio no
formato. O programa leva uma cópia, fixada pelo hash, então nem a página nem o
computador pedem nada ao GitHub para mostrar as nossas peças. Uma versão nova
entra por um pull request que troca essa cópia, e todos os testes rodam nele.

## Confiança

O que a peça de um estranho **não consegue** fazer não depende da revisão de
ninguém: ela não tem por onde ler um arquivo, alcançar a rede, ver outra peça ou
outra sessão, nem rodar sem fim. O que ela **consegue** é estar errada, ser lenta
dentro dos limites, ou dizer algo falso. Por isso:

- Antes de carregar pela primeira vez uma biblioteca que não é nossa, a janela diz
  de quem é, qual versão, quantas peças tem e quantas levam código, que ninguém no
  Protobench a conferiu, e o que ela não alcança. Abrir um projeto que cita uma
  pergunta o mesmo. A resposta fica guardada naquele computador, pelo nome da
  biblioteca e pelo hash do arquivo: um projeto que cita outro arquivo da mesma
  biblioteca pergunta de novo, e uma versão mais nova que a própria pessoa pediu,
  não.
- As peças dela levam o nome da biblioteca onde quer que apareçam.
- Palavras são texto simples, com tamanho máximo: sem links e sem formatação. As
  formas e as imagens têm limite de pontos e de tamanho.
- O que ela conta a um assistente é passado como citação, com o nome da
  biblioteca, e nunca como instrução do Protobench: a nota de uma peça é o único
  lugar por onde um estranho poderia escrever ao assistente de alguém.
- O que se registra do uso vai sem os nomes de peças que não são nossas.

### O servidor hospedado

Ele aceita bibliotecas públicas que um projeto cite por commit e hash, na mesma
caixa fechada, com um limite também para a sessão inteira: 16 peças com código e 4
bibliotecas. Ele pede ao GitHub, a `api.github.com` e a onde ele serve os arquivos, e a nenhum outro endereço, por um nome
que tem de ter a forma `dono/nome`, com limite de tamanho e de tempo. A escolha é
uma chave, `--libraries`, que fica desligada até passarem os testes que a atacam.
Só as nossas seria mais simples, mas aí um projeto que funciona na janela não
funcionaria para o assistente, e esse é o tipo de diferença que este projeto não
aceita.

### Bibliotecas privadas

O programa busca o arquivo com o login do GitHub da própria pessoa e passa adiante
só os bytes. A chave nunca entra num projeto, no código de uma biblioteca nem no
servidor hospedado, que recusa uma biblioteca privada e diz por quê.

Quem adiciona uma biblioteca privada dá **uma chave só para esta biblioteca**. Ela
deixa o Protobench ler aquele repositório. Não consegue escrever nele, nem ver
nenhum outro. A janela abre a página do GitHub onde ela é feita e diz o que marcar
ali: só este repositório, e *Contents: read-only*.

O login que todo mundo tem continua pedindo só `public_repo`. Entrar de novo
permitindo mais seria mais rápido, mas o GitHub não separa ler de escrever ali: o
Protobench poderia mudar todos os repositórios privados da pessoa, só para ler uma
biblioteca. Por isso não é oferecido.

A chave fica onde está a do login, naquele computador ou naquele navegador, pelo
nome da biblioteca, e não vai a lugar nenhum além de `api.github.com`. Sair do
GitHub esquece todas, e na próxima vez que a biblioteca for precisa ela é pedida de
novo; o que já foi carregado fica, pelo hash, até ser removido. O `protobench` na
linha de comando e a Action do GitHub pegam a chave de `PROTOBENCH_LIBRARY_TOKEN` e
não a guardam.

## Placas

Uma pasta em `library/boards` é uma placa, e o `board.json` dela diz `"is":
"board"`. O Uno é uma, e é carregado dali. Uma placa não tem código: o chip fica no
programa, porque a 16 milhões de instruções por segundo não dá para interpretá-lo
duas vezes.

| O que uma placa diz | Onde |
| --- | --- |
| Qual chip ela leva, por um nome de uma lista que o programa tem, e a velocidade do cristal | `chip`, `clock` |
| Os pinos, barra por barra: o nome de cada um num projeto, o que está impresso ao lado, o pino do chip por trás dele, ou o que ele alimenta, e onde fica | `headers` |
| Como é alimentado o que se liga nela: a tensão e o que há entre ela e um pino | `supply` |
| A luz soldada nela: qual pino, qual cor, qual resistor | `light` |
| Como se grava e se ouve: os pinos em que está o chip do USB | `usb` |
| O tamanho, e se fica ao lado da protoboard ou sobre o vão dela | `size`, `stands` |

**Quais pinos fazem PWM, serial, I²C, SPI ou analógico não é a placa que diz**: isso
vem do pino do chip por trás de cada um, e o programa conhece o chip. Dito duas
vezes, um dia seria dito diferente.

Ainda no programa e a caminho da pasta: como a placa é desenhada, como o programa
dela é compilado e enviado (o nome que o `arduino-cli` dá a ela e a velocidade do
bootloader), e de que outro jeito ela pode ser alimentada. Uma placa de uma
biblioteca que não é nossa se carrega como uma peça, com os chips que o programa
tem.

## Em que pé está

As pastas das nossas peças estão num repositório só delas,
[`protobench-parts`](https://github.com/3dneweraai/protobench-parts). Aqui fica o
arquivo que elas viram, [`library/protobench.library`](../library/), com o commit e
o hash de onde veio em `ours.json`; o `library/update.sh` traz outra versão. Quem o
lê é a crate `library`. Em cada pasta de lá:

- `part.json`: os ajustes e como a mão alcança cada um, as pernas, o que há entre
  elas e quanto isso aguenta, como a peça fica na mesa, o que ela precisa ter para
  fazer o que faz, o que o guia de montagem avisa, e como se chama na lista de
  compras. O que brilha vem primeiro no que há entre as pernas. Um módulo tem ali o
  `supply`, e as luzes dele logo depois: elas brilham na bancada, e a peça
  continua não sendo uma lâmpada pro verificador.
- `guide.json` e `practice.ino`: tudo o que se conta dela a quem monta, como se
  liga para o primeiro sketch, esse sketch, o que se lê dela com tudo andando, e
  com que peças ela combina.
- `symbol.json`: como ela é desenhada num esquema, e o que ela é no KiCad.
- `drawing.json`: como ela é na bancada, com o que está impresso nela e o que
  gira, brilha ou se aperta, e como é vista de cima nas páginas do guia.
- `code/`: o que ela faz no tempo, em Rust, para as 19 que têm memória ou relógio.

O verificador, o teste de ligação, a montagem, o esquema, a bancada e a janela
perguntam à peça o que ela tem, nunca qual ela é. O que o código dela faz passa
pelo interpretador, que está na crate `parts`, atrás de um trait só, `Works`. Ainda
em Rust ali dentro, até cada um ter a sua pasta: os motores do
acelerômetro, do cartão de memória, do display colorido e do receptor de
infravermelho.

## A ordem

1. **Uma peça se registra sozinha, dentro do repositório principal.** Cada peça
   vira uma pasta neste formato, e o resto do código para de citar peças, um tipo
   de fato por vez. A resposta antiga e a nova são comparadas em todas as peças
   antes de a antiga sair.
2. **A biblioteca fora**: o repositório, o arquivo único, o interpretador, e todas
   as peças levadas para lá.
3. **Qualquer repositório**: na janela, num projeto, na linha de comando, na
   Action e para um assistente.
4. **Para quem escreve uma peça**: um modelo, um jeito de testá-la na bancada antes
   de publicar, e o que uma biblioteca precisa para entrar na nossa lista.
