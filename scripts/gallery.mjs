// Makes the list the public gallery shows, `web/gallery/gallery.json`, when the
// site is built: docs/gallery.md.
//
// A project is in it because its author said yes in the window, which puts the
// topic `protobench-gallery` on its repository. So GitHub is asked, by its
// search, for the repositories that have it. One question brings fifty of them
// with their `project.json`, and each is read by what reads it everywhere else:
// what the bench would refuse is not listed.
//
// All of it was written by strangers. Only what is told here goes on to the
// page: an address that is one, texts that were cut, the parts Protobench knows
// by the names it has for them, and numbers.
//
// Usage: GITHUB_TOKEN=… node scripts/gallery.mjs web kept
// `kept` is a folder with the last list, for when GitHub does not answer. With
// no token GitHub is not asked, and only the examples are listed.

import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Worker } from "node:worker_threads";

/// What a project has on its repository when its author said yes: `GALLERY` in
/// `crates/publish`.
export const TOPIC = "protobench-gallery";
/// How many projects of one account are listed, the newest.
export const MOST_OF_ONE = 24;
/// For how long the last list stands in for one that did not come.
export const DAY = 24 * 60 * 60 * 1000;
/// GitHub's search gives no more than this, in pages of this many.
const MOST = 1000;
const PAGE = 50;
/// As large as the page of a project reads one, in bytes.
const LARGEST = 512 * 1024;
/// How what a repository says it is ends, when Protobench wrote it.
const MADE_WITH = ": a circuit made with Protobench";
/// What of a list of things to buy is a board, and what every project takes.
const BOARDS = ["uno", "nano", "mega", "esp32c3_supermini"];
const PLAIN = ["breadboard", "jumper"];
/// And what most have, which says the least of one.
const COMMON = ["led", "button", "diode", "transistor", "capacitor", "electrolytic", "resistor"];

const FIELDS = `nameWithOwner description stargazerCount createdAt isPrivate
  repositoryTopics(first: 20) { nodes { topic { name } } }
  project: object(expression: "HEAD:project.json") { ... on Blob { byteSize isTruncated text } }`;
const SEARCH = `query ($words: String!, $after: String) {
  search(query: $words, type: REPOSITORY, first: ${PAGE}, after: $after) {
    repositoryCount pageInfo { hasNextPage endCursor } nodes { ... on Repository { ${FIELDS} } } } }`;
const ONE = `query ($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { ${FIELDS} } }`;

/// Asks GitHub something, signed. Throws when it does not answer.
export const github = (token) => async (query, variables) => {
  const answer = await fetch("https://api.github.com/graphql", {
    method: "POST",
    headers: { authorization: `bearer ${token}`, "content-type": "application/json", "user-agent": "protobench-gallery" },
    body: JSON.stringify({ query, variables }),
    signal: AbortSignal.timeout(30_000),
  });
  if (!answer.ok) throw new Error(`GitHub answered ${answer.status}`);
  const { data } = await answer.json();
  if (!data) throw new Error("GitHub answered with nothing");
  return data;
};

/// What reads a project: `read(text)` answers what `crates/page` tells of it, or
/// `null` when it took too long. `pkg` is where that was built.
export const reader = (pkg, patience = 5000) => {
  let worker = null;
  let hear = null;
  /// What the worker says next, or `null` when it breaks or takes too long.
  const heard = (most) => new Promise((done) => {
    const late = setTimeout(() => hear(null), most);
    hear = (what) => { clearTimeout(late); hear = null; done(what); };
  });
  const stop = async () => { const its = worker; worker = null; await its?.terminate(); };
  const read = async (text) => {
    if (!worker) {
      worker = new Worker(new URL("gallery-reader.mjs", import.meta.url), { workerData: pkg });
      worker.on("message", (what) => hear?.(what)).on("error", (error) => { console.error(error); hear?.(null); });
      if (await heard(60_000) === null) throw new Error(`what reads a project is not in ${pkg}: scripts/web.sh builds it`);
    }
    worker.postMessage(text);
    const told = await heard(patience);
    // It is put away with whatever it was at, and the next has one of its own.
    if (told === null) await stop();
    return told === null ? null : JSON.parse(told);
  };
  return { read, stop };
};

