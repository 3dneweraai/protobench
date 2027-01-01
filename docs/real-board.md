# On a real Uno, Nano or Mega

With an Arduino Uno, Nano or Mega 2560 plugged into the computer, the USB sign at the
end of the bar with the clock, or the key U, opens a panel that sends it the program on the
bench. The panel lists what is plugged in by what it is, an Arduino Uno or a
clone by its chip, finds a board that is plugged in while it is open, and says
how far the sending is. Each byte is read back from the board before it is
called sent, and no other tool has to be installed.

When it does not go, the panel says why and what to do: the command that lets a
Linux account use the port, another program that holds it, a cable that only
carries power, the driver of a clone, a board that is another. Only an Uno, a
Nano and a Mega 2560 can be sent to, each with a program compiled for it. A Nano comes with one of two bootloaders, the newer or the
one of older boards and many clones, which listens at another speed: both are
tried, and there is nothing to choose.

The same panel tests what you built. **Test the wiring** feels what is wired to
each pin and tells what is not as in the project: an LED the wrong way round, a
wire one row over, a part that is missing. **Compare with the simulated one** runs
your program on both boards and tells where they part. Either takes the place of
what is on the board for some seconds, and then the program of the project goes
there. A real Mega is not tested yet, and what it prints is compared, not its pins.
[How the test works](wiring-test.md), and
[how the two are compared](real-and-simulated.md).

The serial monitor hears it too: **Real board** in it opens the port, at the rate
the program on the bench speaks at or another you pick, starts the program over,
writes or draws what comes and sends what you type. What the simulated board said
stays apart. The port is let go of when the monitor is closed, and while a program
is sent.

In a browser it works the same in Chrome and Edge on a computer, which have Web
Serial: the browser asks once which port the page may use. There is no compiler
there, so what goes is the program the project came with, or the `.hex` given to
it. Safari, Firefox and phones may have no way to a board, and the panel says
so.

An assistant can do it when you ask: it lists the ports, sends a project to the
one you name, tells what the board prints, tests whether it is wired as the
project says, and tells where it parts from the simulated one. See
[`send`](tools/send.md), [`selftest`](tools/selftest.md) and
[`compare`](tools/compare.md).
