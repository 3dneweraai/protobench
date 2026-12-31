# Adding a feature to the window

A feature adds itself from its own files. Outside them it takes two lines, both
in alphabetical order:

1. its `mod` line in `crates/app/src/lib.rs`;
2. its line in `crates/app/src/features.rs`, `&crate::ruler::FEATURE,`.

No other file changes: no test, no document and no list elsewhere names it. Two
features added by two pull requests at once only meet when they are neighbors in
the alphabet.

## A whole one

```rust
//! The ruler: how far two holes are from each other.

use eframe::egui::{Color32, Key, Modifiers, Painter, Pos2, Ui, Vec2};

use crate::{
    app::App,
    bars::{Bar, OnBar},
    column::Column,
    feature::{Action, Feature, Section, Sign},
    theme::Glass,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("ruler")
    .actions(ACTIONS)
    .places(&[("ruler", "the ruler")])
    .shows(&[("the ruler", |app| app.is_in_column(&COLUMN))])
    .column(&COLUMN)
    .bar(&[OnBar::new("ruler", Bar::Views, 75).leaves(20)]);

const COLUMN: Column = Column::new("ruler", App::ruler_panel);

const ACTIONS: &[Action] = &[Action::new(
    "ruler",
    Section::Panels,
    ["Ruler", "Régua"],
    "measure distance holes medir distancia furos",
    Sign::Drawn(ruler),
    |app, _| app.toggle_column(&COLUMN),
)
.key(Modifiers::NONE, Key::M)
.on(|app| app.shows_in_column(&COLUMN))];

/// Its sign: a rule with its marks.
fn ruler(painter: &Painter, middle: Pos2, ink: Color32) {
    ..
}

/// What it keeps.
#[derive(Debug, Default)]
struct Ruler {
    from: Option<String>,
}

impl App {
    fn ruler_panel(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let ruler = self.states.get_mut::<Ruler>();
        ..
    }
}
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
- a **sign**: drawn around a point by a function in the feature's own file. The
  font of icons has only the ones already in use, and a new one in it is a file
  two features would both change;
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
  draws, with `keys::is_pressed(app, ctx, "its id")`.

When two shortcuts match, the one with more keys held wins: Shift+L locks and L
shows the labels, in whatever order they are declared. Two actions with the same
key do not pass the tests.

## Reports

When something breaks, the person may send a report of what they did, told in
names written in the source and never in words of theirs.

- `places` are the areas a click can land on: the id of the `egui::Area`, or the
  name of the `Column`, and what to call it.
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

## A button in a bar

```rust
    .bar(&[OnBar::new("ruler", Bar::Views, 75).leaves(20)])
```

That is all of it for most: the id of the action it is the button of, which bar
(`Bar::Project` at the left, `Bar::Run` in the middle, `Bar::Views` at the
right) and its place there. The sign, the name, the key told in it, whether it
is lit, whether it can be pressed and what it does come from the action. Leave
room between the numbers, as the others do.

**Say when it leaves.** With `.leaves(step)`, it goes to the "more" menu where
the bars have no room, the lowest step first. To choose one by, and not to be added to:

| Step | What leaves |
| --- | --- |
| 5 | the words of the count of problems: the number stays |
| 6 | what puts the circuit in order: to the panel at the right, and to the menu on a phone |
| 7 | what records the run: to the panel at the right, and to the menu on a phone |
| 10 | the shopping list, and the button of a new project |
| 20 | the labels, the current, the inside of the chip and the schematic |
| 30 | the real board |
| 40 | what searches everything |
| 50 | the speeds: the one it goes at stays, and opens the others |

One that says nothing never leaves, and takes its room from all the others: a new
button says a step. The sound and what runs and stops the bench never leave, and a
test holds them to it. Nor does one that has a menu: it would not open from inside
another. A feature does not measure the window. The bars are
measured in every frame, in `bars.rs`, and a step is taken only when that makes
room.

When it needs more:

- `.lit(..)`, `.called(..)`, `.signed(..)` and `.does(..)`, where the button is
  not as the action says;
- `.mark(..)` for a dot on it, when there is something to be seen;
- `.after_a_line()` for the first of a group;
- `.when_wide()` and `.when_narrow()`, for what only one of them has;
- `.menu(Menu::new(margin, draw))` for what opens under it. The action opens it
  too, with `app.open_menu("ruler")`;
- `OnBar::own(..)` for what is not a button: it says how wide it is and draws
  itself.

What measures goes beside the oscilloscope and not on a bar: `Bar::Instruments`
puts its button in the head of that panel, with its name where there is room for
words. It is always its action that is done there: the rest of an `OnBar` but
`.lit(..)` is not for it.

## A side panel

It shows where the inspector is, and comes from below on a phone:

```rust
pub(crate) const FEATURE: Feature = Feature::new("ruler")
    .column(&COLUMN)
    ..

