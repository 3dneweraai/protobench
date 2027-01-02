# Escreva suas peças

[In English](your-own-parts.md)

Uma peça que o Protobench não tem pode vir de qualquer pessoa. Você a escreve
numa pasta, guarda num repositório seu no GitHub, e quem escrever o nome desse
repositório tem a peça na bancada. Se o repositório for privado, só você e quem
você der uma chave têm.

Esta página escreve uma do zero: um sensor de toque, o TTP223.

## Começar

Você precisa do [Protobench no seu computador](install.pt-BR.md), numa versão depois
da v0.1.0. Num terminal:

```sh
protobench library new minhas-pecas
protobench library try minhas-pecas
```

O primeiro faz uma biblioteca que funciona, com o sensor de toque dentro. O
segundo abre a janela com o sensor numa protoboard. Clique no sensor, ponha o
dedo nele pelo painel, e a luz da placa acende.

Na primeira vez, a janela pede o seu GitHub, como faz para montar qualquer coisa. O
projeto de teste fica no seu computador: nada dele é publicado.

O que há na pasta:

| | |
| --- | --- |
| `library.json` | Como a biblioteca se chama, a licença e que peças ela tem, na ordem em que aparecem |
| `parts/touch_sensor/` | A peça |
| `bench/` | Projetos para testá-la, com os [cenários](scenarios.md) que provam que funciona |

## O que uma peça diz

Tudo sobre uma peça está na pasta dela. Mude um dos arquivos e rode
`protobench library try` de novo para ver.

O `part.json` é o que ela é para o circuito. Estas são as pernas do sensor, na
ordem em que ficam na fileira, e o que a mão pode fazer com ele:

```json
"settings": [
  {"name": "touched", "rest": 0, "unit": "yes_or_no", "new": 0,
   "hand": {"name": ["A finger on it", "Um dedo em cima"],
            "ends": [["Nobody", "Ninguém"], ["A finger on it", "Um dedo em cima"]]}}
],
"legs": [
  {"name": "GND"},
  {"name": "IO", "pushes": true},
  {"name": "VCC"}
],
"branches": [
  {"between": ["VCC", "GND"], "how": "supply", "ohms": 1000000}
]
```

`pushes` diz que a perna empurra o fio, e assim o verificador avisa quando um pino
que é saída está ligado nela. `"pushes": {"ohms": 220}` diz que ela faz isso por um
resistor próprio, e um LED nela não precisa de outro. `branches` é o que há entre duas pernas: aqui, o que
o chip gasta da alimentação. Uma resistência pode ser uma fórmula dos ajustes,
como `"1e5 * pow(10, -2 * light)"`. Um sensor que é só uma resistência não precisa
de mais nada, nem de código.

Todo texto que uma pessoa lê está em inglês e em português, sempre aos pares.

| Arquivo | |
| --- | --- |
| `part.json` | As pernas, o que há entre elas, quanto a peça aguenta, como ela fica |
| `drawing.json` | Como ela é, em milímetros, a partir do meio das pernas |
| `symbol.json` | Como é desenhada num esquema, e o que ela é no KiCad: se nada de lá servir, dê qualquer nome depois de `Protobench:`, e o símbolo e a pegada dela são feitos sozinhos |
| `guide.json` | O que se conta dela: o que faz, como, do que precisa, como se liga |
| `practice.ino` | O primeiro sketch para testar com ela |

Uma pegada feita assim tem as duas fileiras de um chip a 7,62 mm uma da outra,
como elas ficam por cima do vão da protoboard. Se a peça de verdade é mais larga,
diga quantos furos: `"stands": {"holes": "chip", "rows": 6, "placed": 0}`.

