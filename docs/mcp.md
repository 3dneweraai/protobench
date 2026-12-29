# Building with an assistant

`protobench mcp` speaks the Model Context Protocol on its standard input and
output, one JSON-RPC message a line. It is the same program as the window, so
what an assistant builds and measures is what you see when you open the file.

```json
{ "mcpServers": { "protobench": { "command": "protobench", "args": ["mcp"] } } }
```

With Claude Code: `claude mcp add protobench -- protobench mcp`.

The window tells the same, with where the program is on your computer already
filled in and a button to copy it: the star in its title bar, **Build with
AI**. To have `protobench` as a command:

```sh
cargo install --locked --git https://github.com/3dneweraai/protobench protobench
```

## What it can do

Five tools, made to take few words and few turns.

| Tool | What it does |
| --- | --- |
| `parts` | Tells every kind of part, its legs and settings, the board's pins, and the examples. |
| `read` | Reads a project, or `example:<name>`, as `build` takes it, with its firmware's source and what is joined to what. |
| `build` | Writes a whole project: the parts, what is joined, and the firmware in C. |
| `run` | Runs it for a time, pressing buttons, turning knobs and typing to the serial port on the way, and tells what every part did. Can return a picture. |
| `show` | Opens the project in the window, once: the window follows the file. |

The window that `show` opens follows the project file. Each time `build`
writes it again, the bench changes to what it holds now, with its new program,
and what was there comes back with undo: the person watches the circuit being
made, and touches it at any point. The same goes for a file opened by hand
with `protobench my-project.json` and edited in an editor. With a GitHub
account connected, what is built this way is kept there like any project made
by hand, with the program and the C it was compiled from.

`parts`, `read` and `run` change nothing and say so (`readOnlyHint`), so a
client can let them go without asking each time.

`build` asks only what a person would say: which parts, and which legs and
pins are one point.

```json
{
  "path": "night-light/night-light.json",
  "name": "Night light",
  "parts": [
    { "id": "R1", "kind": "light_sensor" },
    { "id": "R2", "kind": "resistor", "ohms": 10000 },
    { "id": "R3", "kind": "resistor", "ohms": 220 },
    { "id": "D1", "kind": "led", "color": "yellow" }
  ],
  "nets": [
    ["5V", "R1.1"],
    ["A0", "R1.2", "R2.1"],
    ["GND", "R2.2", "D1.-"],
    ["D9", "R3.1"],
    ["R3.2", "D1.+"]
  ],
  "code": "#include <avr/io.h>\nint main(void) { ... }"
}
```

It finds a place for each part on the breadboard and lays the wires, power
along the rails. A part given with its `legs` stays where it is, and `wires`
given are kept, so a circuit made by hand is changed without being laid again.
`"layout": "loose"` leaves out the breadboard. Nothing is written when
something is wrong: an unknown leg, a part with no room, a program that does
not compile. The answer says what.

`run` answers with what a meter would read, averaged over each stretch:

```
At 0.300 s, after 300 ms:
  R1 potentiometer ohms=10000.0 turn=0.9: -500 µA, -4.50 V
  R2 resistor ohms=220.0: 7.72 mA, 1.70 V — pulsed too fast to see, on about 90% of the time, peak 8.71 mA
  D1 led color=white: 7.72 mA, 2.54 V — pulsed too fast to see, on about 90% of the time, peak 8.71 mA
  S1 button: 0 A, 5.00 V, not held
  pins now: D2 5.00 V, D9 4.78 V, A0 4.50 V
```

With it come what the board said on its serial port, and what a display
shows. A step `{"type": "on"}` types a line to the board, as a serial monitor
does.

And `DANGER` for what would burn on a table: an LED with no resistor, a
pin asked for more than it gives, a short.

## Compiling

Firmware is C for avr-gcc, with avr-libc. The server looks for a compiler in
this order:

1. the program named by `PROTOBENCH_AVR_GCC`;
2. `avr-gcc` on the path (`gcc-avr` and `avr-libc` on Debian and Ubuntu);
3. Docker, with the image `protobench-avr-tools`, or the one named by
   `PROTOBENCH_AVR_IMAGE`. It runs with no network.

```sh
docker build -t protobench-avr-tools tools/avr-tools
```

With none of them, `build` still works for a circuit with firmware already
compiled, or with none: the chip then does nothing.

## What it does not do

It does not ask the model anything, and it does not need a network: it is a
bench for an assistant, not an assistant. It writes only the files it is told
to: the project, `<name>.c` and `<name>.hex` beside it.
