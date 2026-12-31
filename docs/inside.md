# Inside the chip

The chip in the tools at the top right, or the key I, shows what is inside the
ATmega328P while it runs or stands still: the instruction it is at, the
registers and the status flags, each port bit by bit with the name of its
Arduino pin, the timers and the PWM they make, the converter, the serial port,
the RAM, the EEPROM, and how much of the memory the program and its stack take.
What changed since it last stopped is marked.

With the source of the program there are its variables too, by name, and it is
gone through by lines: a click beside a line in the code stops the program
there, F10 goes to the next line, F11 into the function it calls, Shift+F11 out
of it, and F9 does one instruction. A sketch is gone through by the lines you
wrote. A program that came only as a `.hex`, and any program in a browser, is
shown as instructions and goes on by those.

An assistant can do the same: see [Finding out why](tools/run.md#finding-out-why).
