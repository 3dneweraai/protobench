# Where a held thing lands

While a part or the end of a wire is held over the bench, the holes it will take
are lit, and a label beside the pointer says what the end of the wire goes to:
"D13", "R1 leg 2", "5V". When it cannot go there the holes are red, and the
label says why.

- A part lands in the holes under it when it fits, and in the nearest ones it
  fits in when it does not. A chip goes across the gap, and two legs do not go
  where a wire already joins them, which would leave the part doing nothing. A
  push button takes four holes, and all four are lit.
- The end of a wire lands on the pin, the leg or the hole nearest to it. Where
  that hole is taken, it goes in a free one of the same column, which is the
  same point.
- `Alt` holds it free: it lands only right where it is.

The rules are in `crates/view/src/snap.rs`, with no window, and what is shown of
them is in `crates/app/src/landing.rs`.
