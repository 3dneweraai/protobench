# How accurate it is

`web/accuracy/` is a page that tells what Protobench is compared with, how
close it comes, and what it does not simulate. No number on it is typed: each
was written by a run, and one command makes them all again.

```sh
scripts/accuracy.sh
```

## What is measured

| Measures | Against | Where |
| --- | --- | --- |
| Every instruction of the ATmega328P and of the ATmega2560: registers, flags, stack, memory and cycles | simavr 1.6, and the datasheet where simavr is wrong | `crates/engine-simavr/tests/instructions.rs` |
| Timers, serial port, converter, SPI, I²C, EEPROM, watchdog and sleep | the datasheet | `crates/accuracy/tests/datasheet/` |
| The same, by programs drawn at random from fixed seeds, on both chips | simavr 1.6 | `crates/engine-simavr/tests/simavr.rs` |
| Whole sketches, for an Uno and for a Mega 2560, and the examples, pin by pin and byte by byte | simavr 1.6 | `crates/engine-simavr/tests/simavr/programs.rs` |
| Circuits of a textbook and of the examples | ngspice | `crates/circuit-ngspice/tests/accuracy.rs` |

The ESP32-C3 is not among them: what its engine is compared with is in
[ESP32](esp32.md).

A test that measures makes a `Measure` of `crates/accuracy` and calls its
`keep`, which writes it to the folder `PROTOBENCH_ACCURACY` names. A measure
has cases, and each case says how many things were compared, how many were as
the reference says, the largest distance, and the first few differences.

The sketches are in `crates/accuracy/programs`, each beside the program that
arduino-cli made of it, with the core and the libraries of the image
`tools/avr-tools`. Those of a Mega are in `crates/engine-simavr/tests/mega`.

## The ATmega2560

It is held to simavr by the same comparisons, whose measures end in
`-atmega2560`. simavr 1.6 has less of this chip, and what it has not is held to
the datasheet in `crates/engine-avr/tests/mega*.rs`, which run on every pull
request:

- the analog comparator;
- the pin changes of ports E, J and K;
- the pin timer 1 counts;
- the last byte of the flash read by `ELPM` with Z+, after which simavr leaves a
  bit in `RAMPZ` that the chip has not.

It has room for the voltages of eight analog inputs, and not of sixteen, so the
bridge gives it the eight that the program picks with `MUX5`.

These the chip has and Protobench does not simulate. A program that uses one
stops, and is told which it was:

- the external memory interface;
- the difference of two analog inputs, with or without gain;
- a serial port that is synchronous, an SPI master, or one of many on a line;
- turning a timer or a serial port off in `PRR0` or `PRR1`;
- JTAG and the lock bits, the fuses and the signature read by the program;
- all that is left out of the ATmega328P: the chip as a slave on SPI or I²C,
  timer 2 on a watch crystal, the noise canceler of a capture, and a conversion
  started by a pin, by the comparator or by a capture.

## When it differs from the reference

The datasheet decides who is right. What is wrong in the reference is left out
of the comparison, or allowed for, with the reason in the test and in the words
of the page. What is wrong in Protobench stays in the numbers as a difference,
named in the test with how far it may be, until it is mended.

## The files of the page

- `accuracy.json`: the last run that was published. It is what every night is
  held to.
- `history.json`: the sums of every run that was published.
- `catalogue.json`: what each measure is, in English and in Portuguese. It is
  written by hand, and has no numbers of a run. A test fails when something that
  is published has no words there.

## Every night

The nightly run measures all of it and holds it to `accuracy.json`. It fails
when anything is worse: one more difference, a larger distance, or something
that is no longer measured. When something is better, or new, the summary of
the run says so and tells how to publish it:

```sh
gh run download <run> -n accuracy -D web/accuracy
```

That goes in a pull request like any other change. Every pull request runs
what needs no C library, which is all that is compared with the datasheet.
