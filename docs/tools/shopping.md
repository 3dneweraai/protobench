# `shopping`

Tells what to buy to make the project, or `example:<name>`, on a real table,
and how to wire it by hand: the two tables of [the shopping
list](../shopping-list.md), as data.

`kit` is the address of a page of ours with that same list, where the person
picks a store and [one click fills its cart](../buy-the-kit.md), where the store
lets a link do it. It is the only address in the answer: no store is named, and
no price is told. It is `null` when there is nothing left to buy.

`have` takes what the person already has, each by its `kind` in `buy` and, where
it has one, its `value` after a colon: `["uno", "resistor:220 Ω"]`. That is left
out of `buy` and of `kit`, and stays in the wiring. Something that is not in the
list is refused, with what is.
