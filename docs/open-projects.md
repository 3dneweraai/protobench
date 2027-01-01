# Open projects

Everything made with Protobench is open, on a desktop or online.

- **The license is required.** A project file names one of the open licenses
  below, and one that names none, or another, does not open.
- **The author is optional.** `author` may be a name or be left out. An
  anonymous project is just as open. Published, it still shows the account it
  was published from: see below.
- **The window shows both**: in the panel of GitHub, under the name of the
  project, and to whoever stops the pointer on the line under the name in the
  title bar.

| License | For |
| --- | --- |
| `CERN-OHL-P-2.0` | Hardware, permissive |
| `CERN-OHL-W-2.0` | Hardware, changes to it stay open |
| `CERN-OHL-S-2.0` | Hardware, what is made from it stays open |
| `MIT`, `Apache-2.0` | Mostly firmware, permissive |
| `CC-BY-4.0`, `CC-BY-SA-4.0`, `CC0-1.0` | Documents and drawings |

## How a project becomes public

On GitHub, by itself. The window asks for a GitHub account before anything is
built, and from then on each project of the person's is kept in a public
repository of theirs. GitHub hosts it, moderates it, and keeps its history;
Protobench keeps nothing of anyone's on a server of its own.

- **One repository for each project**, named after it: `Luz com dimmer` goes
  to `ada/luz-com-dimmer`. In it are `project.json`, with the parts and the
  wires; the program, in Intel HEX; what the program was made from, when that
  is known; a picture of the bench, `preview.png`; the circuit as a schematic,
  `schematic.svg`; the text of the license; and a README, with
  [what to buy and how to wire it](#the-readme).
- **The window says where it is kept**, always. Under the name of the project
  is one line: the repository, how the two stand, and the account, as
  `ada/luz-com-dimmer · kept · @ada`. It says less when there is less room,
  the repository first, and all of it to a screen reader and to whoever stops
  on it. A click on it opens the panel of GitHub, where the repository is a
  link. What it can say: kept, going now, goes in a moment, not sent, not
  kept yet, someone else's, not kept, unlinking.
- **It is sent by itself.** A project that is the person's own goes twenty
  seconds after the bench stops changing, or after two minutes of building
  with no stop. An example as it comes, an empty bench, and a project of
  someone else that was only looked at are not sent: nothing in them is the
  person's. Flipping a switch or turning a knob is not building.
- **Nothing is written over that did not come from it.** A project goes to the
  repository it names, when that is one of the account's. Any other gets a
  new one, `name-2` when `name` is taken. A commit goes on top of what is
  there and is never forced: what someone pushed by hand stays, and so does a
  README somebody wrote in.
- **Nothing is ever deleted.** Protobench does not delete a repository and
  does not ask GitHub for the permission to.
- **Anyone opens one** by its address, `owner/name`: in the window, with
  `protobench owner/name` on a desktop, or by a link, in a browser. Changed,
  it becomes a project of whoever changed it, in a repository of their own.
- **It is found by its topic.** Every one of these repositories carries the
  topic `protobench`, so GitHub lists them all, and the window shows the
  person's own and everyone's.

`crates/publish` does all of it and has no window in it, so a program can
publish and open projects the same way.

### Browsing the projects

`Browse projects`, in the panel of GitHub under the name of the project, opens
them over the bench: the person's own, in `Mine`, and everyone's.

- **A card says what a project is**: its picture, its name, whose it is, when
  it last changed, how many parts it has, whether what its program was made
  from is there, its stars, and what its owner wrote about it on GitHub. The
  one on the bench is marked.
- **Only what is a project is listed.** Anyone can put the topic on any
  repository, so the `project.json` of each is read before it shows, and one
  with none, or with one that does not open, never does.
- **The search looks at names, owners and descriptions**, accents and
  capitals aside, first in what already came and, while there is more on
  GitHub, there too. An address, `owner/name` or a link of GitHub, opens the
  project that is there: pasted, at once; typed, with Enter.
- **They come thirty at a time**, the last changed first, by name or by
  stars. What came is kept while the window is open, so opening them again is
  instant; the button beside the one that closes asks GitHub again.
- **Of one's own**, a card can open, be renamed, have its link copied, show
  on GitHub and be unlinked, whether it is on the bench or not. **Of someone
  else's**, it opens as a copy to work on.
- **Work that is not on GitHub yet is asked about** before another project
  takes its place, and undo brings it back.
- **What goes wrong is said in place**: no network, and GitHub asking to wait,
  with when it answers again. What had come stays.
- **By the keyboard**: `/` goes to the search, the arrows from card to card,
  Enter opens and Escape closes.

### The README

It is written when the repository is made: the picture, the link that opens
the project in a browser, its license, its files, what there is to buy, how to
wire it, and a link to [the page where it is bought](shopping-list.md#where-to-buy)
with the list in it.

- **It follows the project while nobody wrote in it.** Protobench knows it by
  writing it again from the project as it was kept, and comparing.
- **Once somebody wrote in it, it is theirs**, and is left as it is. Only the
  lists at its end go on following the parts and the wires, while they are
  word by word the ones written here: an old list would send people to buy what
  the project no longer takes. A change of one letter in them stops that.
- **A project published before there were lists** opens as it did, and its
  README gains them the next time the project changes, if nobody wrote in it.
- **What it costs** is one line under what to buy, when the prices are known where
  it is published from: see [what it costs](shopping-list.md#what-it-costs).
- **A name is only a name there.** What a part is called shows as it was
  typed, and cannot be a link, a picture or another column.

### A new name

A project given a new name is owed like any other change, and the next time
it goes its repository is renamed after it: `Luz com dimmer` called `Luz da
noite` moves from `ada/luz-com-dimmer` to `ada/luz-da-noite`, with its whole
history. The description of the repository follows, and so does the title of
the README, the link in it and the address it names, while the README is
still the one Protobench wrote. The window says the new address once, and
from then on everything points at it: the line under the name, the link that
is copied, the lists.

- **Old links keep working.** GitHub answers for the old address with the new
  one, in a browser and to `git`, and the window follows that too: a link
  `?open=ada/luz-com-dimmer` that was sent on still opens the project. This
  lasts until the person makes another repository under the old name; GitHub
  then gives the old address to that one.
- **A name another repository has changes no address.** With `ada/lamp` there
  already, a project renamed `Lamp` keeps the repository it had. Its name,
  its description and its README are the new ones, and the window says why
  the address did not move. Nothing is written over, and it is not tried
  again until the name changes again.
- **A token that may not rename** leaves the address as it was, and the rest
  goes as above. The window says so.
- **With no network, or while the project is on its way**, the new name is
  owed. It is known by comparing the name kept on GitHub with the one on the
  bench, so it is given the next time the project goes, after a restart too.
- **A project of someone else is never renamed.** Changed or renamed, it goes
  to a repository of the person's own, under the name it has on the bench.
- **Renamed on GitHub**, by hand, a repository is followed: the project names
  the new address the next time it goes, the window says so once, and the
  name the project has on the bench stays the person's to choose.
- **Undo does not rename back.** A new name is the name of the project in
  what can be taken back too.

### The versions of a project

Every time a project is sent is a version of it, and none is ever lost: the
repository has them all, one commit each. **History**, in the panel of the line
under the name of the project, or the key H, shows them over the bench by the
day they were saved, each with the hour and what changed in it.

- **Looked at**, a version stands on a bench of its own, where it runs and its
  buttons can be pressed, under a line that says which one it is. Nothing done
  there reaches the project. Whatever the bench had that was in no version is
  saved first, and Escape goes back to it.
- **What is different now is marked on it**: what was added since with a dashed
  line and a plus, what is gone with a minus, and what changed with a wave, in
  three colors, with how many there are of each. The marks can be hidden. When
  the program is another one, its lines show beside the bench, or under it on a
  phone: those that came, those that went, and a few around them.
- **Restored**, it goes on the bench as one change, which undo takes back, and
  is saved as a new version. If GitHub does not answer, how the bench was is
  kept on this computer.
- **Given a name**, such as `works with the sensor`, it is found by it. On
  GitHub the name is a tag of the repository, where anyone finds it too. Two
  versions cannot have the same name, and a new one takes the place of the old.
  Only the owner of a project names its versions.

Under that are the rules `publish` keeps:

- **Listed**, the newest first, thirty at a time, each with when it was made,
  by whom, and what was said of it. What is saved while somebody looks through
  the list does not move it: the next thirty go on from where it began.
- **Opened**, a version is the project as it was then, with its program. One
  that an older Protobench wrote opens as any other. One that is broken, or
  that was there before the project was, says so and leaves the rest alone.
- **Gone back to**, a version is saved again, as a new one on top. Nothing
  after it is taken away, so going back can be gone back from. The name of the
  project, its license, who made it and a README somebody wrote stay as they
  are now. Only the owner of the repository does it.

What changed between two versions is told from the two projects and not from
their files: `R1 from 220 Ω to 1 kΩ`, `D2 and D3 added`, `3 wires added`, `the
program changed (12 lines added, 3 removed)`. How a knob was left is no
change. `project` works it out, in English and in Portuguese.

A project that is in no repository has versions too, **on this computer**: one
that was not sent yet, one that is kept nowhere, or a file that the window
follows. One is kept when a project would be sent, twenty seconds after the
bench stops changing or after two minutes with no stop, and also when another
project takes its place on the bench. On a desktop they are in the folder
`history`, beside the settings; in a browser, with what the page keeps.

There is not room for all of them. A project has fifty at most, and no more
than 8 MB on a desktop and 600 KB in a browser. The first and the last always
stay, unless they are too large, and the others are thinned by age: the last
minutes are there step by step, and of last month a few days. All projects
together have 64 MB, or 1.5 MB in a browser, and the one that was saved longest
ago leaves first, and a version with a name leaves after those with none. Once
a project goes to GitHub its versions are kept there, and the ones from before
stay on the computer, in the same list.

### Unlinking a project

The panel of a project that is kept has `Unlink from Protobench`. It asks
once, saying what stays and what changes, and then:

- **The repository stays on GitHub exactly as it is**: every file, every
  commit, its address. The one thing changed there is that the topic
  `protobench` is taken off, so it is no longer listed as a Protobench
  project, and `protobench-gallery` with it, so it leaves the public gallery.
  Other topics stay.
- **Protobench forgets the link.** The circuit stays on the bench as a
  project kept nowhere, in what can be taken back too, and the line under its
  name says `not kept`. Nothing of it is sent, however much is built, until
  the person presses `Keep it on my GitHub` in the panel. That makes a new
  repository, `name-2` while the old one is still there, and the one that was
  unlinked is never written to again.
- **The lists stop showing it** at once. GitHub's search goes on listing it
  for a while, and the window leaves it out.
- **It needs the network.** Unlinking is done when it is asked, or not at
  all: with GitHub out of reach it is said, and nothing is forgotten.
- **The link still opens it**, as it opens any public repository with a
  project in it. To take it away from everyone, the person deletes the
  repository or makes it private, on GitHub.

A project kept nowhere says so in its file, `"apart": true`, so it is still
so after the window is closed. A published `project.json` never has it.

A repository that was deleted on GitHub, made private, or given to another
account is noticed the next time the project goes. The window says so once,
and the project stays on the bench kept nowhere, the same as one that was
unlinked: what the person took away on GitHub is not made again by itself.

### The picture

Every published project carries `preview.png`, a picture of its bench: 480 by
300, by day, seen from where the whole circuit shows, with the lamps as they
were at that moment. It is a PNG of at most 256 colors, a few tens of kB. The
README shows it at the top.

- **It is drawn again only when the circuit changed.** A new name, a knob
  turned or a switch thrown draws nothing. The first time a window sends a
  project it draws one, so a project published before there were pictures
  gets one the next time it goes, and its README gains the picture if it is
  still the one Protobench wrote.
- **It never holds a project back.** The window is given five seconds to draw
  it; a project goes without one after that, and the one that is there
  stays.
- **The cards show it**, asked for when the card comes in sight and kept.
  While it comes, and for a project with none, a drawing made from the name
  of the project is in its place.
- **It is read with nothing signed**, from
  `https://raw.githubusercontent.com/{owner}/{name}/HEAD/preview.png`, on a
  line that carries no token. A picture is at most 512 kB and 1024
  pixels a side, or it is not shown.

### The schematic

Every published project with something on its bench carries `schematic.svg`,
the circuit as an electrical diagram, made from the parts and the wires each
time it goes. It is text, so nothing has to be drawn by a window. The README
shows it under what the project is. A project published before there were
schematics gets the file the next time it goes, and its README gains it, if it
is still the one Protobench wrote, the next time a picture of the bench goes.

### A gallery

[The public gallery](gallery.md) shows the projects whose authors said yes to
it in the panel of GitHub, with "Show it in the public gallery". That is another
topic, `protobench-gallery`: to be on GitHub is not to be listed there.

For a gallery of somebody else's, the picture is all it needs, and Protobench has
no server for one to ask:

1. `GET https://api.github.com/search/repositories?q=topic:protobench&sort=updated`
   lists the projects, newest first, thirty a page: `full_name` is the
   address, `description` says what it is called.
2. The picture of each is at the address above, and may be put in an `<img>`
   as it is. One that answers 404 has no picture yet.
3. `https://protobench.3dneweraai.com/?open={owner}/{name}` opens
   it.

`explore`, `sheet` and `preview` in `crates/publish` are the first two, with
what reads each answer.
A project that was unlinked leaves the search when GitHub notices its topic
is gone. Anyone can put the topic on any repository, so a gallery shows what
has a `project.json` that opens, not all that the search answers.
`scripts/gallery.mjs` is how ours does it.

### A link

`https://protobench.3dneweraai.com/?open=owner/name` opens that
project in a browser, with nothing to install. "Open in Protobench", in
[the public page of the project](project-page.md), is it. That page is what
people give each other: the README of a published project leads to it, and the
panel of a project that is on GitHub copies [a link to
it](project-page.md#where-the-link-is-shared), and the code that puts the
bench in another page. A README from before there was such a page has the link
above, and gets the new one the next time the project is saved, if nobody wrote
in it. The address of the place is `PAGE`, in
`crates/publish/src/address.rs`.

With `&remix` after it, which is "Remix" in that page, the window offers a copy
in a repository of the person's: it asks for an account, if there is none, and
opens the panel of GitHub, where "Make my copy now" is. It makes none by itself,
for anyone can send a link.

`?example=crossing` opens one of the examples as a link does, by its name in
English with `-` for each space. Nothing is asked of GitHub: it comes with the
page.

- **It takes no account to look.** Whoever has the link sees the project,
  whose it is and its license, and it runs: paused, restarted, slower or
  faster, looked at from any side. A switch is flipped, a button is held, a
  knob is turned and a sensor is warmed, on the bench or in "Controls", which
  is not building. What the board says is read, as text or as curves, and it is
  written to. Nothing is picked up, put down or wired. To build on
  it the person connects an account, as for anything else, and the project is
  still there when they have.
- **It is heard.** A browser lets a page sound only after a click, so a buzzer
  is heard from the first one, wherever it is, and until then the loudspeaker
  says that it waits. It mutes it, too.
- **What the page kept is not lost.** A project that came by a link is a
  visit. It takes the place of what the person had on the bench only when
  they build on it; until then the page keeps what it kept, and opened again
  with no link it shows that. Undo goes back to it too.
- **The address says what is on the bench.** While the project is as it came,
  the link stays in the address bar, to be copied and sent on, and loading
  the page again shows the project as it is on GitHub now. Once it is built
  on, the link leaves the address, so loading again shows the person's work
  and not what they started from.
- **Only a name of a repository is taken.** An owner as GitHub allows one,
  letters, digits and single hyphens, up to 39; a name of letters, digits,
  `.`, `-` and `_`. Anything else is said in the window to be no address, and
  GitHub is asked for nothing. So is a project that is not there, or that
  does not open.
- **It is read with nothing signed.** GitHub answers sixty such requests an
  hour for one address of the network, and a classroom is one address. When
  it says to wait, the files are read from where GitHub serves them as they
  are, which does not count them.

### The account

`author` is still optional in the file, but a project is published from an
account and that shows on GitHub. Nothing is published with no name on it.

An account is connected through the app of Protobench on GitHub, with no
token for the person to make, keep or lose:

- **With a code**, on a desktop: the window shows a code, the person types it
  on GitHub, and the window notices. It takes no password and no server, and
  when the key GitHub gives runs out, the window renews it by itself.
  Protobench is registered for this as an OAuth app of the organization the
  project belongs to, with the device flow turned on and keys that run out.
  Its client id is public and is in `crates/publish/src/device.rs`. A build
  that is not ours names its own app: `PROTOBENCH_GITHUB_CLIENT=… cargo build
  --release`.
- **With a code, in a browser**, the same way, by a relay. GitHub does not
  answer a page that asks for a code, so the page asks a relay, and the relay
  asks GitHub. `services/github-relay` is it: it knows no secret, keeps
  nothing, speaks only for Protobench and only to the two addresses of this.
  For Protobench it runs at the site's own address, `/login/…`, as a function
  of Cloudflare Pages (`functions/login`), and goes up with the site. What signs a request never goes by it. A build that is
  not ours names its own relay, `PROTOBENCH_GITHUB_RELAY=… scripts/web.sh`,
  or none by leaving that empty, and then a page connects with a token.
- **With a personal access token** the person makes on GitHub and pastes in.
  It is one link away, for whoever would rather, and it is what a page with
  no relay has. It is the fragile way: it asks the person to pick the right
  permission, and it runs out or is revoked with nothing to renew it.

Either way Protobench asks for `public_repo`, which lets it write to every
public repository of the account. GitHub has nothing narrower that makes a
repository. It only ever writes to one it made, or one the project names.

The token is kept for the next time: on a desktop in `protobench/account.json`
in the folder of the person's settings, readable by them alone; in a browser,
with the rest the page keeps. It goes nowhere but GitHub. Disconnecting
forgets it and changes nothing on GitHub.

The language of the window, English or Português, is kept apart from it: in
`protobench/settings.json` in the same folder, and in a browser with the rest
the page keeps. Disconnecting does not forget it.

`protobench shot`, which draws a picture with no window, asks for no account,
and neither does opening a project by its address from the command line: what
is public is read with nothing signed.

## What this does not do yet

- **An assistant has the versions of this computer only.** Those on GitHub are
  seen in the window, which lists them, looks at one and goes back to one, and
  was run only against a GitHub in memory.
- **Nobody has connected from a page yet.** In a browser a page asked for a
  code through the relay and was given one by GitHub. Typing it and what
  comes after were not tried there.
- **The window itself has not published to GitHub.** What it is made of has:
  `cargo run -p protobench-publish --example live` connected an account with
  a code, renewed its key with no secret, made a repository, put a commit on
  top of it, saw that nothing had changed the next time, read it back with
  nothing signed, and found it by its topic. The window drives the same code,
  and was only run against a GitHub in memory.
- **What is read with nothing signed may be a minute old**, and five when
  GitHub said to wait and the files were read as they are. GitHub goes on
  giving the same answer for that long to whoever does not say who they are.
  A window with an account says who; a link opened with none and
  `protobench owner/name` do not.
- **The relay answers a page at any address.** It could be kept to the
  site's own, and is not: a build on one's own computer asks it too.
- **The list of one's own projects is GitHub's search**, which takes a while
  to learn of a new repository. The window adds what it sent itself.
- **By name, only what already came is in order.** GitHub does not sort by
  name, so the next thirty may go between the ones that show.
- **A card may be five minutes old**: its `project.json` is read from where
  GitHub serves files as they are.
- **The browser of projects was only run against a GitHub in memory.**
- **A changed copy is not a fork.** It goes to a new repository, with nothing
  on GitHub that says where it came from.
- **A file the project no longer uses stays in the repository**, such as
  the program it had before.
- **Renaming, unlinking and the picture were only run against a GitHub in
  memory**, like the rest the window does. What GitHub answers to each is
  taken from what it documents: that a name already there is refused with
  422, that a token with no say over a repository gets 403, and that the old
  address of a renamed repository answers with the new one.
- **A page draws the picture with the same code as a desktop**, and that was
  built for a browser and not run in one: whether every browser hands back
  what it drew, on WebGL 2 above all, is not known. Where it does not, a
  project goes with no picture, or keeps the one it had.
- **The picture is not among the files the window shows** beside the bench,
  where the README is shown as it was before there were pictures.
- **A window barely wide has little room for the line under the name.**
  Under 1180 pixels the button that starts a new project goes into the menu
  of the examples, to leave the name what room there is. At 1000 the line
  still shows only its mark and the first dozen letters of the address, as
  the name shows its start; the rest is a click away.
- **The name is changed in the panel**, not on the title bar itself.
- **An older Protobench does not open a file that says `"apart": true`.**
  That is a file kept on the same computer, never a published one.
- **Unlinking does not undo.** `Keep it on my GitHub` makes a new repository;
  it does not put the topic back on the old one.
- **The license and the author cannot be changed in the window.** The text of
  the license is written when the repository is made.
- **On a desktop the token is in a file**, not in the keychain of the system.
- **GitHub has not told a page to wait yet.** A link was opened in a browser
  against GitHub itself, and so were the files as they are, with the answer
  to wait made up. What GitHub says when it does say it is taken from what it
  documents.
- **A link opens a project in a browser only.** A desktop takes the address,
  `protobench owner/name`, and no link.
- **Whoever only looks has no oscilloscope**, nor the inside of the chip.
- **A link shows the project as it is now.** It cannot name a commit, so what
  was sent on changes when the project does.
- **The window is in two languages**, and the README of a published project
  in one, English.
- **Faster than the clock stops at four times.** A bench that cannot go that
  fast says the pace it reaches, and there is no "as fast as it goes".
