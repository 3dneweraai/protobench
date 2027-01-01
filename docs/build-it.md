# Build your project on a real breadboard

[Em português](build-it.pt-BR.md)

Your project works on the screen. This leads your hands through building the
same one on a table: one part or one wire at a time, with the hole each leg goes
in. It is for somebody who has never done it.

## Before you begin

- **What it takes.** The cart in the title bar, or the key **B**, has the list:
  the board, the breadboard, each part with its value, and the wires.
- **The project works on the bench.** What is built is what is there, with its
  mistakes. If the title bar shows a warning, see to it first.
- **The USB cable is out.** It goes in at the last step, and nothing on the
  table has power before that.

## Begin

Click on the empty bench, and then on **Build it for real** in the panel beside
it. Or press **D**. On a phone it is on the bar, or in the menu at its end.

The bench is now empty but for the Arduino, and the panel says what to do with
it. An Arduino Nano goes in the breadboard: there you begin with the breadboard,
and the Nano is the step after it. When it is done, press **Next**, or the key **→**.

## One step

Each step is one thing: a part, or a wire.

1. **Take it.** The panel has its picture and its name. A resistor is drawn with
   the colors of its bands, to be told from the others.
2. **Find the holes.** They are ringed on the bench, with their names: `c4` is
   row c, column 4, as printed on the breadboard. **T** shows the bench from
   above, where they are easiest to find.
3. **Put it there.** When it matters which leg goes where, the panel says so:
   the long leg of an LED is the +. Read what has the warning sign beside it
   before you push it in.
4. **Next.** What you put in stays on the bench, and the next thing shows.

**Back**, or **←**, shows the step before. You can close it and come back
another day: it goes on from where you were.

The order is not by chance. The parts go in first, while there is room for your
fingers. Then the wires of the signals, then ground, and the 5V the last.

## Is it right so far?

With the board on the USB cable of this computer, Protobench can feel what is
wired to its pins. From the first wire on, the panel has **Is it right so
far?**. Do the step that shows, put the cable in and test. It says what is
right, or which wire to look at, and marks the place on the bench. Take the
cable out before you go on.

It feels only what gets to a pin of the board, and says what it could not tell.
[How it does that](wiring-test.md) has the rest. In a browser it takes Chrome or
Edge on a computer. With no board there, the steps are all the same.

## On paper, or on a phone

**Page to print**, in the panel at the first step and at the end, makes one file
with every step and its picture. Print it, or send it to your phone and lay it by the breadboard. It
needs no network, and you can tick each step.

The public page of a published project has the same steps, for whoever finds it.

## The last step

Look it over: no two bare legs that touch, and nothing between 5V and GND. Then
put the cable in. If something gets hot or smells, take it out at once.

Send the program from the panel of the real board, with the key **U**. It should
do what the bench beside the panel is doing.

If it does not, take the cable out and go over the steps again. Most of the time
it is a wire or a leg one hole over, an LED the wrong way round, or a rail that
was taken for the other.

## What is not as on the screen

- **A push button in an older project** may show two legs, one on each side of
  the gap. Most real ones have four, and those two would be always joined. The
  steps have it on its four legs, with the wires on opposite corners.
- **A display, a servo or a keypad lies on the table**, with a wire for each of
  its pins.
- **A transistor** has its legs in an order that changes with the maker. Look
  for the data sheet of yours.
- **The rails** of a breadboard have fewer holes than it has columns. The steps
  say near which column, and any hole of that rail does.

[How the steps are worked out](assembly.md) has why each is as it is.
