// `node --test scripts/publish.test.mjs`, with the page built or not.

import assert from "node:assert/strict";
import { access, appendFile, cp, mkdtemp, readFile, readdir, writeFile, mkdir } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, relative } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { SITE } from "./moved.mjs";
import { publish } from "./publish.mjs";

const web = fileURLToPath(new URL("../web/", import.meta.url));
const PAGES = ["index.html", "embed/index.html", "gallery/index.html", "p/index.html", "shop/index.html"];

// What is built stands in for itself, and is as small as it can be.
const made = async () => {
  const folder = await mkdtemp(join(tmpdir(), "protobench-site-"));
  const [from, site, versions] = ["web", "site", "versions"].map((name) => join(folder, name));
  await cp(web, from, { recursive: true, filter: (path) => !path.startsWith(join(web, "pkg")) });
  await mkdir(join(from, "pkg"));
  for (const name of ["protobench", "page"]) {
    await writeFile(join(from, `pkg/${name}.js`), `export default () => new URL("${name}_bg.wasm", import.meta.url);`);
    await writeFile(join(from, `pkg/${name}_bg.wasm`), name);
  }
  return { from, site, versions };
};

/// Every script, style and WebAssembly a page ends up asking for, each by
/// where it is in the site.
const asked = async (site, page) => {
  const found = new Set();
  const read = async (file) => {
    const text = await readFile(join(site, file), "utf8");
    const all = text.matchAll(/(?:(?:src|href)=|from |import\(|new URL\()["']((?![a-z]+:|\/)[^"'\s]+\.(?:css|js|wasm))["']/g);
    for (const [, address] of all) {
      const next = join(dirname(file), address);
      if (found.has(next)) continue;
      found.add(next);
      if (next.endsWith(".js")) await read(next);
    }
  };
  await read(page);
  return [...found];
};

test("all that a page runs is of the same site as the page", async () => {
  const { from, site, versions } = await made();
  const { its } = await publish(from, site, versions);
  for (const page of PAGES) {
    const files = await asked(site, page);
    assert.ok(files.length >= 2, `${page} asks for ${files}`);
    for (const file of files) {
      assert.ok(file.startsWith(`v/${its}/`), `${page} asks for ${file}`);
      await access(join(site, file));
    }
  }
  assert.ok((await asked(site, "p/index.html")).includes(`v/${its}/pkg/page_bg.wasm`));
  assert.ok((await asked(site, "embed/index.html")).includes(`v/${its}/pkg/protobench_bg.wasm`));
});

test("a page that was kept finds its own for a day, and then it is gone", async () => {
  const { from, site, versions } = await made();
  const start = new Date("2026-12-31T12:00:00Z");
  const after = (hours) => new Date(start.getTime() + hours * 3_600_000);
  const first = await publish(from, site, versions, start);
  const files = await asked(site, "p/index.html");
  // The same again is the same folder.
  assert.equal((await publish(from, site, versions, after(1))).its, first.its);

  await appendFile(join(from, "p/github.js"), "\n// Another.\n");
  const second = await publish(from, site, versions, after(2));
  assert.notEqual(second.its, first.its);
  for (const file of files) await access(join(site, file));
  assert.ok((await asked(site, "p/index.html")).every((file) => file.startsWith(`v/${second.its}/`)));

  // A day is from when the other took its place, and not from when it was made.
  await publish(from, site, versions, after(25));
  assert.deepEqual((await readdir(join(site, "v"))).sort(), [first.its, second.its, "versions.json"].sort());
  await publish(from, site, versions, after(27));
  assert.deepEqual((await readdir(join(site, "v"))).sort(), [second.its, "versions.json"].sort());
});

test("many sites in one day leave the last of them", async () => {
  const { from, site, versions } = await made();
  const all = [];
  for (let n = 0; n < 9; n++) {
    await writeFile(join(from, "pkg/page_bg.wasm"), `page ${n}`);
    all.push((await publish(from, site, versions, new Date(Date.UTC(2026, 11, 31, 12, n)))).its);
  }
  assert.deepEqual((await readdir(join(site, "v"))).sort(), [...all.slice(-6), "versions.json"].sort());
});

test("a page that asks for what is not there does not go up", async () => {
  const { from, site, versions } = await made();
  await appendFile(join(from, "shop/index.html"), '<script src="gone.js"></script>');
  await assert.rejects(publish(from, site, versions), /shop\/index\.html asks for gone\.js/);
});

test("every page has its icons and its card, where it says they are", async () => {
  const { from, site, versions } = await made();
  await publish(from, site, versions);
  for (const page of [...PAGES, "accuracy/index.html", "404.html"]) {
    const text = await readFile(join(site, page), "utf8");
    const all = [...text.matchAll(/<link rel="(icon|apple-touch-icon|manifest)" href="([^"]+)"/g)];
    assert.deepEqual(all.map(([, rel]) => rel).filter((rel) => rel !== "manifest"), ["icon", "icon", "apple-touch-icon"], page);
    // What is not there is answered with 404.html at any depth: its own
    // addresses are from the root.
    for (const [, , address] of all) {
      assert.equal(address.startsWith("/"), page === "404.html", `${page} asks for ${address}`);
      await access(address.startsWith("/") ? join(site, address) : join(site, dirname(page), address));
    }
    const cards = [...text.matchAll(/<meta (?:property="og|name="twitter):image" content="([^"]+)"/g)];
    assert.equal(cards.length, /name="description"/.test(text) ? 2 : 0, page);
    for (const [, address] of cards) {
      assert.ok(address.startsWith(`${SITE}/`), `${page} shows ${address}`);
      await access(join(site, address.slice(SITE.length)));
    }
  }
  for (const { src } of JSON.parse(await readFile(join(site, "site.webmanifest"), "utf8")).icons) await access(join(site, src));
});

test("the rest of the site is as it was", async () => {
  const { from, site, versions } = await made();
  await publish(from, site, versions);
  const all = async (folder) => (await readdir(folder, { recursive: true, withFileTypes: true }))
    .filter((one) => one.isFile()).map((one) => relative(folder, join(one.parentPath, one.name)));
  const there = await all(site);
  for (const file of await all(from)) assert.ok(there.includes(file), `${file} is not in the site`);
  for (const file of ["shop/links.json", "shop/parts.json"]) {
    assert.equal(await readFile(join(site, file), "utf8"), await readFile(join(from, file), "utf8"));
  }
});
