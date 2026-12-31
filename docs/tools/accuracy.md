# `accuracy`

How close the simulated board and circuits come to the datasheet of the chip, to
simavr and to ngspice: how many things were compared, how many came out the
same, how far the others were, and what is not simulated.

```json
{ "about": "analogRead" }
```

With nothing, it answers a line for each measure and the list of what is not
simulated. With `about`, a word or the name of a measure, it tells the cases of
what has that word, the first differences of each, and why they are there. What
was never measured has no number, and the answer says so.

The numbers are the ones of [the page](https://3dneweraai.github.io/protobench/accuracy/),
as they were when this version of Protobench was made: the answer says the day
and the commit they were measured at. [How they are measured](../accuracy.md)
has the rest.
