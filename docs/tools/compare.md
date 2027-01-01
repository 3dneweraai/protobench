# `compare`

Runs the program of a project on the real board at a port and on the simulated
one, and tells where they part and what most likely makes them.

It takes a `path` and a `port`, as [`send`](send.md) does, and may take `ms`,
for how long, 5000 when it is left out and 10000 at most, and the `baud` the
program talks at. What the two print is compared, and the levels of the pins
when the program prints nothing: [the comparison](../real-and-simulated.md) has
how, and what it does not see.

The program the board had is gone after it, so the assistant is told to do it
only when the person asks, and to [`selftest`](selftest.md) the wiring first.

On a server for strangers it is not there.
