# `send`

Puts the program of a project on the real Uno, Nano or Mega at a port, and reads it back.

With [`ports`](ports.md) and [`hear`](hear.md) it reaches an Arduino on the
desk:

```json
{ "path": "~/bench/lamp.json", "port": "/dev/ttyACM0" }
```

```
Sent 924 bytes to the ATmega328P on /dev/ttyACM0, and read all of them back
equal. The board is running the program.
```

`send` and `hear` take the name of a port, one that `ports` lists, and no other
is ever opened: opening the port of an Uno starts its program over, and what
else may be plugged in is not known. The assistant is told to do either only
when the person asks. A client that asks before a tool changes something asks
before these two. When a port does not open, the answer says what the person can
do, such as the command that lets a Linux account use it. While the serial
monitor of the window hears a board, the port is its own.

A program that ran on the bench can still fail on the desk, for the wiring there
is the person's: [`selftest`](selftest.md) tells where it is not as the project
says, and [`compare`](compare.md) where the board parts from the simulated one.

On a server for strangers it is not there.
