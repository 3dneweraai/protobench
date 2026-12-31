// Opens the page that tells how accurate Protobench is in a headless Chrome,
// with numbers made up, and fails unless what it shows is what they say: no
// number with no file of them, or with one that is broken, and nothing that a
// file could smuggle in. The page needs nothing built.
// Usage: node scripts/accuracy-test.mjs picture.png

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { pathToFileURL } from "node:url";

import { goesToo } from "./chrome.mjs";

const same = (got, wanted, what) => {
  const [one, other] = [JSON.stringify(got), JSON.stringify(wanted)];
  if (one !== other) throw new Error(`how accurate it is: ${what} is ${one}, not ${other}`);
};

const COMMIT = "0123456789abcdef0123456789abcdef01234567";
const REPOSITORY = "https://github.com/3dneweraai/protobench";
const made = (name, compared, matched, worst, more = {}) => ({ name, compared, matched, worst, ...more });
/// A run made up, with a measure of each kind there is.
const RUN = {
  commit: COMMIT, date: "2026-12-30", run: `${REPOSITORY}/actions/runs/1`,
  measures: [
    { id: "instructions", against: "simavr", unit: "cycles", cases: [made("ADD Rd, Rr", 1_200, 1_200, 0), made("NOP", 34, 34, 0)] },
    { id: "interrupts", against: "datasheet", unit: "cycles", cases: [made("timer 0", 60, 60, 0),
      made("a pin that changes", 40, 10, 3, { differs: ["PB0: 4, not <b>7</b>"] })] },
    { id: "converter", against: "datasheet", unit: "steps", cases: [made("against the supply", 500, 499, 1)] },
    { id: "simavr-spi", against: "simavr", unit: "cycles", cases: [made("the SPI, what comes and goes, not the time", 80, 80, 0)] },
    { id: "circuits", against: "ngspice", unit: "percent", cases: [made("a divider, voltages", 147, 147, 0.00042)] },
    { id: "newer-than-the-page", against: "datasheet", unit: "cycles", cases: [made("<img src=x>", 5, 5, 1)] },
  ],
};
const day = (n, off) => ({ commit: `${n}`.repeat(40), date: `2026-12-${20 + n}`,
  measures: { pins: { compared: 1_000 * n, matched: 1_000 * n - off, worst: 0 } } });

