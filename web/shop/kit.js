// The whole of a list in one store, in one click: the address that opens the
// store with the cart filled, where the store has one, and what is left out of
// it. Where it has none, the page of each thing, in order. Nothing of the page
// is in here. See docs/shopping-list.md.

import { has, pays, where } from "./stores.js";

// What a store calls a thing: letters and numbers, whatever the store.
const ID = /^[A-Za-z0-9][A-Za-z0-9_-]{0,39}$/;
const isId = (id) => typeof id === "string" && ID.test(id);
const isCount = (n, most) => Number.isInteger(n) && n >= 1 && n <= most;

// What a store sells a line of the list as: which product, how many of the
// thing come in one, whether it is only that or an assortment with so many of
// each, and what has to go with it: the cable of a board that comes with none.
// `null` when the table does not know.
export const product = (table, item, store) => {
  for (const key of [item.id, item.kind]) {
    const told = has(table.products, key) && has(table.products[key], store) ? table.products[key][store] : null;
    const id = typeof told === "string" ? told : has(told, "id") ? told.id : null;
    const pack = has(told, "pack") ? told.pack : 1;
    const also = has(told, "also") ? told.also : [];
    if (!isId(id) || !isCount(pack, 10000) || !Array.isArray(also) || also.length > 5 || !also.every(isId)) continue;
    return { id, pack, also, isMixed: key !== item.id || (has(told, "mixed") && told.mixed === true) };
  }
  return null;
};

// The cart of these lines: each product once, with how many of it. Two lines
// of the very same product are added up; two things that come in the same
// assortment take one, for it has some of each.
const NONE = { exact: 0, mixed: 0 };
const filled = (table, list, store) => {
  const products = new Map();
  const inside = [];
  const outside = [];
  for (const item of list) {
    const found = product(table, item, store);
    if (!found) { outside.push(item); continue; }
    const packs = Math.ceil(item.count / found.pack);
    const { exact, mixed } = products.get(found.id) ?? NONE;
    products.set(found.id, found.isMixed ? { exact, mixed: Math.max(mixed, packs) } : { exact: exact + packs, mixed });
    for (const id of found.also) {
      const other = products.get(id) ?? NONE;
      products.set(id, { ...other, exact: other.exact + packs });
    }
    inside.push({ item, packs, pack: found.pack, id: found.id, isMixed: found.isMixed });
  }
  return { products: [...products].map(([id, { exact, mixed }]) => ({ id, count: exact + mixed })), inside, outside };
};

/// What one click does for a list at a store. `cart` is the address that fills
/// it, or `null` for a store that has none or sells nothing of the list there;
/// `inside` is what the cart has, `products` how many of each product, and
/// `pages` what is still to be found by itself, each with its address or
/// `null` where the store has none.
export const kit = (table, list, store, language) => {
  const its = has(table?.stores, store) ? table.stores[store] : null;
  if (!its) return null;
  const { products, inside, outside } = its.cart ? filled(table, list, store) : { products: [], inside: [], outside: list };
  const pages = outside.map((item) => ({ item, to: where(table, item, store, language) }));
  if (products.length === 0) return { cart: null, products, inside, pages };
  const items = products.map(({ id, count }, n) => its.cart.item
    .replaceAll("{id}", encodeURIComponent(id)).replaceAll("{count}", String(count)).replaceAll("{n}", String(n + 1)));
  const url = its.cart.url.replace("{items}", () => items.join(its.cart.between));
  return { cart: { url, paid: pays(url, its.cart.paid) }, products, inside, pages };
};
