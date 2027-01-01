# NAME

[Em português](README.pt-BR.md)

Parts for [Protobench](https://protobench.3dneweraai.com), a bench where an
Arduino project is built, run and measured in simulation.

To use them: in Protobench, open "Libraries of parts" and type the name of this
repository, `owner/name`.

| Part | |
| --- | --- |
| `touch_sensor` | A TTP223, which feels a finger |

## Changing one

Each part is a folder in `parts`.

```sh
protobench library try      # builds it, and opens the window on bench/
protobench library pack     # writes protobench.library, which goes in the commit
protobench library check    # says whether it is fit for a version
```

A version is a release on GitHub, with a tag such as `v1.0.0`. The guide is
[Write your own parts](https://github.com/3dneweraai/protobench/blob/main/docs/your-own-parts.md).
