# The code of a part

[Em português](part-code.pt-BR.md)

A part whose legs do no more than a resistor, a diode, a transistor or a contact
does needs no code: its `part.json` says it all, by formulas of its settings.
Code is for what has a memory or a clock. It is a WebAssembly module,
`code.wasm`, in the folder of the part, and this page is what it and the bench
say to each other. In Rust, the crate `protobench-part` of
[protobench-parts](https://github.com/3dneweraai/protobench-parts) says it all for
you, and there is nothing below you have to know; any other language that makes
WebAssembly will do as well.

## In `part.json`

```json
"code": {
  "interface": 1,
  "fed": {"by": "VCC", "against": "GND", "volts": 4},
  "hears": [{"level": {"leg": "TRIG", "volts": 2.5}}],
  "passes": true,
  "after": 2e-8,
  "shows": "dots"
}
```

Only `interface` has to be there.

- `fed`: the legs it takes its power from, and the least it works with. Without
  it the bench lets go of its legs and calls it for nothing but `pass` and the
  `wake` it asked for: a clock goes on with its battery. Its memory stays as it
  is, and what forgets with no power forgets by itself, in `fed`. All
  voltages below are told from the leg `against`. A part that says no `fed` is
  always awake.
- `hears`: what is worth a call, one or more of these:

  | Ear | What it says | What it calls |
  | --- | --- | --- |
  | `level` | A `leg` goes high or low, by `volts` or by a `share` of its supply. One number, which it is high above, or two: high from the second up, and then until it is down to the first. Any number of them. | `heard` |
  | `step` | The voltage `between` two legs moved by so many `volts` | `stepped` |
  | `pulses` | How long each pulse on a `leg` was, all of them once the wire is low for `rests` seconds; `volts` or `share` as above | `burst` |
  | `i2c` | A talk on the bus, at the address in the `i2c` of the part | `called`, `take`, `give`, `released` |
  | `spi` | The words on an SPI bus, by the legs in the `spi` of the part; `volts` or `share` as above | `selected`, `swap`, `deselected` |
  | `held` | Something began to hold a `leg`, or let go of it. One that nothing holds is at no voltage at all, which the block says as 0. Any number of them; all start let go of, and are told again when power comes. | `held` |
  | `leaves` | A voltage is not between the two the part said last, where it is nothing to it: that of a `leg`; that `between` two; or of a `pull`, how far that leg stays below what the part pulls it to, which by the ohms of that is how much goes out of it. The bench compares and the part is not called, however often it moves. Up to 8 of them; one call for all that moved together. | `wake` |
  | `volts` | The voltage of a `leg` changed, however little | `moved` |

  The last is the way out for what the others cannot say: with it a part follows
  any wire edge by edge. It is dear, above all in a page.

  Who it is on the bus is the `i2c` of `part.json`, beside `code`:

  ```json
  "i2c": {"address": "0x68", "sda": "SDA", "scl": "SCL", "adds": {"AD0": 1}}
  ```

  `adds` is for a part with legs that change its address: what each adds to it
  while it is above half the supply as the bus starts, at the START. One that
  nothing holds is where the circuit of the part leaves it, so a board that
  pulls it to ground says so in `branches`. The bench does the sum, and the code
  is called for its own address only. Up to 6 legs; a part is refused if two ways
  of wiring them make the same address, or if one makes an address outside of
  0x08 to 0x77.
  The legs of a part on an SPI bus are the `spi` of `part.json`, beside `code`:

  ```json
  "spi": {"sck": "SCK", "mosi": "SDI", "miso": "SDO", "cs": "CS"}
  ```

  One that is only told things has no `miso`, one that only tells has no `mosi`,
  and one with no `cs` is talked to for as long as it has power. The ear,
  `{"spi": {"bits": 8, "volts": [0.8, 2], "gives": 3.3}}`, says how many `bits`
  make a word, from 1 to 16 and 8 when it is not told, and what it sends a 1 as,
  in volts: its supply when it is not told. With `bits` at 1 the part says each
  bit it sends knowing all that came before it, as a converter does that is told
  what to measure in the same word it answers in; it is called that much more.

  The bench takes a bit as the clock rises and sends the next one as it falls,
  the highest first, which are the modes 0 and 3 of SPI. It does not hear the
  modes 1 and 2. What is sent moves `after` the clock, so one that is clocked
  faster than it can answer is read wrong, as a real one is. The bench holds
  `miso` while the part is selected and lets go of it after; the code leaves that
  leg alone. The legs it hears need no `level`, and one is refused; another leg,
  such as the one that tells a command from what goes with it, is a `level` like
  any other, told before the word it goes with.
- `passes`: it does something as time goes by, once a millisecond. What its
  branches resist changes only there.
- `after`: how many seconds after something changes its legs move, as a chip
  takes from a clock to its output.
- `hair`: by how little, in volts, what a leg is pulled to may move and the leg
  stay where it is, up to 0.1; 0 when it is not told. Each move of a leg solves
  the circuit again, and a part that feeds others moves its own ground by that.
- `told_as`: what a run that it stops calls it, where that is not its `id`.
- `shows`: what it has to be looked at or listened to: `characters`, `dots`,
  `lights`, `tone`, `asked`, `knob`, `steps` or `hours`, or a glass in colours as
  `{"picture": {"across": 128, "down": 160}}`, up to 320 dots a side.
- `slot`: `true` for one with a slot for a memory card, which the bench keeps:
  "The card in its slot", further on.

A part with many keys, such as a remote control, says them in the `keys` of
`part.json`, beside `code`:

```json
"keys": {"names": ["1", "2", "3", "OK", "VOL+", "CH-"], "across": 3}
```

They are what is printed on each, row after row, and how many are in a row. A
hand, a scenario and the assistant press a key by its name, and the code hears it
in `pressed`, which it then has to export: always down and then up, however
short. How long a tap counts is for the part to say. Up to 64 keys, each name of
up to 6 letters with no space, and all different, `a` and `A` being the same. The
drawing has one `pressed` with a `key` for each, in the same order, or none at
all: then they are pressed in the inspector. One with only some of them is
refused, and told how many there are of each. No branch of such a part is a
`contact`: for a membrane whose keys close contacts, `keys` is a line with a
letter for each branch, and no code hears them.

## What it exports

`memory`, and `protobench_1`. The number is the version of this page: a module
for another says so before it runs. The rest is there to be left out, but for
what `code` says it hears.

| Export | When it is called |
| --- | --- |
| `protobench_1() -> i32` | Once, first: where its block is |
| `slot() -> i32` | Once, right after, when `code` has a `slot`: where that is in its memory |
| `set()` | Next, and each time a hand sets it to something else |
| `fed(at: i64, is_fed: i32)` | Its power came or went |
| `heard(at: i64, changed: i64)` | Legs it hears the `level` of changed: a mask of which |
| `stepped(at: i64, volts: f64)` | The voltage it hears the `step` of moved, to this |
| `held(at: i64, leg: i32, is_held: i32)` | Something holds a leg it hears that of, or nothing does any more |
| `moved(at: i64, leg: i32)` | The voltage of a leg it hears the `volts` of changed |
| `burst(at: i64, count: i32, rests: i32)` | So many pulses are where it said; `rests` is 0 when they are here only because no more fit |
| `called(at: i64, reads: i32)` | Somebody called its address on the bus |
| `take(at: i64, byte: i32) -> i32` | A byte came; 0 refuses it |
| `give(at: i64) -> i32` | The next byte for who reads |
| `released(at: i64)` | Who called it is done |
| `selected(at: i64) -> i32` | Its `cs` went low: the first word it sends. Without this it sends ones. |
| `swap(at: i64, word: i32) -> i32` | A word came: the next one it sends |
| `deselected(at: i64)` | Its `cs` went high. A word that was cut short is forgotten. |
| `pressed(at: i64, key: i32, is_down: i32)` | A hand holds down one of its `keys`, or lets go of it; told by its place among them, from 0 |
| `wake(at: i64)` | The time it asked for came, or a voltage it hears leave did before it. What it asked for is over by then: it asks again. |
| `pass(span: i64, volts: f64)` | So much time went by, with so many volts across the first of its branches |

Times are in picoseconds from when the bench started. It imports nothing: a
module that asks for anything is refused. So is one with a function that runs by
itself, `start`, and one with more than one global that changes, which would be
a memory that does not go back in time with the rest.

## The block

1,952 bytes of its memory, or more by the last line of this table, wherever it
likes, at a multiple of 8.
Numbers are little endian. A leg and a branch are told by their place in
`part.json`; a mask has the bit of each, the first in the lowest.

| At | What | Who writes |
| --- | --- | --- |
| 0 | 40 `f64`: the voltage of each leg | the bench |
| 320 | 8 `f64`: what each of its `settings` is at | the bench |
| 384 | 4 `i32`: which of each of its `choices` is made, from 0 | the bench |
| 400 | `u64`: the legs that are high, of those it hears the `level` of | the bench |
| 408 | `i64`: when it is to be woken, or below 0 for never. It asks again each time. | the part |
| 416 | 3 `f64`: where what turns in it is, in degrees; how fast it turns, from 0 to 1; 1 if its coil is pulled | the part |
| 440 | `u64`: the legs it says something new of below. The bench clears it. | both |
| 448 | `u64`: the branches it says something new of below. The bench clears it. | both |
| 456 | For each of 40 legs, 24 bytes: an `i32`, the leg it is pulled to, from 1, or 0 to let go; at 8 an `f64`, how many volts above that leg; at 16 an `f64`, by how many ohms | the part |
| 1416 | 64 `f64`: what each branch resists, in ohms | the part |
| 1928 | `i32`, where what it shows is; `u32`, one more each time it shows something new | the part |
| 1936 | `i32` and `i32`: where a text is and how long, for why it goes no further. With any length the run stops and says it. | the part |
| 1944 | `i32` and `i32`: where the pulses of a burst go, and room for how many. Each is a `u64`, in picoseconds. | the part |
| 1952 | Only in one that hears what `leaves`: for each of those, in their order, 24 bytes of three `f64`. The first is what it is at now, by the bench; then from where to where it is nothing to the part, by the part. Until it says so, that is at 0 alone. | both |

A leg is pulled to another leg, and not to a voltage: where the supply goes, it
goes, with nobody asking the part. Ohms are above 0: with anything else the run
stops.

## What it shows

| `shows` | Bytes |
| --- | --- |
| `characters` | 40 `u32`, a bit for each of 80 by 16 dots; 32 bytes, the character in each place; a byte, whether the light behind it is on |
| `dots` | 256 `u32`, a bit for each of 128 by 64 dots; a `u32`, how bright, up to 256, or 0 for off |
| `picture` | A `u32`, how bright the light behind it is, up to 256; another, how it is shown; then a `u16` for each dot |
| `lights` | 8 `u32`, `0xRRGGBB`; three `u32`, how many times they were shown, how many pulses were no bit, and how long the last of those was, in nanoseconds |
| `tone` | Three `u64`, how many times the voltage went up, when it last did and how long after the time before; a `u32`, by how many millivolts |
| `asked` | Three `u32`: how many times it answered, was asked too shortly, and too soon |
| `knob` | Two `i64`, where it is in quarters of a click and the click it is turned to; a `u64`, for how long it waited |
| `steps` | An `f64`, how many steps a motor was told to take and did not, less than none when it was to go backwards; a `u32`, whether coils of it that undo each other are on together |
| `hours` | An `f64`, the time a clock shows, in seconds since 2000, or below 0 while it stands still; then the three `u32` of `asked` |

The dots of a `picture` go row after row from the top left, as the glass is seen:
five bits of red, six of green and five of blue. How it is shown is a sum of bits:
1 for its dots to be seen, without which the glass is all white; 2 for the opposite
of each colour; 4 for red and blue in each other's place; 8 for all or nothing of
each of the three. It is read when somebody looks, and not when the code says it
shows something new: once it said so the first time, it only keeps its memory
right, and a byte that arrives costs no copy.

## The card in its slot

A card has 32 MB, which no part has room for: the bench keeps it, and the part
asks for a block of 512 bytes at a time. Its `slot` is 528 bytes, in this order:

| Bytes | What is there |
| --- | --- |
| `u32` | How often the card was taken out and put in, which the bench writes before each call: with an odd number there is none |
| `u32` | What the part asks for: 1 to have a block read, 2 to have one written, 3 to have some made zeros of |
| `u32` | Which block, from 0 to 65,535 |
| `u32` | For 3, the last of them |
| 512 | The bytes of the block that was read, or is to be written |

It asks for one thing in each call, and it is done as the call ends: what was
read is there in the next one. A block past the last stops the run. How long a
card takes is for the part to say.

The card is formatted as a computer does it, FAT16, and the files on it are of
the project, in the `card` of the part:

```json
{"id": "SD1", "kind": "sd_card", "legs": ["..."], "card": {"LOGS/DAY1.TXT": "21.5\n"}}
```

A name has up to eight letters, a dot and up to three more, which is what the
`SD` library of Arduino knows of. What the program writes is part of the run: it
goes back in time with it, and is gone when the board is turned on again.

## How far it goes

A million instructions for each millisecond of the bench, ten million as it
starts, 1 MiB of memory, 256 KiB of module. One that goes further stops the run,
at the same instruction on every computer.
