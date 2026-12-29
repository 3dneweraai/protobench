// Opens web/ in a headless Chrome and fails unless the bench draws and runs,
// and unless the page talks to GitHub as GitHub expects. GitHub here is this
// script: what the page asks of it is answered here and never leaves.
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
// What the page asked of GitHub, and what it is told.
const asked = [];
const said = { code: 401, body: { message: "Bad credentials" } };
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
    // A browser asks leave first, for a request that carries a token.
    const leave = request.method === "OPTIONS";
    if (!leave) asked.push(request);
    call("Fetch.fulfillRequest", {
      requestId,
      responseCode: leave ? 204 : said.code,
      responseHeaders: allowed,
      body: Buffer.from(leave ? "" : JSON.stringify(said.body)).toString("base64"),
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
  await call("Fetch.enable", { patterns: [{ urlPattern: "*://*.github.com/*" }] });
  const started = async () => {
    for (let tries = 0; ; tries++) {
      await new Promise((later) => setTimeout(later, 1000));
      if (await evaluate("!document.getElementById('note')")) break;
      if (errors.length || tries > 90) throw new Error("the bench did not start");
    }
  };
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
  if (errors.length) throw new Error("the page logged errors");
  console.log(`the bench runs in the browser, and talks to GitHub: ${picture}`);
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
