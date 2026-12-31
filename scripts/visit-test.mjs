// Opens somebody's project by its link, with no account, in a headless
// Chrome, and fails unless all of the bench is in the window, whatever the
// site puts over it. GitHub is played here.
// Usage: node scripts/visit-test.mjs pictures-begin-with-this

import { readFile } from "node:fs/promises";

import { browser, pages, same, serve, wait } from "./browser.mjs";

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
  ["/", (await readFile(new URL("index.html", pages), "utf8")).replace("<head>", '<head><script src="/bar.js"></script>')]]);
const site = await serve(pages.pathname, stands);
const tab = await browser(github);
const { evaluate, until } = tab;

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
    await wait(1500);
    await tab.shoot(`${picture}-${width}.png`, false);
  }
  same(tab.strays, [], "what was asked of other places");
  same(tab.errors, [], "what the page logged");
  console.log(`a visit has all of its window: ${picture}-*.png`);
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
