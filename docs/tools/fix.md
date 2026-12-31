# `fix`

Cures one thing that is wrong, by its `id`, where a change is certain to: turns
a part around, or puts in the resistor that is missing.

What [`check`](check.md) tells has a `fix` when a change surely cures it, and
this tool, given the `id`, does it. Before it is offered, each change is tried
on a copy of the project and looked at again: what was wrong has to be gone,
and nothing else may have gone wrong. It turns an LED, a diode or an
electrolytic capacitor around, puts 220 Ω in line with an LED, and 10 kΩ from
the pin of a button to 5V or to GND. The window offers the same ones, as a
button in its list. Where it is not certain, such as with no room on the
breadboard or with a part that is locked, `fix` is `null` and the `cure` is
only told.

A `fix` writes only the project, and what the person did stays. If they change
it while it is being looked at, nothing is written, and the answer asks to look
again.

A version is kept before and after it, to [go back](history.md) to.
