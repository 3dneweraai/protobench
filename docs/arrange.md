# How a circuit is put in order

`crates/arrange` takes a project and gives back the same circuit with less to
it: every part in a better place, and as few wires as it takes. This page says
how that is decided, so that whoever uses it can tell why a part went where it
went, and can trust that nothing else changed.

There are two ways:

- **On a breadboard.** Parts share rows, and power goes through the rails.
- **Direct.** No breadboard: parts lie on the desk in rows, and wires go from
  leg to leg.

## What never changes

- The parts, with their names, values and settings, and the program.
- What is joined to what. The nets of the result are compared with the nets of
  the original, one by one. If any is different, nobody gets the result.
- A locked part. It stays in its holes, or where it lies on the desk, and
  everything else goes around it.
- What the checker finds. An arrangement with more problems than the original
  is thrown away. One with the same problems is not: a missing resistor is part
  of the circuit, and putting things in order does not add it.

A wire that joins nothing, such as one from a pin to an empty row, is left out.
A note stays where it is, and its arrow goes along with the leg it points at. One
that points at an empty hole loses its arrow.

The same project always gets the same arrangement, on any computer and in the
browser. There is no clock in it: it looks for a fixed number of tries, not for
a time.

## What is better

An arrangement is a sum of costs, and the lowest one wins. From what matters
most to what matters least:

1. **Fewer wires.** One wire costs more than anything below it, so none is ever
   added to make things prettier, but for one case: digits are never upside
   down. Legs of the same net go in the same row, and
   a leg can go straight in a rail. When more than one part uses 5 V or ground,
   it goes from the pin to a rail, and from the rail to each part.
2. **Short and straight wires, and few crossings.** A crossing costs as much as
   a wire of 60 mm, and going over a part as much as one of 30 mm. That is what
   brings parts near the pins they use, and near each other when they work
   together. A wire does not start under a part when it can be helped.
3. **Easy to read.** Displays, sensors and chips have their front to you.
   Parts with a + have it on the left. Parts of the same kind are in line. There
   is room between parts for their names, and no part hides another, seen from
   where a bench is first seen: in front, as high as it is far, and a little to
   the left. To be all hidden costs as much as three crossings. Nothing goes under the cable of a display or a motor.
4. **Colors.** Red is 5 V and black is ground. Each other net has a color of
   its own, the same in all of its wires, for as long as there are colors: there
   are seven, and then they start again.

## How it looks for it

Each part has a list of places: every one where a hand could put it, in any row
and column, either way around, along a row, from the front to the back, or
standing over the gap. A push button always goes on its four legs, and nothing
else goes in the four rows of holes they are in, but for what is joined to it.

First, one part after another goes where it costs the least with those already
there. Then parts are moved at random, thousands of times: one alone, two that
are joined, a whole side of the breadboard by a column, or two of a kind that
change places. A move that makes things better is kept. One that makes them
worse is kept now and then, often at first and almost never at the end, because
the way to a better arrangement often goes through a worse one. That is done
again from the start a few times, because luck has a part in it. At the end,
from the best that was found each time, every part tries every other place, for
as long as that helps. The random numbers are always the same ones.

### Wires are drawn before one is chosen

A wire is not drawn as a straight line: it goes around parts, in lanes, with
right angles. To find that way for every wire is far too slow to do for each
move, so the search only guesses it: out of the back pins behind the board, out
of the front ones in front of it, and each in the lane it would have.

The best of each start is then drawn as it would be on the bench, and the one
with fewer crossings **as drawn** is taken, where a part that hides counts as four
of them, and then the one with fewer wires. If wires still cross more than in the
circuit as it was, or a part is behind another, it looks again with other random numbers, up
to three times in all. When even that crosses more, it is said wherever the
result is shown.

### How long it takes

How long it looks goes by how many parts there are: about a thousand moves each
time for a handful of them, and twenty thousand for a full breadboard. `Arranged::steps`
says how many places were looked at, and the tests hold every example to a
limit, so that nobody waits long for it.

