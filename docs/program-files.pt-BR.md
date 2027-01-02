# Programas com mais de um arquivo

[In English](program-files.md)

No Arduino IDE um sketch pode ter outras abas: `pitches.h` com as notas de uma
música, um `.cpp` com o que move um motor. Aqui todas vão no texto único do
programa, cada uma depois de uma linha com o nome dela:

```cpp
#include "pitches.h"

void setup() {
  tone(8, NOTE_A4, 500);
}

void loop() {}
//// file: pitches.h
#define NOTE_A4 440
#define NOTE_B4 494
```

O que vem antes da primeira dessas linhas é o próprio programa. Cada arquivo vai
até onde o próximo começa. São compilados como o Arduino IDE compila as abas, na
janela, na página e por um assistente, e vão aonde o programa vai: no histórico,
em um link, para o GitHub.

- Um arquivo tem um nome simples que termina em `.h`, `.hpp`, `.c`, `.cpp` ou
  `.ino`. Um `.ino` continua de onde o sketch termina, como faz outra aba.
- Uma biblioteca que não está entre as da bancada vai do mesmo jeito, com o `.h` e
  o `.cpp` dela: o programa a acha com o `#include <Dial.h>` como está, ou com aspas.
- Um erro é dito pela sua linha no texto inteiro, e o programa para em linhas de
  qualquer um dos arquivos.
- Um programa em C puro também pode tê-los: cabeçalhos e outros `.c`.

## Trazer um sketch que os tem

Cole o sketch e, depois dele, para cada uma das outras abas, uma linha
`//// file: ` com o nome da aba e então o que há nela. Se uma for esquecida, o
erro que aparece diz qual.

Para levá-lo de volta ao Arduino IDE, faça uma aba para cada arquivo. O sketch como
está aqui não compila lá, porque os arquivos têm de estar em abas próprias.
