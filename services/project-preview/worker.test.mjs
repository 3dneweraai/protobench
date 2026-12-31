// node --test services/project-preview/worker.test.mjs

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { onRequest } from "../../functions/s/[[path]].js";
import worker from "./worker.js";

const RAW = "https://raw.githubusercontent.com/";
const PAGE = "https://3dneweraai.github.io/protobench/p/";

// GitHub, as far as this goes: it remembers what it was asked.
const github = (files) => {
  const asked = [];
  globalThis.fetch = async (url, init = {}) => {
    asked.push(url);
    assert.ok(url.startsWith(RAW), url);
    const body = files[url.slice(RAW.length)];
    if (body instanceof Error) throw body;
    if (typeof body === "number") return new Response("", { status: body });
    if (body === undefined) return new Response("404: Not Found", { status: 404 });
    return new Response(init.method === "HEAD" ? null : body, { headers: { "content-length": String(body.length) } });
  };
  return asked;
};
const lamp = (more = {}) => ({
  "ada/lamp/HEAD/project.json": JSON.stringify({ format: 2, name: "Lamp", author: "Ada", parts: [], source: "lamp.c", ...more }),
  "ada/lamp/HEAD/lamp.c": "// A lamp that turns on when it gets dark.\n//\n// Pin 9: the lamp\nint main() {}\n",
  "ada/lamp/HEAD/preview.png": "a picture",
});
const ask = (path, headers = {}, method = "GET") => worker.fetch(new Request(`https://project.example${path}`, { method, headers }));
const tag = (page, name) => page.match(new RegExp(`<meta (?:property|name)="${name}" content="([^"]*)">`))?.[1];

test("what draws a card is told the name, what it does and the picture", async () => {
  const asked = github(lamp());
  const answer = await ask("/ada/lamp");
  const page = await answer.text();
  assert.equal(answer.status, 200);
  assert.equal(tag(page, "og:title"), "Lamp");
  assert.equal(tag(page, "og:description"), "A lamp that turns on when it gets dark.");
  assert.equal(tag(page, "description"), "A lamp that turns on when it gets dark.");
  assert.equal(tag(page, "og:image"), `${RAW}ada/lamp/HEAD/preview.png`);
  assert.equal(tag(page, "og:url"), "https://project.example/ada/lamp");
  assert.equal(tag(page, "twitter:card"), "summary_large_image");
  assert.ok(page.includes(`<a href="${PAGE}?ada/lamp">Lamp</a>`));
  assert.equal(answer.headers.get("cache-control"), "public, max-age=600");
  assert.equal(asked.length, 3);
});

test("a person goes to the page, and GitHub is not asked", async () => {
  const asked = github(lamp());
  for (const path of ["/ada/lamp", "/ada/lamp/", "/ada/lamp?fbclid=1"]) {
    const answer = await ask(path, { "Sec-Fetch-Mode": "navigate" });
    assert.equal(answer.status, 302);
    assert.equal(answer.headers.get("location"), `${PAGE}?ada/lamp`);
    assert.equal(answer.headers.get("vary"), "Sec-Fetch-Mode");
  }
  assert.equal(asked.length, 0);
});

test("a browser that does not say it is one goes too, by the only script there is", async () => {
  github(lamp());
  const answer = await ask("/ada/lamp");
  const scripts = [...(await answer.text()).matchAll(/<script>(.*?)<\/script>/g)];
  assert.equal(scripts.length, 1);
  const hash = createHash("sha256").update(scripts[0][1]).digest("base64");
  assert.ok(answer.headers.get("content-security-policy").includes(`script-src 'sha256-${hash}';`));
});

test("nothing leads anywhere else", async () => {
  const asked = github(lamp());
  for (const path of ["/", "/ada", "//evil.example/x", "/ada/lamp/../../x/y/z", "/%0d%0aSet-Cookie:x/y", "/a%22b/c", "/https://evil.example"]) {
    const person = await ask(path, { "Sec-Fetch-Mode": "navigate" });
    assert.ok(["https://3dneweraai.github.io/protobench/", `${PAGE}?x/y`].includes(person.headers.get("location"))
      || person.headers.get("location").startsWith(`${PAGE}?`), path);
    assert.ok(!person.headers.get("location").includes("evil.example/"), path);
  }
  assert.equal((await ask("/")).status, 404);
  assert.equal(asked.length, 0);
});

