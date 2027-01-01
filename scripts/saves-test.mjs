// Opens the bench of `web/` in a headless Chrome and saves its project from
// it, as a person does: the schematic as an SVG and as a PNG, the project for
// KiCad, and the circuit board. Fails unless each file comes down whole, by its name.
// Usage: node scripts/saves-test.mjs pictures-begin-with-this
// `WEB` is the folder of another build of the page, to try it on that one.

import { execFileSync } from "node:child_process";
import { mkdtemp, readFile, readdir, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { browser, same, serve, wait } from "./browser.mjs";

const picture = process.argv[2] ?? "web-test-saves";
const root = new URL("../", import.meta.url);
const project = await readFile(new URL("examples/dimmer/dimmer.json", root), "utf8");
const place = await mkdtemp(join(tmpdir(), "protobench-saved-"));

const server = await serve(process.env.WEB ?? new URL("web/", root).pathname);
// The palette asks GitHub for the projects of the person, who has none.
const page = await browser(({ url, method }) => {
  if (new URL(url).hostname !== "api.github.com") return null;
  const headers = { "access-control-allow-headers": "authorization, accept, content-type, x-github-api-version",
    "content-type": "application/json" };
  if (method === "OPTIONS") return { code: 204, headers };
  if (url.includes("/search/")) return { body: JSON.stringify({ total_count: 0, items: [] }), headers };
  return { code: 404, body: JSON.stringify({ message: "Not Found" }), headers };
});

const press = async (key, code, windowsVirtualKeyCode, modifiers = 0) => {
  const it = { key, code, windowsVirtualKeyCode, modifiers };
  await page.call("Input.dispatchKeyEvent", { type: "rawKeyDown", ...it });
  await page.call("Input.dispatchKeyEvent", { type: "keyUp", ...it });
};

/// Asks the palette for something, and waits for the file that comes of it.
const saves = async (words, name) => {
  await press("k", "KeyK", 75, 2);
  await page.drawn(5);
  await page.call("Input.insertText", { text: words });
  await page.drawn(5);
  await page.shoot(`${picture}-${name.split(".").pop()}.png`);
  await press("Enter", "Enter", 13);
  // Chrome holds the name with an empty file until all of it is there.
  const isThere = async () => (await readdir(place)).includes(name) && (await stat(join(place, name))).size > 0;
  for (let tries = 0; !(await isThere()); tries++) {
    if (tries > 120) throw new Error(`${name} did not come: there is ${JSON.stringify(await readdir(place))}`);
    await wait(250);
  }
  return readFile(join(place, name));
};

let failed = null;
try {
  await page.call("Page.setDownloadBehavior", { behavior: "allow", downloadPath: place });
  await page.size(1280, 800);
  await page.call("Page.navigate", { url: server.url });
  const kept = { account: JSON.stringify({ login: "ada", token: "made-up-for-this-test" }), project, language: "en" };
  for (const [key, value] of Object.entries(kept)) {
    await page.evaluate(`localStorage.setItem("protobench.${key}", ${JSON.stringify(value)})`);
  }
  await page.evaluate("window.isOld = true");
  await page.call("Page.reload");
  await page.until("!window.isOld && document.getElementById('bench') && !document.getElementById('note')", "the bench did not start", 90);
  await page.drawn(5);

  const svg = (await saves("save the schematic as svg", "dimmer-schematic.svg")).toString();
  same(svg.startsWith("<svg ") && svg.trimEnd().endsWith("</svg>"), true, "whether the SVG is whole");
  for (const part of ["R1", "R2", "D1"]) same(svg.includes(`>${part}</text>`), true, `whether ${part} is drawn`);

  const png = await saves("save the schematic as png", "dimmer-schematic.png");
  same(png.subarray(1, 4).toString(), "PNG", "how the picture begins");
  same(png.subarray(-8, -4).toString(), "IEND", "how the picture ends");

  await saves("export to kicad", "Dimmer-kicad.zip");
  const zip = join(place, "Dimmer-kicad.zip");
  // Another program than the one that wrote it says it is sound.
  execFileSync("unzip", ["-tq", zip]);
  const names = execFileSync("unzip", ["-Z1", zip]).toString().trim().split("\n").sort();
  const wanted = [...["-bom.csv", ".kicad_pro", ".kicad_sch", ".net"].map((end) => `Dimmer${end}`),
    "fp-lib-table", "protobench.pretty/Arduino_UNO_R3_Shield.kicad_mod"].map((name) => `Dimmer-kicad/${name}`);
  same(names, wanted.sort(), "what is in the ZIP");
  const sheet = execFileSync("unzip", ["-p", zip, "*.kicad_sch"]).toString();
  same(sheet.startsWith("(kicad_sch") && sheet.includes('"Device:LED"'), true, "whether the schematic is in it");

  await saves("save the circuit board", "Dimmer-board.zip");
  const board = join(place, "Dimmer-board.zip");
  execFileSync("unzip", ["-tq", board]);
  const inside = execFileSync("unzip", ["-Z1", board]).toString().trim().split("\n");
  for (const name of ["Dimmer-gerbers.zip", "front.svg", "kicad/Dimmer.kicad_pcb", "LEIA-ME.txt"]) {
    same(inside.includes(`Dimmer-board/${name}`), true, `whether ${name} is with the board`);
  }

  same(page.strays, [], "what was asked of other places");
  same(page.errors, [], "what the page logged");
  console.log(`the browser saves the schematic, the project for KiCad and the board: ${picture}`);
} catch (error) {
  failed = error;
  await page.shoot(`${picture}-failed.png`).catch(() => {});
}
page.close();
server.close();
if (failed) console.error(failed.message, page.errors);
process.exit(failed ? 1 : 0);
