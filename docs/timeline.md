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

A red mark on the line is where something that breaks a part began: an LED that
takes too much, a pin asked for more than it gives, a part that burned. It says
what and when under the pointer, and pressing it takes the bench there. In the
palette, **Go to where the problem began** goes to the first of them. What was
wrong already when the recording began has no mark, for when it began is not known.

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

## A run in a file

**Save the run in a file**, on the line of the run and in the palette, keeps all
that was done since the bench was turned on: each button pressed, each knob
turned, each line typed, and when. The project is in it as it was then, with its
program and what that was made from. It works with nothing recorded too, for what
is done to the bench is always written down.

Dropping the file on the window opens it, and so does `protobench run.json` on a
computer. The run is done again from the start, as fast as the computer goes, and
the bench that was there stays until it is ready, or for good if one stops
waiting. Then the line of the run has all of it to go back in, up to as much
memory as a recording takes.

- It is the same run to the last bit, on another system too. The file has a sum of
  all there was on the bench at the end, and the window says so when it is not the
  same: that is what a newer Protobench, with a part that behaves better, makes
  of it.
- It is small: the state of the bench is not in it. A run that nobody touches takes
  some hundred bytes besides the project, for a minute or for an hour. What takes
  room is dragging a knob, and running slower than real time.
- Past fifty thousand things done it is let go of, and can no longer be saved. Some
  fifteen minutes at a hundredth of the speed are that.
- Anybody who opens the file sees what was typed to the board, as the project's
  name and code. A report of a problem has a box for it, which nobody ticks but
  the person. A crash that closes the window goes with no run.

The file is a [`Bundle`](../crates/app/src/bundle.rs), the text of a project with
its program, and its `run` has a version of its own. The code is in
`crates/app/src/again.rs`, `crates/app/src/sim/again.rs`,
`crates/project/src/replay.rs` and `crates/project/src/build/tape/log.rs`.