test("what anyone wrote is only text", async () => {
  const evil = '"><script>alert(1)</script><meta http-equiv="refresh" content="0;url=https://evil.example">';
  const files = lamp({ name: evil, author: evil });
  files["ada/lamp/HEAD/lamp.c"] = `// ${evil} \u202Eand turned around\n`;
  github(files);
  const page = await (await ask("/ada/lamp")).text();
  assert.equal(page.match(/<script/g).length, 1);
  assert.ok(!page.includes("<meta http-equiv"), page);
  assert.ok(!page.includes("\u202E"));
  assert.ok(tag(page, "og:title").startsWith("&#34;&#62;&#60;script&#62;"));
  // Tags inside of a quoted value would be cut at its quotes.
  assert.equal(page.match(/<meta /g).length, 11);
});

test("a source elsewhere is not asked for", async () => {
  const asked = github(lamp({ source: "../../../mallory/x/HEAD/secret.c" }));
  const page = await (await ask("/ada/lamp")).text();
  assert.equal(asked.length, 2);
  assert.match(tag(page, "og:description"), /^A circuit on a breadboard, by Ada\./);
});

test("odd kinds of value do not break it", async () => {
  github(lamp({ name: 7, author: { a: 1 }, source: ["x"] }));
  const page = await (await ask("/ada/lamp")).text();
  assert.equal(tag(page, "og:title"), "ada/lamp");
  assert.match(tag(page, "og:description"), /^A circuit on a breadboard\. /);
  for (const body of ["null", "7", "[]", "{", '{"name": "Not a project"}']) {
    github({ "ada/lamp/HEAD/project.json": body });
    assert.equal((await ask("/ada/lamp")).status, 404, body);
  }
});

test("one without a picture says so, and long words are cut", async () => {
  const files = lamp({ name: "🔌".repeat(300) });
  delete files["ada/lamp/HEAD/preview.png"];
  github(files);
  const page = await (await ask("/ada/lamp")).text();
  assert.equal(tag(page, "og:image"), undefined);
  assert.equal(tag(page, "twitter:card"), "summary");
  assert.equal([...tag(page, "og:title")].length, 90);
});

test("what is not there is not vouched for, and what did not come is asked again", async () => {
  github({});
  assert.equal((await ask("/ada/lamp")).status, 404);
  for (const trouble of [429, 500, new Error("no network")]) {
    github({ "ada/lamp/HEAD/project.json": trouble });
    const answer = await ask("/ada/lamp");
    assert.equal(answer.status, 200);
    assert.equal(answer.headers.get("cache-control"), "no-store");
    assert.equal(tag(await answer.text(), "og:title"), "ada/lamp");
  }
  github({ ...lamp(), "ada/lamp/HEAD/project.json": " ".repeat(600 * 1024) });
  assert.equal((await ask("/ada/lamp")).headers.get("cache-control"), "no-store");
});

test("it only answers what reads", async () => {
  assert.equal((await ask("/ada/lamp", {}, "POST")).status, 405);
});

test("it is a part of the site, where the links that are copied go", async () => {
  const asked = github(lamp());
  const root = new URL("../../", import.meta.url);
  const text = (path) => readFile(new URL(path, root), "utf8");
  const here = (await text("web/p/index.html")).match(/<meta name="protobench-share" content="([^"]*)">/)[1];
  const { pathname } = new URL(here);
  assert.ok(JSON.parse(await text("web/_routes.json")).include.includes(`${pathname}/*`));
  assert.equal(here, new URL("..", PAGE).href + pathname.slice(1));

  const get = (path, headers = {}) => onRequest({ request: new Request(`${here}${path}`, { headers }) });
  const person = await get("/ada/lamp?fbclid=1", { "Sec-Fetch-Mode": "navigate" });
  assert.equal(person.headers.get("location"), `${PAGE}?ada/lamp`);
  assert.equal(asked.length, 0);
  const page = await (await get("/ada/lamp")).text();
  assert.equal(tag(page, "og:title"), "Lamp");
  assert.equal(tag(page, "og:url"), `${here}/ada/lamp`);
  for (const path of ["", "/", "/ada"]) assert.equal((await get(path)).status, 404, path);
});
