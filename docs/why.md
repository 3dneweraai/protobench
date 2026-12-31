# Why doesn't it work?

**Why doesn't it work?** (`W`, or the end of the list of problems) opens at the
right of the bench, or from below on a phone. A part is pointed at, or picked from the list of all of them, where
each says whether it does what it is for. Then what it should do is picked, and
for what a button or a sensor should set off, which one.

What it answers is a chain, from what drives the part to what it does. Each step
has what was measured there: a voltage, a current, how often a pin changed, what
the program wrote in the register that makes it an output. It ends at the first
step that is missing, which says what to do. Where a change is certain to cure
it, a button does it, and undo takes it back. That step is outlined on the bench,
and a click on any other goes to where that one is.

A step that nobody tried is told apart from one that is broken: a button that was
not pressed yet is not a wrong circuit.

Nothing of it is read from the text of the program. It is what the chip did, and
what was measured, in the last ten seconds of the run. How it is worked out, and
the table of what each part needs, are in
[architecture.md](architecture.md#why-a-part-does-not-work).

## When it stopped

Ten seconds do not tell when something stopped. With the run being
[recorded](timeline.md), an answer that ends at a pin that stands still has
**When did it stop?** under it. It looks back in the recording for the last change
of that pin, takes the whole bench to that instant and says whether it worked until
then. From there the run can be stepped, looked at or gone on from, as from any
other place of the line. A long recording takes more than one click:
the bench stays where it is, and each looks further back than the one before.

## For an assistant

The tool `why` answers the same as data: see [mcp.md](mcp.md#why-a-part-does-not-work).
