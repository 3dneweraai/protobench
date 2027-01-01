// Opens somebody's project by its link, with no account, in a headless
// Chrome, and fails unless all of the bench is in the window, whatever the
// site puts over it, and unless its buzzer is heard after the first click,
// wherever that is, and until the loudspeaker is clicked. GitHub is played
// here.
// Usage: node scripts/visit-test.mjs pictures-begin-with-this

import { readFile } from "node:fs/promises";

import { browser, same, serve, wait } from "./browser.mjs";

const picture = process.argv[2] ?? "web-test-visit";
const root = new URL("../", import.meta.url);
const text = (path) => readFile(new URL(path, root), "utf8");
const files = {
  "project.json": JSON.stringify({ ...JSON.parse(await text("examples/melody/melody.json")), name: "Melody of Grace" }),
  "melody.hex": await text("examples/melody/melody.hex"),
};
const github = ({ method, url }) => {
  // The browser asks leave first, for what the bench says of itself to the API.
  if (method === "OPTIONS") {
    return { code: 204, headers: { "access-control-allow-headers": "accept, x-github-api-version", "access-control-allow-methods": "GET" } };
  }
  const file = url.match(/^https:\/\/raw\.githubusercontent\.com\/grace\/melody\/HEAD\/(.+)$/)?.[1];
  if (file) return files[file] === undefined ? { code: 404, body: "404: Not Found" } : { body: files[file] };
  if (!url.startsWith("https://api.github.com/")) return null;
  // Enough was asked from here for now, as for a whole classroom.
  return { code: 403, body: JSON.stringify({ message: "API rate limit exceeded for 203.0.113.7." }) };
};

// The place this is served from adds a bar of its own to the pages: a script
// first in the head, that puts it first in the body.
const BAR = 52;
const bar = `addEventListener("DOMContentLoaded", () => {
  const bar = document.createElement("site-bar");
  bar.style.cssText = "display: block; position: sticky; top: 0; height: ${BAR}px; background: #405; z-index: 45";
  document.body.prepend(bar);
});`;
const stands = new Map([["/bar.js", bar],
  ["/", (await text("web/index.html")).replace("<head>", '<head><script src="/bar.js"></script>')]]);
const site = await serve(new URL("web/", root).pathname, stands);
const tab = await browser(github);
const { evaluate, until } = tab;
// Takes note of the sound the page asks the browser for: each note, and how
// loud.
await tab.call("Page.addScriptToEvaluateOnNewDocument", { source: `
  window.sound = { contexts: [], notes: [], loud: [] };
  window.AudioContext = class extends AudioContext { constructor(...given) { super(...given); sound.contexts.push(this); } };
  for (const [name, kept] of [["setValueAtTime", "notes"], ["setTargetAtTime", "loud"]]) {
    const real = AudioParam.prototype[name];
    AudioParam.prototype[name] = function (value, ...rest) { sound[kept].push(value); return real.call(this, value, ...rest); };
  }` });
const click = async (x, y) => {
  await tab.call("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
  await tab.drawn(2);
  // One held for long is no click, and a slow machine draws little meanwhile.
  await Promise.all(["mousePressed", "mouseReleased"].map((type) =>
    tab.call("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 })));
  await tab.drawn(4);
};
// The notes of the tune, a little under their names: a beat of the chip is not
// quite a millionth of a second.
const HEARD = `sound.contexts.length === 1 && sound.contexts[0].state === "running" && sound.loud.some((loud) => loud > 0)
  && sound.notes.some((note) => [261.6, 293.7, 329.6, 349.2, 392.0].some((one) => Math.abs(note - one) < 1))`;
const sounds = async () => {
  await evaluate("sound.loud.length = 0");
  await wait(1500);
  return evaluate("sound.loud.some((loud) => loud > 0)");
};

let failed = null;
try {
  for (const [width, height, scheme] of [[1360, 800, "dark"], [1000, 700, "light"], [390, 760, "dark"]]) {
    await tab.size(width, height, scheme);
    await tab.call("Page.navigate", { url: "about:blank" });
    await tab.call("Page.navigate", { url: `${site.url}?open=grace/melody` });
    await until("document.title.startsWith('Melody of Grace')", "the link did not open its project", 90);
    const room = `(() => { const { left, right, top, bottom } = document.querySelector("canvas").getBoundingClientRect();
      return [left, right, top, bottom]; })()`;
    same(await evaluate(room), [0, width, BAR, height], `where the bench is in a window of ${width}`);
    // It is drawn for the room it has, and not made smaller or larger.
    const drawn = `(() => { const { width, height } = document.querySelector("canvas"); return [width, height]; })()`;
    await until(`${drawn}.join() === "${width},${height - BAR}"`, "it is drawn for another room");
    // Until it says that a click is what it waits for.
    await tab.drawn(45);
    // Nobody clicked, and the browser lets nothing be heard: it says so.
    same(await evaluate("sound.contexts.some(({ state }) => state === 'running')"), false, "whether it is heard before a click");
    await tab.shoot(`${picture}-${width}.png`, false);
    // On the desk, where there is nothing.
    await click(30, height - 30);
    await until(HEARD, "no tune after a click", 30);
    // The loudspeaker is the last of the tools: 23 from their edges, which are
    // 10 from those of the bench and, in a narrow window, under two bars.
    const loudspeaker = [width - 33, BAR + 33 + (width < 980 ? 2 * 54 : 0)];
    await tab.drawn(10);
    await tab.shoot(`${picture}-${width}-heard.png`, false);
    await click(...loudspeaker);
    same(await sounds(), false, "whether it is heard when it is muted");
    await evaluate("sound.loud.length = 0");
    await click(...loudspeaker);
    await until("sound.loud.some((loud) => loud > 0)", "it is not heard again", 30);
  }
  same(tab.strays, [], "what was asked of other places");
  same(tab.errors, [], "what the page logged");
  console.log(`a visit has all of its window, and is heard: ${picture}-*.png`);
} catch (error) {
  failed = error;
  await tab.shoot(`${picture}-failed.png`, false).catch(() => {});
}
for (const error of tab.errors) console.error(error);
tab.close();
site.close();
if (failed) {
  console.error(failed.message);
  process.exit(1);
}
process.exit(0);
