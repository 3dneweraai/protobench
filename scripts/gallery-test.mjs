// Opens the public gallery, `web/gallery/`, in a headless Chrome, with a list
// made by `scripts/gallery.mjs` over a GitHub that is played here, and with one
// that nobody looked at. Fails unless what is good shows whole and can be found,
// what is hostile shows as text and asks nothing of any other place, who is
// blocked is not there, and it says so when there is no list.
// Usage: node scripts/gallery-test.mjs pictures-begin-with-this

import { readFile } from "node:fs/promises";

import { browser, same, serve } from "./browser.mjs";
import { TOPIC, gather, settings } from "./gallery.mjs";

const start = process.argv[2] ?? "web-test-gallery";
const root = new URL("../", import.meta.url);
const still = await readFile(new URL("scripts/fixtures/preview.png", root));
const { examples, ...files } = await settings(root);
// With one board more than there may be to buy.
const known = { ...files.known, mega: { name: ["Arduino Mega 2560, with its USB cable", "Arduino Mega 2560, com o cabo USB"] } };

const EVIL = '"><img src=x onerror=alert(1)><script>alert(2)</script>';
// What a repository has is read by `crates/page`, which has tests of its own
// and `scripts/gallery.test.mjs`: here it is played too.
const read = async (text) => {
  const { name, buy, parts } = JSON.parse(text);
  const kinds = buy ?? ["uno", "breadboard", "led", "button", "jumper"];
  return { name: name?.en ?? name, buy: kinds.map((id) => ({ id })), parts: parts?.length ?? kinds.length, list: `${kinds[0]}=1` };
};
const repository = (at, name, buy, more = {}) => {
  const text = JSON.stringify({ name, buy });
  return { nameWithOwner: at, description: "", stargazerCount: 0, createdAt: "2026-12-01T10:00:00Z", isPrivate: false,
    repositoryTopics: { nodes: [{ topic: { name: TOPIC } }] }, project: { byteSize: text.length, isTruncated: false, text }, ...more };
};
const theirs = [
  repository("grace/crossing", "Crossing of Grace", ["uno", "breadboard", "led", "button", "buzzer", "lcd", "servo", "relay"],
    { description: "Lights for cars and people, with a night mode", stargazerCount: 12, createdAt: "2026-12-20T10:00:00Z" }),
  repository("ada/engine", "Engine", ["mega", "lcd"], { stargazerCount: 1200, createdAt: "2026-12-10T10:00:00Z" }),
  repository("mallory/evil", `${EVIL}\u202egnp.exe${"y".repeat(500)}`, ["https://evil.example/x.png", "constructor", "led"],
    { description: `${EVIL} ![](https://evil.example/track.png) ${"w".repeat(900)}`, createdAt: "2026-12-25T10:00:00Z" }),
  repository("blocked/one", "Blocked one"), repository("ada/blocked-too", "Blocked two"),
  ...Array.from({ length: 30 }, (_, n) => repository(`many${n}/lamp`, `Lamp ${n}`, ["nano", "led"], { createdAt: `2026-11-01T10:00:${10 + n}Z` })),
];
const { list } = await gather({
  ask: async (_, { owner }) => (owner ? { repository: repository("us/maestro", "Maestro", ["uno", "buzzer"]) }
    : { search: { repositoryCount: theirs.length, nodes: theirs, pageInfo: { hasNextPage: false } } }),
  read, known, ours: ["us/maestro"], examples: examples.map(({ text, ...one }) => ({ ...one, text: JSON.stringify({ name: "x" }) })),
  blocked: { owners: ["Blocked"], repositories: ["ada/BLOCKED-too"] },
});
const all = list.projects.length;

// One that did not come from there: every place of it is a try.
const raw = { made: EVIL, projects: [
  null, 7, EVIL, [], {}, { at: "https://evil.example/x" }, { at: "a/b/../../c" }, { at: "javascript:alert(3)//x" }, { at: ["a/b"] },
  { example: "../../evil", ours: true, name: ["a", "b"] }, { example: "crossing", name: ["not ours", "x"] },
  { at: "mallory/raw", name: EVIL, about: { toString: "x" }, board: "__proto__", parts: ["constructor", { led: 1 }, "led", EVIL, "led"],
    list: "javascript:alert(4)", stars: "9".repeat(400), since: EVIL, picture: "https://evil.example/x.png", ours: EVIL },
] };

const wide = Buffer.concat([still.subarray(0, 16), Buffer.from([0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]), still.subarray(24)]);
const github = ({ url }) => {
  const at = url.match(/^https:\/\/raw\.githubusercontent\.com\/([\w-]+\/[\w.-]+)\/HEAD\/preview\.png$/)?.[1];
  if (!at) return null;
  if (at === "mallory/evil") return { body: wide };
  if (at === "mallory/raw") return { body: '<svg xmlns="http://www.w3.org/2000/svg" onload="alert(5)"/>', headers: { "content-type": "image/svg+xml" } };
  return at === "ada/engine" ? { code: 404, body: "404: Not Found" } : { body: still };
};

