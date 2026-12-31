# `rewind`

Goes back in the last `run` of a project, to find out why something happened. It
answers when that was, what it was before and after, and the line and the
instruction the program was at, and reads what is asked for as it was then.

- `before` is what to go back to the last change of: a point (`D9`, `R1.1`,
  `c10`), a part, a variable or a register, `instruction`, or `danger` for the
  first time something took more than it takes. Asked again, it is the change
  before that one; `times` goes back by many at once.
- `to` goes to an instant, in seconds since power-on.
- `read` takes the same names as a `read` step of [`run`](run.md).

It is the same run, to the last bit, and nothing of it is lost by looking.
[`run`](run.md) with `continue` goes on from where it was left, and then what came
after is gone. A run that stopped at an error can be gone back in too.

What a program writes again with the same value is no change. The instruction told
beside a pin is the one right before it moved: a pin that a timer moves, or a
button, was not moved by it.

A run may take 16 MB to be gone back in. In a long one the oldest is let go, and
it says so when asked for more. How it is done is in
[Going back in the run](../timeline.md).

On a server for strangers it is not there.
