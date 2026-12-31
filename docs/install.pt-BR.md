# Instalar o Protobench

[English](install.md) · **Português**

Uma linha põe o comando `protobench` em um computador, com um compilador de
firmware quando não há nenhum. Ela não pede senha nem administrador. Para
experimentar sem instalar nada, existe
[a página](https://protobench.3dneweraai.com/).

**Linux e macOS**, em um terminal:

```sh
curl -fsSL https://github.com/3dneweraai/protobench/releases/latest/download/install.sh | sh
```

**Windows**, no PowerShell:

```powershell
irm https://github.com/3dneweraai/protobench/releases/latest/download/install.ps1 | iex
```

Depois, `protobench` abre a janela. Na primeira vez, ela pede uma conta do
GitHub, gratuita, antes de montar qualquer coisa: cada projeto é guardado em
[um repositório público](open-projects.md#how-a-project-becomes-public) seu. Os
comandos não pedem conta, nem um assistente pelo `protobench mcp`. A mesma linha,
rodada de novo, atualiza.

## O que a linha faz

Ela baixa a [versão](https://github.com/3dneweraai/protobench/releases/latest)
mais nova para o computador, confere com o `SHA256SUMS` publicado junto, vê se
ela abre, e só então a põe no lugar:

| | O comando | O compilador |
| --- | --- | --- |
| Linux | `~/.local/bin` | `~/.local/share/protobench` |
| macOS | `~/.local/bin` | `~/Library/Application Support/protobench` |
| Windows | `%LOCALAPPDATA%\Programs\protobench`, que ela põe no seu `PATH` | `%LOCALAPPDATA%\protobench` |

No Linux e no macOS, quando `~/.local/bin` não está no `PATH`, ela diz qual linha
acrescentar, e em qual arquivo. Quem busca o compilador é o
`protobench doctor --fix`: cerca de 40 MB, da Arduino, e 215 MB depois de
desempacotado. `protobench doctor` diz a qualquer momento o que há e o que falta.

| Para | Linux e macOS | Windows, antes da linha |
| --- | --- | --- |
| deixar o compilador para depois | `… \| sh -s -- --no-compiler` | `$env:PROTOBENCH_NO_COMPILER = '1'` |
| instalar uma versão, e não a mais nova | `… \| PROTOBENCH_VERSION=v0.1.0 sh` | `$env:PROTOBENCH_VERSION = 'v0.1.0'` |
| pôr o comando em outra pasta | `… \| PROTOBENCH_INSTALL_DIR=… sh` | `$env:PROTOBENCH_INSTALL_DIR = '…'` |

## Onde ele roda

- **Linux** em x86-64, com glibc 2.35 ou mais nova: Ubuntu 22.04, Debian 12,
  Fedora 36, ou mais novos. Ele precisa da biblioteca do ALSA para abrir, mesmo
  sem som: um desktop a tem, e um servidor pode não ter.
  `sudo apt install libasound2t64` (`libasound2` antes do Ubuntu 24.04 e do Debian
  13), ou `sudo dnf install alsa-lib`. Para desempacotar o compilador é preciso o
  `bzip2`. A janela precisa de um driver que desenhe por Vulkan ou OpenGL, que um
  desktop também tem. Onde não há desktop, no Debian e no Ubuntu, isto é tudo:
  `sudo apt install libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon-x11-0 libvulkan1 mesa-vulkan-drivers`.
- **macOS** 11 ou mais novo, em Apple silicon e em Intel. Em Apple silicon o
  compilador roda com o Rosetta, porque a Arduino só o faz para Intel:
  `softwareupdate --install-rosetta`, quando o doctor disser. A Apple mantém o
  Rosetta até o macOS 27.
- **Windows** 10 ou 11, em x86-64. Não é preciso instalar nada antes.

Antes de ser publicada, cada versão é instalada e usada por uma máquina de cada
tipo: Ubuntu 22.04 e 26.04, Debian 12, o Fedora mais novo, Windows Server 2025,
macOS 15 em Intel e 26 em Apple silicon. A janela abre em todas, menos no Fedora,
onde só os comandos são experimentados. O Windows 10 e os macOS mais antigos devem
rodá-la, e ninguém viu isso acontecer:
[conte para nós](https://github.com/3dneweraai/protobench/issues).

Para qualquer outro computador, [compile](#compilar).

## Ninguém o assinou

Um certificado que a Apple e a Microsoft reconheçam custa dinheiro todo ano, e o
Protobench ainda não tem nenhum. Os sistemas dizem isso, cada um do seu jeito. O
checksum diz que o que chegou é o que foi publicado, e não quem publicou: isso é
quem pode publicar uma versão
[neste repositório](https://github.com/3dneweraai/protobench), e as
[execuções](https://github.com/3dneweraai/protobench/actions/workflows/release.yml)
dele mostram como cada uma foi feita.

**macOS.** O que a linha instala abre sem nenhuma pergunta, porque o sistema só
barra o que um navegador marca como baixado. Um macOS recente pode avisar quando
a linha é colada no Terminal: ele faz isso com qualquer comando. Se você baixar o
arquivo pelo navegador e abrir, o macOS diz que não pôde verificar se ele está
livre de malware. Para liberar, ou desempacote no Terminal e tire a marca,

```sh
tar -xzf protobench-aarch64-apple-darwin.tar.gz
xattr -d com.apple.quarantine protobench-aarch64-apple-darwin/protobench
```

ou aperte **OK** e, dentro de uma hora, vá em Ajustes do Sistema, Privacidade e
Segurança, **Abrir Mesmo Assim**. Quando o `xattr` diz que não existe esse
atributo, não há nada a tirar.

**Windows.** O que a linha instala não tem a marca da web, e o SmartScreen não
pergunta nada. Se você baixar o arquivo pelo navegador, ele diz que o Windows
protegeu o computador: **Mais informações**, e depois **Executar assim mesmo**. O
**Controle Inteligente de Aplicativos** (Smart App Control), que está ligado em
alguns computadores que vieram com o Windows 11, é outra coisa: ele não abre
nenhum programa que não seja assinado nem conhecido, venha de onde vier, e não
libera um só. Ali o Protobench não abre, a linha diz isso e não instala nada. Dá
para desligá-lo na Segurança do Windows, Controle de aplicativos e do navegador, o que tira essa
proteção de todos os programas: não pedimos que você faça isso.
[A página](https://protobench.3dneweraai.com/) funciona ali, sem instalar nada.

## À mão

Pegue o arquivo do seu computador e o `SHA256SUMS` na
[versão](https://github.com/3dneweraai/protobench/releases/latest), e confira:
`sha256sum --check --ignore-missing SHA256SUMS` no Linux, `shasum -a 256` e o
arquivo no macOS, `Get-FileHash` e o arquivo no Windows. O único arquivo de que
ele precisa é o `protobench`, onde você quiser pôr. Junto vêm as licenças e o
`THIRD-PARTY-NOTICES.txt`, com o aviso de tudo o que há dentro dele.

## Versões novas

A janela pergunta ao GitHub, no máximo uma vez por dia, se há uma versão mais
nova, e só avisa: [privacy.md](privacy.md#asking-whether-there-is-a-newer-one),
em inglês. Nada se atualiza sozinho.

## Tirar do computador

Apague o comando e a pasta do compilador, que estão na tabela acima, e o que o
Protobench guarda de você: `~/.config/protobench` no Linux,
`~/Library/Application Support/protobench` no macOS, `%APPDATA%\protobench` no
Windows. Essa última tem as versões dos projetos que não estão no GitHub.

## Compilar

Com o [Rust](https://rustup.rs), no Linux, no macOS ou no Windows:

```sh
cargo install --locked --git https://github.com/3dneweraai/protobench protobench
```

No Linux, ele precisa do que o som usa para compilar:
`sudo apt install libasound2-dev` no Debian e no Ubuntu. Depois,
`protobench doctor --fix` busca o compilador.
