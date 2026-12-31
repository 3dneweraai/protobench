# Names, locks and several at once

Every part has an `id`, such as `R1`, which wires, the program and assistants
know it by. It can also have a name of your own, up to 40 letters: select it
and press F2, or double-click its title in the inspector. Enter or a click
anywhere else keeps what you typed, Escape gives up, and nothing typed takes
the name away. The name is what the tags on the bench, the measurements and
the oscilloscope show from then on, with the `id` beside it.

Shift+click, or Ctrl+click (Command on a Mac), adds a part to what is selected
or takes it out, and a drag with Ctrl held draws a rectangle that selects the
parts in it. Several are locked, unlocked or removed together. Escape selects
nothing.

With a finger, press a part and hold it: from then on a tap adds a part or
takes it out, and a drag over the empty bench draws the rectangle. A bar says
how many are selected, locks, duplicates or removes them, and ends it with **Done**. Two
fingers still slide the bench and bring it nearer. What a finger presses, such
as a push button, goes on being pressed: start with another part, or with
**Select several** in the inspector.

Drag one of the selected parts and all of them move, as far apart as they were.
The wires between them go along, and a wire to anything else stays in its hole,
as it does when one part is moved. If one of them does not fit, none of them
moves, and the window says why. What is locked stays where it is. The arrow
keys move what is selected by one hole, and by five with Shift, to where they
point on the screen. Each move is one step to undo. Parts that lie on the desk
move together too.

Ctrl+C copies what is selected, with the values, the names and the sides of the
parts and the wires among them, and Ctrl+X takes it off the bench too. Ctrl+V
puts the copy in your hand: it follows the pointer, and a click, or a tap,
leaves it where it fits, with an `id` of its own for each part and the next
number after its name, such as `Porch light 2`. Esc gives up. Ctrl+D duplicates
in one go, to the nearest free place, joined to nothing that was there but the
rails. On a Mac it is Command. The inspector has a button for each. A copy goes
on the clipboard as text, so it can be pasted in another project, in another
window or in a browser; any other text pastes nothing. An assistant duplicates
parts with the tool [`duplicate`](tools/duplicate.md).

The padlock in the inspector, or Shift+L, locks what is selected where it is.
A locked part is not dragged, turned or removed until it is unlocked, neither
by you nor by an assistant. All else goes on: its button is pressed, its values
change, wires go to it. The board and the breadboard have no padlock: the board
never moves, and the breadboard is only taken away with nothing plugged in it.
Names and locks are kept in the project file as `name` and `locked`, and undo
takes them back like any change.
