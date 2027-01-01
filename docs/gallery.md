# The public gallery

[Em português](gallery.pt-BR.md)

<https://protobench.3dneweraai.com/gallery/> shows what people made with
Protobench. Each project has its picture, its name, whose it is, its board and
its parts. It can be filtered by part and by board, and ordered by the newest or
by the stars it has on GitHub. **Open** goes to [the page of the
project](project-page.md), where it runs, and **Make it mine** offers a copy in
a repository of your own.

What is ours is marked, "By Protobench": the examples that come with it and the
projects of our own account.

## Who is in it

Only who said yes. A project that is public on GitHub is not in the gallery for
that. The window asks, in the panel of GitHub, and until you turn it on the
answer is no.

- **To be in it**: turn on **Show it in the public gallery**, once the project is
  on your GitHub. It shows in about two hours. A copy somebody makes of it is not
  in it for that, and neither is your next project.
- **To leave**: turn it off, unlink the project, make the repository private, or
  delete it. It is gone in about two hours too. We keep no copy of a project: what the
  gallery has of it is one line of a list, which is made again each time.
- **At most 24 projects of one account**, the newest.

The answer is kept on GitHub and nowhere else, as one more topic of the
repository, `protobench-gallery`. It can be put and taken off there too, beside
"About" in the page of the repository, and the window shows it as it is each time
the panel is opened.

## What it shows of you

The name of your account on GitHub, and of the project: its address, its name,
the description of its repository, its picture, its board and parts, how many
stars it has and the day its repository was made. All of it was public on
GitHub before. The `author` written in the file is not shown, since it may be a
name that is said nowhere else.

Who looks at the gallery is not counted. The pictures come from GitHub, which
sees the internet address of whoever asks for them, as any site does, and is not
told which page they are on.

## Something is wrong with one

Each card has **Report**, which opens an issue on our repository with the
address of the project written in it. Nothing is posted until you post it, and
then anyone can read it. For what breaks the rules of GitHub there is "Report
repository" in the page of the repository as well.

We do not look at each project before it is listed. One that should not be there
goes in `scripts/gallery-blocked.json`, alone or with all of its owner's, and is
gone when the site is built again, some minutes later:

```json
{ "owners": ["mallory"], "repositories": ["ada/not-this-one"] }
```

## How it is made

There is no server and nothing is stored. The site is built when something
reaches `main` and every two hours, by `.github/workflows/site.yml`, and there
`scripts/gallery.mjs` asks GitHub's search for the repositories with the topic
and writes a file of the site, `gallery/gallery.json`.

- **One question brings fifty projects**, each with its `project.json`, signed
  with the token GitHub gives every workflow. A thousand projects are twenty
  questions, of the thousands an hour there are. Whoever opens the gallery asks
  GitHub's API for nothing.
- **What reads a project there is what reads it in the page**, `crates/page`:
  one that does not open is not listed. It has five seconds for each.
- **GitHub's search gives a thousand at most.** Past that the build says so, and
  the ones changed last are the ones listed.
- **When GitHub does not answer**, the last list stands in for a day, without
  whoever was blocked since. After that only our examples are shown.
- **Our own** are in `scripts/gallery-ours.json`. An example opens in the
  window with `?example=crossing`.

## What strangers wrote is not trusted

- **Every text is one line, cut**, with nothing in it that turns the text around
  it, and shows as text: there is no `innerHTML` in the page.
- **No address comes from a project.** The page makes each of them out of the
  name of the repository, when that is one.
- **A picture comes only from the project's own `preview.png`**, at the address
  GitHub serves it, when it is a PNG of at most 512 kB and 1,024 pixels a side.
  It is asked for when its card is about to be seen.
- **Nothing of a project runs** in the gallery. It does when somebody opens it
  and presses play.
- **The page has a policy of its own** (`Content-Security-Policy`): scripts and
  styles from its own files alone, and requests only to them and to
  `raw.githubusercontent.com`.

`scripts/gallery.test.mjs` makes the list over a GitHub that is played, and
`scripts/gallery-test.mjs` opens the page in Chrome with a hostile project, a
blocked owner, and a list that nobody looked at. No test asks GitHub for
anything:

```sh
scripts/web.sh
node --test scripts/gallery.test.mjs
node scripts/gallery-test.mjs web-test-gallery
```
