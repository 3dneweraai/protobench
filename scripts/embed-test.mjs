// Puts the bench of a project in a page of another site, in a headless
// Chrome, and fails unless it costs that page nothing until play is pressed,
// runs and is played with after that, and lets the page around it scroll, be
// read with the keyboard and choose the colors. And unless the public page of
// a project runs it too, and gives the code to embed it. GitHub is played here.
// Usage: node scripts/embed-test.mjs pictures-begin-with-this

import { readFile } from "node:fs/promises";

import { browser, same, serve, wait } from "./browser.mjs";

const picture = process.argv[2] ?? "web-test-embed";
const root = new URL("../", import.meta.url);
const bytes = (path) => readFile(new URL(path, root));
const example = async (name, more) => {
  const [project, hex, source] = await Promise.all(["json", "hex", "c"].map((kind) => bytes(`examples/${name}/${name}.${kind}`)));
  return { "project.json": JSON.stringify({ ...JSON.parse(project), format: 2, source: `${name}.c`, ...more }),
    [`${name}.hex`]: hex, [`${name}.c`]: source, "preview.png": await bytes("scripts/fixtures/preview.png") };
};
const EVIL = '"><img src=x onerror=alert(1)><script>alert(2)</script>';
const talk = await example("talk");
const repositories = {
  "grace/talk": talk,
  "grace/crossing": await example("crossing"),
  "grace/safe": await example("safe"),
  "mallory/evil": { ...talk, "project.json": JSON.stringify({ ...JSON.parse(talk["project.json"]), name: EVIL,
    parts: JSON.parse(talk["project.json"]).parts.map((part) => ({ ...part, name: "<svg onload=alert(3)>" })) }) },
  "mallory/broken": { ...talk, "talk.hex": "this is no program" },
  "mallory/away": { ...talk, "project.json": JSON.stringify({ ...JSON.parse(talk["project.json"]), firmware: "../../evil.hex" }) },
};
const github = ({ url }) => {
  const raw = url.match(/^https:\/\/raw\.githubusercontent\.com\/([^/]+\/[^/]+)\/HEAD\/(.+)$/);
  if (raw) {
    const body = repositories[raw[1]]?.[raw[2]];
    return body === undefined ? { code: 404, body: "404: Not Found" } : { body };
  }
  const api = url.match(/^https:\/\/api\.github\.com\/repos\/([^/]+\/[^/]+)$/)?.[1];
  if (!api) return null;
  return repositories[api] ? { body: JSON.stringify({ full_name: api }) } : { code: 404, body: "{}" };
};

const site = await serve(new URL("web/", root).pathname);
// The page of somebody else, at another address: three of them, and room to
// scroll past.
const stands = new Map();
const host = await serve("/nowhere", stands);
const frame = (query) => `<iframe src="${site.url}embed/?${query}" title="A circuit" allow="fullscreen"
  style="width:100%;aspect-ratio:16/10;min-height:340px;border:0;border-radius:12px"></iframe>`;
const around = (inside, scheme = "light") => `<!doctype html><meta name="viewport" content="width=device-width">
  <style>:root { color-scheme: ${scheme}; } body { max-width: 760px; margin: 0 auto; padding: 16px; font: 16px/1.6 Georgia, serif;
  background: ${scheme === "dark" ? "#15171c" : "#fff"}; color: ${scheme === "dark" ? "#ddd" : "#222"} }</style>
  <h1>How I made a board talk</h1><p>It says where its knob is. <a id="before" href="#x">Before</a></p>${inside}
  <p><a id="after" href="#y">After</a></p><div style="height: 2400px">The rest of the article.</div>`;

