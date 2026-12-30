# The shopping list

What to buy to make a project on a real table, and how to wire it there. The
cart in the title bar, or the key B, shows it beside the bench, in the place of
the inspector, and puts it away; in a window barely wide, or on a phone, it is in the menu of
the examples. A part that is selected comes over it, and Escape goes back to the
list. `Copy` copies both tables as text, for a message or a sheet of paper. An
assistant gets the same two tables as data, from the tool `shopping` of
[`protobench mcp`](mcp.md). `Where to buy` opens [the page](#where-to-buy) where
each thing is bought.

The README of a [published project](open-projects.md#the-readme) has both tables
too, and the link to that page.

## What to buy

The board, the breadboard, each kind of part with its value and how many, and
the jumper wires.

- **Two parts are one line when a shop sells the same thing for both.** What
  is set on the bench does not count: how warm a sensor is, how far a knob is
  turned.
- **The breadboard is there only when something is plugged in it.**
- **Wires are counted by what they have at their ends**, and told by color. A
  hole and a pin of the board take a male end, the pins of a module a female
  one, and a bare leg on the desk a crocodile clip.
- **A module beside the breadboard takes wires of its own.** On the bench its
  legs go straight into the holes; on a table a display, a servo or a keypad
  that does not fit in the breadboard is plugged with a wire for each leg. Those
  are counted too.

It does not tell how long a wire has to be, and it does not count what has to
be soldered: the wires of a small motor and the pads of a light stick may come
bare.

## How to wire it

For each part, where each leg goes, and what that joins it to: the pins of the
board, or the legs of other parts when it reaches none. A part is told by the
name it was given, with its `id`: `Roof (D1)`. A leg is told by what is seen
with the part in hand, such as the long leg of an LED. Then every wire, from
end to end, with its color.

Holes go by the letters and numbers printed on a breadboard. The rails are told
by the row they are beside, since not every breadboard prints them the same way
up.

## Where to buy

`Where to buy` opens a page of ours, `shop/` beside the bench in the browser,
with the list after the `#` of its address:

```
https://paginas.leandroferreira.me/protobench/shop/#uno=1&resistor:220%20%CE%A9=5&led:red=2
```

That is all it is told: what, of what value, and how many. Nothing of who asks
or of the project, and what is after a `#` is sent to no server. The page keeps
in the browser the region of the stores and what the person said they already
have. Another address is given to a build with `PROTOBENCH_SHOP`, a whole
address that ends in `/`.

The page is `web/shop/`: plain HTML, CSS and JavaScript, with nothing to build.
`parts.json` has the names, the searches and the pictures of the parts, and a
test holds it to what the program calls them. The pictures are drawn by the
bench: the window test `each_part_has_a_picture_for_the_page` writes them as
`part-*.png`.

### Links to the stores

They are in `links.json`, beside the page, and are read each time it opens, so
they change with no release. Another place for them is written in
`web/shop/index.html`, in the `meta` called `protobench-links`. **The one in
this repository is a sample**, of plain searches that pay nobody. The real one
is kept out of it, and goes over the sample when the page is put online.

```json
{
  "stores": {
    "amazon-br": {
      "name": "Amazon",
      "region": "br",
      "search": "https://www.amazon.com.br/s?k={query}&tag=your-tag"
    },
    "shopee-br": {
      "name": "Shopee",
      "region": "br",
      "search": { "url": "https://shopee.com.br/search?keyword={query}", "paid": false }
    }
  },
  "links": {
    "uno": { "shopee-br": "https://s.shopee.com.br/an-uno" },
    "resistor": { "amazon-br": "https://www.amazon.com.br/dp/a-kit-of-resistors?tag=your-tag" },
    "resistor:220 Ω": { "amazon-br": "https://www.amazon.com.br/dp/only-220?tag=your-tag" }
  }
}
```

- **`stores`**, in the order their buttons show. `region` is `br` or `world`.
  `search` is for what has no link of its own: `{query}` becomes what is looked
  for, and `{slug}` the same in small letters with hyphens. A store with no
  `search` shows only where it has a link.
- **`links`**, by kind of part, the `kind` of a project file, or `uno`,
  `breadboard` and `jumper`. After a colon goes a value, written as the list
  writes it: `resistor:220 Ω`, `capacitor:100 nF`, `led:red`,
  `jumper:male-female`. The link of a value goes before the one of the kind,
  and that one before the search.
- **`paid`**, on a store or on a link written as `{ "url": …, "paid": … }`, says
  whether buying through it pays a commission. It is seldom needed, for the
  page knows most links by their address: see below.

A link has to begin with `https://`. What is wrong in the table is left out, and
a region with no store left, or a table that is missing or cannot be read, gets
the plain searches: a line always has somewhere to go.

### Two rules

- **A link that pays is told, once and in few words.** The page does it by
  itself, and only when some link on it pays: a line over the buttons, the
  sentence of Amazon at its foot when one of them is of Amazon, and a small
  `ad` in the buttons of Amazon outside Brazil. No price is shown: a store
  changes it, and does not want an old one told.
- **No link to a store goes in the program**, nor in what an assistant is told.
  Amazon does not take links from inside a program that runs on a computer, nor
  ones that go through another site on the way. So the program opens the page,
  and there the person clicks the final address of the store. A test looks for
  store addresses in the code.

### What each affiliate programme asks for

What a site that earns a commission has to say, as each programme had it on
2026-12-30, and what the page does about it. Read the terms again before putting
a real table online: they are what counts, and they change.

| Programme | What it asks for | On the page |
| --- | --- | --- |
| [Amazon, Brazil](https://associados.amazon.com.br/help/operating/agreement) | Section 5: a sentence on the site, word by word | At the foot: "Como participante do Programa de Associados da Amazon, sou remunerado pelas compras qualificadas efetuadas." |
| [Amazon, United States](https://affiliate-program.amazon.com/help/operating/agreement) | Section 5: a sentence on the site, word by word; its [help](https://affiliate-program.amazon.com/help/node/topic/GHQNZAU6669EZS98) also asks for a clear notice near each link, such as "#ad" | At the foot: "As an Amazon Associate I earn from qualifying purchases."; and `ad` in each button |
| [Mercado Livre](https://www.mercadolivre.com.br/l/boas-praticas-links) | Its good practices ask that what has an affiliate link be clearly marked as advertising | Over the buttons: "Publicidade: links com comissão" |
| Shopee, Brazil | Not found in what is public: see the terms in the affiliate's own panel | The same line |
| AliExpress | Not found in what is public: see the advertising rules in the help of [its portal](https://portals.aliexpress.com/help.htm) | The same line |

### How a link that pays is known

By its address, in `LOOKS` of `web/shop/shop.js`:

1. One with the mark of an affiliate pays, even if the table says that it does
   not: `tag` on Amazon, a short address such as `amzn.to`, `meli.la`,
   `s.shopee.com.br` or `s.click.aliexpress.com`, and the like.
2. One of those stores with nothing after its `?` but the words of a search is
   plain, and is told only if the table says that it pays.
3. Of any other, `paid` in the table is believed. **With nothing said it counts
   as paid**: a notice too many is no harm, and one that is missing may be.

The stores do not publish every form of their links, so a new one falls in the
third.
