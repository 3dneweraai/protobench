# Scenarios

A scenario says what a person does on the bench and what must then be true. It
is a text file, kept with the project in `tests/`, and tried as often as anyone
wants.

```yaml
# tests/button.yaml
name: The button holds the light on
steps:
  - press: S1
  - expect:
      D1: lit
      pin 8: high
    within: 50 ms
  - release: S1
  - expect:
      D1: { blinks: about 2 Hz }
    within: 2 s
```

Every example of the repository has one, in `examples/<name>/tests/`.

## In the window

"Scenarios" in the palette opens the ones of the project that is on the bench:
those in `tests/` beside its file, or those that came with an example. Each goes
on a bench of its own, just turned on, at the pace you choose, and every step
says how it went. One that fails stands where it did, with what was seen in the
place of what was expected. "Try them all" goes through all of them with
nothing to be seen, as `protobench test` does.

What a scenario does stays there: your bench is as you left it. The files are
read again as they are written, so they can be edited beside the window.

They are among the files of the project too (F): typed in there, a scenario
goes in its file, and what is wrong is told on its line as you type. Those that
came with an example are only read.

"Record" turns the board on again and takes note of what you press, turn, flip
and type, with its times, until "Stop". It becomes `tests/recorded.yaml` beside
the project, or, where the project is not a file of this computer, a text that
is copied for you to paste. What must be true after each thing is yours to say:
with no `expect`, a scenario only plays.

## Time

Time is that of the simulation, a millisecond at a time from when the board is
turned on. The bench is a calculation: it has no clock and no chance in it. A
scenario does the same things at the same instants on any computer, and ends
the same. The tests of `crates/scenario` try each scenario of the examples
twice and compare all of what came of it.

## A file

The file is YAML. `---` on a line of its own begins another scenario, which
starts with the board turned off and on again and every part as the project has
it.

| | |
| --- | --- |
| `name` | What it is called. Left out, it is called as the file is. |
| `steps` | What is done and expected, in order. |
| `always` | What must be true from the first millisecond to the last, written as under `expect`. |
| `dangers: allowed` | For a circuit that is meant to be wrong. Without it, a scenario fails as soon as something would break on a real table: an LED with no resistor, 5 V joined to ground. |

A text with a `#`, or that begins with a sign such as `*` or `>`, goes between
quotes.

## What is done

A part is called by its id, such as `S1`, or by the name it was given, when no
other has it.

| Step | |
| --- | --- |
| `wait: 500 ms` | Lets time go by. Times have their unit: `ms`, `s` or `min`. |
| `press: S1` | Holds down a button, or the knob of an encoder, until `release: S1`. |
| `press: S1`, `for: 100 ms` | Presses it and lets go. |
| `press: KP1`, `key: 5` | A key of a keypad, with `for` or until it is released with the same `key`. |
| `press: KP1`, `keys: 1234` | One after the other, 100 ms each and 100 ms apart. |
| `press: U1`, `key: VOL+` | The same for any part with keys, by what is printed on each. Where one has more than one letter, `keys` has a space between two: `keys: 1 2 OK`. |
| `type: on` | Types a line to the board and presses Enter, once the program listens. |
| `set: R1`, `turn: 80%` | Sets a part at once. |
| `set: R1`, `turn: 80%`, `over: 2 s` | Takes it there little by little. |

What is set, by the part:

| Part | |
| --- | --- |
| Potentiometer | `turn: 80%` |
| Light sensor | `light: 20%` |
| Temperature sensor | `celsius: 31` |
| DHT11, DHT22 | `celsius: 24`, `humidity: 70%` |
| Clock | `time: 2027-01-01T06:59:55`, `battery: no`, `celsius: 31` |
| Distance sensor | `cm: 12` |
| Motion sensor | `moving: yes` |
| MPU6050 | `roll: 30`, `pitch: -10`, `yaw: 90`, in degrees, `push_x: 0.5`, `push_y`, `push_z`, in g, `celsius: 31` |
| Switch | `closed: yes` |
| Encoder | `position: 3`, in clicks |

## What must be true

Everything under one `expect` is true at the same instant.

- `within: 2 s` waits for it for up to that long. Without it, it must be true a
  millisecond after what was done before.
- `for: 1 s` wants it to stay true for that long.

