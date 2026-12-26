// Opens web/ in a headless Chrome and fails unless the bench draws and runs.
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
socket.addEventListener("message", ({ data }) => {
  const message = JSON.parse(data);
  if (message.id) waiting.get(message.id)?.(message.result);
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
  await call("Page.navigate", { url: page });
  for (let tries = 0; ; tries++) {
    await new Promise((later) => setTimeout(later, 1000));
    if (await evaluate("!document.getElementById('note')")) break;
    if (errors.length || tries > 90) throw new Error("the bench did not start");
  }
  // Two pictures half a blink apart: something has to have changed.
  const shoot = async () => (await call("Page.captureScreenshot", { format: "png" })).data;
  const pictures = new Set();
  for (let n = 0; n < 6; n++) {
    await new Promise((later) => setTimeout(later, 700));
    const data = await shoot();
    pictures.add(data);
    await writeFile(picture, Buffer.from(data, "base64"));
  }
  if (pictures.size < 2) throw new Error("the picture never changes");
  if (errors.length) throw new Error("the page logged errors");
  console.log(`the bench runs in the browser: ${picture}`);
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