/// `served` holds what the server answers in place of a file: text, or `null`
/// for a file that is not there.
export const accuracy = async ({ call, evaluate, page, picture, served }) => {
  const [report, history] = ["/accuracy/accuracy.json", "/accuracy/history.json"];
  let visits = 0;
  const visit = async () => {
    await call("Page.navigate", { url: `${page}accuracy/?visit=${++visits}` });
    for (let tries = 0; !(await evaluate(
      `location.search === "?visit=${visits}" && document.documentElement?.dataset.ready === "yes"`)); tries++) {
      if (tries > 50) throw new Error("how accurate it is did not open");
      await new Promise((later) => setTimeout(later, 100));
    }
  };
  const told = async (expression) => JSON.parse(await evaluate(`JSON.stringify(${expression})`));
  const press = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
  const text = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).innerText.replace(/\\s+/g, " ").trim()`);
  const lines = () => told(`[...document.querySelectorAll("#groups details")].map((one) => [one.id,
    one.querySelector("h3").textContent, one.querySelector(".found").innerText.replace(/\\s+/g, " ").trim()])`);
  // As many frames, however long they take.
  const drawn = (frames) => evaluate(`window.framesToGo = ${frames}; new Promise((done) => {
    requestAnimationFrame(function next() { if (--framesToGo > 0) requestAnimationFrame(next); else done(true); }); })`);
  const hidden = (id) => evaluate(`document.getElementById("${id}").hidden`);
  const look = async (name, width, height, scheme) => {
    await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
    // The chart is drawn again at another width, with letters of one size.
    await drawn(5);
    const letters = await told(`[...document.querySelectorAll(".chart text")].map((one) => {
      const { left, right, height } = one.getBoundingClientRect();
      return height > 10 && height < 20 && left >= 0 && right <= innerWidth; })`);
    const over = await told(`(() => {
      const boxes = [...document.querySelectorAll(".chart text")].map((one) => one.getBoundingClientRect());
      return boxes.some((a, n) => boxes.slice(n + 1).some((b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom));
    })()`);
    if (over) throw new Error(`how accurate it is, ${name}: letters of the chart over others`);
    if (letters.includes(false)) throw new Error(`how accurate it is, ${name}: the letters of the chart`);
    // Nothing goes out of the window, or over what is beside it.
    const wide = await told(`[document.documentElement.scrollWidth, innerWidth]`);
    if (wide[0] > wide[1]) throw new Error(`how accurate it is, ${name}, is ${wide[0]} wide in a window of ${wide[1]}`);
    const cut = await told(`[...document.querySelectorAll("a, button, h1, h2, h3, summary, .found, .plain li")]
      .filter((one) => one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).display !== "inline")
      .map((one) => one.textContent)`);
    same(cut, [], `what is cut, ${name}`);
    const shot = await call("Page.captureScreenshot", { format: "png", captureBeyondViewport: true,
      clip: { x: 0, y: 0, width, height: await evaluate("document.documentElement.scrollHeight"), scale: 1 } });
    await writeFile(picture.replace(/(\.png)?$/, `-accuracy-${name}.png`), Buffer.from(shot.data, "base64"));
  };

  await visit();
  await evaluate("localStorage.clear(); localStorage.setItem('protobench.language', 'en')");

  // Each measure by its words, in the order of the page, with its numbers and
  // no other. One the page has no words for goes by its id, at the end.
  served.set(report, JSON.stringify(RUN));
  served.set(history, JSON.stringify([day(1, 30), day(2, 41), day(3, 12)]));
  await visit();
  same(await lines(), [
    ["instructions", "Every instruction", "✓1,234 of 1,234 the same exact to the clock cycle"],
    ["interrupts", "Interrupts", "≠70 of 100 the same 3 cycles apart at most (0.19 µs)"],
    ["converter", "The number analogRead gives", "≠499 of 500 the same 1 of 1,024 apart at most"],
    ["simavr-spi", "SPI", "✓80 of 80 the same values and order, not times"],
    ["circuits", "Circuits of a textbook", "✓147 of 147 the same 0.00042% apart at most"],
    ["newer-than-the-page", "newer-than-the-page", "✓5 of 5 the same 1 cycle apart at most (0.063 µs)"],
  ], "the list");
  same(await text("#run"), "Measured on Dec 30, 2026, at commit 0123456 · the log of the run", "the run");
  same(await told(`[...document.querySelectorAll("#run a")].map((a) => a.href)`),
    [`${REPOSITORY}/commit/${COMMIT}`, `${REPOSITORY}/actions/runs/1`], "where the run leads");
  same([await hidden("nothing"), await hidden("missing"), await hidden("history")], [true, false, false], "what is hidden");

  // A line opens to its cases, with what differs as the run wrote it, and no
  // file puts a tag in the page.
  await press("#interrupts summary");
  same(await told(`[...document.querySelectorAll("#interrupts tbody tr")].map((row) => [...row.cells].map((cell) => cell.innerText.trim()))`), [
    ["timer 0", "60", "60", "exact to the clock cycle"],
    ["a pin that changes\n\nPB0: 4, not <b>7</b>", "40", "10", "3 cycles apart at most (0.19 µs)"],
  ], "the cases of a measure");
  same(await evaluate(`document.querySelectorAll("#interrupts .known li").length > 0`), true, "whether a known difference has its reason");
  same(await evaluate(`document.querySelectorAll("main img, main b b, .raw b").length`), 0, "tags from a file");

  // The command goes to the commit that was measured.
  await evaluate(`Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => { window.copied = text; } } })`);
  await press("#copy");
  same(await evaluate("window.copied"),
    `git clone ${REPOSITORY}\ncd protobench\ngit checkout 0123456789ab\nscripts/accuracy.sh`, "the command");

  // The chart: the last number at the end of its line, and each run under the
  // pointer, by the keys too. Its table says the same.
  same(await evaluate(`document.querySelector(".chart .end").textContent`), "12", "the end of the line");
  await call("Emulation.setDeviceMetricsOverride", { width: 1000, height: 900, deviceScaleFactor: 1, mobile: false });
  await drawn(5);
  const point = async (share) => {
    await evaluate(`document.querySelector(".chart svg").scrollIntoView({ block: "center" })`);
    const [left, top, width, height] = await told(`(({ left, top, width, height }) => [left, top, width, height])(document.querySelector(".chart svg").getBoundingClientRect())`);
    await call("Input.dispatchMouseEvent", { type: "mouseMoved", x: left + width * share, y: top + height / 2 });
    return text(".tip");
  };
  same(await point(0.1), "30 different of 1,000 Dec 21, 2026 · 1111111", "the first run under the pointer");
  same(await point(0.5), "41 different of 2,000 Dec 22, 2026 · 2222222", "the second run under the pointer");
  await look("chart", 1000, 900, "dark");
  await call("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1, y: 1 });
  same(await evaluate(`document.querySelector(".tip").hidden`), true, "whether the tip goes away");
  await evaluate(`document.querySelector(".chart svg").focus()`);
  await call("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowLeft", code: "ArrowLeft", windowsVirtualKeyCode: 37 });
  same(await text(".tip"), "41 different of 2,000 Dec 22, 2026 · 2222222", "the run before, by the keys");
  await evaluate(`document.activeElement.blur()`);
  same(await told(`[...document.querySelectorAll(".chart tbody tr")].map((row) => [...row.cells].map((cell) => cell.textContent))`), [
    ["Dec 23, 2026", "3333333", "3,000", "12"], ["Dec 22, 2026", "2222222", "2,000", "41"], ["Dec 21, 2026", "1111111", "1,000", "30"],
  ], "the table of the chart");

  // As it looks, in either language, by night and by day.
  await look("night", 1360, 860, "dark");
  await look("day", 1000, 860, "light");
  await press('[data-language="pt"]');
  same((await lines())[1], ["interrupts", "Interrupções", "≠70 de 100 iguais até 3 ciclos de distância (0,19 µs)"], "a line in Portuguese");
  same(await evaluate(`document.querySelector("#interrupts").open`), true, "whether what was open stays so");
  same((await told(`[...document.querySelectorAll("#interrupts td:first-child")].map((cell) => cell.firstChild.firstChild.data)`)),
    ["temporizador 0", "um pino que muda"], "the cases in Portuguese");
  await look("phone-night", 390, 844, "dark");
  await look("phone-day", 390, 844, "light");
  same(await evaluate("localStorage.getItem('protobench.language')"), "pt", "the language picked");
  await press('[data-language="en"]');

  // One run makes no line. A log somewhere else is no log.
  served.set(history, JSON.stringify([day(1, 30)]));
  served.set(report, JSON.stringify({ ...RUN, run: "javascript:alert(1)" }));
  await visit();
  same(await evaluate(`[document.querySelectorAll(".chart svg").length, document.querySelectorAll(".chart tbody tr").length].join()`), "0,1", "one run");
  same(await evaluate(`document.querySelectorAll("#run a").length`), 1, "the links of a run with no log");

  // With no file there is no number, and it says so. With one that makes no
  // sense there is none either, and it says something else.
  served.set(report, null);
  await visit();
  same(await text("#nothing"), "No run has been published yet, so there is no number to show. You can make one with the command below.", "what it says of no run");
  same([await lines(), await hidden("history"), await text("#run"), await hidden("missing")], [[], true, "", false], "the numbers of no run");
  same(await text("#command"), `git clone ${REPOSITORY} cd protobench scripts/accuracy.sh`, "the command with no run");
  await look("nothing", 1000, 700, "light");
  for (const broken of ["", "{", "null", "7", "[]", "{}", JSON.stringify({ ...RUN, measures: [] }), JSON.stringify({ ...RUN, measures: [null] }),
    JSON.stringify({ ...RUN, measures: [{ ...RUN.measures[0], cases: [made("ADD", "many", 1, 0)] }] }),
    JSON.stringify({ ...RUN, measures: [{ ...RUN.measures[0], against: "constructor" }] })]) {
    served.set(report, broken);
    await visit();
    same([await text("#nothing"), await lines(), await hidden("history")],
      ["The numbers could not be read. Try again later.", [], true], `the page with ${broken.slice(0, 60)}`);
  }
  // A history that is broken takes nothing else with it, and neither does a
  // catalogue that is not there.
  served.set(report, JSON.stringify(RUN));
  served.set(history, '[{"commit": 7}]');
  served.set("/accuracy/catalogue.json", null);
  await visit();
  same([(await lines()).map(([id, title]) => id === title), await hidden("history"), await hidden("missing")],
    [RUN.measures.map(() => true), true, true], "the page with no words");

  // And what is in the repository opens as it is.
  served.clear();
  await visit();
  await call("Emulation.clearDeviceMetricsOverride");
  await call("Emulation.setEmulatedMedia", { features: [] });
  await evaluate("localStorage.clear()");
};

/// A server of web/ and a Chrome that finds nothing but it.
const alone = async (picture) => {
  const root = new URL("../web/", import.meta.url).pathname;
  const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json" };
  const served = new Map();
  const server = createServer(async (request, response) => {
    const path = normalize(new URL(request.url, "http://x").pathname);
    try {
      const stand = served.get(path);
      if (stand === null) throw new Error("not there");
      const body = stand ?? await readFile(join(root, path.endsWith("/") ? `${path}index.html` : path));
      response.writeHead(200, { "content-type": types[extname(path)] ?? "text/html" });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  const chrome = goesToo(spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", "--no-sandbox", "--window-size=1280,800",
    "--remote-debugging-port=0", "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
    `--user-data-dir=${await mkdtemp(join(tmpdir(), "protobench-"))}`, "about:blank"]));
  const address = await new Promise((found, failed) => {
    let said = "";
    chrome.stderr.on("data", (chunk) => {
      said += chunk;
      const match = said.match(/DevTools listening on ws:\/\/([^/]+)/);
      if (match) found(match[1]);
    });
    chrome.on("exit", () => failed(new Error(`Chrome did not start: ${said}`)));
    setTimeout(() => failed(new Error(`Chrome took too long: ${said}`)), 60_000).unref();
  });
  const tab = await (await fetch(`http://${address}/json/new?about:blank`, { method: "PUT" })).json();
  const socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((open) => socket.addEventListener("open", open));
  const waiting = new Map();
  const errors = [];
  let last = 0;
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) waiting.get(message.id)?.(message.result ?? {});
    if (message.method === "Runtime.exceptionThrown") {
      errors.push(message.params.exceptionDetails.exception?.description ?? "exception");
    }
  });
  const call = (method, params = {}) => new Promise((done) => {
    waiting.set(++last, done);
    socket.send(JSON.stringify({ id: last, method, params }));
  });
  const evaluate = async (expression) => {
    const { result, exceptionDetails } = await call("Runtime.evaluate", { expression, awaitPromise: true });
    if (exceptionDetails) throw new Error(`${exceptionDetails.exception?.description}, in ${expression}`);
    return result?.value;
  };
  try {
    await call("Runtime.enable");
    await call("Page.enable");
    await accuracy({ call, evaluate, page: `http://127.0.0.1:${server.address().port}/`, picture, served });
    if (errors.length) throw new Error(errors.join("\n"));
    console.log("how accurate it is: all as it should be");
  } finally {
    chrome.kill();
    server.close();
  }
};

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  await alone(process.argv[2] ?? "web-test.png").catch((error) => {
    console.error(error);
    process.exitCode = 1;
  });
  // The tab's socket would hold it here.
  process.exit();
}
