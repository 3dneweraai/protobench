// Opens web/ in a headless Chrome and tries what each feature does there. Each
// file of scripts/web-tests/ is one: its `test` is given what
// scripts/web-page.mjs makes, and its `order` is its place among the others.
// Every one of them opens the page for itself, and none leaves anything for
// the next.
// Usage: node scripts/web-test.mjs picture.png [feature...]
// With the names of some, only those: `shopping` needs nothing built.

import { readdir } from "node:fs/promises";

import { launch } from "./web-page.mjs";

const [picture = "web-test.png", ...only] = process.argv.slice(2);
const folder = new URL("web-tests/", import.meta.url);
const names = (await readdir(folder)).filter((file) => file.endsWith(".mjs")).map((file) => file.slice(0, -4));
const missing = only.filter((name) => !names.includes(name));
if (missing.length) {
  console.error(`there is no scripts/web-tests/${missing[0]}.mjs`);
  process.exit(1);
}
const tests = await Promise.all(names.filter((name) => !only.length || only.includes(name)).map(async (name) => {
  const { order, test } = await import(new URL(`${name}.mjs`, folder));
  if (typeof order !== "number" || typeof test !== "function") throw new Error(`${name}.mjs has no order or no test`);
  return { name, order, test };
}));
tests.sort((one, other) => one.order - other.order || (one.name < other.name ? -1 : 1));

const web = await launch(picture);
let failed = null;
for (const { name, test } of tests) {
  const began = Date.now();
  try {
    await web.clear();
    await test(web);
    if (web.errors.length) throw new Error("the page logged errors");
    if (web.strays) throw new Error("the page asked for something from a place that is not played here");
    console.log(`ok ${name}, in ${((Date.now() - began) / 1000).toFixed(1)} s`);
  } catch (error) {
    failed = `${name}: ${error.message}`;
    // How it was when it failed says more than the words.
    await web.save(`${name}-failed`).catch(() => {});
    break;
  }
}
for (const error of web.errors) console.error(error);
web.close();
if (failed) {
  console.error(failed);
  process.exit(1);
}
process.exit(0);
