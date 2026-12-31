# Going back in the run

The button with a dot in a ring, on the bar of the run, records what the bench
does from then on, and a line appears under the bench. Dragging along it takes
the whole bench back to that instant: the lights, the displays, what turns, the
meters, the traces of the scope, what the serial monitor had said, and the
buttons, knobs and switches as the hand had them. It stands still there.

- **Go on from here**, or running it in any way, goes on from that instant. What
  came after it is gone, and the window says so. The same happens when something
  is done to the bench there: a button pressed, a knob turned, a line typed.
- **Back to the end of the run** changes nothing: the run goes on later as if
  nobody had looked.
- **Stop recording** forgets all of it.

Beside the instant is the memory the recording takes. It may take 64 MB on a
computer and 16 MB in a page; past that the oldest is let go, and the line starts
later. Changing the circuit or starting over begins another recording.

## What it is, and what it is not

The bench keeps its state every tenth of a second and all that was done to it in
between, and gets to an instant by doing it again from the state before. It is
the same run to the last bit: `docs/architecture.md` says why. The older an
instant is the fewer states are near it, two seconds apart at most, and the
longer it takes to get there.

What the window makes of the run is less exact:

- the monitor goes back to the end of a picture of the screen, about a sixtieth
  of a second;
- lights and meters are averages, and are read again over the last 16 and 100
  milliseconds before the instant;
- the scope keeps the last moves of each voltage. Of an instant older than those
  it shows nothing, until the run goes on.

The code is in `crates/app/src/timeline.rs` for the line, in
`crates/app/src/sim/travel.rs` for what the window knows of the run, and in
`crates/project/src/build/tape.rs` for the bench.
