// The wiring of a real board is tested from a browser: the test program goes to
// it, it is asked for all that the test asks, and it is left with the program
// of the project. What the Uno of fake-uno.js says is what a table with an LED
// the wrong way round does, which crates/selftest wrote down.

import { readFile } from "node:fs/promises";

import { read } from "../web-page.mjs";

export const order = 45;

/// Where the buttons of the panel are, which a test in crates/app/src/board.rs
/// holds them to.
const CHOOSE = [1124, 296];
const TEST = [1040, 366];

export const test = async (web) => {
  const table = await read("scripts/web-tests/crossing-table.json");
  const uno = await readFile(new URL("fake-uno.js", import.meta.url), "utf8");
  await web.inEveryPage(`${uno}\nuno.table = ${table};`);
  await web.open();
  const until = (what, why, given) =>
    web.until(what, why, { tell: "JSON.stringify({ ...uno, flash: 0, out: 0, table: 0 })", ...given });
  await web.press("board");
  await web.drawn(10);
  await web.click(CHOOSE);
  await until("uno.asked.length === 1", "the browser was not asked for a port");
  await web.drawn(10);
  await web.click(TEST);
  await until("uno.opened === 1", "the board was not visited");
  await until("!uno.isOpen", "the test did not end, or the port was kept", { tries: 240 });
  const strange = await web.evaluate("uno.heard.filter((line) => !(line in uno.table)).join()");
  if (strange) throw new Error(`the board was asked what no table was: ${strange}`);
  const missing = await web.evaluate("Object.keys(uno.table).filter((line) => !uno.heard.includes(line)).join()");
  if (missing) throw new Error(`the test ended before all was asked: ${missing}`);
  const code = (await read("examples/crossing/crossing.hex")).split(/\r?\n/)
    .filter((line) => /^:.{6}00/.test(line))
    .flatMap((line) => [...Buffer.from(line.slice(9, -2), "hex")]
      .map((byte, n) => [parseInt(line.slice(3, 7), 16) + n, byte]));
  const flash = (await web.evaluate("[...uno.flash].join()")).split(",").map(Number);
  if (!code.length || code.some(([at, byte]) => flash[at] !== byte)) {
    throw new Error("the program of the project did not go back to the board");
  }
  // What was felt is worked out after, a little in each frame.
  for (let n = 0; n < 3; n++) await web.drawn(60);
  await web.save("board-wiring");
};
