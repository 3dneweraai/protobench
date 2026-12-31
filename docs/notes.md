# Notes on the bench

`M`, or "New note" in the panel at the side, puts a note on the part that is selected,
or on the bench with none. It has one of four colors, and up to 280 letters.
One on the bench may point at a pin, a hole or a leg, with an arrow. A note is
moved by hand, and one of a part goes where the part goes: when it is moved,
copied with a group, or taken away.

The notes also show in the margin of the schematic, as high as the part they
are about. A picture of the schematic that is saved does not have them.

## Where they are kept

In the file of the project, and so they are public in a project that is
published, where its README lists them too. A report of a problem never has
them, unless the project itself is sent with it.

A part has its own in `notes`. The ones of the bench are written in the first
part as `bench_notes`: an older Protobench reads the file and leaves them out,
and would refuse a file with a field it does not know outside a part. With no
part on the bench they are in `notes` of the project.

An assistant reads and writes them: see [mcp.md](mcp.md).

The model is `crates/project/src/note.rs`, how it is filed is
`crates/project/src/filed.rs`, and the window is `crates/app/src/notes.rs`.
