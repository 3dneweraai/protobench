// Opens the public page of a project, `web/p/`, in a headless Chrome, over a
// GitHub that is played here, and fails unless it shows a good project whole,
// reads a README written by hand in the language of who opens it, shows a hostile one as text, and says what is wrong when there is none, when
// GitHub asks to wait and when there is no network.
// Usage: node scripts/page-test.mjs pictures-begin-with-this

import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";

import { browser, same, serve, wait } from "./browser.mjs";

const picture = process.argv[2] ?? "web-test-page";
const root = new URL("../", import.meta.url);
const bytes = (path) => readFile(new URL(path, root));
const example = JSON.parse(await bytes("examples/crossing/crossing.json"));
const source = (await bytes("examples/crossing/crossing.c")).toString();
// Of the size of a preview, and at hand.
const still = await bytes("scripts/fixtures/preview.png");

const README = `# Crossing of Grace

![The bench of Crossing of Grace](preview.png)

A circuit made with [Protobench](https://github.com/3dneweraai/protobench), which runs it with its firmware on an emulated Arduino Uno.

- **To see it run:** [Open in Protobench](https://protobench.3dneweraai.com/?open=grace/crossing), in a browser, with nothing to install.
- **To open it:** in Protobench, open \`grace/crossing\`.
- **License:** [CERN-OHL-P-2.0](https://spdx.org/licenses/CERN-OHL-P-2.0.html). Anyone may use, study, change and share it.
- **Made by:** Grace

| File | What it is |
| --- | --- |
| \`project.json\` | The parts and the wires |

## What to buy

| How many | What | For |
| ---: | --- | --- |
| 1 | Arduino Uno R3, with its USB cable |  |

[Where to buy](https://protobench.3dneweraai.com/shop/#uno=1): a page with this list, and the stores that have each thing.
`;
const HERS = `
## Why a night mode

In my street the lights only blink **after ten**. Cover the \`light sensor\` and see it.

- The [standard](https://example.org/lights) says two seconds of yellow
- Mine waits three
`;

const project = { ...example, format: 2, name: "Crossing of Grace", author: "Grace", source: "crossing.c", repository: "grace/crossing" };
const about = (at, more = {}) => JSON.stringify({ full_name: at, description: "Lights for cars and people, with a night mode",
  stargazers_count: 12, pushed_at: "2026-12-20T10:00:00Z", ...more });

const EVIL = '"><img src=x onerror=alert(1)><script>alert(2)</script>';
const hostile = {
  ...project, name: `${EVIL}\u202egnp.exe`, author: `<b onmouseover=alert(3)>me</b>${"y".repeat(5000)}`, source: "evil.ino",
  parts: project.parts.map((part, n) => (n ? part : { ...part, name: "<svg onload=alert(4)>" })),
};
const hostileReadme = `<script>alert(5)</script>

<img src=x onerror=alert(6)>

[press me](javascript:alert(7)) and [me](data:text/html,<script>alert(8)</script>) and ![](https://evil.example/track.png)

Text <b onclick=alert(9)>in the middle</b> stays text.

[a site](https://example.org/a"onclick="alert(10))

[**one**](//evil.example/a) [two](../../../../evil/repository) [three](\\\\evil.example) [four](docs/x.md) **[five](vbscript:alert(13))**

<details><summary>Fold <img src=x onerror=alert(14)></summary>

<script>

alert(15)

</script>

In the fold.

</details>

${"[".repeat(30_000)}
`;

