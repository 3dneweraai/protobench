// The program goes to a real board: the browser is asked for the port only
// when the button is clicked, and what is sent is what arrives. The Uno on the
// USB port is fake-uno.js.

import { readFile } from "node:fs/promises";

import { read } from "../web-page.mjs";

export const order = 40;

/// Where the buttons of its panel are, which a test in crates/app/src/board.rs
/// holds them to.
const CHOOSE = [1124, 296];
const SEND = [1124, 253];

export const test = async (web) => {
  await web.inEveryPage(await readFile(new URL("fake-uno.js", import.meta.url), "utf8"));
  await web.open();
  const until = (what, why) => web.until(what, why, { tell: "JSON.stringify({ ...uno, flash: 0, out: 0 })" });
  await web.press("board");
  await web.drawn(10);
  await web.save("board");
  if (await web.evaluate("uno.asked.length + uno.opened")) throw new Error("a port was asked for before a click");
  await web.click(CHOOSE);
  await until("uno.asked.length === 1", "the browser was not asked for a port");
  await web.drawn(10);
  await web.save("board-chosen");
  if (await web.evaluate("uno.opened")) throw new Error("the port was opened before anything was to be sent");
  await web.click(SEND);
  await until("uno.opened === 1 && !uno.isOpen", "nothing was sent, or the port was kept");
  await web.drawn(10);
  await web.save("board-sent");
  const crossing = await read("examples/crossing/crossing.hex");
  const code = crossing.split(/\r?\n/).filter((line) => /^:.{6}00/.test(line)).flatMap((line) => {
    const at = parseInt(line.slice(3, 7), 16);
    return [...Buffer.from(line.slice(9, -2), "hex")].map((byte, n) => [at + n, byte]);
  });
  const flash = (await web.evaluate("[...uno.flash].join()")).split(",").map(Number);
  if (!code.length || code.some(([at, byte]) => flash[at] !== byte)) {
    throw new Error("the board does not have the program that was sent to it");
  }
  if (!(await web.evaluate("uno.isRunning && uno.baud === 115200"))) throw new Error("the program was not started");
};
