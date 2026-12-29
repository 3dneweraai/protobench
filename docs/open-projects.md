# Open projects

Everything made with Protobench is open, on a desktop or online.

- **The license is required.** A project file names one of the open licenses
  below, and one that names none, or another, does not open.
- **The author is optional.** `author` may be a name or be left out. An
  anonymous project is just as open. Published, it still shows the account it
  was published from: see below.
- **The window shows both**, next to the name of the project.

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
  is known; the text of the license; and a README.
- **It is sent by itself.** A project that is the person's own goes twenty
  seconds after the bench stops changing, or after two minutes of building
  with no stop. An example as it comes, an empty bench, and a project of
  someone else that was only looked at are not sent: nothing in them is the
  person's. Flipping a switch or turning a knob is not building.
- **Nothing is written over that did not come from it.** A project goes to the
  repository it names, when that is one of the account's. Any other gets a
  new one, `name-2` when `name` is taken. A commit goes on top of what is
  there and is never forced: what someone pushed by hand stays, and so does
  the README, which is written once.
- **Anyone opens one** by its address, `owner/name`: in the window, or with
  `protobench owner/name` on a desktop. Changed, it becomes a project of
  whoever changed it, in a repository of their own.
- **It is found by its topic.** Every one of these repositories carries the
  topic `protobench`, so GitHub lists them all, and the window shows the
  person's own and everyone's.

`crates/publish` does all of it and has no window in it, so a program can
publish and open projects the same way.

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
  asks GitHub. `services/github-relay` is it, a Cloudflare Worker: it knows
  no secret, keeps nothing, speaks only for Protobench and only to the two
  addresses of this. What signs a request never goes by it. A build that is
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

`protobench shot`, which draws a picture with no window, asks for no account,
and neither does opening a project by its address from the command line: what
is public is read with nothing signed.

## What this does not do yet

- **Nobody has connected from a page yet.** In a browser a page asked for a
  code through the relay and was given one by GitHub. Typing it and what
  comes after were not tried there.
- **The window itself has not published to GitHub.** What it is made of has:
  `cargo run -p protobench-publish --example live` connected an account with
  a code, renewed its key with no secret, made a repository, put a commit on
  top of it, saw that nothing had changed the next time, read it back with
  nothing signed, and found it by its topic. The window drives the same code,
  and was only run against a GitHub in memory.
- **What is read with nothing signed may be a minute old.** GitHub goes on
  giving the same answer for that long to whoever does not say who they are.
  The window always says who; `protobench owner/name` does not.
- **The relay answers a page at any address.** The page has none of its own
  yet to keep it to.
- **The list of one's own projects is GitHub's search**, which takes a while
  to learn of a new repository.
- **A changed copy is not a fork.** It goes to a new repository, with nothing
  on GitHub that says where it came from.
- **A new name does not rename the repository**, and a file the project no
  longer uses, such as the program it had before, stays there.
- **The license and the author cannot be changed in the window.** The text of
  the license is written when the repository is made.
- **On a desktop the token is in a file**, not in the keychain of the system.
- **No link opens a project straight in a browser.** The web version has no
  address of its own yet.