O jeito mais rápido de fazer outra é copiar a pasta de uma peça parecida: [todas as
nossas](https://github.com/3dneweraai/protobench-parts/tree/main/parts) são assim.
Dê à pasta e ao `id` o mesmo nome novo, e ponha esse nome no `library.json`.

## O que ela faz no tempo

O TTP223 não responde na hora: ele olha o dedo de poucos em poucos milissegundos,
e quer que algumas olhadas concordem. Isso pede memória e relógio, então esta
peça tem código, em `code/src/lib.rs`:

```rust
fn wake(&mut self, bench: &mut Bench, at: Time) {
    bench.wake_at(at + EVERY);
    let is_touched = bench.setting(TOUCHED) > 0.5;
    if is_touched == self.is_on {
        self.other = 0;
        return;
    }
    self.other += 1;
    if self.other == LOOKS {
        (self.is_on, self.other) = (is_touched, 0);
        self.tell(bench);
    }
}
```

A bancada acorda a peça na hora que ela pediu. A peça olha o que a mão ajustou, e
puxa a perna para o VCC ou para o GND. É tudo o que ela alcança: as próprias
pernas e os próprios ajustes. Ela não tem arquivo, nem rede, nem relógio além do da
bancada, e por isso uma execução é igual toda vez.

Para mudar o código você precisa do [Rust](https://rustup.rs); `try`, `pack` e
`check` compilam quando ele mudou. Qualquer linguagem que gere WebAssembly serve:
nesse caso, você mesmo põe o `code.wasm` na pasta da peça. [O código de uma
peça](part-code.pt-BR.md) tem tudo o que a bancada e a peça dizem uma à outra.

Tire os números do datasheet da peça, e diga no código de onde vieram. Uma peça
que responde mais rápido que a de verdade faz um projeto que só funciona na
simulação.

## Prove que funciona

Em `bench/` há um projeto com o sensor, e `bench/tests/touch.yaml` diz o que tem de
acontecer:

```yaml
- set: U1
  touched: yes
- expect: { L: dark }
  for: 20 ms
- expect: { L: lit, pin 2: high }
  within: 100 ms
```

```sh
protobench library pack minhas-pecas
protobench library check minhas-pecas
```

`pack` escreve `protobench.library`, o arquivo único de que a biblioteca é
carregada. `check` diz se ela está pronta para uma versão: o código começa, o
arquivo é feito do que há nas pastas, toda peça está em algum projeto de `bench/`,
e todo cenário passa.

Num projeto de `bench/` a biblioteca se chama `this/library`, porque ela pode ainda
não ter um repositório.

## Publique

1. Ponha a pasta num repositório no GitHub, com o `protobench.library` dentro.
2. Faça uma release, com uma tag como `v1.0.0`.

Quem quiser as peças abre "Bibliotecas de peças" no Protobench e escreve
`dono/nome`. O projeto guarda o commit e o hash do arquivo, então uma versão nova
sua não muda nada nele até a pessoa pedir. Sem nenhuma release, vem o último
commit.

Para mudar uma peça: mude, `pack`, `check`, commit, e faça outra release. Não tire
uma peça nem um ajuste de uma biblioteca que outras pessoas usam: um projeto que
tem aquilo não vai para a versão nova, e diz que peça falta.

**Num repositório privado**, a biblioteca é só sua. O Protobench pede uma chave que
lê só aquele repositório e diz como criá-la. Num terminal e na Action do GitHub, a
chave vai em `PROTOBENCH_LIBRARY_TOKEN`.

## Para entrar na nossa lista

Publicar uma biblioteca não passa por aprovação nenhuma. Mantemos uma lista, no fim
desta página, das que olhamos. Para entrar nela:

- `protobench library check` passa, e os cenários testam o que cada peça faz, e não
  só que ela está ali.
- Cada peça é uma que dá para comprar, e os números são do datasheet, com o link no
  README.
- Os textos estão certos nas duas línguas.
- O repositório é público, tem uma licença que deixa qualquer pessoa usar, e tem uma
  release.

Abra [uma issue](https://github.com/3dneweraai/protobench/issues) com o nome dela.
Estar na lista diz que ela foi olhada naquele dia, e nada sobre as versões que
vierem depois.

| Biblioteca | |
| --- | --- |
| [3dneweraai/protobench-parts](https://github.com/3dneweraai/protobench-parts) | As que vêm com o Protobench |
