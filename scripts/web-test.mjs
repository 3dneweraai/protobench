// Opens web/ in a headless Chrome and fails unless the bench draws and runs,
// unless a buzzer is heard after a click and not before, unless the page
// talks to GitHub as GitHub expects, and unless a link opens a project for
// someone with no account, and unless the program goes to an Uno on a USB
// port. The Uno is `fake-uno.js`. GitHub here is this script: what the page asks
// of it is answered here and never leaves.
// Usage: node scripts/web-test.mjs picture.png

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";

const picture = process.argv[2] ?? "web-test.png";
const root = new URL("../web/", import.meta.url).pathname;
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };

const server = createServer(async (request, response) => {
  const path = normalize(new URL(request.url, "http://x").pathname);
  try {
    const body = await readFile(join(root, path === "/" ? "index.html" : path));
    response.writeHead(200, { "content-type": types[extname(path)] ?? "text/html" });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const page = `http://127.0.0.1:${server.address().port}/`;

const chrome = spawn(process.env.CHROME ?? "google-chrome", [
  "--headless=new", "--no-sandbox", "--enable-unsafe-swiftshader", "--use-angle=swiftshader",
  "--window-size=1280,800", "--remote-debugging-port=0",
  `--user-data-dir=${await mkdtemp(join(tmpdir(), "protobench-"))}`, "about:blank",
]);
const address = await new Promise((found, failed) => {
  let text = "";
  chrome.stderr.on("data", (chunk) => {
    text += chunk;
    const match = text.match(/DevTools listening on (ws:\S+)/);
    if (match) found(match[1]);
  });
  chrome.on("exit", () => failed(new Error(`Chrome did not start: ${text}`)));
  setTimeout(() => failed(new Error(`Chrome took too long: ${text}`)), 60_000).unref();
});

const base = address.replace(/^ws/, "http").replace(/\/devtools.*/, "");
const tab = await (await fetch(`${base}/json/new?about:blank`, { method: "PUT" })).json();
const socket = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((open) => socket.addEventListener("open", open));
let last = 0;
const waiting = new Map();
const errors = [];
// What the page asked of GitHub, what it asked leave for first, and what it
// is told.
const asked = [];
const leaves = [];
let said = () => ({ code: 401, body: { message: "Bad credentials" } });
const allowed = [
  { name: "Access-Control-Allow-Origin", value: "*" },
  { name: "Access-Control-Allow-Methods", value: "GET, POST, PUT, PATCH" },
  { name: "Access-Control-Allow-Headers", value: "authorization, accept, content-type, x-github-api-version" },
  { name: "Content-Type", value: "application/json" },
];
socket.addEventListener("message", ({ data }) => {
  const message = JSON.parse(data);
  if (message.id) waiting.get(message.id)?.(message.result);
  if (message.method === "Fetch.requestPaused") {
    const { requestId, request } = message.params;
    // A browser asks leave first, for a request that carries a token or
    // anything else it does not send by itself.
    const leave = request.method === "OPTIONS";
    (leave ? leaves : asked).push(request);
    const { code, body } = leave ? { code: 204, body: "" } : said(request);
    call("Fetch.fulfillRequest", {
      requestId,
      responseCode: code,
      responseHeaders: allowed,
      body: Buffer.from(typeof body === "string" ? body : JSON.stringify(body)).toString("base64"),
    });
  }
  if (message.method === "Runtime.exceptionThrown") {
    errors.push(message.params.exceptionDetails.exception?.description ?? "exception");
  }
  if (message.method === "Runtime.consoleAPICalled" && message.params.type === "error") {
    errors.push(message.params.args.map((a) => a.value ?? a.description).join(" "));
  }
});
const call = (method, params = {}) => new Promise((done) => {
  waiting.set(++last, done);
  socket.send(JSON.stringify({ id: last, method, params }));
});
const evaluate = async (expression) =>
  (await call("Runtime.evaluate", { expression, awaitPromise: true })).result.value;

let failed;
try {
  await call("Runtime.enable");
  await call("Page.enable");
  await call("Fetch.enable", {
    patterns: [{ urlPattern: "*://*.github.com/*" }, { urlPattern: "*://raw.githubusercontent.com/*" }],
  });
  // Takes note of the sound the page asks the browser for: each note an
  // oscillator is given, and how loud each is to be.
  await call("Page.addScriptToEvaluateOnNewDocument", { source: `
    window.sound = { contexts: [], notes: [], loud: [] };
    window.AudioContext = class extends window.AudioContext {
      constructor(...given) { super(...given); window.sound.contexts.push(this); }
    };
    for (const [name, kept] of [["setValueAtTime", "notes"], ["setTargetAtTime", "loud"]]) {
      const real = AudioParam.prototype[name];
      AudioParam.prototype[name] = function (value, ...rest) {
        window.sound[kept].push(value);
        return real.call(this, value, ...rest);
      };
    }
  ` });
  const started = async () => {
    for (let tries = 0; ; tries++) {
      await new Promise((later) => setTimeout(later, 1000));
      if (await evaluate("!document.getElementById('note')")) break;
      if (errors.length || tries > 90) throw new Error("the bench did not start");
    }
  };
  const uno = await readFile(new URL("fake-uno.js", import.meta.url), "utf8");
  await call("Page.addScriptToEvaluateOnNewDocument", { source: uno });
  await call("Page.navigate", { url: page });
  await started();
  // Nobody is connected: the bench is behind glass, and GitHub is not asked
  // for anything.
  const shoot = async () => (await call("Page.captureScreenshot", { format: "png" })).data;
  await writeFile(picture.replace(/(\.png)?$/, "-gate.png"), Buffer.from(await shoot(), "base64"));
  if (asked.length) throw new Error(`GitHub was asked for ${asked[0].url} with no account`);

  // With an account, made up for this, the bench is there to be used.
  const account = { login: "ada", token: "made-up-for-this-test" };
  const keep = (key, value) =>
    evaluate(`localStorage.setItem(${JSON.stringify(key)}, ${JSON.stringify(JSON.stringify(value))})`);
  await keep("protobench.account", account);
  await call("Page.reload");
  await started();
  // Two pictures half a blink apart: something has to have changed.
  const pictures = new Set();
  for (let n = 0; n < 6; n++) {
    await new Promise((later) => setTimeout(later, 700));
    const data = await shoot();
    pictures.add(data);
    await writeFile(picture, Buffer.from(data, "base64"));
  }
  if (pictures.size < 2) throw new Error("the picture never changes");
  // An example as it comes is nobody's to publish.
  if (asked.length) throw new Error(`GitHub was asked for ${asked[0].url} with nothing built`);

  const press = async (fromRight, y) => {
    const at = { x: (await evaluate("innerWidth")) - fromRight, y, button: "left", clickCount: 1 };
    await call("Input.dispatchMouseEvent", { type: "mouseMoved", ...at, button: "none" });
    await call("Input.dispatchMouseEvent", { type: "mousePressed", ...at });
    await call("Input.dispatchMouseEvent", { type: "mouseReleased", ...at });
  };
  const type = async (key, code, windowsVirtualKeyCode) => {
    const text = key.length === 1 ? { text: key } : {};
    const pressed = { key, code, windowsVirtualKeyCode, ...text };
    await call("Input.dispatchKeyEvent", { type: "keyDown", ...pressed });
    await call("Input.dispatchKeyEvent", { type: "keyUp", ...pressed });
  };

  // The program goes to a real board: the browser is asked for the port only
  // when the button is clicked, and what is sent is what arrives. Where the
  // buttons are is what a test in crates/app/src/board.rs holds them to.
  const until = async (what, why) => {
    for (let tries = 0; !(await evaluate(what)); tries++) {
      if (tries > 60) throw new Error(`${why}: ${await evaluate("JSON.stringify({ ...uno, flash: 0, out: 0 })")}`);
      await new Promise((later) => setTimeout(later, 250));
    }
  };
  const save = async (name) =>
    writeFile(picture.replace(/(\.png)?$/, `-${name}.png`), Buffer.from(await shoot(), "base64"));
  const clickAt = async ([x, y]) => press((await evaluate("innerWidth")) - x, y);
  const places = { board: [858, 33], choose: [990, 270], send: [990, 250] };
  await clickAt(places.board);
  await new Promise((later) => setTimeout(later, 1500));
  await save("board");
  if (await evaluate("uno.asked.length + uno.opened")) throw new Error("a port was asked for before a click");
  await clickAt(places.choose);
  await until("uno.asked.length === 1", "the browser was not asked for a port");
  await new Promise((later) => setTimeout(later, 2000));
  await save("board-chosen");
  if (await evaluate("uno.opened")) throw new Error("the port was opened before anything was to be sent");
  await clickAt(places.send);
  await until("uno.opened === 1 && !uno.isOpen", "nothing was sent, or the port was kept");
  await new Promise((later) => setTimeout(later, 1000));
  await save("board-sent");
  const crossing = await readFile(new URL("../examples/crossing/crossing.hex", import.meta.url), "utf8");
  const code = crossing.split(/\r?\n/).filter((line) => /^:.{6}00/.test(line)).flatMap((line) => {
    const at = parseInt(line.slice(3, 7), 16);
    return [...Buffer.from(line.slice(9, -2), "hex")].map((byte, n) => [at + n, byte]);
  });
  const flash = await evaluate("[...uno.flash].join()").then((text) => text.split(",").map(Number));
  if (!code.length || code.some(([at, byte]) => flash[at] !== byte)) {
    throw new Error("the board does not have the program that was sent to it");
  }
  if (!(await evaluate("uno.isRunning && uno.baud === 115200"))) throw new Error("the program was not started");
  // The panel goes with a click anywhere else.
  await type("Escape", "Escape", 27);

  // The chip can be looked into: with the bench paused the picture stands
  // still, and one instruction more changes what is shown of it.
  const settled = async () => {
    await new Promise((later) => setTimeout(later, 1500));
    return shoot();
  };
  await type("i", "KeyI", 73);
  await type(" ", "Space", 32);
  // The hand is over the button before the first picture, as after it.
  await press(146, 129);
  const still = await settled();
  if ((await settled()) !== still) throw new Error("a paused bench does not stand still");
  await press(146, 129);
  const stepped = await settled();
  await writeFile(picture.replace(/(\.png)?$/, "-inside.png"), Buffer.from(stepped, "base64"));
  if (stepped === still) throw new Error("an instruction more changed nothing that is shown");

  // Ctrl+K is the palette's, and not the browser's.
  await evaluate(`addEventListener("keydown", (event) => { window.taken = event.defaultPrevented; }, true)`);
  const k = { key: "k", code: "KeyK", windowsVirtualKeyCode: 75, modifiers: 2 };
  await call("Input.dispatchKeyEvent", { type: "rawKeyDown", ...k });
  await call("Input.dispatchKeyEvent", { type: "keyUp", ...k });
  if (!(await evaluate("window.taken"))) throw new Error("the browser keeps Ctrl+K for itself");
  const palette = await settled();
  await writeFile(picture.replace(/(\.png)?$/, "-palette.png"), Buffer.from(palette, "base64"));
  if (palette === stepped) throw new Error("Ctrl+K opened nothing");
  const escape = { key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 };
  await call("Input.dispatchKeyEvent", { type: "rawKeyDown", ...escape });
  await call("Input.dispatchKeyEvent", { type: "keyUp", ...escape });

  // A program built elsewhere, let go over the page, becomes the program of
  // the project, the crossing here, and is still it on the next visit: a
  // page that came back to the program of the example would have forgotten
  // what it kept.
  const hex = new URL("../examples/blink/blink.hex", import.meta.url).pathname;
  const data = { items: [], files: [hex], dragOperationsMask: 1 };
  for (const type of ["dragEnter", "dragOver", "drop"]) {
    await call("Input.dispatchDragEvent", { type, x: 640, y: 400, data });
  }
  const program = "JSON.parse(localStorage.getItem('protobench.program') ?? '{}')";
  const taken = `${program}.firmware === 'crossing.hex' && ${program}.hex?.startsWith(':')`;
  for (let tries = 0; !(await evaluate(taken)); tries++) {
    if (tries > 20) throw new Error("the program dropped on the page was not taken");
    await new Promise((later) => setTimeout(later, 500));
  }
  const dropped = await evaluate(`${program}.hex`);
  await call("Page.reload");
  await started();
  await new Promise((later) => setTimeout(later, 1500));
  if ((await evaluate(`${program}.hex`)) !== dropped) {
    throw new Error("the program dropped on the page was not kept between visits");
  }
  await evaluate("localStorage.removeItem('protobench.program')");

  // A buzzer plays a tune. A page starts muted, as browsers want: nothing is
  // asked of the browser's sound until the loudspeaker at the top is clicked.
  const melody = new URL("../examples/melody/melody.json", import.meta.url);
  await keep("protobench.project", JSON.parse(await readFile(melody, "utf8")));
  await call("Page.reload");
  await started();
  await new Promise((later) => setTimeout(later, 1500));
  if (await evaluate("sound.contexts.length")) throw new Error("the page sounds before a click");
  const click = () => press(216, 33);
  await click();
  // The tune is of these five notes, in hertz, a little under their names:
  // a beat of the chip is not quite a millionth of a second.
  const tune = [261.6, 293.7, 329.6, 349.2, 392.0];
  const heard = `sound.contexts.length === 1 && sound.contexts[0].state === "running"
    && sound.loud.some((loud) => loud > 0)
    && sound.notes.some((note) => ${JSON.stringify(tune)}.some((one) => Math.abs(note - one) < 1))`;
  for (let tries = 0; !(await evaluate(heard)); tries++) {
    if (tries > 20) throw new Error(`no tune after a click: ${await evaluate("JSON.stringify(sound)")}`);
    await new Promise((later) => setTimeout(later, 500));
  }
  if (await evaluate(`sound.notes.some((note) => !${JSON.stringify(tune)}.some((one) => Math.abs(note - one) < 1))`)) {
    throw new Error(`a note that is not of the tune: ${await evaluate("JSON.stringify(sound.notes)")}`);
  }
  // A page that is not seen draws nothing: its last note does not go on.
  const seen = async (is, state) => {
    await evaluate(`Object.defineProperty(document, "hidden", { configurable: true, get: () => ${!is} });
      document.dispatchEvent(new Event("visibilitychange"))`);
    for (let tries = 0; (await evaluate("sound.contexts[0].state")) !== state; tries++) {
      if (tries > 10) throw new Error(`the sound of a page ${is ? "seen again" : "not seen"} is not ${state}`);
      await new Promise((later) => setTimeout(later, 200));
    }
  };
  await seen(false, "suspended");
  await seen(true, "running");
  // Clicked again, it is quiet again.
  await click();
  await new Promise((later) => setTimeout(later, 500));
  await evaluate("sound.loud.length = 0");
  await new Promise((later) => setTimeout(later, 1500));
  if (await evaluate("sound.loud.length === 0 || sound.loud.some((loud) => loud > 0)")) {
    throw new Error(`muted, it still sounds: ${await evaluate("JSON.stringify(sound.loud)")}`);
  }
  if (asked.length) throw new Error(`GitHub was asked for ${asked[0].url} too soon`);

  // A project that is the person's own: the blink with another resistor.
  // Some twenty seconds after it stops changing, it goes by itself.
  const blink = new URL("../examples/blink/blink.json", import.meta.url);
  const project = JSON.parse(await readFile(blink, "utf8"));
  project.parts[0].ohms = 330;
  await keep("protobench.project", project);
  await call("Page.reload");
  await started();
  for (let tries = 0; !asked.length; tries++) {
    if (tries > 60) throw new Error("the project was not sent to GitHub");
    await new Promise((later) => setTimeout(later, 1000));
  }
  const [{ url, method, headers }] = asked;
  const header = (name) =>
    Object.entries(headers).find(([key]) => key.toLowerCase() === name)?.[1];
  const sent = [method, url, header("authorization"), header("accept"), header("x-github-api-version")];
  const expected = [
    "GET", "https://api.github.com/repos/ada/blink-with-a-button",
    `Bearer ${account.token}`, "application/vnd.github+json", "2022-11-28",
  ];
  if (JSON.stringify(sent) !== JSON.stringify(expected)) {
    throw new Error(`GitHub was asked ${JSON.stringify(sent)}, not ${JSON.stringify(expected)}`);
  }
  // GitHub said it does not know the token: the page heard it, and forgot
  // the account.
  for (let tries = 0; ; tries++) {
    if (await evaluate("localStorage.getItem('protobench.account') === null")) break;
    if (tries > 20) throw new Error("the page did not hear what GitHub said");
    await new Promise((later) => setTimeout(later, 500));
  }

  // A link opens a project for whoever has it, with nobody connected. The
  // API has answered this address enough for now, as it does a whole
  // classroom behind one: the files come from where GitHub serves them as
  // they are, which answers a page only if no leave is asked for.
  const example = (name) => readFile(new URL(`../examples/crossing/${name}`, import.meta.url), "utf8");
  const shared = { ...JSON.parse(await example("crossing.json")), name: "Crossing of Grace" };
  const files = { "project.json": JSON.stringify(shared), "crossing.hex": await example("crossing.hex") };
  const raw = "https://raw.githubusercontent.com/";
  said = ({ url }) => {
    if (!url.startsWith(raw)) return { code: 403, body: { message: "API rate limit exceeded for 203.0.113.7." } };
    const file = url.slice(raw.length).match(/^grace\/crossing\/HEAD\/(.+)$/)?.[1];
    return file in files ? { code: 200, body: files[file] } : { code: 404, body: "404: Not Found" };
  };
  const kept = await evaluate("localStorage.getItem('protobench.project')");
  asked.length = 0;
  leaves.length = 0;
  await call("Page.navigate", { url: `${page}?open=grace/crossing` });
  await started();
  for (let tries = 0; ; tries++) {
    if ((await evaluate("document.title")).startsWith("Crossing of Grace")) break;
    if (tries > 40) throw new Error(`the link did not open its project: ${asked.map((a) => a.url)}`);
    await new Promise((later) => setTimeout(later, 500));
  }
  await writeFile(picture.replace(/(\.png)?$/, "-link.png"), Buffer.from(await shoot(), "base64"));
  const got = asked.slice(0, 3).map((a) => a.url);
  const wanted = [
    "https://api.github.com/repos/grace/crossing/contents/project.json",
    `${raw}grace/crossing/HEAD/project.json`,
    `${raw}grace/crossing/HEAD/crossing.hex`,
  ];
  if (JSON.stringify(got) !== JSON.stringify(wanted)) {
    throw new Error(`GitHub was asked ${JSON.stringify(got)}, not ${JSON.stringify(wanted)}`);
  }
  const carries = (request, name) => Object.keys(request.headers).some((key) => key.toLowerCase() === name);
  if (asked.some((request) => carries(request, "authorization"))) {
    throw new Error("a link was opened with something signed");
  }
  const plain = asked.filter((request) => request.url.startsWith(raw));
  if (plain.some((request) => carries(request, "x-github-api-version")) || leaves.some((l) => l.url.startsWith(raw))) {
    throw new Error("a file was asked for in a way its host does not answer a page");
  }
  // The address still names the project, to be copied and sent on, and what
  // the page kept from last time is still what it keeps.
  if ((await evaluate("location.search")) !== "?open=grace/crossing") {
    throw new Error("the address no longer names the project it shows");
  }
  if ((await evaluate("localStorage.getItem('protobench.project')")) !== kept) {
    throw new Error("a project that was only looked at was kept in place of the person's own");
  }

  // A link that names no repository asks GitHub for nothing. And the page
  // speaks the language picked on the bench, not the one of the browser.
  const other = (await evaluate("document.documentElement.lang")) === "pt" ? "en" : "pt";
  await evaluate(`localStorage.setItem("protobench.language", "${other}")`);
  asked.length = 0;
  await call("Page.navigate", { url: `${page}?open=grace/../crossing` });
  await started();
  if ((await evaluate("document.documentElement.lang")) !== other) {
    throw new Error("the page does not speak the language that was picked");
  }
  await new Promise((later) => setTimeout(later, 3000));
  await writeFile(picture.replace(/(\.png)?$/, "-no-link.png"), Buffer.from(await shoot(), "base64"));
  if (asked.length) throw new Error(`GitHub was asked for ${asked[0].url} by a link that names nothing`);

  if (errors.length) throw new Error("the page logged errors");
  console.log(`the bench runs in the browser, is heard, talks to GitHub, and opens a link: ${picture}`);
} catch (error) {
  failed = error;
}
for (const error of errors) console.error(error);
socket.close();
chrome.removeAllListeners("exit");
chrome.kill();
server.close();
if (failed) {
  console.error(failed.message);
  process.exit(1);
}
process.exit(0);
