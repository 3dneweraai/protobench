# Adding a feature to the window

A feature adds itself from its own files. Outside them it takes two lines, both
in alphabetical order:

1. its `mod` line in `crates/app/src/lib.rs`;
2. its line in `crates/app/src/features.rs`, `&crate::ruler::FEATURE,`.

No other file changes: no test, no document and no list elsewhere names it. Two
features added by two pull requests at once only meet when they are neighbors in
the alphabet.

This is being built in four steps, each one a pull request. What is marked
_(step 3)_ or _(step 4)_ is the design it is going to, and not there
yet; the rest is.

## A whole one

```rust
//! The ruler: how far two holes are from each other.

use eframe::egui::{Key, Modifiers};

use crate::{
    feature::{Action, Feature, Section, Sign},
    theme::icon,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("ruler")
    .actions(ACTIONS)
    .places(&[("ruler", "the ruler")])
    .shows(&[("the ruler", |app| app.ruler_is_open())]);

const ACTIONS: &[Action] = &[Action::new(
    "ruler",
    Section::Bench,
    ["Ruler", "Régua"],
    "measure distance holes medir distancia furos",
    Sign::Icon(icon::RULER),
    |app, _| app.toggle_ruler(),
)
.key(Modifiers::NONE, Key::M)
.on(|app| app.ruler_is_open())];
```

`Feature` and all that goes in it are in `crates/app/src/feature.rs`. What a
feature has none of is left out.

## Actions

Everything a person can ask of the window is an `Action`: the palette lists it,
a key does it, a button of a bar does it. It has:

- an **id**, which people's palettes remember. It is never changed once it is
  out;
- a **section** of the palette, and `.at(n)` for its place there. With no
  `.at`, it comes after the ones that have it, by its id;
- a **name** in English and in Portuguese, that no other action has;
- **other words** for it in both, with no accents;
- a **sign**: an icon, a picture drawn around a point, or a word;
- what it **does**.

And, when it needs them:

- `.on(..)` for what is on or off;
- `.unless(..)` for when it cannot be done now: it answers why, in the language
  being spoken. The palette shows it dimmed, with the reason;
- `.suggested(n)` to be among what the palette offers before anything is typed;
- `.unlisted()` for one that is only a key.

## Keys

A key is the shortcut of an action, and the key does the action itself. All of
them are read in one place, `keys.rs`, from the registry. No feature reads one.

- `.key(modifiers, key)` is the key, which the palette also tells beside the
  name. `.desk_key` is for one that a browser has a use of its own for.
- `.or_key(modifiers, key)` is another one that does the same.
- `.when(keys::hands_free)` lets the key go when it means nothing now. What is
  let go is still there for whoever else may want it. `hands_free` is for what
  must not happen while a part is held.
- `.heard(..)` says where it is heard. With nothing said, that is on the bench:
  not while something is being typed, nor with anything over it. `Heard::Typing`
  is also while something is typed, `Heard::Anywhere` is whatever is over the
  bench, and `Heard::Itself` is for a key that the feature asks for where it
  draws, with `keys::is_pressed(ctx, "its id")`.

When two shortcuts match, the one with more keys held wins: Shift+L locks and L
shows the labels, in whatever order they are declared. Two actions with the same
key do not pass the tests.

## Reports

When something breaks, the person may send a report of what they did, told in
names written in the source and never in words of theirs.

- `places` are the areas a click can land on: the id of the `egui::Area`, and
  what to call it.
- `shows` are the things that open and close, and how to tell whether they are
  open.
- The keys of the actions are told by themselves. `.untold()` is for one that
  says nothing.

## Tools of the MCP server

A `Tool` is one thing an assistant can ask for. The server only runs on a
desktop, so a feature says its tools inside of `on_desk!`, and the code of them
is not in the page:

```rust
pub(crate) const FEATURE: Feature = Feature::new("ruler")
    .actions(ACTIONS)
    .tools(on_desk!(tools::TOOLS));

#[cfg(not(target_arch = "wasm32"))]
mod tools;
```

