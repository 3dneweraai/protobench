# The page of a project

Every project on GitHub has a public page:

```
https://protobench.3dneweraai.com/p/?owner/name
```

It shows what the project is, whose, under which license, what its author says
of it, its picture, its schematic, its code, what there is to buy and how to
wire it. It opens at once, on a phone too: it is a page of plain HTML, and the
bench is loaded when somebody presses "Run it", and runs right there. Nobody
needs an account to see it, and its author does nothing to have it: it is made,
in the browser of whoever opens it, from what is already in the repository the
project is published in.

It is `web/p/`, with nothing to build but one small WebAssembly, and the bench
in it is [the one other sites have in theirs](#in-another-page).

From it a person goes on to the window, with "Open in Protobench", to a copy
of their own, with [Remix](open-projects.md#a-link), or to [the
gallery](gallery.md).

## The address

The repository goes right after the `?`. The place is a static host, which knows
no path that is not a file, and a `?` is kept by every site and app a link goes
through, where what is after a `#` is sometimes cut. What such a place puts
behind it, as `&fbclid=…`, is ignored, and so is a slash written `%2F`. The
address of the page is all there is to it: it stays the same for as long as the
repository has its name, and when the repository gets another one, GitHub says
which and the page follows it.

## What it reads

From GitHub, with nothing signed, no cookie, and nothing that says where the
person comes from:

| What | From | If it does not come |
| --- | --- | --- |
| `project.json` | `raw.githubusercontent.com` | The page says why there is nothing to show |
| `preview.png` | the same | A drawn place for it |
| The program's source | the same | No code |
| `README.md` | the same | No words of the author |
| Description, stars, last change | `api.github.com`, one question | They are left out |

GitHub answers somebody with no account sixty questions an hour of its API, for
everyone behind one address: a classroom is one. The files are not counted among
those, so a project shows whole with the limit reached. The answer of the API is
used for ten minutes before it is asked again.

Whatever came is kept in the browser, the last sixty answers. With no network,
or when GitHub does not answer, a project that was seen before shows as it was,
and the page says from when. One that GitHub says is not there is forgotten: its
author may have taken it away.

`schematic.svg` is not read. The schematic, the list, the wiring and
[the steps that build it](assembly.md) are made again from `project.json`, by `crates/page`: the crates that read a project,
count what there is to buy and draw the circuit in the window, built into a
WebAssembly of their own, `web/pkg/page.js`. So the page never shows a project
the bench would refuse, and says the same things in the same words. It works
away from the page, and is put away if it takes too long.

The steps, with a picture of each, open as a page of their own, to be printed or
kept beside the breadboard. That page is made in the browser, and is under the
policy of this one: it can run nothing, and the one style it has is let in by
its hash, in `web/p/index.html`. When that style changes, `scripts/page-test.mjs`
fails and says the new one. A project with more than 250 steps has none.

## What the author says

The description of the repository, unless it is the one Protobench gave it, and
what the author wrote in the README: what Protobench writes there by itself is
left out, for the page tells it in its own way. With neither, the first words of
the comment at the top of the program.

- **Of Markdown** it knows headings, paragraphs, lists, tables, code, bold,
  slanted, and links, one inside another as they come. A link goes to a site, or
  to a file of the same repository, on GitHub.
- **Of HTML**, `<details>` folds. A tag that only says how words look goes and
  its words stay. Any other block is left out whole, and so are comments.
- **No picture of it is asked for**: a drawing is a program too, and the page of
  a stranger is no place to run it. Badges are left out with them. When the
  author put pictures of their own in it, the page says where to see them.
- **In the language of who reads.** When the README begins with a line that links
  to itself in the other language, as `**English** · [Português](README.pt-BR.md)`
  does, the page takes the line out, and shows the one in the language it is in.

## None of it is to be trusted

Anyone can put anything in a repository, and give out the link. So:

- **All of it is text.** The page makes its elements itself and writes in them;
  there is no `innerHTML` in it. A link goes to `https:` or `http:` and nowhere
  else.
- **The page has a policy of its own** (`Content-Security-Policy`): scripts and
  styles only from its files, pictures only from its files and from what it read
  itself, and no request but to the two addresses of GitHub above.
- **Everything has a size.** `project.json` is read up to 512 KB, a program up
  to 256 KB and shown up to 1,500 lines, a README up to 64 KB, a picture up to
  512 KB and 1,024 pixels a side. What goes on past that is not downloaded.
- **What would deceive the eye is shown.** Letters that turn the text around
  them are taken out of names, and in the code they are written by their number.

`scripts/page-test.mjs` opens the page in Chrome over a GitHub that it plays:
a good project, one made to do harm, a renamed one, one that is not there or is
not a project, the limit reached, and no network; in both languages, by day and
by night, and as wide as a phone. No test asks GitHub itself for anything:

```sh
scripts/web.sh
node scripts/page-test.mjs web-test-page
```

## Where to buy

The stores, their links and what is said of the ones that pay are those of
[the page where parts are bought](shopping-list.md#where-to-buy): the table is
`shop/links.json`, and what reads it is `web/shop/stores.js`, which both pages
use. So is what fills the cart of a store with all of it: [the kit in one
click](buy-the-kit.md).

## In another page

`web/embed/` is the bench alone, for an `iframe`. "Embed", in the page of a
project, gives the code and shows how it looks, and the panel of GitHub in the
window copies it:

```html
<iframe src="https://protobench.3dneweraai.com/embed/?owner/name&amp;inputs"
  title="The name of the project" loading="lazy" allow="fullscreen"
  style="width: 100%; aspect-ratio: 16 / 10; min-height: 340px; border: 0; border-radius: 12px"></iframe>
```

| In the address | What it does |
| --- | --- |
| `&inputs` | What there is to press and to turn is open beside the bench |
| `&serial` | So is the serial port, with a line to write to the board |
| `&plot` | So is the serial port, with the numbers it says as curves |
| `&code` | So is the program |
| `&theme=light`, `&theme=dark` | These colors, and not those of the page around it |
| `&language=en`, `&language=pt` | This language, and not the browser's |
| `&play` | It runs with nobody pressing play |

The three that open are always a click away, asked for or not. With less than
720 pixels one of them shows at a time.

- **It costs nothing until play is pressed**: the picture of the project is all
  it asks for. Ten in an article are ten pictures. The bench is 14 MB, about a
  third of that on the way, and the browser keeps it for the others.
- **It has the size the page gave it**, before and after play.
- **The page around it goes on scrolling**: the wheel is the bench's only after
  a click on it, until the pointer leaves. One finger that goes up or down
  scrolls the page, and two fingers, or a pinch, are always the bench's.
- **Tab goes through it and out**: the drawing takes no key, and all there is to
  touch in it has a button or a slider in "Controls".
- **It is heard**, when it has a buzzer: the click on play is what a browser
  waits for. With `&play` there was none, and the loudspeaker says "Click to
  hear it" until there is. It mutes it, too.
- **Out of sight it stands still**, and takes no processor.
- **Its colors are those of the page around it**, by the `color-scheme` that
  page declares, and else by the computer's.

What runs is `crates/app/src/stage.rs`: the bench as in the window, with no
panel, nothing to edit, nothing kept and nothing sent. A program is a program of
the chip, and what it can do ends at the pins.

`scripts/embed-test.mjs` puts it in a page of another address and does all of
that, with the program of an example really running.

### What the host has to send

Files, and nothing else is needed:

- **`X-Frame-Options` and `frame-ancestors` must not be sent for `embed/`**:
  either would keep it out of other sites. For the rest of the place, the app
  above all, `Content-Security-Policy: frame-ancestors 'self'` is worth sending:
  the app holds the sign-in of whoever connected GitHub, and should not be drawn
  under somebody else's buttons. `embed/` has no sign-in and nothing to click
  that changes anything of anyone.
- **No `Cross-Origin-Resource-Policy: same-origin`, nor
  `Cross-Origin-Embedder-Policy`.** The bench runs in one thread and needs
  neither.
- **What the site adds to its pages stays out of these.** A host that puts
  something of its own into every page has to be told not to: the policy of
  these takes the style from it, and leaves a grey box over the page; and in
  another site it would be the bar of a stranger. Ours puts a bar over each, and
  `p/`, `embed/` and `shop/` ask to go without it, as it lets a page do:
  `<meta name="paginas-barra" content="nao">`.
- **`.wasm` as `application/wasm`**, compressed, as for the app.
- **Files of one site, together.** A host of files lets each be kept for some
  minutes by itself, and the script of one site with the WebAssembly of another
  opens nothing: the window stays at "Loading the bench…", and the bench in a
  page blames the browser. So `scripts/publish.mjs` makes the folder that goes
  up: what a page runs is in `v/<hash>/`, named after what is in it, each page
  says which is its own, and the folders of the last day stay, for a page that
  was kept or left open. A `?v=` in the address would not do: a host
  may answer with what it kept, whatever is after the `?`.
- **Nobody may be asked to sign in** to get `p/`, `embed/`, `shop/` and `pkg/`:
  a frame of another site sends no cookie, and would show the sign-in page.

The site is on Cloudflare Pages, and `web/_headers` sends what a page cannot
say of itself: `frame-ancestors 'self'` for all but `embed/`, so another site
cannot put the window in a frame, and `no-transform` for each page, so the zone
adds no script of its own to it (see `docs/ci.md`, "The site"). It sends no
`X-Frame-Options`, and any site can have the embed in it. What each page may do
is still said in the page itself, so a copy on a host of plain files (GitHub
Pages had it before) loses only the frame rule.

## Where the link is shared

A chat or a social network draws a card for a link: a picture, a name, a
sentence. What asks for them runs no script, and the page is made by one, in the
browser of whoever opens it: shared as it is, the link says "Protobench" and
nothing of the project. So the link that "Copy the link" gives, here and in the
window, is another one, `/s/owner/name`: `functions/s/` of the site, a function
of Cloudflare Pages, and all it does is in `services/project-preview`.

- A browser that opens it goes on to the page (`302`), and nothing is read. It
  is told by `Sec-Fetch-Mode: navigate`, which every browser of today sends, and
  one that does not gets there by the one script in the answer.
- Anything else gets a page of HTML with Open Graph tags: the name, the first
  words of the comment at the top of the program, or a sentence with whose it
  is, and `preview.png` where GitHub serves it.

It reads only the files of the project, never the API, whose sixty questions an
hour would be shared by all who use Cloudflare. All that anyone wrote is
escaped, and cut; no address in the answer comes from it. It keeps nothing: the
answers of GitHub stay ten minutes in Cloudflare's own cache.

It goes up with the site, and has no secret, no storage and no binding.
`web/_routes.json` says that `/s/` is a function, and `web/p/index.html` where
the links that are copied go:

```html
<meta name="protobench-share" content="https://protobench.3dneweraai.com/s">
```

A page served somewhere else can leave it empty, and then gives its own
address. The same file is also a Worker by itself, with `npx wrangler deploy` in
its folder.

If the address of the page changes, it is `PAGE` in `worker.js`.

**What it costs**: nothing on Cloudflare's free plan, which gives 100,000
requests a day to all the functions and Workers of an account together, the
sign-in relay among them. One link opened is one request, and one card drawn is
one, with three files read of the fifty a request may ask for. Past the limit
the links go on opening, with no card until midnight UTC, as long as the project
is set to "fail open" in Cloudflare: then `web/404.html` answers, and takes
`/s/owner/name` to the page. A request's own time is limited to 10 ms, and
waiting for GitHub does not count.
