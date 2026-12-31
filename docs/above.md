# The bench from above

`T`, "From above" in the panel at the side or in the palette, or its button under
the "…" of the bar on a phone, looks straight down on the bench with no
perspective, as the drawings in a book do: rows and columns are straight, the
letters and the numbers of the holes are written large enough to be read, and
each wire has an edge, to be told from the one it goes over. `T` again goes back
to the angle there was before.

All that a hand does in 3D it does there too: it picks parts, drags them, pulls
wires and draws a box around several. One that slides over the empty desk moves
the bench instead of turning it.

The code is in `crates/app/src/above.rs`, and the camera in
`crates/view/src/camera.rs`: one that looks straight down is one with no
perspective, and nothing else says so.
