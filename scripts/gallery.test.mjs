// Tests of what makes the list of the public gallery, over a GitHub that is
// played here, with the WebAssembly the site has: `scripts/web.sh` builds it.
// Usage: node --test scripts/gallery.test.mjs

import assert from "node:assert/strict";
import { access, readFile } from "node:fs/promises";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";

import { DAY, MOST_OF_ONE, TOPIC, gather, line, reader, settings } from "./gallery.mjs";

const root = new URL("../", import.meta.url);
const { read, stop } = reader(fileURLToPath(new URL("web/pkg", root)));
after(stop);

const crossing = JSON.parse(await readFile(new URL("examples/crossing/crossing.json", root), "utf8"));
const known = JSON.parse(await readFile(new URL("web/shop/parts.json", root), "utf8"));
const NOW = new Date("2026-12-31T12:00:00Z");
const EVIL = '"><img src=x onerror=alert(1)><script>alert(2)</script>';

/// A repository as GitHub tells of it, with a project in it.
const repository = (at, { project = {}, topics = ["protobench", TOPIC], ...more } = {}) => {
  const text = typeof project === "string" ? project
    : JSON.stringify({ ...crossing, format: 2, name: `Crossing of ${at}`, source: "crossing.c", repository: at, ...project });
  return {
    nameWithOwner: at, description: "Lights for cars and people", stargazerCount: 3, createdAt: "2026-12-20T10:00:00Z", isPrivate: false,
    repositoryTopics: { nodes: topics.map((name) => ({ topic: { name } })) },
    project: { byteSize: Buffer.byteLength(text), isTruncated: false, text },
    ...more,
  };
};

