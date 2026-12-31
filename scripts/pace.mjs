// Runs the `pace` example in a headless Chrome and prints what it says.
// Usage: node scripts/pace.mjs folder, with pace.js and pace_bg.wasm in it.

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";

import { goesToo } from "./chrome.mjs";

const folder = resolve(process.argv[2] ?? "target/pace");
const types = { ".js": "text/javascript", ".wasm": "application/wasm" };
const page = `<!doctype html><script type="module">
  import init from "./pace.js";
  init().catch((error) => console.error(String(error)));
</script>`;

// Kept apart from every other page, a page gets a clock of 5 µs and not of
// 100.
const alone = {
  "cross-origin-opener-policy": "same-origin",
  "cross-origin-embedder-policy": "require-corp",
};
const server = createServer(async (request, response) => {
  const name = new URL(request.url, "http://x").pathname.slice(1);
  if (name === "") {
    response.writeHead(200, { "content-type": "text/html", ...alone }).end(page);
  } else if (["pace.js", "pace_bg.wasm"].includes(name)) {
    const body = await readFile(join(folder, name));
    response.writeHead(200, { "content-type": types[extname(name)], ...alone }).end(body);
  } else {
    response.writeHead(404).end();
  }
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));

const profile = await mkdtemp(join(tmpdir(), "protobench-pace-"));
const chrome = goesToo(spawn(process.env.CHROME ?? "google-chrome", [
  "--headless=new", "--no-sandbox", "--remote-debugging-port=0",
  `--user-data-dir=${profile}`, "about:blank",
]));
let failed;
try {
  const address = await new Promise((found, lost) => {
    let text = "";
    chrome.stderr.on("data", (chunk) => {
      text += chunk;
      const match = text.match(/DevTools listening on (ws:\S+)/);
      if (match) found(match[1]);
    });
    chrome.on("exit", () => lost(new Error(`Chrome did not start: ${text}`)));
    chrome.on("error", lost);
  });
  const base = address.replace(/^ws/, "http").replace(/\/devtools.*/, "");
  const tab = await (await fetch(`${base}/json/new?about:blank`, { method: "PUT" })).json();
  const socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((open) => socket.addEventListener("open", open));
  const ended = new Promise((done, lost) => {
    socket.addEventListener("message", ({ data }) => {
      const { method, params } = JSON.parse(data);
      if (method === "Runtime.exceptionThrown") {
        lost(new Error(params.exceptionDetails.exception?.description ?? "exception"));
      }
      if (method !== "Runtime.consoleAPICalled") return;
      const line = params.args.map((a) => a.value ?? a.description).join(" ");
      if (params.type === "error") lost(new Error(line));
      else if (line === "done") done();
      else console.log(line);
    });
    setTimeout(() => lost(new Error("it took more than ten minutes")), 600_000).unref();
  });
  const call = (id, method, params = {}) => socket.send(JSON.stringify({ id, method, params }));
  call(1, "Runtime.enable");
  call(2, "Page.navigate", { url: `http://127.0.0.1:${server.address().port}/` });
  await ended;
  socket.close();
} catch (error) {
  failed = error;
}
chrome.removeAllListeners("exit");
const gone = new Promise((exit) => chrome.on("exit", exit));
chrome.kill();
await gone;
server.close();
await rm(profile, { recursive: true, force: true, maxRetries: 5 });
if (failed) {
  console.error(failed.message);
  process.exit(1);
}
