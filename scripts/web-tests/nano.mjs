// A project on a Nano goes to a real one from the page, and to one that came
// with the older bootloader: what answers nothing at the speed of the new is
// asked at that of the old, by closing the port and opening it again, with
// nothing more asked of the person. The Nano on the USB port is fake-uno.js.

import { readFile } from "node:fs/promises";

import { read } from "../web-page.mjs";

export const order = 42;

/// Where the buttons of its panel are, as in board.mjs.
const CHOOSE = [1124, 296];
const SEND = [1124, 253];

/// The blink on a Nano, which stands on the breadboard: each wire of the board
/// goes in a hole beside the pin.
const NANO = {
  format: 3, name: "Blink on a Nano", license: "CERN-OHL-P-2.0", firmware: "blink.hex", board: "nano",
  parts: [
    { id: "R1", kind: "resistor", ohms: 220, legs: ["c18", "c22"] },
    { id: "D1", kind: "led", color: "red", legs: ["d22", "d23"] },
  ],
  wires: [
    { from: "h5", to: "b18", color: "#e0a526" },
    { from: "b14", to: "b23", color: "#2b2d31" },
  ],
};

export const test = async (web) => {
  const uno = await readFile(new URL("fake-uno.js", import.meta.url), "utf8");
  await web.inEveryPage(`${uno}\nuno.speaks = 57600;`);
  // A project of the person's own goes to GitHub by itself, in the middle of
  // this. Here it is away, and the person goes on being who they are.
  web.answer = () => ({ code: 503, body: {} });
  await web.open({ project: NANO });
  const until = (what, why, given) =>
    web.until(what, why, { tell: "JSON.stringify({ ...uno, flash: 0, out: 0 })", ...given });
  await web.drawn(30);
  await web.save("nano");
  await web.press("board");
  await web.drawn(10);
  await web.click(CHOOSE);
  await until("uno.asked.length === 1", "the browser was not asked for a port");
  await web.drawn(10);
  await web.click(SEND);
  await until("uno.opened > 1 && !uno.isOpen && uno.isRunning", "nothing was sent, or the port was kept", { tries: 240 });
  await web.drawn(10);
  await web.save("nano-sent");
  const code = (await read("examples/blink/blink.hex")).split(/\r?\n/)
    .filter((line) => /^:.{6}00/.test(line))
    .flatMap((line) => [...Buffer.from(line.slice(9, -2), "hex")]
      .map((byte, n) => [parseInt(line.slice(3, 7), 16) + n, byte]));
  const flash = (await web.evaluate("[...uno.flash].join()")).split(",").map(Number);
  if (!code.length || code.some(([at, byte]) => flash[at] !== byte)) {
    throw new Error("the board does not have the program that was sent to it");
  }
  if (await web.evaluate("uno.asked.length !== 1")) throw new Error("the person was asked for the port again");
};
