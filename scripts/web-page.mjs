// A headless Chrome with the page of web/ in it, for the tests of
// scripts/web-tests/. GitHub is played here: what the page asks of it is
// answered here and never leaves, and any other place is refused and told.

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";

import { goesToo } from "./chrome.mjs";

const root = new URL("../web/", import.meta.url).pathname;
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm",
  ".css": "text/css", ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png" };
// A page of the same place with nothing in it, to set what a visit finds kept.
const EMPTY = "/empty-for-a-test.html";
// Whose bench it is, made up for this.
const account = { login: "ada", token: "made-up-for-this-test" };
const allowed = [
  { name: "Access-Control-Allow-Origin", value: "*" },
  { name: "Access-Control-Allow-Methods", value: "GET, POST, PUT, PATCH" },
  { name: "Access-Control-Allow-Headers", value: "authorization, accept, content-type, x-github-api-version" },
  { name: "Content-Type", value: "application/json" },
];
// The places that are played here. A build of the site knows where real
// reports go, and nothing a test does may get there.
const played = (host) => host === "github.com" || host.endsWith(".github.com")
  || host === "raw.githubusercontent.com" || host === "reports.example";
const unknown = () => ({ code: 401, body: { message: "Bad credentials" } });

export const wait = (milliseconds) => new Promise((later) => setTimeout(later, milliseconds));

/// A file of the repository, by its path there.
export const read = (path) => readFile(new URL(`../${path}`, import.meta.url), "utf8");

/// Whether a request has a header of this name.
export const carries = (request, name) => Object.keys(request.headers).some((key) => key.toLowerCase() === name);