/// A GitHub with these repositories, whose search gives so many at a time.
const played = (all, page = 50) => {
  const asked = [];
  const ask = async (query, { words, after: from, owner, name }) => {
    asked.push(words ?? `${owner}/${name}`);
    if (owner) return { repository: all.find(({ nameWithOwner }) => nameWithOwner === `${owner}/${name}`) ?? null };
    assert.match(query, /search\(/);
    const first = Number(from ?? 0);
    return { search: {
      repositoryCount: all.length, nodes: all.slice(first, first + page),
      pageInfo: { hasNextPage: first + page < all.length, endCursor: String(first + page) },
    } };
  };
  return { ask, asked };
};

const make = async (all, more = {}) => {
  const warned = [];
  const { list, keep } = await gather({ ask: all && played(all).ask, read, known, ours: [], blocked: { owners: [], repositories: [] },
    now: NOW, wait: async () => {}, warn: (words) => warned.push(words), ...more });
  return { list, keep, warned, names: list.projects.map(({ at, example }) => at ?? example) };
};

test("a project whose author said yes is listed, with what it is made of", async () => {
  const { list, keep } = await make([repository("grace/crossing")]);
  const [its] = list.projects;
  assert.deepEqual(Object.keys(its), ["at", "name", "about", "board", "parts", "count", "list", "stars", "since"]);
  assert.equal(its.at, "grace/crossing");
  assert.equal(its.name, "Crossing of grace/crossing");
  assert.equal(its.about, "Lights for cars and people");
  assert.equal(its.board, "uno");
  assert.ok(its.parts.includes("led") && !its.parts.includes("uno") && !its.parts.includes("jumper"));
  assert.match(its.list, /(^|&)uno=1(&|$)/);
  assert.equal(its.stars, 3);
  assert.equal(its.since, "2026-12-20T10:00:00.000Z");
  assert.deepEqual(keep, list);
});

test("what Protobench wrote of a project is not said again", async () => {
  const { list } = await make([repository("grace/bare", { description: "Bare: a circuit made with Protobench" })]);
  assert.equal(list.projects[0].about, "");
});

test("nobody is listed without having said yes, and who took it back leaves at once", async () => {
  const { names } = await make([
    repository("ada/only-shared", { topics: ["protobench"] }), repository("ada/left", { topics: [] }),
    repository("ada/private", { isPrivate: true }), repository("ada/there"),
  ]);
  assert.deepEqual(names, ["ada/there"]);
});

test("what is not a project that opens is not listed", async () => {
  const whole = repository("mallory/x").project;
  const { names } = await make([
    repository("mallory/page", { project: "<!doctype html><script>alert(1)</script>" }),
    repository("mallory/none", { project: "" }),
    repository("mallory/closed", { project: { license: undefined } }),
    repository("mallory/list", { project: "[]" }),
    { ...repository("mallory/gone"), project: null },
    { ...repository("mallory/huge"), project: { ...whole, byteSize: 9_000_000 } },
    { ...repository("mallory/cut"), project: { ...whole, isTruncated: true } },
    repository("grace/crossing"),
  ]);
  assert.deepEqual(names, ["grace/crossing"]);
});

test("one that breaks what reads it does not take the others with it", async () => {
  const breaks = async (text) => {
    if (text.includes("mallory")) throw new Error("it broke");
    return read(text);
  };
  const { names, warned } = await make([repository("mallory/x"), repository("grace/crossing")], { read: breaks });
  assert.deepEqual(names, ["grace/crossing"]);
  assert.match(warned.join(), /mallory\/x/);
});

test("the texts of a stranger are cut to one line, and their marks taken out", async () => {
  const { list } = await make([repository("mallory/evil", {
    project: { name: `${EVIL}\u202egnp.exe\u200b\n${"y".repeat(5000)}`, author: "<b>Grace Hopper</b>" },
    description: `a\u0301${"\u0301".repeat(400)}${"z".repeat(9000)}`, stargazerCount: EVIL, createdAt: EVIL,
  })]);
  const [its] = list.projects;
  assert.equal([...its.name].length, 80);
  assert.ok(its.name.startsWith(EVIL.slice(0, 40)), "it is still what they wrote, for the page to show as text");
  assert.doesNotMatch(its.name + its.about, /[\p{Cc}\u202e\u200b]/u);
  assert.ok([...its.about].length <= 240);
  assert.doesNotMatch(its.about, /\p{M}{4}/u);
  assert.equal(its.stars, 0);
  assert.equal(its.since, null);
  // Only the account is told, never the name somebody wrote in the file.
  assert.doesNotMatch(JSON.stringify(list), /Hopper/);
});

test("a family stays together and a text of only marks is nothing", () => {
  assert.equal(line("a 👩‍👩‍👧 b", 20), "a 👩‍👩‍👧 b");
  assert.equal(line("\u202e\u200b \n\t", 20), "");
  assert.equal(line(null, 20), "");
  assert.equal(line("abcdef", 4), "abc…");
});

test("an address that is not one is not listed", async () => {
  const { names } = await make(["a/b/c", "a/..", "javascript:alert(1)//x", 'a/b"onclick=x', "-a/b", "a/b?x", "a/b.git"].map((at) => repository(at)));
  assert.deepEqual(names, []);
});

test("a blocked owner and a blocked repository are not listed, however they are written", async () => {
  const blocked = { owners: ["Mallory"], repositories: ["ada/BAD"] };
  const { names } = await make([repository("mallory/fine"), repository("MALLORY/other"), repository("Ada/bad"), repository("ada/good")], { blocked });
  assert.deepEqual(names, ["ada/good"]);
});

test("one account does not fill the gallery, and the newest come first", async () => {
  const many = Array.from({ length: MOST_OF_ONE + 6 }, (_, n) => (
    repository(`mallory/p${n}`, { createdAt: new Date(NOW - n * 1000).toISOString() })));
  const { names } = await make([...many.reverse(), repository("grace/newer", { createdAt: new Date(NOW.getTime() + 1000).toISOString() })]);
  assert.equal(names.length, MOST_OF_ONE + 1);
  assert.ok(names.includes("mallory/p0") && !names.includes(`mallory/p${MOST_OF_ONE}`));
  assert.deepEqual(names.slice(1), Array.from({ length: MOST_OF_ONE }, (_, n) => `mallory/p${n}`));
});

test("all the pages of the search are read, and it says when there are more than it gives", async () => {
  const all = Array.from({ length: 5 }, (_, n) => repository(`a${n}/x`));
  const { ask, asked } = played(all, 2);
  assert.equal((await make(null, { ask })).names.length, 5);
  assert.equal(asked.length, 3);
  assert.match(asked[0], /^topic:protobench-gallery /);
  const many = async (...told) => {
    const { search } = await ask(...told);
    return { search: { ...search, repositoryCount: 1200 } };
  };
  assert.match((await make(null, { ask: many })).warned.join(), /1200/);
});

test("ours are marked, are there once, and need no topic", async () => {
  const its = repository("us/maestro", { topics: ["protobench"] });
  const { list, warned } = await make([its, repository("us/listed"), repository("grace/crossing")], { ours: ["us/maestro", "us/listed", "us/gone"] });
  assert.deepEqual(list.projects.map(({ at, ours = false }) => [at, ours]),
    [["grace/crossing", false], ["us/maestro", true], ["us/listed", true]]);
  assert.match(warned.join(), /us\/gone/);
});

test("when GitHub is away the last list stands for a day, without who was blocked since", async () => {
  const kept = (await make([repository("grace/crossing"), repository("mallory/x")])).keep;
  let times = 0;
  const away = { ask: async () => { times += 1; throw new Error("503"); }, kept, blocked: { owners: ["mallory"], repositories: [] } };
  const later = (ms) => make(null, { ...away, now: new Date(NOW.getTime() + ms) });
  const soon = await later(DAY / 2);
  assert.deepEqual(soon.names, ["grace/crossing"]);
  assert.equal(soon.list.made, NOW.toISOString());
  assert.equal(soon.keep, null, "a list that stood in is not kept as a new one");
  assert.equal(times, 3);
  assert.deepEqual((await later(DAY + 1)).names, []);
  assert.deepEqual((await later(-1)).names, []);
  assert.deepEqual((await make(null, { ...away, kept: null })).names, []);
});

test("a GitHub that fails once is asked again", async () => {
  const { ask } = played([repository("grace/crossing")]);
  let times = 0;
  const { names, warned } = await make(null, { ask: async (...told) => {
    times += 1;
    if (times === 1) throw new Error("502");
    return ask(...told);
  } });
  assert.deepEqual([names, warned], [["grace/crossing"], []]);
});

test("the files of the repository make a gallery on their own", async () => {
  const its = await settings(root);
  const { list } = await make(null, its);
  assert.equal(list.projects.length, its.examples.length);
  for (const { example, name, about, board, parts, ours } of list.projects) {
    assert.deepEqual([name.length, about.length, ours], [2, 2, true]);
    assert.ok(board && parts.length, `${example} has a board and parts`);
    await access(new URL(`web/gallery/examples/${example}.webp`, root));
  }
});