| What is looked at | It is | It has |
| --- | --- | --- |
| An LED, `L` for the one on the board | `lit`, `dark`, `blinking` | `blinks: 2 Hz` |
| RGB LED | the same | `color: red`, `blinks` |
| Digit of seven segments | `lit`, `dark` | `shows: 7` |
| Display of two lines | `lit`, `dark` | `shows: Hello`, on any line, or `shows: [first, second]` |
| Display of dots | `lit`, `dark` | `dots: above 100`, how many are lit |
| Display in colours | `lit`, `dark`: the light behind it | `color: blue`, that of most of its dots; `dots: above 100`, how many are of another |
| Strip of lights | `lit`, `dark` | `colors: [red, any, "#0000ff"]` |
| Servo | | `angle: 90°` |
| Motor | `turning`, `stopped` | `speed: above 80%` |
| Relay | `pulled`, `released` | |
| Buzzer | `sounding`, `silent` | `sounds: 440 Hz`, one with no oscillator |
| Shift register | | `outputs: 1000 000x`, from Q7 to Q0 |
| Any part | `burning` | `current: below 20 mA`, `peak`, `voltage` |
| `pin 9`, `pin A0` | `high`, `low`, `floating` | `voltage`, `duty: 50%`, `frequency: 490 Hz`, `current`, `peak` |
| `serial` | | `prints: ready`, `prints: [one, two]`, `does not print: error` |
| `problems`, `dangers` | `none` | `found: no-resistor:D1` |

`problems` are those the window lists, and `dangers` the ones among them that
would break something.

An amount is `2 Hz`, `about 2 Hz`, `above 3 V`, `at least 3 V`, `below 20 mA`,
`at most 20 mA`, `between 2 and 3 V`, `2 to 3 V`, `20 mA ± 2` or
`20 mA ± 10%`. One alone has some slack: 10% of a current or of a frequency, 5%
of a voltage, 5 points of a percentage and 3° of an angle.

In a text to look for, `*` is anything, `<number>` is any number and
`<20 to 25>` is one between those two: `T = <20 to 25> C`. `<*>` is an
asterisk. A line that was found is not found again by the next `prints`.

## How it is measured

- A light is as an eye sees it: the average of the last 20 ms. More than 0.3 mA
  is lit, and less than 0.05 mA is dark.
- A current and a voltage are as a meter shows them: the average of the last
  100 ms, and never of what came before the last thing that was done. `peak` is
  the most there was since then, with every pulse in it.
- The current of a supply is what it gives, and that of a chip what it takes in,
  with what its outputs give.
- A blink takes three times of coming on to be one.
- A pin is `high` or `low` when it was so for all of the last millisecond.

## From a terminal

```sh
protobench test                 # the project of this folder
protobench test examples/blink  # of that one
protobench test ada/blink       # of a repository on GitHub
```

It needs no window, no screen and no graphics card. It ends with 0 when all
passed, with 1 when one failed, and with 2 when something could not be tried: a
file that is not a scenario yet, a program that did not compile, no scenario at
all.

| | |
| --- | --- |
| `--scenario NAME` | Only that one, by its name or its file. It may be given again. |
| `--junit FILE` | What came of it, as `JUnit` writes it, for a CI. |
| `--json FILE` | The same with each step, for a program. |
| `--pictures FOLDER` | The bench as it was when each one failed. This does need something to draw with. |
| `--vcd FOLDER` | What every pin did in each one that failed, from when the board was turned on to that moment, to the cycle. `GTKWave` and `PulseView` open it. |
| `--list` | Tells which scenarios there are, as JSON, and tries none. |
| `--build` | Compiles the program first, always. |
| `--no-build` | Never. |

With neither of the last two the program is compiled when its source, the
`.ino` or the `.c` beside it, was written after it. That takes `avr-gcc` or
`arduino-cli`: `protobench doctor` tells whether one is there.

`protobench build` only compiles. `protobench run --for 5s --serial` runs a
project and writes what the board says, and `protobench check` tells what is
wrong with its circuit.

## From an assistant

The tool [`test`](tools/test.md) tries the scenarios beside a
project, or one that the assistant has just written and gives as `scenario`,
which goes in no file. `only` names which to try. The answer is what the
terminal shows. A scenario that fails is an answer, and one that cannot be read
is an error, with the line and what may go there.

## In GitHub Actions

[Test your firmware in GitHub Actions](github-actions.md) goes through it step
by step, [em português](github-actions.pt-BR.md) too.

```yaml
- uses: actions/checkout@v7
- uses: 3dneweraai/protobench@COMMIT
  with: { project: my-circuit }
```

`COMMIT` is the whole name of a commit of this repository, all 40 letters of
it: what it names never changes. The lines that failed are marked in the files
of the pull request, what came of it is in the summary of the run, and
`protobench-report/junit.xml` is there for a step that wants it.

What is tried is the `.hex` that is in the repository. To compile it from the
source beside it, install a compiler in a step before, `sudo apt-get install -y
gcc-avr avr-libc` for a program in C or `arduino-cli` with the core
`arduino:avr` for a sketch, and add `build: always`.

The first run builds Protobench from the source of the version of the action that
was asked for, in some ten minutes, and keeps it in the cache of the repository:
the next ones take seconds.
