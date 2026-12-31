# `test`

Tries the [scenarios](../scenarios.md) beside a project, or one that is given,
on `example:<name>` too, and tells which passed and why the others did not.

It takes a `path`, and the files of the folder `tests` beside the project are
tried. With a `scenario`, which is the text of one, that one alone is tried and
goes in no file. `only` names which to try.

```
1 passed, 0 failed.
```

A scenario that fails is an answer, and one that cannot be read is an error,
with the line and what may go there.

On a server for strangers a `scenario` has to be given: none is kept there.
