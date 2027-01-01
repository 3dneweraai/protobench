# What is checked, and when

Every pull request is checked by GitHub Actions (`.github/workflows/ci.yml`).
The checks come in three sizes, so that a small change is answered in minutes
and reaches `main` the same hour.

## The short one

A pull request that keeps to its own files gets:

- **Format, Clippy and docs**: `cargo fmt`, Clippy with warnings denied, the
  documentation.
- **Test (ubuntu-latest)**: the tests of the whole workspace.
- **Build for WebAssembly**: Clippy for the browser, the page built, and the
  page opened in Chrome and used. Every example is also run on Linux and in
  WebAssembly, and has to be the same to the last bit (`scripts/same.sh`).
- **Window (n of m)**: the window tests of the modules of `crates/app/src` it
  touches, and only those. A change to `shelf.rs` runs `shelf::`; one inside
  `palette/` runs `palette::`. A line added to the list of the features,
  `features.rs`, also runs the tests of what holds for every feature, in
  `bars::`, `feature::` and `keys::`. A change that touches no module of the
  window runs none.

When those are green it is merged. Nothing else is waited for. What reaches
`main` is checked the same way once more, without the window: the lint, the
tests and the page say whether it still builds and passes joined to the rest.

## Every window

The short one with every window test, in six shards. It runs:

- once an hour on `main`, which is where pull requests meet: each was
  checked alone, and this says whether they hold together;
- for a pull request that touches one of the files every window is drawn
  through (`app.rs`, `main.rs`, `theme.rs`, `text.rs`) or every feature stands
  on (`feature.rs`, `states.rs`, `bars.rs`, `column.rs`, `keys.rs`);
- for a pull request whose modules hold more than sixty window tests, where
  all of them are as quick.

## Everything

Every window, and also the tests on Windows, where every example has to run
the same as on Linux to the last bit, the oldest Rust that is supported, the
licenses and advisories of what it is built from, a program sent through a
real bootloader, what is exported to KiCad opened by KiCad 9, and the action
other repositories use, on a project that passes and on one that has to fail.
It runs:

- four times a day, by the clock, on `main`;
- for a pull request that changes how things are built or checked: the
  workflows, the scripts of the CI, `scripts/web.sh`, `tools/`, `action.yml`,
  `deny.toml` or `rust-toolchain.toml`;
- when it is asked for by hand, on any branch:

  ```sh
  gh workflow run CI --ref <branch>
  ```

  Its checks show on the pull request of that branch, beside the short ones.

Which of the three a change gets is decided by `scripts/ci-scope.sh`, from the
names of the files that changed, and `scripts/ci-scope.test.sh` says what it
answers for each kind of change. To see what a change would get before
pushing it:

```sh
git diff --name-only origin/main... | scripts/ci-scope.sh pull_request
```

## What follows from it

A pull request that passed the short one can break a window test of another
module, and the run of the hour on `main` is what finds it. A break on Windows,
in the oldest Rust or in a license is found by the next run of the clock, some
hours later at most. Either is mended by the next pull request: `main` is not
held back for it, and neither is the site.

A run on `main` is never stopped by the next thing that reaches it: that one
waits, and when several are waiting only the newest runs.

What was still running for a pull request stops when it is merged or closed
(`.github/workflows/closed.yml`). A pull request may be merged on its three
checks while its window tests run, and those would hold, for a result nobody
reads, machines the next pull request waits for: twenty run at a time, and no
more.

Each nightly run (`.github/workflows/nightly.yml`) adds what needs C libraries
or a machine that is not always free: simavr, ngspice and macOS. Another
(`.github/workflows/real-programs.yml`) fetches
[programs of other people](real-programs.md) and runs them unchanged. It is no
gate, and a pull request gets it only when it changes their lists.


## What it is built from

A pull request that changes a `Cargo.toml` or `Cargo.lock` does not get
everything: it gets the short CI, and with it the oldest Rust that is supported
and the licenses and advisories, which are what a new dependency can break. The
line a new module adds to `crates/app/src/lib.rs` asks for nothing by itself:
the files of the module come in the same pull request, and they say which
window tests to run.

## The site

What reaches `main` is published some minutes later at
<https://protobench.3dneweraai.com/>, by Cloudflare Pages (the project
`protobench`), for anyone with no account. It has a workflow of its own,
`.github/workflows/site.yml`, which builds the page and publishes it and runs
no test: it waits for nothing, and the newest `main` is what is there. A site
goes up whole or not at all. To publish again by hand:

```sh
gh workflow run Site --ref main
```

