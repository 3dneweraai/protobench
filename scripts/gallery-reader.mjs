// Reads the `project.json` of a stranger for `scripts/gallery.mjs`, away from
// it, so that one that takes too long can be put away: with `crates/page`, the
// WebAssembly the page of a project reads it with.

import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { parentPort, workerData } from "node:worker_threads";

// The script is made for a browser: here it is given its WebAssembly.
const script = await readFile(join(workerData, "page.js"), "base64");
const { initSync, sheet } = await import(`data:text/javascript;base64,${script}`);
initSync({ module: await readFile(join(workerData, "page_bg.wasm")) });
parentPort.on("message", (text) => parentPort.postMessage(sheet(text)));
parentPort.postMessage("ready");
