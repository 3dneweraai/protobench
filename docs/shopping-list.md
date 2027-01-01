# The shopping list

What to buy to make a project on a real table, and how to wire it there. The
cart in the title bar, or the key B, shows it beside the bench, in the place of
the inspector, and puts it away; in a window barely wide, or on a phone, it is in the menu of
the examples. A part that is selected comes over it, and Escape goes back to the
list. `Copy` copies both tables as text, for a message or a sheet of paper. An
assistant gets the same two tables as data, from the tool `shopping` of
[`protobench mcp`](mcp.md). `Buy the kit` opens [the page](#where-to-buy) where
all of it is bought: see [the kit in one click](buy-the-kit.md).

A click on a line says that you already have it: it leaves the sum and the kit,
and is remembered for the next project. In a browser, the page where the parts
are bought and the page of a project know it too.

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

`Buy the kit` opens a page of ours, `shop/` beside the bench in the browser,
with what is left of the list after the `#` of its address:

```
https://protobench.3dneweraai.com/shop/#uno=1&resistor:220%20%CE%A9=5&led:red=2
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

- **`cart`**, on a store, and **`products`** are what fills the cart of a store in
  one click: see [the kit in one click](buy-the-kit.md#the-table).

A link has to begin with `https://`. What is wrong in the table is left out, and
a region with no store left, or a table that is missing or cannot be read, gets
the plain searches: a line always has somewhere to go.

- **`factories`**, for the page where [a board](circuit-board.md) is ordered,
  `board.html` beside this one: a `name`, a `region`, a `url` in which `{width}`
  and `{height}` become the size of the board, and `paid`. How the links of a
  factory look is not known by the page, so one that does not say `"paid":
  false` is told as one that pays. With none in the table, the page has three.

### Two rules

- **A link that pays is told, once and in few words.** The page does it by
  itself, and only when some link on it pays: a line over the buttons, the
  sentence of Amazon at its foot when one of them is of Amazon, and a small
  `ad` in the buttons of Amazon outside Brazil. The price of a store is never
  shown: it changes it, and does not want an old one told. What a thing costs
  is told as [an estimate](#what-it-costs), of no store in particular.
- **No link to a store goes in the program**, nor in what an assistant is told,
  which is the address of our page.
  Amazon does not take links from inside a program that runs on a computer, nor
  ones that go through another site on the way. So the program opens the page,
  and there the person clicks the final address of the store. A test looks for
  store addresses in the code.

### What it costs

Beside each line, and at the foot for all of it, the page tells about what it
costs, from the lowest to the highest: `about R$ 85 to R$ 130`. In reais for
Brazil, in dollars for anywhere else, without delivery, and always with the
month the prices were looked at.

- **Whole packs are counted.** Two resistors cost a pack of a hundred, for no
  shop opens one, and the line says so. What the person has already is out of
  the sum.
- **What has no price is told**, by its name, and is not counted as nothing.
- **A price grows old.** After as many months as the table says, it is not shown.
- **A kit is offered** when it has more than half of what is left to buy, and
  with the rest bought by itself comes out at least a tenth cheaper.

The prices are in `prices.json`, beside `links.json`, and are kept the same way:
read each time the page opens, and changed with no release. **The one in this
repository has no price in it**, for one that nobody looked at is not to be told
to anyone. The real one goes over it when the page is put online.

```json
{
  "months": 6,
  "seen": "2026-12-30",
  "prices": {
    "uno": { "br": [60, 110], "world": [12, 28] },
    "breadboard": { "br": [12, 25], "world": [3, 6] },
    "resistor": { "pack": 100, "br": [8, 15.5], "world": [2, 5] },
    "led:blue": { "pack": 10, "br": [5, 9], "seen": "2026-11-02" }
  },
  "kits": {
    "starter": {
      "name": ["Starter kit", "Kit iniciante"],
      "br": [120, 160],
      "world": [25, 40],
      "has": { "uno": 1, "breadboard": 1, "resistor:220 Ω": 10, "led:red": 5 }
    }
  }
}
```

These are made up, to show the form.

- **`months`**: for how long a price is shown after it was seen, 1 to 60.
- **`seen`**: the day the prices were looked at. One that was looked at on
  another day says so for itself.
- **`prices`**, by what `links` goes by: a kind, or a kind and a value. The one
  of a value goes before the one of the kind. `br` in reais and `world` in
  dollars, each `[lowest, highest]`, for one `pack`: how many come together, 1
  if it does not say. `null` is one that was not filled yet.
- **`kits`**: a `name` in English and in Portuguese, the price in each region,
  and what it `has`, each thing with its value and how many. Where it is bought
  goes in `links.json`, under `kit:starter`; with none there, it is searched for
  by its name.

What is wrong in a table is left out, and one that is missing, that cannot be
read or that does not say its `months` shows no price: the list and the stores
are as they were.

#### In the app, and in a README

The panel tells the same under each thing and at its foot, from the same table:
the app asks our page for `prices.json` when the list is opened or a project is
about to be published, and says nothing of the project or of who asks. The
desktop app keeps the last table it read, in `prices.json` beside its settings,
for when there is no network. With no table, the list is as if there were no
prices: no error, and no empty place. The money goes by the language until
another is picked.

A project that is published has one line of it in its README, under what to
buy, in both moneys and with the month the prices were looked at. It is written
again only when something else in the README changes: a project nobody touched
gets no commit because a price moved.

The page does its sums in `web/shop/prices.js` and the app in
`crates/project/src/cost.rs`. `scripts/price-cases.json` holds both to the same
answers.

#### To fill it by hand

```sh
node scripts/check-prices.mjs --new > prices.json
```

writes a table with every thing the bench has, today for a date, and `null`
where a price goes. Look for each in two or three stores, write the lowest and
the highest that a person would pay, and leave out the odd ones. Then

```sh
node scripts/check-prices.mjs prices.json
```

reads it as the page does and says what is wrong and where, and what is odd: a
price that is missing or too old, and one whose comma may be out of place. It
ends with 1 when something is wrong, for a script that puts the site online.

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

By its address, in `LOOKS` of `web/shop/stores.js`:

1. One with the mark of an affiliate pays, even if the table says that it does
   not: `tag` on Amazon, a short address such as `amzn.to`, `meli.la`,
   `s.shopee.com.br` or `s.click.aliexpress.com`, and the like.
2. One of those stores with nothing after its `?` but the words of a search is
   plain, and is told only if the table says that it pays.
3. Of any other, `paid` in the table is believed. **With nothing said it counts
   as paid**: a notice too many is no harm, and one that is missing may be.

The stores do not publish every form of their links, so a new one falls in the
third.
