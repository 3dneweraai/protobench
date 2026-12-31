// What the browser tests of the pages stand on: a server with the files of
// `web/`, a headless Chrome, and a GitHub that is played here. Whatever a page
// asks of any other place is refused and counted, so no test ever talks to an
// outside service.

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";

import { goesToo } from "./chrome.mjs";

const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".wasm": "application/wasm",
  ".css": "text/css", ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png", ".webp": "image/webp" };

export const wait = (ms) => new Promise((later) => setTimeout(later, ms));

export const same = (got, wanted, what) => {
  const [one, other] = [JSON.stringify(got), JSON.stringify(wanted)];
  if (one !== other) throw new Error(`${what} is ${String(one).slice(0, 1500)}, not ${String(other).slice(0, 1500)}`);
};

/// Serves a folder. `stands` holds what is answered in place of a file, by
/// its path: text, or `null` for one that is not there.
export const serve = async (folder, stands = new Map(), headers = {}) => {
  const server = createServer(async (request, response) => {
    const path = normalize(new URL(request.url, "http://x").pathname);
    try {
      const stand = stands.get(path);
      if (stand === null) throw new Error("not there");
      const body = stand ?? await readFile(join(folder, path.endsWith("/") ? `${path}index.html` : path));
      response.writeHead(200, { "content-type": types[extname(path)] ?? types[".html"], ...headers });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  return { url: `http://127.0.0.1:${server.address().port}/`, close: () => server.close() };
};

/// A Chrome with one tab. `answer` plays every place outside this machine: it
/// is given a request and says `{ code, body, headers }`, `"offline"`, or
/// nothing, and then the request is a stray one.
export const browser = async (answer) => {
  const chrome = goesToo(spawn(process.env.CHROME ?? "google-chrome", [
    "--headless=new", "--no-sandbox", "--enable-unsafe-swiftshader", "--use-angle=swiftshader",
    "--window-size=1280,800", "--remote-debugging-port=0", "--hide-scrollbars", "--accept-lang=en-US",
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

  const it = { errors: [], asked: [], strays: [], dialogs: [] };
  const waiting = new Map();
  // Where the script of each frame runs, by the frame.
  const frames = new Map();
  let last = 0;
  it.call = (method, params = {}, sessionId = undefined) => new Promise((done, failed) => {
    waiting.set(++last, ({ result, error }) => (error ? failed(new Error(`${method}: ${error.message}`)) : done(result)));
    socket.send(JSON.stringify({ id: last, method, params, sessionId }));
  });
  const fulfill = (requestId, { code = 200, body = "", headers = {} }, sessionId) => it.call("Fetch.fulfillRequest", {
    requestId, responseCode: code,
    responseHeaders: Object.entries({ "access-control-allow-origin": "*", ...headers }).map(([name, value]) => ({ name, value })),
    body: Buffer.from(body).toString("base64"),
  }, sessionId);
  socket.addEventListener("message", async ({ data }) => {
    const { id, method, params, sessionId, ...rest } = JSON.parse(data);
    if (id) { waiting.get(id)?.(rest); waiting.delete(id); return; }
    if (method === "Fetch.requestPaused") {
      const { requestId, request } = params;
      const { protocol, hostname } = new URL(request.url);
      if (!protocol.startsWith("http") || hostname === "127.0.0.1") {
        it.call("Fetch.continueRequest", { requestId }, sessionId).catch(() => {});
        return;
      }
      it.asked.push(request);
      const told = await answer(request);
      if (!told) it.strays.push(request.url);
      const done = !told || told === "offline"
        ? it.call("Fetch.failRequest", { requestId, errorReason: "InternetDisconnected" }, sessionId)
        : fulfill(requestId, told, sessionId);
      // A page that was left does not hear the answer.
      done.catch(() => {});
    }
    if (method === "Runtime.executionContextCreated") {
      const { id: context, auxData } = params.context;
      if (auxData?.isDefault) frames.set(auxData.frameId, context);
    }
    if (method === "Page.javascriptDialogOpening") {
      it.dialogs.push(params.message);
      it.call("Page.handleJavaScriptDialog", { accept: true }, sessionId).catch(() => {});
    }
    if (method === "Runtime.exceptionThrown") {
      it.errors.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    }
    if (method === "Runtime.consoleAPICalled" && params.type === "error") {
      it.errors.push(params.args.map((one) => one.value ?? one.description).join(" "));
    }
    // What the page's own policy refused.
    if (method === "Log.entryAdded" && params.entry.source === "security") it.errors.push(params.entry.text);
  });
  for (const domain of ["Runtime", "Page", "Log"]) await it.call(`${domain}.enable`);
  await it.call("Fetch.enable", { patterns: [{ urlPattern: "*" }] });

  /// Runs in the page, or in a frame of it: the `inside`-th one whose address
  /// has that in it.
  it.evaluate = async (expression, inside = null, nth = 0) => {
    let contextId;
    if (inside) {
      const all = [];
      const look = ({ frame, childFrames = [] }) => { all.push(frame); childFrames.forEach(look); };
      look((await it.call("Page.getFrameTree")).frameTree);
      const found = all.slice(1).filter(({ url }) => url.includes(inside))[nth];
      contextId = found && frames.get(found.id);
      if (!contextId) throw new Error(`no frame of ${inside}`);
    }
    const { result, exceptionDetails } = await it.call("Runtime.evaluate",
      { expression, awaitPromise: true, returnByValue: true, contextId });
    if (exceptionDetails) throw new Error(`${expression.slice(0, 120)}: ${exceptionDetails.exception?.description}`);
    return result.value;
  };
  it.until = async (expression, why, seconds = 20, inside = null, nth = 0) => {
    for (const end = Date.now() + seconds * 1000; ;) {
      if (await it.evaluate(expression, inside, nth).catch(() => false)) return;
      if (Date.now() > end) throw new Error(`${why} (${expression})`);
      await wait(100);
    }
  };
  /// Waits for the page to have drawn as many frames as these. A slow machine
  /// takes seconds for what others do at once, so no test counts on a time.
  it.drawn = (frames) => it.evaluate(`new Promise((done) => {
    let left = ${frames};
    requestAnimationFrame(function next() { if (--left > 0) requestAnimationFrame(next); else done(true); });
  })`);
  /// `null` for the colors leaves each page and each frame with its own.
  it.size = (width, height, scheme = "dark") => Promise.all([
    it.call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false }),
    it.call("Emulation.setEmulatedMedia", { features: scheme ? [{ name: "prefers-color-scheme", value: scheme }] : [] }),
  ]);
  it.shoot = async (path, whole = true) => {
    const [width, height, all] = await it.evaluate(
      "[innerWidth, innerHeight, Math.ceil(document.documentElement.getBoundingClientRect().height)]");
    const shot = await it.call("Page.captureScreenshot", { format: "png", captureBeyondViewport: whole,
      clip: { x: 0, y: 0, width, height: whole ? Math.max(height, all) : height, scale: 1 } });
    await writeFile(path, Buffer.from(shot.data, "base64"));
  };
  it.close = () => { socket.close(); chrome.removeAllListeners("exit"); chrome.kill(); };
  return it;
};