```rust
//! What an assistant can ask of the ruler, in `ruler/tools.rs`.

use crate::mcp::tool::{Call, Effect, Given, PATH_TOO, Takes, Tool, say};

pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "measure",
    "Measure between two holes",
    "How far two holes of a project are from each other, in millimeters. Also takes \
     `example:<name>`.",
    Effect::Reads,
    |call| say(measure(call)),
)
.takes(&[
    PATH_TOO,
    Takes::new("from", Given::Text, "The hole to start from, such as \"c10\".").needed(),
    Takes::new("to", Given::Text, "The hole to end at, such as \"c14\".").needed(),
])
.for_strangers()];

fn measure(call: &Call) -> Result<String, String> {
    let opened = call.opened()?;
    ..
}
```

- The arguments it `takes` are its schema. Any other, or one of another kind, is
  refused before the tool is called. `PATH` is the project, `PATH_TOO` the
  project of a tool that also takes an example.
- `Effect` says what it does to what is there: `Reads`, `Adds` or `Replaces`.
  A client asks the person before the last two.
- One that changes a project does it by `call.rewrite(|was| ..)`, which is given
  the project there is and answers the one to write. A version is kept before
  and after, and nothing is written over what the person did meanwhile.
- `.at(n)` is its place in the list. With none it comes after the ones that say.
- `.doing(..)` and `.did(..)` are what the window says while an assistant is at
  it, and after. One that writes the project is `Done::Changed`.

**A stranger does not get a tool unless it says so.** The hosted server is open
to anybody, and lists only the tools marked `.for_strangers()`: the others are
not there. A tool that touches this computer, its files, its ports or its
network is not marked. One that is marked reaches a project only by its `Call`,
and says with `.at_most(n)` how long a list may be. `.not_for_strangers(why)` is
for one that a stranger may expect, and is told why it is missing.

## A button in a bar _(step 3)_

`entries` has one `Entry` for each button: the bar (`Bar::Project` on the left,
`Bar::Run` in the middle, `Bar::Views` on the right), its order there, the id of
the action it does, and when it gives up its room. The picture, the name, the
key told in it and whether it is lit all come from the action.

A feature does not measure the window. The bars are measured as they are drawn,
and what does not fit goes in their "more" menu, the first to leave first.

## A side panel _(step 3)_

`panel` is what shows in the column at the right, and from below on a phone: its
title, whether it is open, and what draws it. Opening one puts the others away,
in one place. A feature never names the state of another.

A large sheet over the bench is declared the same way. While one is open the
keys are its own, and Escape puts away only what is on top.

## State _(step 3)_

What a feature keeps is a type of its own that has a `Default`, in its own file,
and is reached with `app.kept::<ruler::State>()`. There is no field to add to
`App`.

## Tests

They go in the file of the feature. What every feature has to be is tested over
the registry, and there is nothing to add there: ids and names that are its own,
both languages, a key that no other has, a report that can name it. The feature
tests what is its own:

- that its tools are there, and whether a stranger gets them:
  `has("measure", true)`, from `mcp::tool::tests`;
- that its words find it: `finds(&[("measure", "ruler"), ("régua", "ruler")])`,
  from `palette::tests`;
- what it does, and how it looks, in a window test. These are
  `#[ignore = "needs a GPU, or lavapipe"]` and run in the CI, which keeps their
  pictures.

## Document and browser test _(step 4)_

What the feature is goes in `docs/<feature>.md`, with a section for each of its
tools, and what is checked of it in a browser in
`scripts/web-tests/<feature>.mjs`.

## What the CI runs

A pull request that adds a feature touches `lib.rs` and gets the whole of it:
see [ci.md](ci.md).

## What not to do

- Do not name the state of another feature: not to close it, not to ask about
  it.
- Do not read a key: declare it.
- Do not add a constant for how wide a window has to be.
- Do not list or count features, tools, keys or actions in a test or a
  document.