const maestro = async (name) => (await bytes(`scripts/fixtures/maestro-2kb/${name}`)).toString();
const repositories = {
  "grace/maestro": { "project.json": JSON.stringify({ ...project, repository: "grace/maestro" }), "crossing.c": source,
    "README.md": await maestro("README.md"), "README.pt-BR.md": await maestro("README.pt-BR.md"), about: about("grace/maestro") },
  // It says there is one in Portuguese, and there is none.
  "grace/half": { "project.json": JSON.stringify({ ...project, repository: "grace/half" }), "crossing.c": source,
    "README.md": "# Half\n\n**English** | [Português](./README.pt-BR.md)\n\nOnly in English.\n", about: about("grace/half") },
  "grace/crossing": { "project.json": JSON.stringify(project), "README.md": README + HERS, "crossing.c": source,
    "preview.png": still, about: about("grace/crossing") },
  "mallory/evil": { "project.json": JSON.stringify(hostile), "README.md": hostileReadme,
    "evil.ino": `// ${EVIL} \u202e reversed\n${"int x = 1; /* <script>alert(11)</script> */\n".repeat(40_000)}`,
    // It says it is a picture 60 000 pixels wide.
    "preview.png": Buffer.concat([still.subarray(0, 16), Buffer.from([0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]), still.subarray(24)]),
    about: about("mallory/evil", { description: EVIL, stargazers_count: EVIL, pushed_at: EVIL }) },
  "mallory/huge": { "project.json": `{"format": 2, "name": "${"x".repeat(3_000_000)}"}`, about: about("mallory/huge") },
  "mallory/page": { "project.json": "<!doctype html><script>alert(12)</script>", about: about("mallory/page") },
  "mallory/closed": { "project.json": JSON.stringify({ ...project, license: undefined }), about: about("mallory/closed") },
  "ada/notes": { about: about("ada/notes") },
  "grace/bare": { "project.json": JSON.stringify({ ...project, name: "Bare", author: undefined, repository: "grace/bare" }),
    "crossing.c": source, about: about("grace/bare", { description: "Bare: a circuit made with Protobench", stargazers_count: 0 }) },
};
// Where a repository went when it was given another name.
const moved = { "grace/old-name": "grace/crossing" };

let limited = false;
let offline = false;
const github = ({ url }) => {
  if (offline) return "offline";
  const raw = url.match(/^https:\/\/raw\.githubusercontent\.com\/([^/]+\/[^/]+)\/HEAD\/(.+)$/);
  if (raw) {
    const body = repositories[raw[1]]?.[raw[2]];
    return body === undefined || raw[2] === "about" ? { code: 404, body: "404: Not Found" } : { body };
  }
  const api = url.match(/^https:\/\/api\.github\.com\/repos\/([^/]+\/[^/]+)$/)?.[1];
  if (!api) return null;
  if (limited) return { code: 403, body: '{"message": "API rate limit exceeded"}' };
  const body = repositories[moved[api] ?? api]?.about;
  return body ? { body } : { code: 404, body: '{"message": "Not Found"}' };
};

// What answers for a link that was shared when nothing draws its card.
const nothing = (await bytes("web/404.html")).toString();
const site = await serve(new URL("web/", root).pathname, new Map([["/s/grace/crossing", nothing], ["/s/grace", nothing]]));
const tab = await browser(github);
const { evaluate, until, asked } = tab;

const visit = async (query) => {
  asked.length = 0;
  await tab.call("Page.navigate", { url: "about:blank" });
  await tab.call("Page.navigate", { url: `${site.url}p/${query}` });
  await until("document.documentElement.dataset.ready === 'yes'", `the page of ${query} did not open`, 40);
};
const state = () => evaluate("document.documentElement.dataset.state");
const texts = (selector) => evaluate(`[...document.querySelectorAll(${JSON.stringify(selector)})]
  .filter((one) => one.checkVisibility()).map((one) => one.textContent)`);
