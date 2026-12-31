# The VS Code extension

It is in `editors/vscode`. What it does is in its
[README](../editors/vscode/README.md).

## How it is made

- The bench is the browser version, inside the extension. The page of it has a
  policy that lets it load what is in the extension and nothing else.
- The page and the editor talk by `crates/app/src/guest.rs`: the editor gives a
  project and its program, and a line to type; the page gives what the board
  said. Nothing is built by hand there, so it asks for no account.
- The rest is the `protobench` command: `build` compiles, `test --list` tells
  which scenarios there are, and `test --json` tries them.
- A folder that is not trusted has none of it: compiling and running what is in
  a folder is what trusting one is about.

## Making and testing it

```sh
scripts/web.sh            # the browser version, once
cd editors/vscode
npm ci
npm run bundle            # puts the browser version in the extension
npm run build
npm run test:unit
PROTOBENCH_COMMAND=../../target/release/protobench npm test
npm run package           # protobench.vsix
```

`npm test` downloads a VS Code, opens it with the extension on a folder of
examples, and uses it. `PROTOBENCH_VSCODE` names one that is already there. The
CI does the same on a screen that is not there (`.github/workflows/vscode.yml`,
only when what the extension is made of changes), and keeps the `.vsix` and a
picture with each run, as the artifact `vscode`. To try one,
`code --install-extension protobench.vsix`.

## Publishing it

Nothing publishes it, and this is what it takes, once, by the owner:

1. A publisher in the [Marketplace](https://marketplace.visualstudio.com/manage),
   which asks for a Microsoft account. `package.json` calls it `3dneweraai`: if
   the name is taken, it changes there and in `src/test/inside.ts`.
2. Taking `"private": true` out of `package.json`, and giving it an `icon`, a
   PNG of at least 128 by 128.
3. `npx vsce login 3dneweraai`, with a token of that account that may manage
   the Marketplace, and `npx vsce publish --packagePath protobench.vsix` with
   the `.vsix` of a run on `main`.
4. For VSCodium and the editors made from it, the same file goes to
   [Open VSX](https://open-vsx.org): `npx ovsx publish protobench.vsix`, with an
   account of its own.

It is of little use to who has no `protobench` command, and there is no release
of it yet: that comes first.
