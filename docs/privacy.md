# What Protobench tells its makers

Nothing, unless you say yes. When Protobench breaks it can make a report of
it, which helps whoever maintains it to find the fault. This is what one of
those has in it, what it never has, and where it goes.

## When it asks

When Protobench breaks, or when a simulation stops by a fault of ours and not
of your circuit, a window says what happened and shows the report. You can send
it, copy it, open an issue on GitHub with the short of it, or say not now, and
the same fault is not asked about again until you open Protobench anew.

- **Send** sends that one report, and nothing else.
- **With my project too** is off each time. Ticked, the circuit and the code
  that were on the bench go with that report, and are shown with it.
- **Send the next ones without asking** is off until you tick it. From then on
  reports go by themselves, never with your project, and the window says when
  one went. To change it, open the menu of the language and find **Send crash
  reports**. If there is no network it gives up without a word.
- **Open an issue** opens GitHub in your browser with the message, the place
  and the last things done already written. Nothing is posted until you post
  it, and then anyone can read it.

On a desktop, what stopped the window is asked about the next time it opens.
Until then the report waits in `stopped.json`, beside Protobench's settings in
your own folder, with the project that was on the bench. Only you can read that
file. It is erased when a window opens and asks, and written again if you close
that window without an answer, or if a report you agreed to did not go. In a
browser the page asks at once, over the bench that stopped, and keeps nothing.

## When you ask

**Report a problem**, in the menu of the language and under Ctrl+K, or F1 on a
desktop, opens the same window with a place to write what you saw. It is there
for what Protobench does not notice by itself: a part that does not behave as
the real one, something that looks wrong. What you write goes as you wrote it,
but for the keys of an account and the folders of your computer, which are
taken out.
With it goes what is listed below, and four things only when you tick them,
each time: your project, a picture of the bench, what a real board did, if you
tested or compared one, and the run. The picture and what the board did are shown
there before they go. What you wrote and did not send is there if you open it again,
until Protobench is closed.

**Report this**, under what a test of the wiring or a comparison found, opens
the same window with what the real board did already ticked, since that is what
you asked to tell. It has what each pin did, or the first lines your program
printed on both boards, and the names of the parts and pins that are not as in
the project. It is there to be read, a click takes it out, and nothing goes
before you press **Send**.

An assistant that works with `protobench mcp` can write such a report too, with
the names of the tools it called in place of what you did. It is given the
text and a link to an issue, to show you, and it sends nothing.

## What a report has

- The version of Protobench, the commit it was built from, and whether it runs
  on a desktop or in a browser.
- The operating system and its version. In a browser: the name of the browser,
  the first number of its version, and the system it says it is on.
- The name of the graphics adapter, the language of the window and its size.
- What went wrong: the message of the fault, the file and the line of
  Protobench's code it was in, and the calls that led there.
- The last 40 things you did, by names that are written in the code of
  Protobench: `placed a part: led`, `started the run`, `opened: the
  oscilloscope`, `clicked on: the inspector`. Of the keys, only those that do
  something in the window, such as `pressed: O`, and none while you type.
- A number drawn at random, and the time.

## What a report never has

- Your GitHub account: neither its name nor the token that speaks for it.
- What you typed anywhere but in the report itself, the names you gave to
  projects and parts, the circuit and the code.
- The folders of your computer. Of the path of a file only what is the same on
  any computer is left, such as `crates/app/src/app.rs`.
- What you see on the screen.

The circuit and the code, the picture of the bench, the run, and what a real
board did, with what your program printed on it, go only when they are ticked, for
that one report.

**With the run too** is off each time as well. Ticked, `run.json` goes: the
circuit, its program and its code, and all that was done to the bench since it was
turned on, which is each button and knob, when, and every line typed to the board.
Where the project is published is taken out of it.
With it whoever gets the report sees the very same run. It is offered when you
tell of a problem and when the simulation stopped, and never after a crash that
closed the window.

## How that is held to

- What you did is told by words that are in the code. The part of the program
  that keeps them takes no other: a text that was typed does not compile there.
- The message of a fault can quote anything, so everything between its first
  quotation mark and its last is taken out. So are paths, addresses of pages
  and mailboxes, accounts, keys, lists of bytes, and every word that is known
  to be yours: the names of the project, of its parts and files, your account,
  your name on the computer.
- If what is yours cannot be known at the moment of the fault, the message
  stays out of the report altogether.
- Tests make reports out of a state full of secrets, and fail if one shows.

It is not perfect: a fault could say something of yours in words nobody
thought of. That is why the report is shown to you, word for word as it would
go, before it does.

## Asking whether there is a newer one

The Protobench that is downloaded as a release asks GitHub, as its window
opens and once a day at most, which release is the newest:
`https://api.github.com/repos/3dneweraai/protobench/releases/latest`, the
address anyone can open. It sends nothing with the question: no account, no
version, nothing of the computer. GitHub sees your internet address, as any
site you open does. The makers of Protobench are told nothing of it.

When there is a newer one, the window says so, and the menu of the language has
a button that opens its page. Nothing is downloaded and nothing changes by
itself. To never be asked for, take the mark off **Tell me of new versions**, in
the same menu. What is built from the source, `protobench mcp` and the other
commands with no window never ask, and neither does the page.

## What compiling asks for

Code you build in the page is compiled in your browser and sent nowhere. The
compiler comes from the site of the page. A sketch that includes NewPing or
LiquidCrystal I2C makes your browser fetch that library from
`downloads.arduino.cc`, since their licenses let nobody else give them, and
Arduino then sees your internet address, as any site does, and not your code.

## What being in the gallery shows

[The public gallery](gallery.md) has nothing of yours unless you say yes, for
each project, by turning on **Show it in the public gallery**. Then anyone sees the name of your account on GitHub and, of that
project, its address, its name, the description of its repository, its picture,
its board and parts, its stars and the day its repository was made. All of that
is public on GitHub already. Whoever is written as `author` in the file is not
shown. When you take the yes back it is gone in about two hours, and we keep no
copy.

Looking at the gallery tells us nothing. The pictures come from GitHub, which
sees the internet address of whoever asks for them, as any site does.

## Where it goes

To [Sentry](https://sentry.io), a service that keeps faults for whoever makes a
program, and only from a build that was given an address there: the page at the
site of Protobench, and the commands of its releases. A build of your own has
none, and sends nothing. A report names nobody, and asks Sentry not to keep the
internet address it came from; like any page you open, Sentry does see that
address while it is being talked to.

The code of all this is in [`crates/report`](../crates/report), and in
`trail.rs`, `faults.rs` and `reports.rs` of `crates/app/src`.