const text = async (selector) => (await texts(selector))[0] ?? null;
const press = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
// As a person sees it, with nothing cut or going out of the window.
const look = async (name, width, height, scheme) => {
  await tab.size(width, height, scheme);
  await tab.drawn(5);
  const [wide, there] = await evaluate("[document.documentElement.scrollWidth, innerWidth]");
  if (wide > there) throw new Error(`${name}: the page is ${wide} wide in a window of ${there}`);
  await evaluate("Promise.all([...document.images].map((one) => { one.loading = 'eager'; return one.decode().catch(() => {}); }))");
  await tab.shoot(`${picture}-${name}.png`);
};
// Nothing of a repository became a part of the page, and nothing of it ran.
const isSafe = async (what) => {
  same(tab.dialogs, [], `${what}: what ran`);
  same(tab.strays, [], `${what}: what was asked of other places`);
  const odd = await evaluate(`[...document.querySelectorAll("*")].filter((one) =>
      one.getAttributeNames().some((name) => name.startsWith("on"))
      || (one.localName === "script" && !one.src.startsWith(location.origin))
      || (one.localName === "a" && one.href && !/^(https?|blob):/.test(one.href))
      || (one.localName === "img" && one.getAttribute("src") && !/^(blob:|\\.\\.\\/shop\\/pictures\\/)/.test(one.getAttribute("src"))))
    .map((one) => one.outerHTML.slice(0, 200))`);
  same(odd, [], `${what}: what of it is in the page`);
};