/// Somebody's text as one line: with nothing in it that does not show or turns
/// the text around it, no pile of marks on a letter, and cut at so many letters.
export const line = (words, most) => {
  const plain = String(words ?? "").slice(0, most * 20)
    .replace(/[\p{Cc}\p{Zl}\p{Zp}]+/gu, " ")
    .replace(/(?!\u200d)\p{Cf}/gu, "")
    .replace(/(\p{M}{3})\p{M}+/gu, "$1")
    .replace(/\s+/gu, " ").trim();
  const letters = [...plain];
  return letters.length > most ? `${letters.slice(0, most - 1).join("")}…` : plain;
};

/// An address of a repository, as GitHub lets one be: nothing else is a link.
const isAddress = (at) => typeof at === "string"
  && /^[a-z0-9](?:-?[a-z0-9]){0,38}\/[\w-][\w.-]{0,99}$/i.test(at) && !/\.git$/i.test(at);

/// Whether an address is among the blocked ones. GitHub does not tell `Ada`
/// from `ada`.
const blocks = ({ owners, repositories }) => {
  const all = new Set([...owners, ...repositories].map((one) => one.toLowerCase()));
  return (at) => all.has(at.toLowerCase()) || all.has(at.toLowerCase().split("/")[0]);
};

/// What is told of the parts of a project, from what there is to buy for it.
const parted = (sheet, known) => {
  const kinds = [...new Set(sheet.buy.map(({ id }) => id.split(":")[0]))].filter((kind) => Object.hasOwn(known, kind));
  return {
    board: kinds.find((kind) => BOARDS.includes(kind)) ?? null,
    // What tells it from another comes first.
    parts: kinds.filter((kind) => !BOARDS.includes(kind) && !PLAIN.includes(kind))
      .sort((one, other) => COMMON.indexOf(one) - COMMON.indexOf(other)),
    count: sheet.parts,
    list: /^[\w:=&%.~+-]{0,2000}$/.test(sheet.list) ? sheet.list : "",
  };
};

/// Makes the list. `ask` asks GitHub and may be `null`, `read` reads a project,
/// `known` is the table of the parts, and `kept` the list from last time.
export const gather = async ({ ask, read, known, ours, examples = [], blocked, kept = null,
  now = new Date(), wait = (ms) => new Promise((later) => setTimeout(later, ms)), warn = console.warn }) => {
  const isBlocked = blocks(blocked);

  const patiently = async (query, variables) => {
    for (const pause of [2000, 8000, null]) {
      try {
        return await ask(query, variables);
      } catch (error) {
        if (pause === null) throw error;
        await wait(pause);
      }
    }
    return null;
  };

  const card = async (found) => {
    const { nameWithOwner: at, project } = found;
    if (!isAddress(at) || found.isPrivate || typeof project?.text !== "string") return null;
    if (project.isTruncated || project.byteSize > LARGEST) return null;
    const sheet = await read(project.text);
    if (!sheet || sheet.wrong) return null;
    const told = line(found.description, 240);
    const since = new Date(found.createdAt);
    return {
      at,
      name: line(sheet.name, 80) || at.split("/")[1],
      about: told.endsWith(MADE_WITH) ? "" : told,
      ...parted(sheet, known),
      stars: Number.isSafeInteger(found.stargazerCount) ? Math.max(0, found.stargazerCount) : 0,
      since: Number.isNaN(since.getTime()) ? null : since.toISOString(),
    };
  };

  const theirs = async () => {
    const found = [];
    for (let after = null; found.length < MOST;) {
      const { search } = await patiently(SEARCH, { words: `topic:${TOPIC} sort:updated-desc`, after });
      if (!search) throw new Error("GitHub's search did not answer");
      if (!after && search.repositoryCount > MOST) warn(`There are ${search.repositoryCount} projects, and the search gives ${MOST}`);
      found.push(...search.nodes.filter(Boolean));
      const { hasNextPage, endCursor } = search.pageInfo;
      if (!hasNextPage || !endCursor || endCursor === after) break;
      after = endCursor;
    }
    // The search takes a while to learn that a topic is gone, and the
    // repository itself knows at once.
    const says = (one) => one.repositoryTopics?.nodes.some(({ topic }) => topic.name === TOPIC);
    const isOurs = (at) => ours.some((one) => one.toLowerCase() === at.toLowerCase());
    const cards = new Map();
    for (const one of found) {
      const at = String(one.nameWithOwner);
      if (!says(one) || isBlocked(at) || isOurs(at)) continue;
      // One that breaks what reads it leaves the others there.
      const its = await card(one).catch((error) => {
        warn(`${at} was not read: ${error.message}`);
        return null;
      });
      if (its) cards.set(at.toLowerCase(), its);
    }
    const newest = [...cards.values()].sort((one, other) => String(other.since).localeCompare(String(one.since)));
    const many = new Map();
    return newest.filter(({ at }) => {
      const owner = at.split("/")[0].toLowerCase();
      many.set(owner, (many.get(owner) ?? 0) + 1);
      return many.get(owner) <= MOST_OF_ONE;
    });
  };

  const made = async () => {
    const cards = [];
    for (const at of ours) {
      const [owner, name] = at.split("/");
      const { repository } = await patiently(ONE, { owner, name });
      const its = repository && await card(repository);
      if (its) cards.push({ ...its, ours: true });
      else warn(`${at} is ours and is not a project that can be listed`);
    }
    return cards;
  };

  let list = { made: now.toISOString(), projects: [] };
  let isNew = false;
  if (ask) {
    try {
      const strangers = await theirs();
      list.projects = [...strangers, ...await made()];
      isNew = true;
    } catch (error) {
      const age = now - new Date(kept?.made ?? NaN);
      const stands = age >= 0 && age < DAY;
      warn(`GitHub did not tell the gallery: ${error.message}. ${stands ? "The last list stands in." : "Only ours is listed."}`);
      // Whoever was blocked since is not in it any more.
      if (stands) list = { made: kept.made, projects: kept.projects.filter(({ at }) => !isBlocked(at)) };
    }
  }
  const own = [];
  for (const { example, name, about, text } of examples) {
    const sheet = await read(text);
    if (!sheet || sheet.wrong) throw new Error(`the example ${example} does not open`);
    own.push({ example, name, about, ...parted(sheet, known), stars: 0, since: null, ours: true });
  }
  return { list: { made: list.made, projects: [...list.projects, ...own] }, keep: isNew ? list : null };
};