const stands = new Map([["/gallery/gallery.json", JSON.stringify(list)], ["/shop/parts.json", JSON.stringify(known)]]);
const site = await serve(new URL("web/", root).pathname, stands);
const tab = await browser(github);
const { evaluate, until, asked } = tab;

const visit = async (query = "") => {
  asked.length = 0;
  await tab.call("Page.navigate", { url: "about:blank" });
  await tab.call("Page.navigate", { url: `${site.url}gallery/${query}` });
  await until("document.documentElement.dataset.ready === 'yes'", `the gallery did not open with ${query}`, 40);
};
const texts = (selector) => evaluate(`[...document.querySelectorAll(${JSON.stringify(selector)})]
  .filter((one) => one.checkVisibility()).map((one) => one.textContent)`);
const text = async (selector) => (await texts(selector))[0] ?? null;
const press = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
const pick = (id, value) => evaluate(`(() => { const one = document.getElementById(${JSON.stringify(id)});
  one.value = ${JSON.stringify(value)}; one.onchange(); })()`);
const shown = () => evaluate("[...document.querySelectorAll('.card')].map((one) => one.dataset.project)");
const card = (at) => `[data-project="${at}"]`;
const links = (at) => evaluate(`[...document.querySelectorAll('${card(at)} a')].map((one) => one.getAttribute("href"))`);
const query = () => evaluate("location.search");
const look = async (name, width, height, scheme) => {
  await tab.size(width, height, scheme);
  await tab.drawn(5);
  const [page, there] = await evaluate("[document.documentElement.scrollWidth, innerWidth]");
  if (page > there) throw new Error(`${name}: the page is ${page} wide in a window of ${there}`);
  await evaluate("Promise.all([...document.images].map((one) => { one.loading = 'eager'; return one.decode().catch(() => {}); }))");
  await tab.shoot(`${start}-${name}.png`, false);
};
// Nothing of a project became a part of the page, and nothing of it ran.
const isSafe = async (what) => {
  same(tab.dialogs, [], `${what}: what ran`);
  same(tab.strays, [], `${what}: what was asked of other places`);
  const odd = await evaluate(`[...document.querySelectorAll("*")].filter((one) =>
      one.getAttributeNames().some((name) => name.startsWith("on"))
      || (one.localName === "script" && !one.src.startsWith(location.origin))
      || (one.localName === "a" && new URL(one.href).origin !== location.origin && new URL(one.href).origin !== "https://github.com")
      || (one.localName === "img" && !/^(blob:|examples\\/[a-z0-9-]+\\.webp$)/.test(one.getAttribute("src"))))
    .map((one) => one.outerHTML.slice(0, 200))`);
  same(odd, [], `${what}: what of it is in the page`);
};

