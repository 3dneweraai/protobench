# The kit in one click

**English** | [Português](buy-the-kit.pt-BR.md)

From any project, one click opens a store with what it takes to build it on a
real table in the cart: the board, the breadboard, each part in the right
quantity, and the jumper wires. You look the cart over, and pay there. Protobench
sells nothing, signs in nowhere and never finishes a purchase.

## How to get there

- **In the window:** the cart in the title bar, or the key B, opens the
  [shopping list](shopping-list.md). Click on what you already have, and then on
  `Buy the kit`: our page opens with the rest, and its button fills the cart.
- **On the page of a project:** `Buy the kit`, beside its name, goes to the kit, and
  the button there opens the store.
- **With an assistant:** the tool [`shopping`](tools/shopping.md) answers the
  address of our page with the list, as `kit`.

## What shows

- **All of the kit**, each thing with how many. `I already have this` takes one out,
  and is remembered.
- **The stores** of your region. The one you pick is remembered, for each region.
- **About how much it costs**, when [the prices](shopping-list.md#what-it-costs)
  are known.
- **What goes in the cart**, in the packs the store sells: 21 jumper wires are one
  pack of 40.
- **What does not**: something the store does not have is told, with a link to look
  for it.

A store that ran out of something leaves it out of the cart, and says so there. In
some, the kit takes the place of what was in your cart.

**Some stores have no link that fills a cart.** The page says it, and the button
opens the page of each thing instead, one at a time, in order. Nothing is opened
that you did not click.

## The table

What each store sells is in `links.json`, beside [the
links](shopping-list.md#links-to-the-stores), and changes with no release:

```json
{
  "stores": {
    "a-store": {
      "name": "A store",
      "region": "br",
      "paid": false,
      "search": "https://store.example/?s={query}",
      "cart": {
        "url": "https://store.example/checkout-link/?products={items}",
        "item": "{id}:{count}",
        "between": ","
      }
    }
  },
  "products": {
    "uno": { "a-store": "1511" },
    "resistor:220 Ω": { "a-store": { "id": "2075", "pack": 10 } },
    "led": { "a-store": { "id": "934", "pack": 5 } }
  }
}
```

- **`cart`** is how the store is given a cart in an address. `url` has `{items}`
  once, where the things go. `item` is how each is written: `{id}` is the product,
  `{count}` how many, and `{n}` its number in the list, from 1, for a store that
  counts them. `between` goes between two of them, `&` if it does not say.
- **`products`**, by what `links` goes by: a kind of part, or a kind and a value.
  Each is what the store calls the product, or that and how many come in a
  `pack`.
- **A product of a kind that has values is an assortment**, with a `pack` of each
  value: red and green LEDs take one box, not two. One of a value goes before it.
  `"mixed": true` says the same of a product of one value, for a box that has
  only some of them.
- **`also`** is what has to go with a product, by what the store calls it: the
  cable of a board sold without one, `{ "id": "403", "also": ["428"] }`.

Forms that are known to exist:

| Kind of store | `url` | `item` | `between` |
| --- | --- | --- | --- |
| WooCommerce, 10 or later ([its guide](https://developer.woocommerce.com/docs/best-practices/urls-and-routing/checkout-urls/)) | `https://…/checkout-link/?products={items}` | `{id}:{count}` | `,` |
| Shopify ([its guide](https://shopify.dev/docs/apps/build/checkout/create-cart-permalinks)) | `https://…/cart/{items}?storefront=true` | `{id}:{count}`, with the number of the variant | `,` |

**Amazon is not in it.** Its address that fills a cart, `/gp/aws/cart/add.html`,
asked for a sign-in on 2026-12-31, in Brazil and in the United States, and its
guide is no longer there. It gets a page for each thing.

Open the address signed out before putting a store in the table: a shop may have
turned it off.

```sh
node scripts/check-links.mjs links.json 'uno=1&resistor:220%20%CE%A9=5'
```

says what is wrong in a table and where, what each store has no product for, and
the address each gives for a list. It asks nothing of any store.

### The table in this repository

It pays nobody. On 2026-12-31 its two carts were opened, signed out. Instituto
Digital, in Brazil, had the eleven things of the example Crossing in it, in the
right quantities. The Arduino Store of the United States had the eight products
that were asked of it, but it sells few parts by themselves: of the Crossing it has the
board, the breadboard, the LEDs, the button and the wires. The products are what
the shops had that day.

The real table, with the marks of an affiliate, comes from the secret
`PROTOBENCH_SHOP_LINKS` when the site is published, and is not in the repository.
A cart that pays is told as any other link that does: [once, in one
line](shopping-list.md#two-rules).
