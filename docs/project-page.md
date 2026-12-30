# The page of a project

Every project on GitHub has a public page:

```
https://paginas.leandroferreira.me/protobench/p/?owner/name
```

It shows what the project is, whose, under which license, what its author says
of it, its picture, its schematic, its code, what there is to buy and how to
wire it. It opens at once, on a phone too: it is a page of plain HTML, and the
bench is not loaded for it. Nobody needs an account to see it, and its author
does nothing to have it: it is made, in the browser of whoever opens it, from
what is already in the repository the project is published in.

It is `web/p/`, with nothing to build but one small WebAssembly.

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

`schematic.svg` is not read. The schematic, the list and the wiring are made
again from `project.json`, by `crates/page`: the crates that read a project,
count what there is to buy and draw the circuit in the window, built into a
WebAssembly of their own, `web/pkg/page.js`. So the page never shows a project
the bench would refuse, and says the same things in the same words. It works
away from the page, and is put away if it takes too long.

## What the author says

The description of the repository, unless it is the one Protobench gave it, and
what the author wrote in the README: what Protobench writes there by itself is
left out, for the page tells it in its own way. With neither, the first words of
the comment at the top of the program. Of Markdown it knows headings,
paragraphs, lists, tables, code, bold, slanted and links to a site. HTML in a
README is left out, and no picture of it is asked for.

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
use.
