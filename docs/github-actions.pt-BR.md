# Teste seu firmware no GitHub Actions

[In English](github-actions.md)

A cada push, o GitHub compila o seu programa, roda num Arduino simulado, o
Uno, o Nano ou o Mega do seu projeto, com o seu circuito em volta, aperta os botões e olha as luzes. Sem placa, sem outra
conta além da do GitHub e sem pagar nada num repositório público. São dois
arquivos e uns cinco minutos seus.

## O que é preciso

Um projeto do Protobench num repositório do GitHub. Um que você montou na
janela já está lá: o Protobench guarda cada projeto num repositório seu, com o
circuito em `project.json` e o programa ao lado. A linha embaixo do nome do
projeto diz qual é.

Os passos abaixo são para o exemplo `Pisca com botão`: uma luz, `D1`, e um
botão, `S1`, que a mantém acesa.

## 1. Diga o que tem de ser verdade

Crie o arquivo `tests/button.yaml`:

```yaml
name: The button holds the light on
steps:
  - press: S1
  - expect: { D1: lit }
    within: 100 ms
```

Ele aperta o botão `S1` e espera a luz `D1` acesa em até 100 ms. Os nomes são
os das peças na bancada. O tempo é o da simulação, então o resultado é o mesmo
em qualquer computador, sempre. [Scenarios](scenarios.md), em inglês, tem tudo
o que dá para fazer e olhar: potenciômetros, sensores, displays, sons,
correntes e o que a placa diz na serial.

## 2. Diga quando testar

Crie o arquivo `.github/workflows/firmware.yml`:

```yaml
name: Firmware
on: [push, pull_request]
permissions:
  contents: read
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - run: sudo apt-get update && sudo apt-get install -y gcc-avr avr-libc
      - uses: 3dneweraai/protobench@9de07f5dd8a132c180397cb44baab3195a95b088
        with:
          build: always
```

Isso é para um programa em C. Para um sketch, um `.ino`, ponha estas duas
linhas no lugar da que começa com `run`:

```yaml
      - uses: arduino/setup-arduino-cli@v2
      - run: arduino-cli core install arduino:avr
```

## 3. Faça o push

A execução aparece na aba Actions do repositório. A primeira leva de cinco
a dez minutos, porque compila o Protobench a partir do código; ele fica no cache
do seu repositório, e as próximas levam cerca de um. O que um pull request
guarda é só dele: o ramo principal também compila uma vez.

## Veja falhar uma vez

Um teste que nunca falhou prova pouco. Troque `lit` (acesa) por `dark`
(apagada), faça o push, e a execução fica vermelha:

```text
tests/button.yaml
  FAIL The button holds the light on (100 ms)
       line 4, at 100 ms: expect: {D1: dark}, within: 100 ms
         D1 should be dark. It was lit, with 13.3 mA through it.
```

Ou seja: `D1` deveria estar apagada, e estava acesa, com 13,3 mA passando. Num
pull request, as mesmas palavras aparecem na linha 4 de `tests/button.yaml`.
Volte para `lit`.

## Mais

- **Testar o programa que está no repositório**, sem compilar: tire o
  compilador e o `build: always`. É mais rápido, e não diz nada de um código
  que mudou depois do `.hex`.

```yaml
      - uses: actions/checkout@v7
      - uses: 3dneweraai/protobench@9de07f5dd8a132c180397cb44baab3195a95b088
```

- **O projeto está numa pasta**, ou são vários: `project: my-circuit`, dentro
  de `with`, diz qual, e o passo se repete para cada um.
- **Peças da biblioteca de alguém** vêm sozinhas: o projeto diz qual é a
  biblioteca e a versão, e não há nada a acrescentar aqui. Para uma num
  repositório privado, dê ao passo uma chave que a leia:

```yaml
        env:
          PROTOBENCH_LIBRARY_TOKEN: ${{ secrets.PROTOBENCH_LIBRARY_TOKEN }}
```

- **O relatório para outra ferramenta** está em `protobench-report/junit.xml` e
  `report.json`, para um passo que venha depois com `if: always()`.
- **Um exemplo maior**: o [Maestro](https://github.com/3dneweraai/maestro-2kb),
  um compositor em 2 KB de memória, tem quatro cenários em
  [`tests/maestro.yaml`](https://github.com/3dneweraai/maestro-2kb/blob/ba2bf43ecb7f8a9ad64037973372d89aa8320ecf/tests/maestro.yaml),
  com o buzzer, o display, o teclado e o potenciômetro, executados por esta
  action.
- **O próprio comando**, para os passos seguintes: dê um `id` ao passo, e
  `steps.<id>.outputs.command` diz onde ele está. O Maestro desenha as imagens
  dele assim.
- **No seu computador** é `protobench test`, na pasta do projeto.

As 40 letras depois do `@` são um commit do Protobench. Elas apontam sempre para
a mesma coisa: os seus testes só mudam quando você muda.