It is published every two hours too, with nothing new on `main`, for [the public
gallery](gallery.md): its list is made there, by `scripts/gallery.mjs`, with the
token GitHub gives the workflow. When GitHub does not answer, the last list is
used for a day, and the site goes up all the same. GitHub stops the clock of a
repository where nothing happened for sixty days, and says so by mail.

The workflow publishes with two more secrets, `CLOUDFLARE_API_TOKEN` (a token
that may write Cloudflare Pages, and nothing else) and `CLOUDFLARE_ACCOUNT_ID`.
`functions/` goes up with the site: `/login/…`, through which a page connects
a GitHub account, and `web/_routes.json` keeps every other address a plain
file. `web/_headers` lets a browser keep the folders named after what is in
them, `v/<hash>/`, for good, and says what a page cannot say of itself: that no
other site may put it in a frame (`embed/` apart, which is made for that), that
a browser comes back by HTTPS alone (`Strict-Transport-Security`), and
that Cloudflare passes each page on as it was written (`no-transform`). Without
that the zone adds its Web Analytics script to every page, the window that holds
a GitHub sign-in included; turning it off for one address of a zone takes a paid
plan, so the pages refuse it themselves. The main page also takes scripts from
this site alone, in a `Content-Security-Policy` of its own, as `p/`, `embed/`,
`shop/` and `accuracy/` already did; `404.html` runs the one script written in
it (the one that takes a shared link to its page), named in its policy by its
hash: whoever changes that script changes the hash, and `scripts/page-test.mjs`
fails until they do.

The site was at <https://3dneweraai.github.io/protobench/> before. That
address stays, on GitHub Pages, with pages that send whoever comes to the same
place in the new one: `scripts/moved.mjs`.

The real tables of links to the stores and of prices are not in the
repository: they are the secrets `PROTOBENCH_SHOP_LINKS` and
`PROTOBENCH_SHOP_PRICES`, each the JSON of its file, and go over the samples
of `web/shop/` when they are set:

```sh
gh secret set PROTOBENCH_SHOP_LINKS -R 3dneweraai/protobench < links.json
gh secret set PROTOBENCH_SHOP_PRICES -R 3dneweraai/protobench < prices.json
```

## A release

A tag `vX.Y.Z`, on a commit whose `Cargo.toml` has that version and whose
`docs/releases/vX.Y.Z.md` is what its page will say, in both languages, runs
`.github/workflows/release.yml`:

1. the command is built and packed for each computer it is given out for, with
   the notices of all that is inside of it (`scripts/notices.py`);
2. the release is put together once, with its checksums (`scripts/release.sh`);
3. it is installed from those very files, by the lines the README has, on
   Ubuntu, Debian and Fedora with nothing in them, on Windows in both
   PowerShells, and on macOS with each chip: `scripts/try-release.sh` says all
   that is asked of it, and `scripts/try-window.sh` opens the window and keeps a
   picture of the screen;
4. only if all of that passed, those files are published;
5. it is installed once more, from where everybody gets it.

By hand it does the same but for 4 and 5, and nothing of it is public. Do that
before a tag, on the commit it will be on:

```sh
gh workflow run Release --ref main
```

A tag with a hyphen, `v0.2.0-rc1`, is published as one to try: the install
scripts and the window go on answering with the one before it.

## The hosted bench

The bench an AI reaches with no install, `https://protobench-mcp.3dneweraai.com/mcp`,
is `protobench mcp --http --hosted` ([mcp-hosting.md](mcp-hosting.md)) in a
container on a server of the house, behind a Cloudflare Tunnel. The site stays
on Cloudflare Pages: the two share nothing but the name.

A tag puts a commit there, and nothing else does:

```sh
git tag mcp-v0.1.0 <commit> && git push origin mcp-v0.1.0
```

`.github/workflows/mcp-host.yml` builds `tools/mcp-host/Dockerfile`, publishes
`ghcr.io/3dneweraai/protobench-mcp:v0.1.0`, and tells the server that version.
The server fetches the image, takes the folder `deploy/` out of it, and runs
`deploy/deploy.sh`: the new one is put up, asked at `/health`, and the one
before comes back when it does not answer. The workflow then asks `/health`
from outside, through the tunnel. The tags `v*` are the releases of the
program for a computer and do not start this.

What the key of the CI may do on the server is say `deploy vX.Y.Z` and
`status`. Which image is fetched is written on the server, so a leaked key
can at most put up a release that was already published. The six secrets it
needs are named at the top of the workflow.

`deploy/compose.yml` is how it is started: no file and no Docker socket of the
server, a root that is only read, sessions in memory, 1.5 processors and 1 GB.
