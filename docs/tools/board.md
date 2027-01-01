# `board`

Makes [a circuit board](../circuit-board.md) of a project, or of
`example:<name>`, that stands on a real Arduino Uno as a shield, and answers in
JSON:

- `every_connection_is_made`: only then can it be sent to a factory;
- `missing`: each connection there was no room for, by its net and the two pads
  it goes between, such as `R1.2`;
- `width_mm`, `height_mm`, `layers`, and `parts_to_solder`;
- `before_ordering`: what the person has to know, such as that no voltage of a
  house may be joined to a relay on it;
- `saved`: the file that was written beside the project, `<name>-board.zip`, over
  none that is there. For an example nothing is written.

A project on another board, such as a Nano, has none made: the answer says so.

With `"files": "gerbers"` or `"files": "kicad"`, the text of those files comes
after, in the order of `files`. They are long.

Nothing is ordered and nothing is sent anywhere. On a server for strangers
nothing is written: the answer has the link where the person opens the project in
the page and saves the board there.
