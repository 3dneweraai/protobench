# The names of the pins

What is under the pointer, or under a finger that taps it, says what it is and
what it is joined to: "Hole a12, joined to R1 leg 2 and D1 +".

`N`, or "Pin names" in the panel of what is selected, writes the names of all the pins of
what is selected around it at once, each with a line to its pin and with the
hole it is in. No name covers another, and no two lines cross. It works in 3D
and from above, for a part and for the board, until `N` is pressed again.

The words are in `crates/app/src/points.rs`, and where the names go is in
`crates/app/src/callouts.rs`.
