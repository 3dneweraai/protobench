#!/usr/bin/env node
// Checks a table of prices before it is put on the site, with the code the
// page reads it with, and says in words what is wrong and where.
//
//   node scripts/check-prices.mjs prices.json     what is wrong, and what is missing
//   node scripts/check-prices.mjs --new           a table to fill, with every thing there is
//
// It ends with 1 when something in the table would not be used. What it only
// finds odd, or not filled yet, stops nothing. See docs/shopping-list.md.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

import { MONEY, isFresh, read, today } from "../web/shop/prices.js";

// How many come together where it is no surprise, for a table to begin with.
const PACKS = { resistor: 100, capacitor: 10, electrolytic: 10, led: 10, button: 10, diode: 10, transistor: 10, jumper: 40,
  "jumper:male-clip": 10, "jumper:clip-clip": 10 };
// Of a high price so many times the low one, the comma may be out of place.
const WIDE = 5;

const has = (of, key) => of !== null && typeof of === "object" && Object.hasOwn(of, key);

// Whether something of the bench goes by this name, and if not, why.
export const unknown = (id, parts, isExact) => {
  const [, kind, value] = id.match(/^([^:]*)(?::(.*))?$/s);
  if (!has(parts, kind)) return `there is no part called ${kind}`;
  const part = parts[kind];
  if (value === undefined) {
    const isOne = !part.values && !part.name[0].includes("{value}");
    return isExact && !isOne ? `needs a value, as ${part.values ? `${kind}:${Object.keys(part.values)[0]}` : `resistor:220 Ω`}` : null;
  }
  if (part.values) return has(part.values, value) ? null : `is none of ${Object.keys(part.values).join(", ")}`;
  if (!part.name[0].includes("{value}")) return `${kind} has no values`;
  // As the bench writes it, or it is never found.
  const unit = /apacitor/.test(part.name[0]) ? /^\d{1,3}(\.\d)? [pn\u00b5]F$/ : /^\d{1,3}(\.\d{1,2})? [kM]?\u03a9$/;
  return unit.test(value) ? null : "has a value the bench does not write so: it is 220 Ω, 4.7 kΩ, 100 nF or 10 µF, with the space";
};

/// What is wrong in a table, what is only odd, and how many prices it gives in
/// each region.
export const check = (table, parts, date) => {
  const wrong = [];
  const odd = [];
  const book = read(table, (at, what) => wrong.push(`${at}: ${what}`));
  const counts = Object.fromEntries(Object.keys(MONEY).map((region) => [region, 0]));
  if (!book) return { wrong, odd, counts };
  const aged = (at, { seen }) => {
    if (isFresh(seen, book.months, date)) {
      if (seen > date) odd.push(`${at}: was seen on ${seen}, which is still to come`);
      return;
    }
    if (seen > date) wrong.push(`${at}: was seen on ${seen}, which is still to come`);
    else odd.push(`${at}: was seen on ${seen}, more than ${book.months} months ago, and is not shown`);
  };
  const spans = (at, told) => {
    for (const region of Object.keys(MONEY)) {
      if (!told[region]) continue;
      counts[region] += 1;
      const [low, high] = told[region];
      if (high > low * WIDE) odd.push(`${at}, ${region}: from ${low / 100} to ${high / 100} is a long way`);
    }
  };
  for (const [id, told] of book.prices) {
    const why = unknown(id, parts, false);
    if (why) wrong.push(`${id}: ${why}`);
    aged(id, told);
    spans(id, told);
  }
  for (const kit of book.kits) {
    const at = `kit ${kit.id}`;
    for (const id of kit.has.keys()) {
      const why = unknown(id, parts, true);
      if (why) wrong.push(`${at}, ${id}: ${why}`);
    }
    aged(at, kit);
    spans(at, kit);
  }
  // Each thing there is, and each of its values where they are few.
  for (const [kind, part] of Object.entries(parts)) {
    const ids = part.values ? Object.keys(part.values).map((value) => `${kind}:${value}`) : [kind];
    for (const region of Object.keys(MONEY)) {
      const isMissing = (id) => !book.prices.get(id)?.[region] && !book.prices.get(kind)?.[region];
      const missing = ids.filter(isMissing);
      if (missing.length > 0) odd.push(`${missing.length === ids.length ? kind : missing.join(", ")}, ${region}: has no price`);
    }
  }
  return { wrong, odd, counts };
};

/// A table to fill, each thing on a line of its own.
export const blank = (parts, date) => {
  const ids = Object.keys(parts).flatMap((kind) => [kind, ...Object.keys(PACKS).filter((id) => id.startsWith(`${kind}:`))]);
  const lines = ids.map((id) => {
    const pack = PACKS[id] ? `"pack": ${PACKS[id]}, ` : "";
    return `    ${JSON.stringify(id)}: { ${pack}"br": null, "world": null }`;
  });
  return `{
  "months": 6,
  "seen": "${date}",
  "prices": {
${lines.join(",\n")}
  },
  "kits": {
    "starter": {
      "name": ["Starter kit", "Kit iniciante"],
      "br": null,
      "world": null,
      "has": {
        "uno": 1, "breadboard": 1, "jumper:male-male": 65,
        "resistor:220 Ω": 10, "resistor:1 kΩ": 10, "resistor:10 kΩ": 10,
        "led:red": 5, "led:yellow": 5, "led:green": 5, "button": 5
      }
    }
  }
}
`;
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [file] = process.argv.slice(2);
  const parts = JSON.parse(await readFile(new URL("../web/shop/parts.json", import.meta.url), "utf8"));
  if (file === "--new") {
    process.stdout.write(blank(parts, today()));
  } else if (!file) {
    console.error("Usage: node scripts/check-prices.mjs prices.json, or --new for a table to fill");
    process.exitCode = 2;
  } else {
    let table;
    try {
      table = JSON.parse(await readFile(file, "utf8"));
    } catch (error) {
      console.error(`${file} cannot be read: ${error.message}`);
      process.exit(1);
    }
    const { wrong, odd, counts } = check(table, parts, today());
    for (const line of odd) console.log(`  odd    ${line}`);
    for (const line of wrong) console.log(`  WRONG  ${line}`);
    const told = Object.entries(counts).map(([region, count]) => `${count} in ${region}`).join(", ");
    console.log(wrong.length > 0
      ? `Not good yet: ${wrong.length} wrong, and not used by the page.`
      : `Good to go. Prices: ${told}.`);
    process.exitCode = wrong.length > 0 ? 1 : 0;
  }
}
