# Programs of more than one file

[Em português](program-files.pt-BR.md)

In the Arduino IDE a sketch may have other tabs: `pitches.h` with the notes of a
tune, a `.cpp` with what drives a motor. Here they all go in the one text of the
program, each after a line that names it:

```cpp
#include "pitches.h"

void setup() {
  tone(8, NOTE_A4, 500);
}

void loop() {}
//// file: pitches.h
#define NOTE_A4 440
#define NOTE_B4 494
```

What comes before the first of those lines is the program itself. Each file goes
on until the next one begins. They are compiled as the Arduino IDE compiles the
tabs, in the window, in the page and by an assistant, and go wherever the program
goes: in the history, in a link, to GitHub.

- A file is called by a plain name that ends in `.h`, `.hpp`, `.c`, `.cpp` or
  `.ino`. A `.ino` goes on where the sketch ends, as another tab does.
- A library that is not among those of the bench goes the same way, as its `.h` and
  its `.cpp`: the program finds it with `#include <Dial.h>` as it is, or with quotes.
- An error is told by its line of the whole text, and the program stops at lines
  of any of the files.
- A program in plain C may have them too: headers, and other `.c`.

## Bringing a sketch that has them

Paste the sketch, and after it, for each of its other tabs, a line
`//// file: ` with the name of the tab and then what is in it. If one is
forgotten, the error that comes says which.

To take it back to the Arduino IDE, make a tab for each file. The sketch as it is
here does not compile there, for the files have to be in tabs of their own.
