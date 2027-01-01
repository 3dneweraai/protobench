# Compiling in the page

[Em português](compiling-in-the-page.pt-BR.md)

In the page, with nothing installed, you change the code of a project, press
**Build** or Ctrl+Enter, and what you wrote runs on the bench. It works for a
program in C and for an Arduino sketch, with the libraries that come with
Protobench. As for anything else you build in the page, a GitHub account is
connected first. One of more than one file has them all in
[the one text](program-files.md).

## Where it is compiled

In your browser. The compiler is avr-gcc itself, with its assembler and its
linker, built to WebAssembly. It runs apart from the bench, which goes on
running the old program until the new one is ready. Your code is sent
nowhere: there is no server that compiles, and so none to pay for, to fill up
or to break into.

The first time, the page fetches the compiler from the same site: 8.4 MB for a
program in C, 9.2 MB for a sketch, and what each library weighs. The panel says
how much came. Nothing of it comes before you first build something, or mark a
line for the program to stop at. The browser keeps it for the next visits,
until there is a newer one.

How long it takes, measured in Chrome with the blink and with a sketch that
moves a servo. It is the compiler alone, with no bench drawn beside it: with one,
on a busy computer with no graphics card, the first time took from 2 to 14 s.

| | First time | After that, C | After that, sketch |
| --- | --- | --- | --- |
| A desktop computer, with the site beside it | 1 to 6 s | 0.1 s | 0.2 s |
| Half a core of it, and a line of 10 Mbit/s | 13 s | 1.5 s | 2.3 s |
| A quarter of a core, and the same line | 21 s | 2.8 s | 4 s |

On that line, 7 to 8 s of the first time are the download.

Two libraries come from somewhere else. The licenses of NewPing and of
LiquidCrystal I2C do not let others give them, so your browser gets them from
`downloads.arduino.cc`, where the Arduino IDE gets them, checks that they are
what they should be, and compiles them. Only a sketch that includes one of
them asks for it, and Arduino then sees the request as any site does.

## What it says

What avr-gcc refuses is shown at its lines, in the words of the compiler, with
what to do about it in the language of the page when it is something common.
The program that was running goes on.

If the compiler cannot be reached, the page says so, says that nothing was
built, and leaves the code as you wrote it. Build again once there is a
connection. A compile that takes more than a minute is stopped, and said: some
code gives a compiler work that never ends.

## The same as on a computer?

A program in C is the one that avr-gcc 14.2.0, built from the same sources for
a computer, makes with the same options and the same C library, 2.2.1. A test
compares every example of the repository, to the last byte. Your own avr-gcc may
be another one, and write the same program with other instructions: the one of
Debian 13 calls itself 14.2.0 and has fixes of after it, and 5 of the 16
examples come out different there.

A sketch does the same and has other bytes. On a computer, arduino-cli builds
it with the avr-gcc that Arduino gives, 7.3.0, and lets the linker optimize the
whole program once more. The page has the same Arduino core, 1.8.8, and the
same versions of the libraries, compiled with 14.2.0 and with no such second
step, so the program is a little larger. The tests that run the sketches on the
bench pass with both.

It compiles for two chips: the ATmega328P, of the Uno and of the Nano, and the
ATmega2560 of the Mega. What is compiled ahead for the second one comes only to
who builds for it.

What is not here: a library that does not come with Protobench, more than one
file, and any other chip.

## What it costs

Nothing by the month. The files are part of the site, 26 MB of it on Cloudflare
Pages, whose free plan charges nothing for the files a page fetches. The largest
has 7.6 MB, and one may have 25. A visit that builds nothing fetches none of
them. In the browser it takes some 700 MB of memory while it compiles.
Two minutes after the last build it leaves the memory, and the next build takes
about a second more to bring it back.

A service that compiles would work too, and this is why there is none. It would
need a machine that is always there, and compiling what strangers send means
running it closed in, with limits of time, memory and how often each may ask. It
would cost every month, stop when it stopped, and read everybody's code. What
it would save is the first download.

## Where the compiler comes from

`tools/avr-web/Dockerfile` makes it from the sources of GCC 14.2.0, binutils
2.43.1, GMP, MPFR and MPC at `ftp.gnu.org`, each by its checksum, with no
change to them, and takes the headers, the C library, the Arduino core and the
libraries from the container of `tools/avr-tools`. The workflow
`browser-compiler.yml` runs it when something there changes, tries what came
out, and keeps it as a prerelease of this repository called
`browser-compiler-` and a number. `scripts/web.sh` fetches the one that
`web/compiler/kept.js` names, by its checksum, into `web/avr/`.

## Its licenses

GCC and binutils are under the GPL, version 3 or later, and are programs
apart from Protobench, which only runs them, as it does on a computer. avr-libc
is under a BSD license, the Arduino core under the LGPL, and each library under
its own. `NOTICE.txt`, beside the compiler on the site and in the notes of its
prerelease, names each of them with its version, its license, the address of the
exact sources and their checksum, and the texts of the licenses are next to it.
Nothing in the sources is changed, so there are no patches to give: the options
they are built with are all in `tools/avr-web`.

## Changing it

Change what is in `tools/avr-web`, put the next number in its `version`, and
merge. A new library is a line in `tools/avr-tools/Dockerfile`, and asks for a
new number too. The page goes on with the compiler it had until, once the
prerelease is there, `kept.js` is given its number and its checksum, which is in
its notes.

```bash
scripts/web.sh                            # the page, with its compiler
PROTOBENCH_NO_COMPILER=1 scripts/web.sh   # the page alone: it says it has none
node --test scripts/compiler.test.mjs     # every example and every sketch
node scripts/web-test.mjs web-test.png compiler   # changing the blink in Chrome
```