It is a search and not a proof: a better arrangement may exist. What is sure is
that the result is the same circuit.

## Without a breadboard

Any number of wires can be clipped to a loose leg, and a pin takes one. So the
number of wires is not up to the arrangement: a net takes one less than the
things it joins. Without rows and rails to share, that is often more than on a
breadboard. What is chosen is the row and the place of each part, which way it
faces, and which leg each wire goes to next, so that the wires are the shortest
that join the net and cross the least.

## Around a board that stands on the breadboard

A Nano stands across the middle of the breadboard, and each of its pins is in a
column. Parts go around it, and nothing goes in a hole it covers. A leg in the
column of a pin is joined to that pin with no wire at all, so that is what is
looked for first. It has only this way: without the breadboard there would be
nothing for it to stand on.

The same search takes a circuit from one board to another. Each net goes to the
pin of the new board with the same name, and everything is laid again around it.
The result is held to the same rule: the same nets, or nobody gets it. What was
clipped, such as the probes of the scope, is let go.

## In the window

The button that arranges is beside undo and redo, and its key is A. Where the
bar has no room for it, it is in the panel of the measurements, and alone under
the bar while that panel does not show. On a phone it can be in the menu of the
three dots. It opens a panel with the two ways, and picking
one changes nothing yet. The bench shows how the circuit would be, running, and
the panel tells how many wires, how many crossings and how much wire there were
and there would be. The other way is one click from there, to compare them.
Who looks at the bench from above goes on seeing it from there.

**Use this** puts it on the bench, as one change: one undo brings back all that
was there. **Keep it as it was**, or Escape, goes back to the bench with nothing
changed. The bars are away until one of them is chosen, because the bench that
shows is not the person's yet. A switch that is flipped on it, to try the circuit,
is not kept either.

When wires would cross more than they do now, the panel says so, with the number
in another color. It happens most without a breadboard, where there are more
wires. The person may still want it, and can use it, but it is not told as
better.

When the circuit is laid that way already and there is nothing to gain, the panel
says so. Fewer wires that cross more are no gain either: then the circuit stays,
and the panel tells what was found and why it is not offered. When it cannot be done, it says why, as below. When something in the
circuit would burn, it says that it still would, and shows the way to the list of
problems.

If the project changes while the panel is open, because an assistant or a file
wrote it, what was found is let go and the two ways are there to pick again.

## For an assistant

The tool [`arrange`](tools/arrange.md) does this to a project file. It
takes the `path` and the `way`, `breadboard` or `direct`, and answers how many
wires there were and there are, how long they are together and how many times
one goes over another, or why it was not done. It is the same on the server that
is open to anybody, where it counts as a run.

It writes the project and nothing beside it, and on this computer how it was is
kept as a version first, so `restore` goes back. When the project is laid that
way already and the best that was found is no better by those three numbers, or
crosses more, nothing is written. When wires cross more than they did, the answer
says so. Nothing is written either when somebody changed the project
while it was looking.

It does not mend the circuit. If something in it would burn, the answer says so,
and `check` tells what. A `build` that tells the parts again places anew the
ones it gives no `legs`, so this comes last. One that gives only the program
leaves everything where it is.

## When it says no

Then nothing changes, and it says which of these it is:

| | |
|---|---|
| `Empty` | There is no part on the bench. |
| `NoRoom` | It did not find room for everything, and names a part that was left out. |
| `Held` | A locked part is in the way. For the direct way, it is locked in the breadboard. For the breadboard, it lies where the breadboard goes, or takes room that something else needs. Unlocked, there is a way. |
| `Pins` | Three or more pins of the board are joined to each other and to no part. A pin takes one wire, so it takes a row of holes to do that, with nothing in it to move. |
| `Stands` | The board of the project stands on the breadboard, as a Nano does, so there is no direct way. |
| `NoPin` | On the way to another board: something is joined to a pin that board has not, and it says which. |
| `Broken` | The project says something that no bench can have, and it says what. |
| `Worse`, `NotTheSame` | The result had more problems, or was not the same circuit. Neither should happen. |
