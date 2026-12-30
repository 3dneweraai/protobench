# The shopping list

What to buy to make a project on a real table, and how to wire it there. The
cart in the title bar, or the key B, shows it over the bench; in a window
barely wide, it is in the menu of the examples. `Copy as text` copies both
tables, for a message or a sheet of paper. An assistant gets the same two
tables as data, from the tool `shopping` of [`protobench mcp`](mcp.md).
`Where to buy` opens [the page](#where-to-buy) where each thing is bought.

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
  whether buying through it pays a commission. **What does not say so counts as
  paid.**

A link has to begin with `https://`. What is wrong in the table is left out, and
a region with no store left, or a table that is missing or cannot be read, gets
the plain searches: a line always has somewhere to go.

### Two rules

- **The page writes nothing of a commission**, beside the links or at its foot.
  From `paid` it only marks a link as `sponsored` for the browser. No price is
  shown: a store changes it, and does not want an old one told.
- **No link to a store goes in the program**, nor in what an assistant is told.
  Amazon does not take links from inside a program that runs on a computer, nor
  ones that go through another site on the way. So the program opens the page,
  and there the person clicks the final address of the store. A test looks for
  store addresses in the code.

### What each affiliate programme asks for

What a site that earns a commission has to say, as each programme had it on
2026-12-30. The page says none of it today. Read the terms again before putting
a real table online: they are what counts, and they change.

| Programme | What it asks for |
| --- | --- |
| [Amazon, Brazil](https://associados.amazon.com.br/help/operating/agreement) | Section 5: this sentence on the site, "Como participante do Programa de Associados da Amazon, sou remunerado pelas compras qualificadas efetuadas." |
| [Amazon, United States](https://affiliate-program.amazon.com/help/operating/agreement) | Section 5: this sentence on the site, "As an Amazon Associate I earn from qualifying purchases." Its [help](https://affiliate-program.amazon.com/help/node/topic/GHQNZAU6669EZS98) also asks for a short notice near each link, such as "(paid link)". |
| [Mercado Livre](https://www.mercadolivre.com.br/l/boas-praticas-links) | Its good practices ask that what has an affiliate link be clearly marked as advertising. No sentence was found. |
| Shopee, Brazil | Not found in what is public: see the terms in the affiliate's own panel. |
| AliExpress | Not found in what is public: see the advertising rules in the help of [its portal](https://portals.aliexpress.com/help.htm). |

A sentence goes in the foot of the page, in `notes` of `web/shop/shop.js`, in
both languages. `scripts/shop-test.mjs` holds what the foot says, so it changes
with it.
