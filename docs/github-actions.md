# Test your firmware in GitHub Actions

[Em português](github-actions.pt-BR.md)

On every push, GitHub compiles your program, runs it on a simulated Arduino, the
Uno, the Nano or the Mega of your project, with your circuit around it, presses the buttons, and looks at the lights. No
board, no account besides GitHub, and nothing to pay for in a public
repository. It takes two files and about five minutes of yours.

## What you need

A project of Protobench in a repository on GitHub. One that you built in the
window is there already: Protobench keeps each project in a repository of
yours, with the circuit in `project.json` and the program beside it. The line
under the name of the project says which.

The steps below are for the example `Blink with a button`: a light, `D1`, and a
button, `S1`, that holds it on.

## 1. Say what must be true

Make the file `tests/button.yaml`:

```yaml
name: The button holds the light on
steps:
  - press: S1
  - expect: { D1: lit }
    within: 100 ms
```

It presses the button `S1` and waits for the light `D1` to be on, for up to
100 ms. The names are those of the parts on the bench. Time is that of the
simulation, so it ends the same on every computer, every time.
[Scenarios](scenarios.md) has all that can be done and looked at: knobs,
sensors, displays, sounds, currents, and what the board says on its serial
port.

## 2. Say when to try it

Make the file `.github/workflows/firmware.yml`:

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

That is for a program in C. For a sketch, a `.ino`, put these two lines in the
place of the one that begins with `run`:

```yaml
      - uses: arduino/setup-arduino-cli@v2
      - run: arduino-cli core install arduino:avr
```

## 3. Push

The run is in the tab Actions of the repository. The first one takes five to
ten minutes, for it builds Protobench from its source; it is kept in the cache
of your repository, and the next ones take about one. What a pull request keeps
is only its own: the main branch builds it once too.

## See it fail once

A test that never failed proves little. Change `lit` to `dark`, push, and the
run goes red:

```text
tests/button.yaml
  FAIL The button holds the light on (100 ms)
       line 4, at 100 ms: expect: {D1: dark}, within: 100 ms
         D1 should be dark. It was lit, with 13.3 mA through it.
```

In a pull request the same words are on line 4 of `tests/button.yaml`. Put
`lit` back.

## More

- **Try the program that is in the repository**, without compiling: leave out
  the compiler and `build: always`. It is quicker, and tells nothing of a
  source that changed after its `.hex`.

```yaml
      - uses: actions/checkout@v7
      - uses: 3dneweraai/protobench@9de07f5dd8a132c180397cb44baab3195a95b088
```

- **The project is in a folder**, or there are several: `project: my-circuit`,
  under `with`, says which, and the step goes once for each.
- **Parts of somebody's library** come by themselves: the project names the
  library and its version, and there is nothing to add here. For one in a
  private repository, give the step a key that reads it:

```yaml
        env:
          PROTOBENCH_LIBRARY_TOKEN: ${{ secrets.PROTOBENCH_LIBRARY_TOKEN }}
```

- **The report for another tool** is in `protobench-report/junit.xml` and
  `report.json`, for a step that comes after with `if: always()`.
- **A larger example**: [Maestro](https://github.com/3dneweraai/maestro-2kb), a
  composer in 2 KB of memory, has four scenarios in
  [`tests/maestro.yaml`](https://github.com/3dneweraai/maestro-2kb/blob/ba2bf43ecb7f8a9ad64037973372d89aa8320ecf/tests/maestro.yaml),
  with its buzzer, its display, its keypad and its knob, run by this action.
- **The command itself**, for steps that come after: give the step an `id`,
  and `steps.<id>.outputs.command` is where it is. Maestro draws its pictures
  with it.
- **On your own computer** it is `protobench test`, in the folder of the
  project.

The 40 letters after the `@` are a commit of Protobench. They name the same
thing for ever: your tests change only when you change them.
