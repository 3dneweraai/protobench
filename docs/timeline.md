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

## What happened just before this?

With a run recorded, that question is in the inspector of a pin, a hole, a leg or
a part. It takes the bench back to the last time one of its points went high, went
low or was let go of, and says which, when, and where the program was. Asked again
there, it is the time before that one. For a part that burned it is the moment
before it did.

Inside the chip, the arrow beside each thing that is watched does the same for the
last instruction that changed it, with what it held and what it was given. The
bench stands right before that instruction. One that wrote the same value again
is passed over. **One instruction back** (Shift+F9 on
a computer) is beside the other steps.

Where nothing is recorded yet, asking turns the recording on: what happened before
that is not known.

- What the program writes with a function of the core, as `digitalWrite`, is told
  by the line of that function's call only when the program came with its source.
- A search does the run again backwards, a piece at a time. What happened long ago
  takes some seconds to be found, and the window goes on meanwhile.
- A level is read as the chip reads it: under 1.5 V is low and over 3 V is high.

The code is in `crates/app/src/before.rs`, and the search itself in
`crates/project/src/build/tape/back.rs`.