let failed = null;
try {
  await tab.size(1280, 800);
  await visit();
  same((await shown()).slice(0, 3), ["mallory/evil", "grace/crossing", "ada/engine"], "the newest, and who is blocked");
  same((await shown()).length, 24, "how many come at first");
  same(await text("#count"), `${all} projects`, "the count");
  same((await texts("*")).some((one) => /blocked/i.test(one)), false, "whether who is blocked is told of");
  // It has what tells it from the others, and where it goes.
  same(await text(`${card("grace/crossing")} h2`), "Crossing of Grace", "the name");
  same(await texts(`${card("grace/crossing")} .whose > *`), ["@grace", "★ 12"], "whose it is");
  same(await text(`${card("grace/crossing")} .about`), "Lights for cars and people, with a night mode", "what it is");
  same(await text(`${card("grace/crossing")} .board`), "Arduino Uno R3", "the board");
  same((await texts(`${card("grace/crossing")} .parts li`)).length, 5, "the parts, with how many more");
  const [picture, name, whose, open, mine, report] = await links("grace/crossing");
  same([picture, name, whose, open, mine],
    ["../p/?grace/crossing", "../p/?grace/crossing", "https://github.com/grace", "../p/?grace/crossing", "../?open=grace/crossing&remix"], "where it goes");
  const issue = new URL(report);
  same([issue.origin + issue.pathname, issue.searchParams.get("title")],
    ["https://github.com/3dneweraai/protobench/issues/new", "Gallery: grace/crossing"], "the report");
  same(issue.searchParams.get("body").includes("https://github.com/grace/crossing"), true, "whether the report says of what");
  // The place of the kit is there with its list, and shows nothing yet.
  same(await evaluate(`(({ hidden, dataset }) => [hidden, dataset.list])(document.querySelector('${card("grace/crossing")} .kit'))`),
    [true, "uno=1"], "the place of the kit");

  // Pictures come from the one place, when they are about to be seen.
  await until(`document.querySelector('${card("grace/crossing")} img')?.naturalWidth > 0`, "the picture did not come");
  same(asked.every(({ url }) => /^https:\/\/raw\.githubusercontent\.com\/[\w-]+\/[\w-]+\/HEAD\/preview\.png$/.test(url)), true, "what is asked");
  same(asked.length < 24, true, "whether only what is in sight is asked for");
  same(await evaluate(`document.querySelectorAll('${card("mallory/evil")} img, ${card("ada/engine")} img').length`), 0, "pictures that are none");
  await isSafe("the list");
  same(await evaluate("typeof wasm_bindgen + document.querySelectorAll('iframe, canvas').length"), "undefined0", "whether anything runs before it is opened");
  await look("night", 1280, 800, "dark");
  await look("day", 1280, 800, "light");

  // The rest comes when it is asked for, and ours last.
  await press("#more");
  same((await shown()).length, 48, "how many come after");
  await press("#more");
  const last = await shown();
  same([last.length, last.at(-1), last.includes("us/maestro")], [all, "blink-with-a-button", true], "all of them");
  same(await texts(`${card("us/maestro")} .ours, ${card("crossing")} .ours`), ["By Protobench", "By Protobench"], "ours are marked");
  same(await evaluate(`document.querySelector('${card("grace/crossing")} .ours')`), null, "whether hers is marked as ours");
  same(await links("crossing"), ["../?example=crossing", "../?example=crossing", "../?example=crossing"], "where an example goes");
  same(await evaluate("Promise.all([...document.querySelectorAll('img[src$=webp]')].map((one) => { one.loading = 'eager'; return one.decode().then(() => 1); })).then((all) => all.length)"),
    examples.length, "the pictures of ours");

  // By part, by board and by stars, with it in the address.
  await pick("part", "lcd");
  same([(await shown()).slice(0, 2), await query()], [["grace/crossing", "ada/engine"], "?part=lcd"], "by part");
  await pick("board", "mega");
  same([await shown(), await query(), await text("#count")], [["ada/engine"], "?part=lcd&board=mega", "1 project"], "by both");
  await pick("part", "servo");
  same([await shown(), await text("#nothing p")], [[], "Nothing here has both."], "what nothing has");
  await press("#nothing button");
  await press("#order [data-value=stars]");
  same([(await shown()).slice(0, 2), await query()], [["ada/engine", "grace/crossing"], "?by=stars"], "by stars");
  await press(`${card("grace/crossing")} .parts button`);
  same((await query()).startsWith("?part="), true, "whether a part of a card filters");
  await visit("?part=lcd&board=mega");
  same(await shown(), ["ada/engine"], "an address that was shared");
  await visit(`?part=${encodeURIComponent(EVIL)}&board=__proto__`);
  same([await text("#count"), await evaluate("document.getElementById('part').value")], [`${all} projects`, ""], "an address with anything in it");
  await isSafe("the address");

  // In the other language, on a phone.
  await press("#languages [data-value=pt]");
  same([await text("h1"), await text(`${card("grace/crossing")} .ways`), await evaluate("document.documentElement.lang")],
    ["Feito com o Protobench", "AbrirFazer a minha", "pt-BR"], "in Portuguese");
  await look("phone-night", 390, 844, "dark");
  await look("phone-day", 390, 844, "light");
  await look("narrow", 320, 640, "light");
  await visit();
  same(await text("h1"), "Feito com o Protobench", "the language that was chosen");
  await press("#languages [data-value=en]");

  // A list that nobody looked at.
  await tab.size(1280, 800);
  stands.set("/gallery/gallery.json", JSON.stringify(raw));
  await visit();
  same(await shown(), ["mallory/raw"], "what of it is a project");
  same([await text("h2"), await texts(".parts li"), await texts(".board, .stars, .ours, .about")], [EVIL, ["LED"], []], "what of it shows");
  await tab.drawn(10);
  same(await evaluate("document.images.length"), 0, "a picture that is none");
  await isSafe("a hostile list");
  await look("hostile", 1280, 800, "light");

  // There is none, or it is not a list.
  for (const body of [null, "<!doctype html>", "[]", "{}"]) {
    stands.set("/gallery/gallery.json", body);
    await visit();
    same([await shown(), await texts("#tools"), (await text("#nothing p")).startsWith("The gallery did not come")], [[], [], true], `with ${body}`);
  }
  same(tab.errors.filter((one) => !/404/.test(one)), [], "what went wrong in the page");
  console.log("The gallery shows what it should");
} catch (error) {
  failed = error;
  await tab.shoot(`${start}-failed.png`, false).catch(() => {});
}
for (const error of tab.errors) console.error(error);
tab.close();
site.close();
if (failed) console.error(failed.message);
process.exit(failed ? 1 : 0);