const tab = await browser(github);
const { evaluate, until, asked } = tab;
const TALK = "embed/?grace/talk";
const open = async (url, scheme = "dark", width = 1000, height = 800) => {
  asked.length = 0;
  await tab.size(width, height, scheme);
  await tab.call("Page.navigate", { url: "about:blank" });
  await tab.call("Page.navigate", { url });
  await until("document.readyState === 'complete'", `${url} did not open`);
};
const state = (inside, nth) => evaluate("document.documentElement.dataset.state", inside, nth);
const ready = (inside, nth) => until("document.documentElement.dataset.ready === 'yes'", `${inside} is not ready`, 20, inside, nth);
const runs = (inside, nth) => until("document.documentElement.dataset.state === 'there'", `${inside} does not run`, 60, inside, nth);
const clock = (inside, nth) => evaluate("parseFloat(document.querySelector('#clock').textContent.replace(',', '.'))", inside, nth);
const click = (selector, inside) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`, inside);
// The middle of something of the page itself, on the screen.
const middle = (selector) => evaluate(`(() => { const { x, y, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
  return [x + width / 2, y + height / 2]; })()`);
const mouse = (type, [x, y], more = {}) => tab.call("Input.dispatchMouseEvent", { type, x, y, ...more });
const wheel = async (at) => {
  await mouse("mouseWheel", at, { deltaX: 0, deltaY: 120 });
  await wait(400);
  return evaluate("scrollY");
};
const swipe = async ([x, y], far) => {
  const touch = (type, ...touchPoints) => tab.call("Input.dispatchTouchEvent", { type, touchPoints });
  await touch("touchStart", { x, y });
  for (let n = 1; n <= 15; n += 1) { await touch("touchMove", { x, y: y + far * n / 15 }); await wait(16); }
  await touch("touchEnd");
  await wait(300);
};
const key = async (name, code) => {
  for (const type of ["keyDown", "keyUp"]) await tab.call("Input.dispatchKeyEvent", { type, key: name, code: name, windowsVirtualKeyCode: code });
};
const isSafe = async (what, inside) => {
  same(tab.dialogs, [], `${what}: what ran`);
  same(tab.strays, [], `${what}: what was asked of other places`);
  same(await evaluate("[...document.querySelectorAll('*')].filter((one) => one.getAttributeNames().some((name) => name.startsWith('on'))).length",
    inside), 0, `${what}: what of it is in the page`);
};

let failed = null;
try {
  // Three in a page of another site, before anyone presses anything.
  stands.set("/article/", around(frame("grace/talk") + frame("grace/crossing") + frame("grace/nowhere")));
  await open(`${host.url}article/`, null);
  for (const nth of [0, 1, 2]) await ready("/embed/", nth);
  same(await state(TALK), "still", "the state of one nobody pressed");
  same(asked.map(({ url }) => url.split("/").at(-1)), ["preview.png", "preview.png", "preview.png"], "what three of them ask before play");
  same(await evaluate("performance.getEntriesByType('resource').some(({ name }) => name.includes('/pkg/'))", TALK), false,
    "whether the bench was downloaded before play");
  same(await evaluate("document.querySelector('#start').textContent", TALK), "Run it", "what it says to press");
  same(await evaluate("document.querySelector('#open').href", TALK), `${site.url}?open=grace/talk`, "where it opens");
  // The colors are those of the page around it, and not of the computer,
  // which is on the light ones.
  same(await evaluate("document.documentElement.dataset.theme", TALK), "light", "the colors in a light page");
  await tab.shoot(`${picture}-host-still.png`, false);
  stands.set("/night/", around(frame("grace/talk") + frame("grace/talk&theme=light"), "dark"));
  await open(`${host.url}night/`, null);
  await ready(TALK, 1);
  same(await evaluate("document.documentElement.dataset.theme", TALK), "dark", "the colors in a dark page");
  same(await evaluate("document.documentElement.dataset.theme", TALK, 1), "light", "the colors that were asked for");

  // A reader scrolls past it, with the wheel over it, before and after play.
  stands.set("/talk/", around(frame("grace/talk&serial&inputs")));
  await open(`${host.url}talk/`, "light");
  await ready(TALK);
  const height = await evaluate("document.querySelector('iframe').getBoundingClientRect().height");
  await click("#start", TALK);
  await runs(TALK);
  same(await evaluate("document.querySelector('iframe').getBoundingClientRect().height"), height, "how tall it is after play");
  await tab.shoot(`${picture}-host-runs.png`, false);
  const [left, top] = await middle("iframe");
  const bench = [left - 150, top - 40];
  await mouse("mouseMoved", bench);
  same(await wheel(bench) > 50, true, "whether the page scrolls with the wheel over a bench that runs");
  await evaluate("scrollTo(0, 0)");
  // Clicked, the wheel is of the bench; and of the page again, when the
  // pointer went away and came back.
  await mouse("mousePressed", bench, { button: "left", clickCount: 1 });
  await mouse("mouseReleased", bench, { button: "left", clickCount: 1 });
  same(await wheel(bench), 0, "how far the page went with the wheel in a bench that was clicked");
  await mouse("mouseMoved", [5, 5]);
  await mouse("mouseMoved", bench);
  same(await wheel(bench) > 50, true, "whether the page scrolls again after the pointer left");
  await evaluate("scrollTo(0, 0)");

  // A reader goes through it with Tab, and comes out at the other side.
  await evaluate("document.querySelector('#before').focus()");
  const stops = [];
  for (let n = 0; n < 24; n += 1) {
    await key("Tab", 9);
    if (await evaluate("document.activeElement.id === 'after'")) { stops.push("after"); break; }
    stops.push(await evaluate("document.activeElement.localName + '#' + document.activeElement.id", TALK));
  }
  same(stops.at(-1), "after", `where Tab ends, after ${stops}`);
  same(stops.some((stop) => stop.startsWith("canvas")), false, "whether Tab stops at the picture of the bench");

  // It pauses, goes on, starts over, and stands still when nobody sees it.
  await click("#run", TALK);
  await wait(300);
  const paused = await clock(TALK);
  await wait(500);
  same(await clock(TALK), paused, "the clock of one that is paused");
  await click("#run", TALK);
  await until(`parseFloat(document.querySelector('#clock').textContent) > ${paused}`, "it does not go on", 20, TALK);
  await click("#again", TALK);
  await until(`parseFloat(document.querySelector('#clock').textContent) < ${paused}`, "it does not start over", 20, TALK);
  await evaluate("scrollTo(0, 2400)");
  await wait(500);
  const away = await clock(TALK);
  await wait(800);
  same(await clock(TALK), away, "the clock of one that is out of sight");
  await evaluate("scrollTo(0, 0)");

  // What the visitor does reaches the program, and what it says comes back.
  await until("document.querySelector('#serial pre').textContent.includes('Hello. Type on, off or knob.')", "the board says nothing", 30, TALK);
  await evaluate(`(() => { const slider = document.querySelector('#inputs input[type="range"]');
    slider.value = 100; slider.dispatchEvent(new Event("input")); })()`, TALK);
  await until("/The knob is at 102\\d of 1023/.test(document.querySelector('#serial pre').textContent)", "the board did not see its knob turned", 30, TALK);
  same(await evaluate("document.querySelector('#inputs output').textContent", TALK), "100%", "what the control says");
  await evaluate(`(() => { document.querySelector('#serial input').value = "on"; document.querySelector('#serial form').requestSubmit(); })()`, TALK);
  await until("/> on\\n[^>]*The light is on/.test(document.querySelector('#serial pre').textContent)", "the board did not answer", 30, TALK);
  await tab.shoot(`${picture}-serial.png`, false);
  await click('[data-panel="code"]', TALK);
  await until("document.querySelectorAll('#source .comment').length > 5", "the code does not show", 20, TALK);
  await isSafe("a good project", TALK);

  // On a phone one thing at a time comes over the bench, and a finger that
  // goes up over it scrolls the page.
  stands.set("/phone/", around(frame("grace/crossing&play&inputs&serial&language=pt")));
  await tab.call("Emulation.setTouchEmulationEnabled", { enabled: true });
  await open(`${host.url}phone/`, "dark", 390, 760);
  await runs("grace/crossing");
  same(await evaluate("[...document.querySelectorAll('#panels > section')].filter((one) => one.checkVisibility()).map((one) => one.id)", "grace/crossing"),
    ["inputs"], "what shows on a phone");
  same(await evaluate("document.querySelector('#inputs h2').textContent", "grace/crossing"), "Controles", "its language");
  await tab.shoot(`${picture}-phone-inputs.png`, false);
  await click('[data-panel="inputs"]', "grace/crossing");
  await wait(400);
  await tab.shoot(`${picture}-phone.png`, false);
  const [x, y] = await middle("iframe");
  await swipe([x, y], -300);
  same(await evaluate("scrollY") > 150, true, "whether a finger over the bench scrolls the page");
  await tab.call("Emulation.setTouchEmulationEnabled", { enabled: false });

  // A keypad, by itself in a window, from the keyboard.
  await open(`${site.url}embed/?grace/safe&play&inputs&language=en`, "dark", 900, 600);
  await runs();
  same(await evaluate("[...document.querySelectorAll('.keys button')].map((one) => one.textContent).join('')"), "123A456B789C*0#D", "the keys");
  await evaluate("document.querySelector('.keys button').focus()");
  await tab.call("Input.dispatchKeyEvent", { type: "keyDown", key: " ", code: "Space", windowsVirtualKeyCode: 32 });
  same(await evaluate("document.querySelectorAll('.held').length"), 1, "how many keys are held");
  await wait(300);
  await tab.shoot(`${picture}-keys.png`, false);
  await tab.call("Input.dispatchKeyEvent", { type: "keyUp", key: " ", code: "Space", windowsVirtualKeyCode: 32 });
  same(await evaluate("document.querySelectorAll('.held').length"), 0, "how many keys are held after");

  // One made to do harm is only words, and what does not open says so.
  await open(`${site.url}embed/?mallory/evil&play&inputs&code&serial&language=en`);
  await runs();
  same((await evaluate("document.querySelector('#inputs b').textContent")).startsWith("<svg onload=alert(3)>"), true, "whether a name is text");
  await isSafe("a hostile project");
  for (const [query, wanted] of [["mallory/broken", "invalid"], ["mallory/away", "invalid"], ["grace/nowhere", "missing"], ["", "unnamed"],
    ["%3Cscript%3E/x", "unnamed"]]) {
    await open(`${site.url}embed/?${query}&play&language=en`);
    await ready();
    same(await state(), wanted, `the state of ${query || "no address"}`);
    same(await evaluate("document.querySelector('#said').checkVisibility() && !document.querySelector('canvas')"), true, `whether ${query} says so`);
    await isSafe(query);
  }

  // The public page of a project runs it where its picture was.
  await open(`${site.url}p/?grace/crossing`, "light", 1280, 900);
  await evaluate("localStorage.setItem('protobench.language', 'en')");
  await open(`${site.url}p/?grace/crossing`, "light", 1280, 900);
  await ready(null);
  same(await evaluate("document.querySelectorAll('iframe').length"), 0, "how many frames the page has before");
  await click("#run");
  await runs("/embed/");
  same(await evaluate("document.querySelector('#inputs').checkVisibility()", "/embed/"), true, "whether what there is to touch shows");
  await tab.shoot(`${picture}-page.png`, false);

  // And gives what puts it in another page, which does.
  await open(`${site.url}p/?mallory/evil`, "dark", 1280, 900);
  await ready(null);
  await click("#share");
  await ready("/embed/");
  await click('[data-way="serial"]');
  const code = await evaluate("document.querySelector('#embed-code').value");
  same(code.includes("&amp;inputs&amp;serial"), true, `whether the code has what was ticked: ${code}`);
  await ready("&serial");
  await wait(300);
  await tab.shoot(`${picture}-dialog.png`, false);
  await isSafe("the code to embed a hostile project");
  await evaluate("document.querySelector('#embed').close()");
  same(await evaluate("document.querySelectorAll('iframe').length"), 0, "how many previews are left behind");
  stands.set("/pasted/", around(code));
  await open(`${host.url}pasted/`);
  await ready("/embed/");
  same(await evaluate("document.querySelector('iframe').title"), EVIL, "the name in the code that was pasted");
  same(await evaluate("document.querySelectorAll('img, script').length"), 0, "what else the code brought");
  await isSafe("a page with the code of a hostile project");

  same(tab.errors, [], "what the pages logged");
  console.log(`a project runs in a page of another site, and leaves it alone until then: ${picture}-*.png`);
} catch (error) {
  failed = error;
  await tab.shoot(`${picture}-failed.png`, false).catch(() => {});
}
for (const error of tab.errors) console.error(error);
tab.close();
site.close();
host.close();
if (failed) {
  console.error(failed.message);
  process.exit(1);
}
process.exit(0);
