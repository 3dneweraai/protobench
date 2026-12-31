// Opens web/ in a headless Chrome and fails unless the bench draws and runs,
// unless a buzzer is heard after a click and not before, unless the page
// talks to GitHub as GitHub expects, and unless a link opens a project for
// someone with no account, and unless the program goes to an Uno on a USB
// port. The Uno is `fake-uno.js`. It breaks the bench on purpose, too, and
// fails unless the page asks what is done with the report, and unless nothing
// goes before a person says so. GitHub here is this script: what the page asks
// of it is answered here and never leaves. The page where parts are bought is
// tested first, by scripts/shop-test.mjs; with --shop, only that, which needs
// nothing built.
// Usage: node scripts/web-test.mjs picture.png [--shop]

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";

import { shop } from "./shop-test.mjs";

const picture = process.argv[2] ?? "web-test.png";
const root = new URL("../web/", import.meta.url).pathname;
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm",
  ".css": "text/css", ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png" };
// What is answered in place of a file, by its path: `null` is not there.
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
const page = `http://127.0.0.1:${server.address().port}/`;

const chrome = spawn(process.env.CHROME ?? "google-chrome", [
  "--headless=new", "--no-sandbox", "--enable-unsafe-swiftshader", "--use-angle=swiftshader",
  "--window-size=1280,800", "--remote-debugging-port=0",
  // No name but this machine is found, whatever the page asks for.
  "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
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
// The places that are played here, and how many times the page asked for any
// other. A build of the site knows where real reports go, and nothing it does
// here may get there. Which place it was is not told: it may be that one.
const played = (host) => host === "github.com" || host.endsWith(".github.com")
  || host === "raw.githubusercontent.com" || host === "reports.example";
let strays = 0;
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
    if (!request.url.startsWith("http") || request.url.startsWith(page)) {
      call("Fetch.continueRequest", { requestId });
      return;
    }
    if (!played(new URL(request.url).hostname)) {
      strays++;
      call("Fetch.failRequest", { requestId, errorReason: "AccessDenied" });
      return;
    }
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

let failed = null;
try {
  await call("Runtime.enable");
  await call("Page.enable");
  await call("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  await shop({ call, evaluate, page, picture, served });
  if (errors.length) throw new Error("the shop logged errors");
  if (process.argv.includes("--shop")) throw null;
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
  // A button of the bars, by its name in the source, wherever it stands now:
  // in the menu of what has no room, when it is not on its bar.
  const place = async (name) => evaluate(`import("${page}pkg/protobench.js")
    .then((bench) => JSON.stringify([...bench.place_of_a_button("${name}")]))`).then(JSON.parse);
  const pressButton = async (name) => {
    let at = await place(name);
    if (!at.length) {
      await clickAt(await place("more"));
      // Drawing takes as long as it takes: the menu is there to be pressed
      // once it was drawn twice in the same place.
      for (let tries = 0, before = ""; tries < 20 && (!at.length || `${at}` !== before); tries++) {
        before = `${at}`;
        await new Promise((later) => setTimeout(later, 500));
        await shoot();
        at = await place(name);
      }
    }
    if (!at.length) throw new Error(`there is no button ${name}`);
    await clickAt(at);
  };
  const places = { choose: [1124, 296], send: [1124, 253] };
  await pressButton("board");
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
  // Opened, it asks GitHub for the projects of the person, who has none.
  const refused = said;
  said = () => ({ code: 200, body: { total_count: 0, items: [] } });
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
  const own = "https://api.github.com/search/repositories?q=topic%3Aprotobench%20user%3Aada&";
  if (asked.length !== 1 || !asked[0].url.startsWith(own)) {
    throw new Error(`the palette asked GitHub for ${JSON.stringify(asked.map((a) => a.url))}`);
  }
  asked.length = 0;
  leaves.length = 0;
  said = refused;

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
  const click = () => pressButton("sound");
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
  // Until GitHub has it, the page keeps the versions of it itself.
  const versions = `Object.keys(localStorage)
    .filter((key) => key.startsWith("protobench.history."))
    .flatMap((key) => JSON.parse(localStorage.getItem(key)).texts)
    .some((text) => text.startsWith("{") && JSON.parse(text).parts?.[0]?.ohms === 330)`;
  for (let tries = 0; !(await evaluate(versions)); tries++) {
    if (tries > 20) throw new Error("the page kept no version of the project");
    await new Promise((later) => setTimeout(later, 500));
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

  // The bench breaks: the page says so and shows the report, which has the
  // calls it was in and nothing that says where the page is or whose. A
  // build with nowhere to send it does not offer to.
  await evaluate(`{
    const real = window.protobenchStopped;
    window.protobenchStopped = (given) => { window.given = given; real(given); };
  }`);
  await evaluate(`import("${page}pkg/protobench.js").then((bench) => {
    try { bench.break_for_a_test(); } catch {}
  })`);
  const seen_there = (what) => evaluate(`document.querySelector("#stopped ${what}")?.textContent`);
  const given = JSON.parse((await evaluate("window.given")) ?? "null");
  if (!given) throw new Error("the page did not hear that the bench broke");
  const letter = await seen_there("pre");
  for (const there of ["broken on purpose, for a test", "break_for_a_test", '"environment": "web"']) {
    if (!letter?.includes(there)) throw new Error(`${there} is not in the report: ${letter}`);
  }
  for (const secret of ["127.0.0.1", "wasm://", account.token]) {
    if (letter.includes(secret)) throw new Error(`${secret} is in the report: ${letter}`);
  }
  // In a build of the site there is a real place to send it, and nobody has
  // said yes.
  await new Promise((later) => setTimeout(later, 1500));
  if (strays || asked.length) throw new Error("the page asked for something when it broke, before the person said so");
  if (!!given.post !== !!process.env.SENDS_REPORTS) throw new Error("whether this build sends reports is not what was asked of it");
  if (!given.post && (await seen_there(".main"))) throw new Error("a build with nowhere to send it offers to send it");
  const photograph = async (name) => {
    for (const [scheme, width, height] of [["dark", 1280, 800], ["light", 390, 760]]) {
      const features = [{ name: "prefers-color-scheme", value: scheme }];
      await call("Emulation.setEmulatedMedia", { features });
      await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
      await new Promise((later) => setTimeout(later, 300));
      const place = picture.replace(/(\.png)?$/, `-${name}-${scheme}.png`);
      await writeFile(place, Buffer.from(await shoot(), "base64"));
    }
    await call("Emulation.clearDeviceMetricsOverride");
  };
  await photograph("stopped");

  // The same from a build that sends, to a place made up for this. Nothing
  // goes until Send, and what goes is what was shown.
  const post = { url: "https://reports.example/api/7/envelope/?k=1", alone: "the report", whole: "all" };
  const breaks = async (more) => {
    errors.length = 0;
    await call("Page.reload");
    await started();
    asked.length = 0;
    leaves.length = 0;
    said = () => ({ code: 200, body: {} });
    const again = JSON.stringify(JSON.stringify({ ...given, post, ...more }));
    await evaluate(`window.protobenchStopped(${again})`);
    await new Promise((later) => setTimeout(later, 1500));
  };
  const reports = () => asked.filter((one) => one.url.startsWith("https://reports.example/"));
  const click_on = async (what) => {
    await evaluate(`document.querySelector("#stopped ${what}").click()`);
    await new Promise((later) => setTimeout(later, 1000));
  };
  await breaks({});
  await click_on("summary");
  await click_on("input");
  if ((await seen_there("pre")) !== given.whole) throw new Error("what goes with the project is not shown");
  await photograph("asks");
  await click_on("input");
  if (reports().length) throw new Error("a report went before the person said so");
  await click_on(".main");
  const [one, ...more] = reports();
  if (more.length || one?.method !== "POST" || one.url !== post.url || one.postData !== post.alone) {
    throw new Error(`what was sent is not what was shown: ${JSON.stringify(reports())}`);
  }
  if (carries(one, "referer") || carries(one, "cookie") || carries(one, "authorization")) {
    throw new Error("a report says where it comes from");
  }
  if (leaves.some((leave) => leave.url === post.url)) throw new Error("a report asked leave first");
  if ((await seen_there("[role=status]")) !== given.words.sent) throw new Error("the page does not say it was sent");
  // Told before to send them without asking, it does, and not the project.
  await breaks({ always: true });
  if (reports().length !== 1 || reports()[0].postData !== post.alone) {
    throw new Error(`a report that was to go by itself did not: ${JSON.stringify(reports())}`);
  }
  if (strays) throw new Error("the page asked for something from a place that is not played here");
  errors.length = 0;
  console.log(`the bench runs in the browser, is heard, talks to GitHub, opens a link, and asks when it breaks: ${picture}`);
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
