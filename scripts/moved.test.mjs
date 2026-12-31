// node --test scripts/moved.test.mjs

import assert from "node:assert/strict";
import { mkdtemp, readFile, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { SITE, moved, there } from "./moved.mjs";

test("a link somebody kept opens the same thing in the new site", () => {
  assert.equal(there("/protobench/", "?open=ada/night-light"), `${SITE}/?open=ada/night-light`);
  assert.equal(there("/protobench/p/", "?ada/night-light", "#code"), `${SITE}/p/?ada/night-light#code`);
  assert.equal(there("/protobench/embed/index.html", "?ada/night-light&inputs"), `${SITE}/embed/index.html?ada/night-light&inputs`);
  assert.equal(there("/protobench/shop/", "", "#uno=1"), `${SITE}/shop/#uno=1`);
  assert.equal(there("/protobench"), `${SITE}/`);
  assert.equal(there("/protobench/v/0123/pkg/protobench.js"), `${SITE}/v/0123/pkg/protobench.js`);
});

test("only the folder of the site is taken out of an address", () => {
  assert.equal(there("/protobenches/"), `${SITE}/protobenches/`);
  assert.equal(there("/"), `${SITE}/`);
});

test("every page the site had goes on, and so does anything else", async () => {
  const to = await mkdtemp(join(tmpdir(), "moved-"));
  try {
    await moved(to);
    assert.deepEqual((await readdir(to)).sort(), ["404.html", "accuracy", "embed", "index.html", "p", "shop"]);
    for (const file of ["index.html", "404.html", "p/index.html", "embed/index.html", "shop/index.html", "accuracy/index.html"]) {
      const text = await readFile(join(to, file), "utf8");
      assert.match(text, /location\.replace\(there\(location\.pathname, location\.search, location\.hash\)\)/);
      assert.match(text, /localStorage\.removeItem\("protobench\.account"\)/);
      // What the page runs is what was tested above, to the letter.
      assert.ok(text.includes(String(there)));
    }
    assert.match(await readFile(join(to, "p/index.html"), "utf8"), /rel="canonical" href="https:\/\/protobench\.3dneweraai\.com\/p\/"/);
  } finally {
    await rm(to, { recursive: true, force: true });
  }
});
