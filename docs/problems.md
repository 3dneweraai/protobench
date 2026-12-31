# What is wrong with a circuit

While you build, the button under the run controls counts what is wrong: an LED
with no resistor, 5V joined to GND, a part the wrong way around, a leg left
loose, a button with nothing that holds its pin, a wire that goes to a row with
nothing else in it. A click on it, or the key P,
lists all of it, the worst first, each with what to do about it. A click on one
goes to its part on the bench and says why it matters. There is a mark over each
of those parts too, and a click on the mark opens the list at it. What would
burn on a real table is told apart from what only does not work, and from what
is just worth knowing. Where a change is certain to put it right, the list has a
button that does it: turn the part around, or put in the resistor that is
missing. Undo takes it back. It is looked at again with each change, and while the
circuit runs, by what goes through its parts and pins.

An assistant gets the same list from the tool [`check`](tools/check.md), and the
same cures from [`fix`](tools/fix.md).
