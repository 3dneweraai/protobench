# NAME

[In English](README.md)

Peças para o [Protobench](https://protobench.3dneweraai.com), uma bancada em que
um projeto de Arduino é montado, roda e é medido em simulação.

Para usar: no Protobench, abra "Bibliotecas de peças" e escreva o nome deste
repositório, `dono/nome`.

| Peça | |
| --- | --- |
| `touch_sensor` | Um TTP223, que sente um dedo |

## Mudar uma

Cada peça é uma pasta em `parts`.

```sh
protobench library try      # compila, e abre a janela com o que há em bench/
protobench library pack     # escreve protobench.library, que vai no commit
protobench library check    # diz se está pronta para uma versão
```

Uma versão é uma release no GitHub, com uma tag como `v1.0.0`. O guia é
[Escreva suas peças](https://github.com/3dneweraai/protobench/blob/main/docs/your-own-parts.pt-BR.md).
