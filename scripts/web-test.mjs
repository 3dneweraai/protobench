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

/// One try of a test, from a page with nothing of another test left in it.
const tried = async (test) => {
  await web.clear();
  web.strays = 0;
  await test(web);
  if (web.errors.length) throw new Error("the page logged errors");
  if (web.strays) throw new Error("the page asked for something from a place that is not played here");
};

// A test that fails is tried once more, from the start. One that then passes
// waited for a moment and not for the thing it means, which a slow machine
// shows: it does not stop what is being checked, and it is said aloud, to be
// mended in the test. One that fails twice is a failure, and the rest is not
// tried: a page that does not open would fail each of them as slowly.
let failed = null;
const twice = [];
for (const { name, test } of tests) {
  const began = Date.now();
  const whys = [];
  while (whys.length < 2) {
    try {
      await tried(test);
      break;
    } catch (error) {
      whys.push(error.message);
      // How it was when it failed says more than the words.
      await web.save(`${name}-failed${whys.length > 1 ? "-again" : ""}`).catch(() => {});
      for (const said of web.errors) console.error(`  ${name}: ${said}`);
    }
  }
  const took = `${((Date.now() - began) / 1000).toFixed(1)} s`;
  if (whys.length === 2) {
    failed = `${name}: ${whys[1]}`;
    break;
  }
  if (whys.length) {
    twice.push(`${name}: ${whys[0]}`);
    console.log(`ok ${name}, at the second try, in ${took}`);
  } else {
    console.log(`ok ${name}, in ${took}`);
  }
}
web.close();
for (const which of twice) {
  // In a pull request this stands beside the check, where it is seen.
  console.log(process.env.GITHUB_ACTIONS
    ? `::warning title=A page test passed only at its second try::${which}`
    : `passed only at its second try: ${which}`);
}
if (failed) {
  console.error(failed);
  process.exit(1);
}
process.exit(0);