const COLUMN: Column = Column::new("ruler", App::ruler_panel);
```

The function draws it, in the room it is given, on `glass.panel(..)`. One thing
stands there at a time, and that is seen to in `column.rs`: `app.toggle_column`
and `app.open_in_column` put away what was there, `app.clear_column()` is for
the button that closes it, and `app.shows_in_column(&COLUMN)` is whether it
shows. Something that is asked about comes over it, and gives the place back.
Escape closes it by itself.

## A sheet

What is over all of the bench, in the middle of the window, is a `Sheet`:

```rust
    .sheet(Sheet::new(|app| .., |app| .., App::ruler_sheet))
```

whether it is open, what closes it, and what draws it, in an `egui::Modal`.
While it is open no key does anything on the bench behind it, and Escape closes
only what is on top.

## State

What a feature keeps is a type of its own that has a `Default`, in its own file.
There is no field to add to `App`: it is made the first time it is asked for.

```rust
app.states.get::<Ruler>()
app.states.get_mut::<Ruler>()
```

What has to be done in every frame, with nothing of it showing, goes in
`.each_frame(App::ruler_frame)`.

## In the place of the bench

What takes the window for a while, with another bench in the place of the
person's and no bars, says `.stands_in(App::ruler_frame)`: it draws, and answers
whether it did. The circuit put in order, the one that is being built and an
older version are such. `app.look_around(..)` draws the bench that is only
shown, and `app.history.stand_in(..)` keeps it from being saved as theirs.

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

## Documents

What the feature is goes in `docs/<feature>.md`. The folder is the index: do not
add it to the README.

Each tool has a page, `docs/tools/<tool>.md`: its name as the title, what it is
for, and what its answer means. A tool that strangers are not given ends with
this line, and a test holds the pages to what the tools say:

```
On a server for strangers it is not there.
```

## Browser test

What is checked of it in the page goes in `scripts/web-tests/<feature>.mjs`,
which `scripts/web-test.mjs` finds by itself:

```js
// The ruler comes up beside the bench, and asks GitHub for nothing.

export const order = 65;

export const test = async (web) => {
  await web.open();
  await web.press("ruler");
  await web.save("ruler", await web.settled());
  if (web.asked.length) throw new Error("GitHub was asked for something");
};
```

`open` begins a visit with an account and nothing else kept, or with what it is
told. `press` is a click on the button of the bars that has this name, wherever it
stands, `type` a key, `save` a picture of the window beside the others, and
`asked` what the page wanted from GitHub, which never leaves: `answer` says what
it gets. An error the page logs fails the test. All of it is in
`scripts/web-page.mjs`. Nothing is left for the next test to find, so the order
only says when it runs. With the page built,
`node scripts/web-test.mjs ruler.png ruler` runs that one.

A test that fails there is tried once more from the start. If it then passes, it
waited for a moment and not for the thing it means, and the run says so (in a
pull request, as a warning beside the check): mend the test, the run is not
stopped by it. A test that fails twice fails the run.

In the checks two browsers run side by side, each with its own page, and each
takes the next test that waits, so a test cannot count on which ran before it
or on being alone on the machine. On your computer it is one browser;
`LANES=2 node scripts/web-test.mjs web-test.png` asks for two.

## What the CI runs

A pull request that adds a feature gets the unit tests, its own window tests
and those of what holds for every feature: see [ci.md](ci.md).

Two pull requests can each be green and not compile together: one moves
something, the other reads it where it was, and no line of the two clashes. A
green check is of the `main` there was when it ran. So before merging one that
touches `crates/app`, join it to the `main` of now and compile that.

## What not to do

- Do not name the state of another feature: not to close it, not to ask about
  it.
- Do not read a key: declare it.
- Do not add a constant for how wide a window has to be.
- Do not list or count features, tools, keys or actions in a test or a
  document.
