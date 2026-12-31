# Maestro 2KB

**English** · [Português](README.pt-BR.md)

<img alt="An Arduino Uno wired to a breadboard with three buttons and a buzzer, a display that draws a melody, a keypad and a strip of lights, on the bench of Protobench" src="docs/cover.png">

**An Arduino Uno that composes music with a transformer, note by note, and plays it while it thinks.**

[**▶ Run it in your browser**](https://paginas.leandroferreira.me/protobench/?open=3dneweraai/maestro-2kb), with no hardware, no account and nothing to install.

[![CI](https://github.com/3dneweraai/maestro-2kb/actions/workflows/ci.yml/badge.svg)](https://github.com/3dneweraai/maestro-2kb/actions/workflows/ci.yml)
[![Code: MIT or Apache-2.0](https://img.shields.io/badge/code-MIT%20or%20Apache--2.0-blue)](#licenses)
[![Hardware: CERN-OHL-P-2.0](https://img.shields.io/badge/hardware-CERN--OHL--P--2.0-blue)](LICENSE-CERN-OHL-P)

<img alt="The bench playing: the display draws the melody note by note, the lights change with each one, and dots of current run along the wires" src="docs/playing.webp">

<sub>Twelve seconds as Protobench draws them, without the sound. The display tells the note and how likely it was, the lights where the attention went, and the dots are the current in the wires.</sub>

The chip has 2,048 bytes of memory and multiplies one byte by another. In it runs what is behind the large language models, small: embeddings, two layers of self-attention with a cache of keys and values, neurons, a softmax and a roll of the die. It learned from the melodies of Bach chorales and old hymn tunes, and no tune is stored in it.

- **Watch what it looks at.** The display draws the melody and, under each note, how much attention it got. A strip of eight lights shows the same for the last notes.
- **Play with it.** Play a phrase on the keypad, and it goes on from there.
- **Turn the knob**, from strict to wild.
- **Teach it.** Two buttons, *more like this* and *less like this*, each do one real step of gradient on the chip. It is kept with the power off.
- **Type a number** on the serial port to hear the tune of that number. With the knob at the same place, and nothing taught, it is the same tune on every machine.

## In numbers

| | |
| --- | --- |
| Weights, of 8 bits, in flash | <!--n:weights-->14,147<!--/n--> |
| The whole program, with them | <!--n:flash-->21,464<!--/n--> bytes, <!--n:flash_percent-->66<!--/n-->% of the flash |
| Memory: variables | <!--n:variables-->1,361<!--/n--> bytes |
| Memory: the stack, at its deepest | <!--n:stack-->203<!--/n--> bytes |
| Memory never used | <!--n:free-->484<!--/n--> bytes |
| Thinking of a note | <!--n:ms-->20.6<!--/n--> ms on average, <!--n:ms_most-->23.9<!--/n--> ms at most, at 16 MHz |
| What it remembers | 32 notes |

Nobody typed these. `make numbers` measures them in [simavr](https://github.com/buserror/simavr), an ATmega328P instruction by instruction, and writes them here.

## How a transformer fits in 2 KB

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/model-dark.svg">
  <img alt="A note is its pitch, its length and its place in the bar, added up. It goes through attention and neurons two times. What comes out chooses the next pitch, and then its length." src="docs/model-light.svg">
</picture>

**A note is one step, and not two.** Its pitch, its length and its place in the bar go in together, as one row of 32 numbers. So 32 notes of memory are 32 rows, and the model thinks once for each note you hear.

**The weights stay in flash.** Only what changes is in memory, and most of that is what the attention remembers: for each of the 32 notes, in each layer, a label to be found by and what it has to tell.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/memory-dark.svg">
  <img alt="A map of the 2,048 bytes of the chip, a square for each: half of them are the memory of the attention, and almost a quarter is never used." src="docs/memory-light.svg">
</picture>

**It was trained in the arithmetic it runs in.** No float ever reaches the chip, and nothing is converted at the end: training runs the chip's own whole numbers, with their rounding and their limits.

**The softmax is in base two.** A score 16 lower weighs half, so `exp` is a table of 16 numbers and a shift.

This is the attention at work. To choose the note in orange, each head looked back at the phrase, and not at the same notes:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/attention-dark.svg">
  <img alt="A phrase it composed, as a piano roll, and under each note how much each of two heads looked at it." src="docs/attention-light.svg">
</picture>

All of it is in [`maestro.c`](maestro.c), in plain C with one loop in assembly. Start at `think`; `attend` is the attention, in about 30 lines.

## Is the attention worth it?

How sure each one is of the next note, in <!--n:tunes_last-->43<!--/n--> tunes that nothing was learned from or chosen by. In bits a note, pitch and length together. Less is better.

| | Bits a note |
| --- | --- |
| **Maestro, as it is on the chip** | **<!--n:bits-->3.47<!--/n-->** |
| The same model, trained with an attention that sees only the last note | <!--n:bits_without-->3.69<!--/n--> |
| The best Markov chain of the 12 tried, with no limit of memory | <!--n:bits_markov-->3.96<!--/n--> |
| Maestro with its attention shut after training | <!--n:bits_shut-->4.66<!--/n--> |

**Does it copy?** The longest stretch a tune of its own shares with any it learned from is <!--n:copied_median-->6<!--/n--> notes in the middle case, and <!--n:copied_most-->9<!--/n--> at most in 100 tunes. For real tunes it never saw, it is <!--n:copied_real_median-->6<!--/n-->, and <!--n:copied_real_most-->8<!--/n--> at most.

**Is it good music?** It keeps time, stays in its key, and mostly sounds like a plain hymn. It has no plan for a whole tune, and now and then it rambles. The tune it opens with, number 1531, was picked by us among its first 3,000. The ones that follow come as they come.

## The proof

A program that is almost right still plays notes. So there is a [reference](model/maestro.py), written from the description and not from the C, and each note of the chip is compared with it: the pitch, the length, and how likely each was.

```sh
git clone https://github.com/3dneweraai/maestro-2kb
cd maestro-2kb
make tools    # a container with the compiler, simavr and numpy, once
make prove
```

In simavr, <!--n:notes_proved-->627<!--/n--> notes in <!--n:runs_proved-->10<!--/n--> runs are all equal: the knob from one end to the other, buttons pressed while it plays, phrases on the keypad, and the assembly against plain C.

A third machine agrees. [Protobench](https://github.com/3dneweraai/protobench) has an engine of its own for this chip, and the whole bench runs on it: <!--n:bench_notes-->135<!--/n--> notes in <!--n:bench_runs-->5<!--/n--> runs, all equal too. Its stack goes <!--n:bench_stack-->203<!--/n--> bytes deep at most, and its checker finds <!--n:bench_problems-->0<!--/n--> problems in the circuit. [CI](.github/workflows/ci.yml) builds it from source and does this again at each change. It also trains the model from nothing, and proves the chip with the new weights.

`make taste` proves the two buttons. Three listeners that are programs, each with a taste of its own, teach eight chips each, and the music has to move their way.

**What is not proved yet:** nobody has run it on a real Uno. If you do, [tell us](https://github.com/3dneweraai/maestro-2kb/issues) what you heard.

## Build it for real

What to buy, as Protobench lists it from the bench:

<!--t:buy-->

| How many | What |
| ---: | --- |
| 1 | Arduino Uno R3, with its USB cable |
| 1 | Breadboard, 400 points |
| 1 | Membrane keypad 4 × 4 |
| 1 | OLED display 128 × 64, I²C (SSD1306) |
| 1 | Potentiometer 10 kΩ |
| 3 | Push button |
| 1 | Resistor 100 Ω |
| 1 | Passive buzzer |
| 1 | Resistor 470 Ω |
| 1 | Light stick, 8 × WS2812B |
| 36 | Jumper wires, male to male |
| 4 | Jumper wires, male to female |

<!--/t-->

<details>
<summary><b>How to wire it, leg by leg</b></summary>

<!--t:wire-->

| Part | Leg | Hole | Goes to |
| --- | --- | --- | --- |
| Keypad KP1 | R1 | h1 | D2 |
| Keypad KP1 | R2 | h2 | D3 |
| Keypad KP1 | R3 | h3 | D4 |
| Keypad KP1 | R4 | h4 | D5 |
| Keypad KP1 | C1 | h5 | D7 |
| Keypad KP1 | C2 | h6 | D8 |
| Keypad KP1 | C3 | h7 | D10 |
| Keypad KP1 | C4 | h8 | D11 |
| Display OLED1 | GND | c2 | GND |
| Display OLED1 | VCC | c3 | 5V |
| Display OLED1 | SCL | c4 | A5 |
| Display OLED1 | SDA | c5 | A4 |
| Potentiometer R1 | 1 | c8 | GND |
| Potentiometer R1 | OUT | c9 | A0 |
| Potentiometer R1 | 2 | c10 | 5V |
| Button S1 | 1 | f13 | A1 |
| Button S1 | 2 | e13 | GND |
| Button S2 | 1 | f16 | A2 |
| Button S2 | 2 | e16 | GND |
| Button S3 | 1 | f19 | D12 |
| Button S3 | 2 | e19 | GND |
| Resistor R2 | 1 | f22 | D9 |
| Resistor R2 | 2 | e22 | B1.+ |
| Buzzer B1 | + | c22 | R2.2 |
| Buzzer B1 | - | c25 | GND |
| Resistor R3 | 1 | f28 | D6 |
| Resistor R3 | 2 | e28 | PX1.DIN |
| Lights PX1 | VCC | c27 | 5V |
| Lights PX1 | DIN | c28 | R3.2 |
| Lights PX1 | GND | c29 | GND |

<!--/t-->

</details>

<img alt="The schematic of the circuit" src="schematic.svg" width="620">

`maestro.hex` is ready to be sent. To compile it in the Arduino IDE, put `maestro.c` in a folder called `maestro`, under the name `maestro.ino`.

## Teach it your music

```sh
make train TUNES=my-tunes.txt
```

It trains from nothing in some minutes on a laptop, with numpy alone, and writes the weights in `maestro.c`. [`model/`](model/README.md) tells how a tune is written, and where the ones it learned from came from.

## Made with Protobench

[Protobench](https://github.com/3dneweraai/protobench) is a free and open simulator of circuits and firmware, in 3D. This is the bench of Maestro open in it:

| The note, on the pin of the buzzer | What the chip says of each note |
| --- | --- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/scope-dark.webp"><img alt="The oscilloscope of Protobench on pin D9: a square wave, with its frequency read under it" src="docs/scope-light.webp"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/plotter-dark.webp"><img alt="The serial monitor of Protobench drawing five curves: pitch, length, chance, sure and heat" src="docs/plotter-light.webp"></picture> |

- **It looks at the circuit while you build**, and says what would burn, what is loose and what to do about it. Here it finds nothing wrong.
- **It stops the chip** at any instruction, and shows the registers, the memory and how deep the stack went.
- **It writes the paperwork.** The shopping list, the wiring and the schematic above came out of it.
- **An AI assistant can use it too**, over [MCP](https://github.com/3dneweraai/protobench/blob/main/docs/mcp.md): build a circuit, run it, read every pin. The proof in CI goes in by that same door.
- **A project is a few files in a repository of yours**, like this one. Nothing is kept anywhere else.

It is early: there is no version to download yet, so it runs in the browser or built from source.

## Change it, and help

[Open the bench](https://paginas.leandroferreira.me/protobench/?open=3dneweraai/maestro-2kb) and connect a GitHub account. What you change becomes a project of yours, in your own repository, and this one stays as it is.

- **Maestro:** play it on a real Uno, teach it other music, or make a note cost less memory. [Issues](https://github.com/3dneweraai/maestro-2kb/issues) and pull requests are welcome; `make prove` says if the notes are still right.
- **Protobench:** a new part or tool is mostly files of its own. [Here is how to add one](https://github.com/3dneweraai/protobench/blob/main/docs/adding-a-feature.md).

## Earlier work

Maestro is not the first transformer on this chip. [arduino-nano-lm](https://github.com/nejdetkadir/arduino-nano-lm) invents Turkish place names on an Arduino Nano, matched bit for bit with its reference on the real board. [UnoLM](https://github.com/simply-ac3/UnoLM) puts an assistant with weights of 3 bits on an Uno. Both came before, both are open, and both are worth reading.

## Licenses

- The code: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), as you like.
- The circuit: [CERN-OHL-P-2.0](LICENSE-CERN-OHL-P).
- The melodies in `model/data`: CC BY 4.0. [Where they come from](model/README.md#what-it-learned-from).
