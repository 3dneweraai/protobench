#!/usr/bin/env node
// Checks a table of links before it is put on the site, with the code the
// pages read it with: says in words what is wrong and where, and how much of a
// kit each store can put in a cart.
//
//   node scripts/check-links.mjs links.json                what is wrong, and what is missing
//   node scripts/check-links.mjs links.json 'uno=1&…'      the same, and the address each store gets
//
// It ends with 1 when something in the table would not be used. Nothing is
// asked of any store. See docs/buy-the-kit.md.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

import { unknown } from "./check-prices.mjs";
import { kit, product } from "../web/shop/kit.js";
import { REGIONS, has, link, read, wanted } from "../web/shop/stores.js";

const isTable = (of) => of !== null && typeof of === "object" && !Array.isArray(of);

/// What is wrong in a table, what is only odd, and what each store with a cart
/// has no product for.
export const check = (table, parts) => {
  const wrong = [];
  const odd = [];
  const without = {};
  if (!isTable(table) || !isTable(table.stores)) return { wrong: ["the table: has no stores, between { and }"], odd, without };
  const book = read(table);
  for (const [id, told] of Object.entries(table.stores)) {
    const store = has(book.stores, id) ? book.stores[id] : null;
    if (!store || store.name !== told?.name?.trim?.().slice(0, 40)) {
      wrong.push(`${id}: needs a name, and a region that is ${Object.keys(REGIONS).join(" or ")}`);
      continue;
    }
    if (has(told, "search") && !store.search) wrong.push(`${id}: its search is not an address that begins with https://`);
    if (has(told, "cart") && !store.cart) {
      wrong.push(`${id}: its cart needs a url that begins with https:// and has {items} once, and an item with {id} and {count}`);
    }
    if (!store.search && !store.cart) odd.push(`${id}: has no search and no cart, and shows only where it has a link`);
  }
  for (const [name, isRight, what] of [
    ["links", (told) => link(told) || (isTable(told) && link(told.url)), "is not an address that begins with https://"],
    ["products", (_, store, item) => product(book, item, store), "is not a product: it is \"123\", or { \"id\": \"123\", \"pack\": 10 }, with \"mixed\": true or \"also\": [\"456\"] when needed"],
  ]) {
    if (has(table, name) && !isTable(table[name])) { wrong.push(`${name}: is not an object, between { and }`); continue; }
    for (const [key, told] of Object.entries(table[name] ?? {})) {
      const why = key.startsWith("kit:") && name === "links" ? null : unknown(key, parts, false);
      if (why) { wrong.push(`${name}, ${key}: ${why}`); continue; }
      if (!isTable(told)) { wrong.push(`${name}, ${key}: is not an object, between { and }`); continue; }
      for (const [store, one] of Object.entries(told)) {
        if (!has(book.stores, store)) wrong.push(`${name}, ${key}: there is no store called ${store}`);
        else if (!isRight(one, store, { id: key, kind: key })) wrong.push(`${name}, ${key}, ${store}: ${what}`);
        else if (name === "products" && !book.stores[store].cart) odd.push(`${name}, ${key}, ${store}: is not used, for the store has no cart`);
      }
    }
  }
  for (const [id, store] of Object.entries(book.stores)) {
    if (!store.cart) continue;
    const isMissing = (key) => !product(book, { id: key, kind: key.split(":")[0] }, id);
    without[id] = Object.entries(parts).flatMap(([kind, part]) => {
      const ids = part.values ? Object.keys(part.values).map((value) => `${kind}:${value}`) : [kind];
      // One that is told by a value nobody listed is there if any is.
      if (!part.values && Object.keys(book.products).some((key) => key.startsWith(`${kind}:`) && has(book.products[key], id))) return [];
      return ids.filter(isMissing);
    });
  }
  return { wrong, odd, without };
};

const main = async ([file, list]) => {
  const parts = JSON.parse(await readFile(new URL("../web/shop/parts.json", import.meta.url), "utf8"));
  let table;
  try {
    table = JSON.parse(await readFile(file, "utf8"));
  } catch (error) {
    console.error(`${file}: ${error.message}`);
    return 1;
  }
  const { wrong, odd, without } = check(table, parts);
  for (const line of wrong) console.log(`wrong  ${line}`);
  for (const line of odd) console.log(`odd    ${line}`);
  for (const [store, ids] of Object.entries(without)) {
    console.log(ids.length > 0 ? `odd    ${store}: has no product for ${ids.join(", ")}` : `       ${store}: has everything there is`);
  }
  if (list) {
    const book = read(table);
    for (const store of Object.keys(book.stores)) console.log(`${store}: ${kit(book, wanted(parts, list), store, 0).cart?.url ?? "no cart"}`);
  }
  console.log(wrong.length > 0 ? `${wrong.length} to mend.` : "Good to go.");
  return wrong.length > 0 ? 1 : 0;
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  if (!process.argv[2]) {
    console.error("which table? node scripts/check-links.mjs links.json");
    process.exit(1);
  }
  process.exit(await main(process.argv.slice(2)));
}
