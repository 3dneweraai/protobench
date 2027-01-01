<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/protobench-logo-dark.svg">
    <img src="assets/brand/protobench-logo.svg" alt="Protobench" width="360">
  </picture>
</h1>

[English](README.md) · **Português**

Prototipe eletrônica com IA: ela monta o circuito, escreve o firmware e testa
tudo em um emulador, em 3D, antes que exista qualquer placa. Um app nativo em
Rust, que roda na sua máquina, e
[uma página no navegador](https://protobench.3dneweraai.com/).

![Uma placa e uma protoboard sobre a mesa, com um LED vermelho aceso](docs/bench.png)

> **Situação: no começo.** Você já monta um circuito à mão: arrasta peças da
> lista para a protoboard, puxa fios de furo a furo e vê tudo funcionar, com
> cada corrente medida. O que você monta fica guardado sozinho em um repositório
> público no seu GitHub. A janela mostra o programa em C ou como sketch e
> compila o que você muda nele: em um computador com avr-gcc ou Docker, e no
> navegador sem nada instalado. Tudo roda em um ATmega328P emulado,
> ou no ATmega2560 de um Mega. Um assistente
> monta, programa e testa um projeto por meio do `protobench mcp`; ainda não há
> assistente dentro da janela.

## Qual é a precisão

Ele é comparado, muitas e muitas vezes, com a folha de dados do chip, com o
[simavr](https://github.com/buserror/simavr) e com o
[ngspice](https://ngspice.sourceforge.io).
[Uma página tem os números](https://protobench.3dneweraai.com/accuracy/):
o que foi comparado, quanto saiu igual, o que difere e por quê, e o que não é
simulado. Quem os escreve é uma execução, nunca uma pessoa, e um comando faz
todos de novo no seu computador: [docs/accuracy.md](docs/accuracy.md).

## Feito com ele

[![Um Arduino Uno ligado a uma protoboard, um teclado, uma fita de luzes e um display que desenha uma melodia](docs/maestro-2kb.webp)](https://github.com/3dneweraai/maestro-2kb)

O **[Maestro 2KB](https://github.com/3dneweraai/maestro-2kb)** é um Arduino Uno
que compõe música com um transformer, nota por nota, dentro dos seus 2 KB de
memória. [Rode no navegador](https://protobench.3dneweraai.com/?open=3dneweraai/maestro-2kb),
sem conta e sem instalar nada. Os testes dele tocam aqui e comparam cada nota
com uma referência em Python.

## Instale

No Linux e no macOS, em um terminal:

```sh
curl -fsSL https://github.com/3dneweraai/protobench/releases/latest/download/install.sh | sh
```

No Windows, no PowerShell:

```powershell
irm https://github.com/3dneweraai/protobench/releases/latest/download/install.ps1 | iex
```

Ela não pede senha, confere o que baixou e busca um compilador de firmware quando
o computador não tem nenhum. A mesma linha atualiza, e `protobench doctor` diz o
que há nele a qualquer momento. Ninguém o assinou ainda, e os sistemas dizem isso:
[docs/install.pt-BR.md](docs/install.pt-BR.md) conta o que você pode encontrar,
onde ele roda, como fazer à mão, como tirar do computador e como compilar a partir
daqui.

## Rode

```sh
protobench                       # a janela, com o exemplo do cruzamento
protobench meu-projeto.json      # com um projeto seu
protobench dono/nome             # com um guardado no GitHub
protobench example:dimmer        # com um exemplo
protobench shot bench.png        # uma imagem, sem janela
protobench doctor                # o que há neste computador e o que falta
```

Em uma cópia deste repositório, `cargo run --release --` faz o papel de
`protobench`.

Um buzzer é ouvido, a não ser que o alto-falante no alto da janela esteja
desligado.

No navegador, com WebGPU ou WebGL 2: `scripts/web.sh` monta a pasta `web/`,
pronta para ser servida como está.

## Crie com IA

`protobench mcp` é um servidor do
[Model Context Protocol](https://modelcontextprotocol.io): um assistente que
fala esse protocolo monta um circuito a partir do que está ligado a quê, procura
o que há de errado nele e conserta, escreve o firmware como sketch de Arduino ou
em C, roda e lê cada corrente de volta. Aponte um cliente para ele:

```json
{ "mcpServers": { "protobench": { "command": "protobench", "args": ["mcp"] } } }
```

Com o Claude Code: `claude mcp add protobench -- protobench mcp`.

Depois, peça o que quiser: "uma luz noturna que acende no escuro". A janela
acompanha o arquivo que o assistente escreve, então você vê o circuito ser
montado e pode mexer nele a qualquer momento: os dois trabalham nele ao mesmo
tempo. A estrela na barra de título da janela, **Criar com IA**, tem tudo isso
pronto para copiar. [docs/mcp.md](docs/mcp.md) conta como vocês dois dividem um
projeto e o que é preciso para compilar, [docs/tools](docs/tools/) tem uma página
para cada coisa que um assistente pode pedir, e
[docs/mcp-hosting.md](docs/mcp-hosting.md) oferece o mesmo por HTTP, também para
quem ele não conhece.

## Todo projeto é aberto

Um projeto feito com o Protobench declara uma licença aberta, ou não abre. A
janela pede uma conta do GitHub e guarda cada projeto seu em um repositório
público de lá, onde qualquer pessoa o abre pelo endereço. Um link o abre no
navegador de quem o tiver, para ver e rodar, sem conta e sem instalar nada:
[docs/open-projects.md](docs/open-projects.md). Cada um tem também
[uma página pública](docs/project-page.md), que conta o que é preciso para
montá-lo. E [a galeria](https://protobench.3dneweraai.com/gallery/) mostra os
projetos de quem disse sim a ela: [docs/gallery.pt-BR.md](docs/gallery.pt-BR.md).

## O que ele faz

Cada coisa que o Protobench faz tem uma página, em inglês, em [docs](docs/).
Para começar:

- [As peças](docs/parts.md) que existem, e todas funcionam.
- [A placa](docs/boards.pt-BR.md) de um projeto: um Arduino Uno, um Nano ou um Mega 2560.
- [Os arquivos e o código](docs/code.md), em C ou como sketch de Arduino,
  escritos e compilados também na página,
  [sem nada instalado](docs/compiling-in-the-page.pt-BR.md).
- [O que há de errado em um circuito](docs/problems.md) e o que fazer.
- [Instrumentos](docs/instruments.md): o osciloscópio, o monitor serial,
  [um analisador lógico](docs/analyzer.pt-BR.md) que lê oito protocolos,
  [geradores](docs/generator.pt-BR.md) de sinais e
  [um espectro e um diagrama de Bode](docs/spectrum.pt-BR.md).
- [Por dentro do chip](docs/inside.md), linha por linha ou instrução por
  instrução.
- [Em uma mesa de verdade](docs/build-it.pt-BR.md): um passo de cada vez, cada
  componente e cada fio no seu furo, a partir [do que comprar](docs/shopping-list.md).
- [O kit em um clique](docs/buy-the-kit.pt-BR.md): uma loja abre com as peças do
  projeto no carrinho, nas quantidades certas, onde a loja permite.
- [Em um Uno, Nano ou Mega de verdade](docs/real-board.md), pelo cabo USB dele.
- [Uma placa sua](docs/circuit-board.pt-BR.md) para pedir a uma fábrica, sem ninguém
  desenhar nada, ou [a partir do KiCad](docs/kicad.md).
- [Testar um projeto sozinho](docs/scenarios.md), em um terminal ou no GitHub.
- [Peças suas](docs/your-own-parts.pt-BR.md), ou de qualquer pessoa, de um
  repositório no GitHub.
- [Programas que rodam em placas de verdade](docs/real-programs.pt-BR.md), de outras
  pessoas, rodam aqui sem nenhuma mudança: quantos, e quais não.
- [Peça qualquer coisa](docs/palette.md): um campo só, com Ctrl+K, para todo o
  resto.

O Protobench não conta nada a quem o faz, a não ser que você diga sim:
[docs/privacy.md](docs/privacy.md) diz o que há em um relato de falha e o que
nunca há.

## Trabalhe nele

[docs/architecture.md](docs/architecture.md) explica as crates e como elas se
encaixam, [docs/adding-a-feature.md](docs/adding-a-feature.md) como a janela
ganha algo novo, [docs/testing.md](docs/testing.md) como testar, e
[docs/ci.md](docs/ci.md) o que é verificado em uma mudança.

## Licença

[MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE), à sua escolha. A exceção é
`tools/simavr-bridge`, um programa separado sob a GPL-3.0-or-later, porque se
liga ao simavr.

Um sketch de Arduino é compilado pelo arduino-cli (GPL-3.0), um programa
separado, com o núcleo do Arduino para AVR (LGPL-2.1) e bibliotecas, cada uma com
a sua licença. Nada disso está neste repositório: `tools/avr-tools/Dockerfile`
diz quais são, com as licenças, e as busca quando a imagem é feita. Um firmware
compilado de um sketch leva o código delas. No navegador, os dois são compilados
pelo avr-gcc e pelos binutils (GPL-3.0-or-later) feitos para WebAssembly, que
`tools/avr-web/Dockerfile` faz a partir do código-fonte deles e lista.

As portas seriais de um computador são alcançadas pelo
[serialport](https://github.com/serialport/serialport-rs), sob a MPL-2.0 e usado
como é publicado.

O optiboot, o bootloader de um Uno, está sob a GPL-2.0-or-later. Ele não está
neste repositório nem em nada feito a partir dele:
[os testes](docs/testing.md) o buscam, e `crates/flash` foi escrita a partir do
que ele responde.