/// The files the list is made with, and what is wrong with them.
export const settings = async (root) => {
  const json = async (path) => JSON.parse(await readFile(new URL(path, root), "utf8"));
  const [ours, blocked, known] = await Promise.all(
    ["scripts/gallery-ours.json", "scripts/gallery-blocked.json", "web/shop/parts.json"].map(json));
  const isOwner = (name) => typeof name === "string" && isAddress(`${name}/x`);
  if (!Array.isArray(blocked.owners) || !blocked.owners.every(isOwner)
    || !Array.isArray(blocked.repositories) || !blocked.repositories.every(isAddress)) {
    throw new Error('scripts/gallery-blocked.json has { "owners": ["name"], "repositories": ["owner/name"] }');
  }
  const examples = await Promise.all(ours.examples.map(async (one) => (
    { ...one, text: await readFile(new URL(one.file, root), "utf8") })));
  return { ours: ours.repositories, examples, blocked, known };
};

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [web, folder] = process.argv.slice(2);
  if (!folder) throw new Error("Usage: GITHUB_TOKEN=… node scripts/gallery.mjs web kept");
  const token = process.env.GITHUB_TOKEN;
  if (!token) console.log("With no GITHUB_TOKEN, GitHub is not asked");
  const { read, stop } = reader(join(process.cwd(), web, "pkg"));
  const { list, keep } = await gather({
    ...await settings(pathToFileURL(fileURLToPath(new URL("../", import.meta.url)))),
    ask: token ? github(token) : null,
    read,
    kept: await readFile(join(folder, "gallery.json"), "utf8").then(JSON.parse).catch(() => null),
    // GitHub shows a line that begins so beside the run.
    warn: (words) => console.log(`::warning::${words.replace(/\s+/g, " ")}`),
  });
  await stop();
  if (keep) {
    await mkdir(folder, { recursive: true });
    await writeFile(join(folder, "gallery.json"), JSON.stringify(keep));
  }
  await writeFile(join(web, "gallery/gallery.json"), JSON.stringify(list));
  console.log(`The gallery has ${list.projects.length} projects, ${list.projects.filter(({ ours }) => ours).length} of them ours`);
}