/// Opens Chrome, and answers what a test is given. The pictures go beside
/// `picture`.
export const launch = async (picture) => {
  // What is answered in place of a file, by its path: `null` is not there.
  const served = new Map();
  const server = createServer(async (request, response) => {
    const path = normalize(new URL(request.url, "http://x").pathname);
    try {
      const stand = path === EMPTY ? "<title>empty</title>" : served.get(path);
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

  const chrome = goesToo(spawn(process.env.CHROME ?? "google-chrome", [
    "--headless=new", "--no-sandbox", "--enable-unsafe-swiftshader", "--use-angle=swiftshader",
    "--window-size=1280,800", "--remote-debugging-port=0",
    // No name but this machine is found, whatever the page asks for.
    "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
    `--user-data-dir=${await mkdtemp(join(tmpdir(), "protobench-"))}`, "about:blank",
  ]));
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
  const call = (method, params = {}) => new Promise((done) => {
    waiting.set(++last, done);
    socket.send(JSON.stringify({ id: last, method, params }));
  });
  const evaluate = async (expression) => {
    const { result, exceptionDetails } = await call("Runtime.evaluate", { expression, awaitPromise: true });
    if (exceptionDetails) {
      const why = exceptionDetails.exception?.description ?? exceptionDetails.text;
      throw new Error(`${why}, in ${expression.slice(0, 120)}`);
    }
    return result.value;
  };

  const web = {
    call, evaluate, page, picture, served, account,
    // What the page logged as an error.
    errors: [],
    // What it asked of GitHub, and what it asked leave for first.
    asked: [],
    leaves: [],
    // What it is answered: a function of the request, or a promise of it when it
    // is to wait. With none given, that GitHub does not know who asks.
    answer: unknown,
    // How many times it asked for a place that is not played here. Which one
    // it was is not told: it may be where real reports go.
    strays: 0,
  };
  socket.addEventListener("message", async ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) waiting.get(message.id)?.(message.result);
    if (message.method === "Fetch.requestPaused") {
      const { requestId, request } = message.params;
      if (!request.url.startsWith("http") || request.url.startsWith(page)) {
        call("Fetch.continueRequest", { requestId });
        return;
      }
      if (!played(new URL(request.url).hostname)) {
        web.strays++;
        call("Fetch.failRequest", { requestId, errorReason: "AccessDenied" });
        return;
      }
      // A browser asks leave first, for a request that carries a token or
      // anything else it does not send by itself.
      const leave = request.method === "OPTIONS";
      (leave ? web.leaves : web.asked).push(request);
      const { code, body } = leave ? { code: 204, body: "" } : await web.answer(request);
      call("Fetch.fulfillRequest", {
        requestId,
        responseCode: code,
        responseHeaders: allowed,
        body: Buffer.from(typeof body === "string" ? body : JSON.stringify(body)).toString("base64"),
      });
    }
    if (message.method === "Runtime.exceptionThrown") {
      web.errors.push(message.params.exceptionDetails.exception?.description ?? "exception");
    }
    if (message.method === "Runtime.consoleAPICalled" && message.params.type === "error") {
      web.errors.push(message.params.args.map((a) => a.value ?? a.description).join(" "));
    }
  });
  await call("Runtime.enable");
  await call("Page.enable");
  await call("Fetch.enable", { patterns: [{ urlPattern: "*" }] });

  /// Forgets what was asked and answered: for the next thing to be tested.
  web.forget = () => {
    web.asked.length = 0;
    web.leaves.length = 0;
    web.errors.length = 0;
    web.answer = unknown;
  };

  /// Runs this in every page that is opened from now on, before the page,
  /// until the test is over.
  const scripts = [];
  web.inEveryPage = async (source) =>
    scripts.push((await call("Page.addScriptToEvaluateOnNewDocument", { source })).identifier);

  /// Leaves nothing of a test for the next.
  web.clear = async () => {
    web.forget();
    served.clear();
    for (const identifier of scripts.splice(0)) {
      await call("Page.removeScriptToEvaluateOnNewDocument", { identifier });
    }
    await call("Emulation.clearDeviceMetricsOverride");
    await call("Emulation.setEmulatedMedia", { features: [] });
  };

  /// Asks the page until this is so. What throws, as in a page that is only
  /// beginning to be there, is not so yet.
  web.until = async (what, why, { tries = 60, every = 250, tell } = {}) => {
    for (let n = 0; !(await evaluate(what).catch(() => false)); n++) {
      if (n > tries) throw new Error(tell ? `${why}: ${await evaluate(tell)}` : why);
      await wait(every);
    }
  };

  /// Asks here until this is so, of what the page asked for or said.
  web.comes = async (is, why) => {
    for (const end = Date.now() + 20_000; !is(); await wait(100)) {
      if (Date.now() > end) throw new Error(why);
    }
  };

  /// Waits for the page to have drawn as many frames as these. A slow machine
  /// takes seconds for what others do at once, and a minute for many: what
  /// fails is a page that stops, and has no new frame for a good while.
  web.drawn = async (frames) => {
    await evaluate(`window.framesToGo = ${frames};
      requestAnimationFrame(function next() { if (--framesToGo > 0) requestAnimationFrame(next); })`);
    let [left, since] = [frames, Date.now()];
    while (left > 0) {
      await wait(100);
      const now = await evaluate("framesToGo").catch(() => left);
      // The first may be that of a page that is only beginning.
      const most = left === frames ? 60_000 : 15_000;
      if (now === left && Date.now() - since > most) {
        throw new Error(`the page draws nothing: ${left} of ${frames} frames to go`);
      }
      if (now !== left) [left, since] = [now, Date.now()];
    }
  };

  /// Waits for the bench of the page that is being opened.
  web.started = async () => {
    const isThere = `location.pathname === "/" && !!document.getElementById("bench") && !document.getElementById("note")`;
    for (let tries = 0; ; tries++) {
      await wait(250);
      if (await evaluate(isThere).catch(() => false)) break;
      if (web.errors.length || tries > 360) throw new Error("the bench did not start");
    }
    await web.drawn(5);
  };

  /// Opens the bench as a visit that finds only this kept from another: an
  /// account, which `null` leaves out, a project, and anything else by its
  /// key. `search` is the end of the address.
  web.open = async ({ account: whose = account, project, kept = {}, search = "" } = {}) => {
    const found = { ...kept };
    if (whose) found["protobench.account"] = JSON.stringify(whose);
    if (project) found["protobench.project"] = JSON.stringify(project);
    // The page that is there may be keeping something as it goes.
    await call("Page.navigate", { url: page.replace(/\/$/, EMPTY) });
    await web.until(`location.pathname === "${EMPTY}" && document.readyState === "complete"`, "the empty page did not open");
    await evaluate(`localStorage.clear();
      Object.entries(${JSON.stringify(found)}).forEach(([key, value]) => localStorage.setItem(key, value))`);
    await call("Page.navigate", { url: `${page}${search}` });
    await web.started();
  };

  /// The same visit again.
  web.reload = async () => {
    // The page that is there looks like the one that comes.
    await evaluate("window.isOld = true");
    await call("Page.reload");
    await web.until("!window.isOld", "the page did not open again");
    await web.started();
  };

  /// What the window shows, as a picture, or only this much of it.
  web.shoot = async (clip) =>
    (await call("Page.captureScreenshot", { format: "png", ...clip && { clip: { scale: 1, ...clip } } })).data;

  /// The same, or only this much of it, once it is done moving, which a
  /// bench that runs never is, nor a field with the caret in it.
  web.settled = async (clip) => {
    await web.drawn(5);
    let shot = await web.shoot(clip);
    for (let same = 0, tries = 0; same < 2; tries++) {
      if (tries > 40) throw new Error("what the window shows does not stand still");
      await web.drawn(5);
      const next = await web.shoot(clip);
      same = next === shot ? same + 1 : 0;
      shot = next;
    }
    return shot;
  };

  /// Keeps a picture beside the others, with this at the end of its name: the
  /// one given, or one of now.
  web.save = async (name, shot) => {
    const place = picture.replace(/(\.png)?$/, name ? `-${name}.png` : ".png");
    await writeFile(place, Buffer.from(shot ?? await web.shoot(), "base64"));
  };

  /// A click there, from the left and the top.
  web.click = async ([x, y]) => {
    const at = { x, y, button: "left", clickCount: 1 };
    await call("Input.dispatchMouseEvent", { type: "mouseMoved", ...at, button: "none" });
    await call("Input.dispatchMouseEvent", { type: "mousePressed", ...at });
    await call("Input.dispatchMouseEvent", { type: "mouseReleased", ...at });
  };

  /// A click on a button of the bars, by the name it has in the source,
  /// wherever it stands now: in the menu of what has no room, if it left.
  web.press = async (name) => {
    const told = async (name) => JSON.parse(await evaluate(`import("${page}pkg/protobench.js")
      .then((bench) => JSON.stringify([...bench.place_of_a_button("${name}")]))`));
    // The bars and a menu measure what is in them in their first frames, and
    // only then is each thing in its place: where it is twice in a row.
    const place = async (name) => {
      let at = await told(name);
      for (let tries = 0; tries < 20; tries++) {
        await web.drawn(3);
        const next = await told(name);
        if (`${next}` === `${at}`) return at;
        at = next;
      }
      throw new Error(`the button called ${name} does not stand still`);
    };
    let at = await place(name);
    if (!at.length) {
      const more = await place("more");
      if (more.length) {
        await web.click(more);
        await web.drawn(3);
        at = await place(name);
      }
    }
    if (!at.length) throw new Error(`there is no button called ${name}`);
    await web.click(at);
  };

  /// A key goes down and up, as in `web.type("i", "KeyI", 73)`. With `ctrl`
  /// held it writes nothing.
  web.type = async (key, code, windowsVirtualKeyCode, { ctrl = false } = {}) => {
    const pressed = { key, code, windowsVirtualKeyCode, modifiers: ctrl ? 2 : 0 };
    const writes = key.length === 1 && !ctrl;
    const down = writes ? { type: "keyDown", text: key } : { type: "rawKeyDown" };
    await call("Input.dispatchKeyEvent", { ...down, ...pressed });
    await call("Input.dispatchKeyEvent", { type: "keyUp", ...pressed });
  };

  web.close = () => {
    socket.close();
    chrome.removeAllListeners("exit");
    chrome.kill();
    server.close();
  };
  return web;
};
