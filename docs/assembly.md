# From the bench to a real table

How it works inside. [The guide](build-it.md) is for whoever builds.

A project that works on the bench is led to a real breadboard, one step at a
time. **Build it for real**, in the panel beside the bench, or the key **D**,
begins it. On a phone it is on the bar, or in the menu at its end.

The bench then has only what is built so far, and what goes in now is marked:
the part, or the wire, and a ring on each hole and pin it goes to, with its
name. The panel says the same in words, with how far it is.

| | |
| --- | --- |
| **Next**, or **→** | it is in: what comes after |
| **Back**, or **←** | the one before |
| **From above**, or **T** | the bench as a drawing, with the letters and the numbers of the holes |
| **Close**, or **Esc** | leaves it, with the bench as it was |

The bench can be turned and brought nearer meanwhile. Nothing on it has power
until all of it is built, as on the table, and then it runs: that is what the
real one should do. How far a project is built is kept on the computer or in the
browser, and it goes on from there the next time. Turning a knob in the project
changes nothing of that. Changing its circuit begins it again.

## What the steps are

`crates/assembly` takes a project and gives the steps that build it by hand: one
part or one wire at a time, each with the holes it goes in. Followed to the end
they are the circuit of the project, and a test does that for every example.

## The order

1. **The boards.** The Arduino with its USB cable out, and the breadboard beside
   it. All else is placed from them. An Arduino Nano goes in the breadboard, so
   that one is laid first, and the step tells the holes of the four pins at the
   corners of the Nano. From there on a hole in line with one of its pins is told
   with the pin.
2. **The parts.** First what only fits across the gap, such as a chip or a
   digit; then buttons and knobs; then from the lowest to the tallest, for a hand
   to reach the holes; and last what stands beside the breadboard. Those of a
   kind go from left to right.
3. **The signal wires**, the ones to the pins of the board after the others.
4. **The ground wires.**
5. **The 5V wires.** The one to the 5V pin is the last of all: until then
   nothing on the breadboard can have power, whatever is still to be placed.
6. **The cable**, after looking it over.

## What a table has that the bench does not

The steps are of the project *as it is built*, `Assembly::project`. It is the
same circuit, net by net, with three things that a hand finds different:

- **A display, a servo or a keypad** goes to its holes by a cable on the bench.
  On a table it takes a wire for each leg, so each one is a step. They are the
  wires the [shopping list](shopping-list.md) counts.
- **A button of an older project** may have both legs in one column, with the gap
  between them. On a real one with four legs [those two are the same
  contact](parts.md#the-push-button): it would be pressed all the time. So one of
  its sides goes two columns away, with what was wired to it. When there is no
  room for that the step says that the place is for a button with two legs. A
  button that stands on its four legs already is built as it stands.
- **A slide switch has three legs**, side by side. It gets the one in the middle
  and one at an end, and the third is in a column with nothing in it.

## What a step says

What to take in hand; for each leg, the hole, by the letter and the number
printed on the breadboard; the side it goes on, where it has one; the bands of a
resistor; and the color of a wire, as the bench shows it. The rails are told by
the row they are beside and about where along it: a real one has fewer holes
than there are columns, and any of them will do.

## Is it right so far?

In the desktop app, and in a browser that reaches a USB port, the panel has **Is
it right so far?** from the first wire to a pin of the board on. It is
[the wiring test](wiring-test.md) of the panel of the real board, asked of what
is built and not of the whole project, with the step that shows as done:
`Assembly::built` gives the circuit after so many steps, and the test plans, runs
and judges with that. What is not there
yet is not missed, and what is there and wrong is told before the rest is built
over it. With all of it built it is **Is it built right?**.

It takes the cable in, and out again before the next step: the panel says so.
With no board, or none that can be reached, the steps are all the same.

A test asks a simulated board at the end of each group of steps, for every
example whose circuit can be tested, and it is found right each time.

## On paper

**Page to print**, in the panel at the first step and at the end, keeps all of the steps as one HTML file among
what is downloaded, and opens it. Each step has its picture, seen from above:
what was there before is faint, what goes in now is whole, and each hole it goes
in is ringed and named. There is a box to tick on each, and the list of what it
takes at the top. It asks for nothing from the network, and it is the same page
at two steps a row on a sheet or on a wide window, and at one on a phone.

`Assembly::page` makes it, and `Assembly::drawing` one picture of it by itself,
as SVG. [The page of a project](project-page.md) has the same one, and an
assistant has the steps as data by the tool [`assembly`](tools/assembly.md).
