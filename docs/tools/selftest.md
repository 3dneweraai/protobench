# `selftest`

Feels what is wired to the real board at a port, and tells what is not as the
project says.

It takes a `path` and a `port`, as [`send`](send.md) does:

```
The board is not wired as the project says.
1. D1 is the wrong way round: its long leg goes in d12.
```

A test program of ours takes the place of the one on the board for some
seconds, and then the program of the project goes there. So the assistant is
told to do it only when the person asks. A circuit that is not safe to test is
refused, with why, and a wire that no pin reaches is not felt:
[the wiring test](../wiring-test.md) tells what is safe and what is seen.

On a server for strangers it is not there.