let failed = null;
try {
  await tab.call("Page.navigate", { url: `${site.url}p/` });
  await evaluate("localStorage.setItem('protobench.language', 'en'); localStorage.setItem('protobench.shop.region', 'world')");

  // A good project, whole.
  await visit("?grace/crossing");
  same(await state(), "there", "the state of a good project");
  same(await evaluate("document.title"), "Crossing of Grace · Protobench", "the title");
  same(await text("#author"), "By Grace · grace/crossing", "who made it");
  same(await text("#lead"), "Lights for cars and people, with a night mode", "what it does");
  same(await texts("#facts dt"), ["License", "Parts", "Changed", "Stars"], "the facts");
  same((await texts("#facts dd")).slice(0, 2), ["CERN-OHL-P-2.0", "14"], "what the facts are");
  // The words of the README that are hers, and none that Protobench wrote.
  same(await texts("#words > *"), ["Why a night mode", "In my street the lights only blink after ten. Cover the light sensor and see it.",
    "The standard says two seconds of yellowMine waits three"], "her words");
  same(await evaluate("document.querySelector('#picture').naturalWidth"), 480, "the width of the picture");
  same(await evaluate("document.querySelector('#schematic img').naturalWidth > 300"), true, "whether the schematic is drawn");
  same(await evaluate("[...document.querySelectorAll('#list > li')].map((row) => row.dataset.id)"),
    ["uno", "breadboard", "resistor:220 Ω", "led:red", "led:yellow", "led:green", "buzzer", "button", "light_sensor",
      "resistor:10 kΩ", "jumper:male-male"], "the list");
  same(await evaluate("[...document.querySelectorAll('#list > li:nth-child(3) a')].map((a) => a.href)"),
    ["https://store-usa.arduino.cc/search?q=resistor%20220%20ohm%201%2F4w", "https://www.amazon.com/s?k=resistor+kit+1%2F4w", "https://www.aliexpress.com/wholesale?SearchText=resistor%20220%20ohm%201%2F4w"],
    "where a resistor is bought");
  same(await text("#paid"), null, "what is said over plain links");
  const legs = project.parts.reduce((sum, part) => sum + part.legs.length, 0);
  same((await texts("#legs tbody tr")).length, legs + project.parts.length, "how many rows the wiring has");
  same((await texts("#wires tbody tr")).length, project.wires.length, "how many wires there are");
  same((await texts("#source .line")).map((line) => line.replace(/\n$/, "")).join("\n"), source.trimEnd(), "the code");
  same(await evaluate("document.querySelectorAll('#source .comment').length > 5 && document.querySelectorAll('#source .type').length > 5"),
    true, "whether the code has its colors");
  same(await evaluate("document.querySelector('#open').getAttribute('href')"), "../?open=grace/crossing", "where it opens");
  same(await evaluate("document.querySelector('#remix').getAttribute('href')"), "../?open=grace/crossing&remix", "where a copy is made");
  same(asked.filter(({ url }) => url.includes("api.github.com")).length, 1, "how many times the API was asked");
  if (asked.some(({ headers }) => Object.keys(headers).some((name) => /^(authorization|cookie|referer)$/i.test(name)))) {
    throw new Error("GitHub was told who asks, or from where");
  }
  same(await text("#steps"), "Step by step, with pictures", "the link to the steps");
  await isSafe("a good project");
  await look("night", 1280, 900, "dark");
  await look("phone-day", 390, 844, "light");

  // A person copies its link, and picks another language and other stores.
  await evaluate("Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (text) => { window.copied = text; } } })");
  await press("#copy");
  same(await evaluate("window.copied"), "https://protobench.3dneweraai.com/s/grace/crossing", "the link that draws a card");
  // Where nothing draws a card for it, the link is of the page itself.
  await evaluate("document.querySelector('meta[name=\"protobench-share\"]').content = ''");
  await press("#copy");
  same(await evaluate("window.copied"), `${site.url}p/?grace/crossing`, "the link that is copied");
  await press('[data-language="pt"]');
  await press('[data-region="br"]');
  same(await texts("h2"), ["Esquemático", "Código", "O que comprar", "Como montar"], "the headings in Portuguese");
  same(await evaluate("document.querySelectorAll('#list > li:first-child a').length"), 4, "the stores of Brazil");
  // The kit in one click, from the page of the project itself: with what
  // the table of the site has, and without what the person has at home.
  const kit = () => evaluate("(() => { const it = document.querySelector('#buy-kit'); return [it.textContent, it.href, it.target]; })()");
  const cart = (things) => `https://institutodigital.com.br/checkout-link/?products=${things}&utm_source=protobench`;
  const rest = "862:1,2075:5,2636:1,2638:1,2637:1,1037:1,2177:1,944:1,1817:1,1104:1";
  same(await kit(), ["Encher o carrinho · Instituto Digital", cart(`1511:1,${rest}`), "_blank"], "the kit in one click");
  same([await text("#to-kit"), await text("#kit .sum")], ["Comprar o kit", "11 itens"], "what leads to the kit");
  await press('[data-id="uno"] input');
  same((await kit())[1], cart(rest), "the kit without what is at home");
  await press('[data-id="uno"] input');
  await look("day", 1280, 900, "light");
  await look("phone-night", 390, 844, "dark");

  // The steps are a page of their own, in the language of the page and under
  // the same policy: with its style, and with nothing that runs.
  const steps = async (what) => {
    await evaluate("location.href = document.querySelector('#steps').href");
    await until("location.protocol === 'blob:' && document.readyState === 'complete'", `the steps of ${what} did not open`, 20);
    if (await evaluate("getComputedStyle(document.body).maxWidth") !== "1000px") {
      const hash = createHash("sha256").update(await evaluate("document.querySelector('style').textContent")).digest("base64");
      throw new Error(`the policy of web/p/index.html does not let in the style of the steps, which is 'sha256-${hash}'`);
    }
    const [each, drawn] = await evaluate("[document.querySelectorAll('.step').length, document.querySelectorAll('.step > svg').length]");
    same([each > project.parts.length + project.wires.length, drawn], [true, each], "the steps, and their pictures");
    await isSafe(`the steps of ${what}`);
  };
  await steps("a good project");
  same(await evaluate("document.documentElement.lang"), "pt-BR", "the language of the steps");
  await look("steps-day", 1280, 900, "light");
  await look("steps-phone", 390, 844, "light");
  await evaluate("document.querySelectorAll('.step')[20].scrollIntoView()");
  await look("steps-phone-later", 390, 844, "light");
  await tab.size(1280, 900, "light");
  await visit("?grace/crossing");
  await press('[data-language="en"]');

  // A README written by hand: what is of its author shows as words, with
  // nothing of how it was written, and each link goes where it says.
  await visit("?grace/maestro");
  const words = await texts("#words > *");
  same(words.slice(0, 3), ["An Arduino Uno that composes music with a transformer, note by note, and plays it while it thinks.",
    "▶ Run it in your browser, with no hardware, no account and nothing to install.",
    "The chip has 2,048 bytes of memory and multiplies one byte by another. In it runs what is behind the large language models, "
      + "small: embeddings, two layers of self-attention with a cache of keys and values, neurons, a softmax and a roll of the die. "
      + "It learned from the melodies of Bach chorales and old hymn tunes, and no tune is stored in it."], "how it begins");
  same(words.at(-1), "See it on GitHub, with its pictures", "how it ends");
  const raw = (all) => all.filter((one) => /\*\*|!\[|\]\(|<\/?[a-z!]|-->|srcset|\.svg/i.test(one));
  same(raw(words), [], "what shows of how it was written");
  const goes = (label) => evaluate(`[...document.querySelectorAll("#words a")].find((one) => one.textContent === ${JSON.stringify(label)})?.href ?? null`);
  same([await goes("▶ Run it in your browser"), await goes("maestro.c"), await goes("Apache-2.0")],
    ["https://paginas.leandroferreira.me/protobench/?open=3dneweraai/maestro-2kb",
      "https://github.com/grace/maestro/blob/HEAD/maestro.c", "https://github.com/grace/maestro/blob/HEAD/LICENSE-APACHE"], "where its links go");
  same(await evaluate("document.querySelector('#words a strong').textContent"), "▶ Run it in your browser", "what is bold in a link");
  same((await texts("#words table:first-of-type tr:first-child"))[0], "Weights, of 8 bits, in flash14,147", "a table with no heads");
  same(await texts("#words summary"), ["How to wire it, leg by leg"], "what folds");
  same(await evaluate("document.querySelector('#words details').open"), false, "whether it is open");
  same(asked.filter(({ url }) => url.includes("README")).length, 1, "how many of them were asked for");
  await isSafe("a README written by hand");
  await look("readme", 1280, 900, "light");
  // Whoever reads Portuguese gets the one in Portuguese, which is asked for then.
  await press('[data-language="pt"]');
  await until("document.querySelector('#words p')?.textContent.startsWith('Um Arduino Uno que')", "the README in Portuguese did not come");
  same(raw(await texts("#words > *")), [], "what shows of how the one in Portuguese was written");
  same((await texts("#words > *")).at(-1), "Ver no GitHub, com as imagens", "how it ends in Portuguese");
  await look("readme-phone", 390, 844, "dark");
  await visit("?grace/maestro");
  same((await texts("#words > *"))[0].startsWith("Um Arduino Uno que"), true, "whether it opens in Portuguese");
  await visit("?grace/half");
  same(await texts("#words > *"), ["Only in English."], "one whose other language is not there");
  await press('[data-language="en"]');
  same(await texts("#words > *"), ["Only in English."], "the same in English");

  // The API is not asked again for what it said a moment ago.
  await visit("?grace%2Fcrossing=&fbclid=made-up");
  same(await state(), "there", "an address with something put behind it");
  same(asked.filter(({ url }) => url.includes("api.github.com")).length, 0, "how many times the API was asked again");

  // GitHub asks to wait: the files still come, and only its own words do not.
  limited = true;
  await visit("?grace/bare");
  same(await state(), "there", "a project with the limit reached");
  same(await text("#author"), "grace/bare", "whose it is, with no author");
  // With no words of the owner anywhere, the ones at the top of the program.
  same((await text("#lead")).startsWith("A crossing with lights for cars and for people."), true, "the words of the program");
  await look("bare", 1280, 900, "dark");
  // And with nothing to say whether there is such a project, it says so.
  await visit("?ada/nowhere");
  same([await state(), await text("#nothing h1")], ["busy", "GitHub asks to wait a little"], "the limit reached");
  limited = false;

  // With no network, a project that was seen is still there, and says from when.
  offline = true;
  await visit("?grace/crossing");
  same(await state(), "there", "a project seen before, with no network");
  same((await text("#stale")).startsWith("GitHub did not answer."), true, "whether it says it is from before");
  same(await evaluate("document.querySelector('#picture').naturalWidth"), 480, "its picture");
  await visit("?grace/never-seen");
  same([await state(), await text("#again")], ["away", "Try again"], "one never seen, with no network");
  await look("away", 390, 700, "dark");
  offline = false;

  // Another name, and what is not there or is not one.
  await visit("?grace/old-name");
  same([await state(), await evaluate("location.search")], ["there", "?grace/crossing"], "a project given another name");
  for (const [query, wanted] of [["?ada/nowhere", "missing"], ["?ada/notes", "invalid"], ["", "unnamed"], ["?grace/../crossing", "unnamed"],
    ["?<script>/x", "unnamed"], ["?https://evil.example/", "unnamed"], ["?mallory/huge", "invalid"], ["?mallory/page", "invalid"],
    ["?mallory/closed", "license"]]) {
    await visit(query);
    same(await state(), wanted, `the state of ${query || "no address"}`);
    same(await evaluate("document.querySelector('#nothing h1').checkVisibility() && !document.querySelector('#project').checkVisibility()"),
      true, `whether ${query || "no address"} says what is wrong`);
    if (wanted === "unnamed") same(asked.length, 0, `what ${query || "no address"} asked`);
    await isSafe(query);
  }
  await look("missing", 1280, 700, "light");

  // A link that was shared still leads to the page with nothing to draw its
  // card, and one that names no project says there is nothing.
  await tab.call("Page.navigate", { url: `${site.url}s/grace/crossing` });
  await until("location.href.endsWith('/p/?grace/crossing') && document.documentElement.dataset.ready === 'yes'", "a shared link did not get to the page", 40);
  same(await state(), "there", "where a shared link leads");
  await tab.call("Page.navigate", { url: `${site.url}s/grace` });
  await until("document.readyState === 'complete' && location.pathname === '/s/grace'", "the page of nothing did not open", 40);
  await tab.drawn(5);
  same(await evaluate("location.pathname"), "/s/grace", "where a link to nothing leads");

  // One made to do harm is only words.
  await visit("?mallory/evil");
  same(await state(), "there", "the state of a hostile project");
  same((await text("#name")).includes("<script>alert(2)</script>"), true, "whether its name is text");
  same((await text("#name")).includes("\u202e"), false, "whether its name turns what is around it");
  same((await text("#author")).length < 200, true, "whether its author is cut");
  same(await evaluate("document.querySelector('#picture').checkVisibility()"), false, "whether a picture too large shows");
  const said = await texts("#words > *");
  same(said.slice(0, 2), ["press me and me and ", "Text in the middle stays text."], "its README");
  // A link goes to a site or to a file of the same repository.
  same(await evaluate("[...document.querySelectorAll('#words a')].map((one) => one.href)"),
    ["https://example.org/a%22onclick=%22alert(10)", "https://github.com/mallory/evil/blob/HEAD/docs/x.md", "https://github.com/mallory/evil"],
    "where the links of a hostile README go");
  same(said[4], "Fold In the fold.", "what folds in it");
  same(said.every((words) => words.length < 3_100), true, "whether a paragraph with no end is cut");
  same(said.at(-1), "Read the rest on GitHub", "the end of a README that goes on");
  same((await texts("#source .line")).length, 1500, "how much of an enormous program shows");
  same((await text("#source .line")).includes("⟨U+202E⟩"), true, "whether what cannot be seen in it is told");
  same((await text("#code .note")).startsWith("The rest is on GitHub"), true, "whether it says there is more");
  await evaluate("document.querySelectorAll('#words *, #name, #author *').forEach((one) => one.click?.())");
  await tab.drawn(10);
  await isSafe("a hostile project");
  await look("hostile", 390, 844, "dark");
  await steps("a hostile project");
  await look("steps-hostile", 390, 844, "light");

  same(tab.errors, [], "what the page logged");
  console.log(`the page of a project shows one whole, and a hostile one as text: ${picture}-*.png`);
} catch (error) {
  failed = error;
}
for (const error of tab.errors) console.error(error);
tab.close();
site.close();
if (failed) {
  console.error(failed.message);
  process.exit(1);
}
process.exit(0);
