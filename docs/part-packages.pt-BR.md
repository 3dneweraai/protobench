# Peças como pacotes

[In English](part-packages.md)

Uma peça é uma pasta que diz tudo sobre ela, e uma biblioteca é um repositório
dessas pastas. O Protobench vem com uma, `3dneweraai/protobench-parts`, e abre
qualquer outra pelo nome do repositório. Aqui está como isso foi desenhado, e por
quê.

**É um desenho, e pouco dele está no programa ainda.** [A ordem](#a-ordem) diz o
que vem primeiro, e [em que pé está](#em-que-pé-está), o que já está no lugar.

## O que um pacote tem de dizer

Tudo o que o programa sabe hoje sobre uma peça. Um fato que o formato não
consegue dizer é defeito do formato, e é o formato que muda.

| Fato | Onde é dito |
| --- | --- |
| Nome, nome curto, nome num fio, em inglês e português; com valor ou cor no meio | `part.json`, `names` |
| O que é, como funciona, seus números, o que a mão pode fazer; do que precisa, com o que combina ou o que substitui | `part.json`, `guide` |
| Palavras que a encontram, grupo e lugar na lista, valores usuais, imagem | `part.json`, `shelf` |
| Como se chama numa loja, por valor; pacotes; em que termina o cabo dela; como se reconhece cada perna | `part.json`, `shopping` |
| Ajustes: faixa, valor em repouso, unidade, como se escreve; se a mão mexe nele com tudo andando, por qual controle e até onde; quanto varia entre duas peças reais | `part.json`, `settings` |
| Pernas: nome, para que serve cada uma, seu lugar no símbolo e na pegada do KiCad, quais têm de estar ligadas | `part.json`, `legs` |
| O que há entre as pernas: resistência, capacitor, diodo, transistor, contato, por fórmulas dos ajustes | `part.json`, `branches` |
| O máximo que aguenta, como se tira a média disso, e o que acontece com ela além disso | `part.json`, `limits` |
| O que precisam o verificador, o "por que não funciona" e o teste de ligação: por onde conduz, que perna empurra, escuta, responde ou é de um barramento, e o que ela está ali para fazer | `part.json`, `legs`, `branches` e `deeds` |
| O que faz no tempo | `behaviour.wasm`, e o que ela ouve em `part.json`, `hears` |
| O que mostra: luz, cores, pontos, letras, ângulo, velocidade, nota, contadores, estado | `part.json`, `shows` |
| O que se diz dela com tudo andando, na janela, a um assistente e num cenário | `part.json`, `says` |
| Como ela é, o que se move, brilha ou se aperta | `drawing.json` |
| O símbolo, o tamanho dele, para que lado se lê | `symbol.json` |
| Como fica: atravessando o vão, no próprio cabo, qual lado é a frente, em que ordem se coloca | `part.json`, `stands` |
| O que o guia de montagem avisa, conforme ela foi posta | `part.json`, `assembly` |
| O primeiro circuito a tentar, e o sketch dele | `part.json`, `wiring`, e `practice.ino` |
| O que se conta dela a um assistente | `part.json`, `note` |
| A prova de que funciona | `tests/`, projetos com [cenários](scenarios.md) |

O que não é de peça nenhuma fica no programa: as regras do verificador, o
cálculo do circuito, como se escreve um valor, a busca de lugar na protoboard, os
instrumentos. Eles perguntam à peça pelas propriedades dela, nunca pelo nome. Uma
regra sobre duas peças é dita por um papel em cada uma: um diodo "costuma estar
ali ao contrário", as pernas 1 e 2 de um motor são "uma bobina".

## Dados, e só então código

`part.json`, `drawing.json` e `symbol.json` são dados. Um número neles pode ser
uma fórmula dos ajustes, como `"1e5 * pow(10, -2 * light)"`, com um conjunto
pequeno e fixo de funções, as mesmas e na mesma ordem em todo computador. Não há
repetição numa fórmula, nem nada que possa não terminar. Resistores, LEDs,
botões, potenciômetros e sensores que são uma resistência não precisam de mais
nada, e quem escreve um deles não precisa de compilador.

Código é para o que tem memória ou relógio: um display, um servo, um sensor que
responde a uma pergunta. O código é um módulo WebAssembly, rodado por um
interpretador escrito em Rust, o [wasmi](https://github.com/wasmi-labs/wasmi),
que é o mesmo código na página e no computador.

### O que o código enxerga

O módulo não importa nada. Um que peça qualquer coisa é recusado antes de rodar,
então não existe chamada pela qual ele alcance um arquivo, a rede, um relógio ou
outra peça. Ele tem uma memória, e exporta:

| Exportação | Quando é chamada |
| --- | --- |
| `exchange() -> i32` | Uma vez: onde está o bloco pelo qual os dois lados conversam: ajustes, tensões, o que cada perna faz, o que se mostra. |
| `start()` | Ao ligar, e quando tudo recomeça. |
| `heard(at, leg)` | Aconteceu algo que ele pediu para ouvir. |
| `wake(at)` | Chegou a hora que ele pediu. |

`at` é em picossegundos. As duas últimas respondem quando ele quer ser acordado
de novo. Ele escreve no bloco o que cada perna faz, e a bancada conta ao circuito
só o que mudou.

### O que ele ouve

`hears` diz, em dados, o que merece uma chamada. A bancada escuta, em Rust, e
chama o módulo com algo inteiro:

| Ouvido | Com o que chama |
| --- | --- |
| `level` | Uma perna foi para alto ou baixo, por limites em volts ou como parte da alimentação |
| `step` | A tensão entre duas pernas andou tanto |
| `volts` | Toda mudança: o ouvido cru, para o que os outros não dizem |
| `i2c` | Um byte de uma conversa no endereço dele, e o começo e o fim dela |
| `pulses` | Todos os pulsos de uma rajada, quando o fio descansa |
| `supply` | A energia chegou ou foi embora |

Um protocolo novo é um ouvido novo, no programa. Enquanto não houver um, a peça
pode acompanhar o fio borda a borda.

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
tem como chegar pela metade. A CI que vem com o modelo recusa um que não bata com
as pastas.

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
- O que vale é o commit e o hash; a versão é para as pessoas. Uma tag que mudou de
  lugar não muda um projeto. Passar a uma versão mais nova é pedido, mostra o que
  muda, e dá para desfazer.
- O que foi carregado fica guardado no computador ou no navegador, pelo hash, e é
  usado dali sem rede. Qualquer cópia com aquele hash vale o mesmo que o original,
  então a pasta do projeto pode levá-la, em `libraries/`, e publicar um projeto a
  põe ali quando a biblioteca é pública.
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
  pergunta o mesmo.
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
bibliotecas. Ele pede a `api.github.com` e a nenhum outro endereço, por um nome
que tem de ter a forma `dono/nome`, com limite de tamanho e de tempo. A escolha é
uma chave, `--libraries`, que fica desligada até passarem os testes que a atacam.
Só as nossas seria mais simples, mas aí um projeto que funciona na janela não
funcionaria para o assistente, e esse é o tipo de diferença que este projeto não
aceita.

### Bibliotecas privadas

O programa busca o arquivo com o login do GitHub da própria pessoa e passa adiante
só os bytes. A chave nunca entra num projeto, no código de uma biblioteca nem no
servidor hospedado, que recusa uma biblioteca privada e diz por quê.

O login do GitHub não separa ler de escrever em repositórios privados, e o
Protobench hoje pede só `public_repo`. Vai continuar assim. Quem adiciona uma
biblioteca privada escolhe na hora: entrar de novo permitindo repositórios
privados, ou colar uma chave que só lê aquele repositório, que é o que
recomendamos. O `protobench` na linha de comando e a Action do GitHub pegam essa
chave de `PROTOBENCH_LIBRARY_TOKEN`.

## Placas, depois

Um pacote diz `"is": "part"`. Um que diga `"is": "board"` vai ter o que uma placa
acrescenta: os nomes dos pinos e onde ficam, o que já vem soldado neles, os
limites, e qual chip ela leva, por um nome de uma lista que o programa tem. O chip
em si fica no programa: a 16 milhões de instruções por segundo, não dá para
interpretá-lo duas vezes. Nada disso está feito, e nada acima atrapalha.

## Em que pé está

As pastas das nossas peças estão em [`library/parts`](../library/parts/), dentro do
repositório principal, e a crate `library` as lê. Um `part.json` tem as pernas de
uma peça e quais delas empurram, o que há entre elas, a corrente que ela aguenta,
e como ela fica na mesa; o que ela precisa para cumprir o papel dela, o que se diz
dela quando isso é só dela, do que o guia de montagem avisa, e como ela se chama na
lista de compras. Um `symbol.json` é como ela é desenhada num esquema e o que ela é
no KiCad. Um `drawing.json` é a aparência dela na bancada, com o que está impresso
nela e o que gira, brilha ou é apertado, e como ela é vista de cima nas páginas do
guia.

O que uma peça faz, que é o circuito e o código dela, continua nas crates `project`
e `parts`, e também o que a janela tem de próprio para cada peça.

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
