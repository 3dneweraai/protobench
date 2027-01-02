#!/usr/bin/env node
// The compiler of the page, run by Node in the place of arduino-cli: what
// tests a sketch on the bench tests with it what a page makes of the sketch.
//
//     PROTOBENCH_ARDUINO_CLI=scripts/page-compiler.mjs \
//         cargo test -p protobench --lib sketches:: -- --ignored
//
// It knows only how `crates/app/src/firmware/here.rs` calls arduino-cli, and
// needs `web/avr/`, which scripts/web-compiler.sh fetches.

import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import { compiler } from "../web/compiler/compile.js";
import { KEPT } from "../web/compiler/kept.js";

const folder = new URL(`../web/avr/${KEPT.version}/`, import.meta.url);

/// The compiler with its files on this disk. What is not of it is fetched.
export const here = () => {
  const all = compiler({
    get: async (address) => (address.startsWith("https:") ? fetch(address) : new Response(await readFile(new URL(address, folder)))),
    script: (name) => import(new URL(name, folder)),
  });
  return {
    ...all,
    compile: async (...what) => {
      const was = process.exitCode;
      try {
        return await all.compile(...what);
      } finally {
        // A tool that finds an error in the code leaves it as if Node failed.
        process.exitCode = was;
      }
    },
  };
};

/// What of an ELF goes in the flash, as Intel HEX.
export const hex = (elf) => {
  const view = new DataView(elf.buffer, elf.byteOffset, elf.byteLength);
  const flash = [];
  for (let n = 0, at = view.getUint32(0x1c, true); n < view.getUint16(0x2c, true); n++, at += view.getUint16(0x2a, true)) {
    const [kind, from, , to, size] = [0, 4, 8, 12, 16].map((k) => view.getUint32(at + k, true));
    if (kind !== 1 || to >= 0x40000) continue;
    for (let k = 0; k < size; k++) flash[to + k] = elf[from + k];
  }
  const lines = [];
  const line = (at, kind, data) => {
    const record = [data.length, (at >> 8) & 0xff, at & 0xff, kind, ...data];
    record.push(-record.reduce((sum, byte) => sum + byte, 0) & 0xff);
    lines.push(`:${record.map((byte) => byte.toString(16).padStart(2, "0")).join("").toUpperCase()}`);
  };
  for (let at = 0; at < flash.length; at += 16) {
    // Which 64 KB the lines after it are of.
    if (at && at % 0x10000 === 0) line(0, 4, [0, at >> 16]);
    line(at, 0, Array.from(flash.slice(at, at + 16), (byte) => byte ?? 0xff));
  }
  line(0, 1, []);
  return `${lines.join("\n")}\n`;
};

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [asked, ...given] = process.argv.slice(2);
  if (asked === "version") {
    console.log(`the compiler of the page, ${KEPT.version}`);
  } else if (asked === "compile") {
    const out = given[given.indexOf("--output-dir") + 1];
    const fqbn = given[given.indexOf("--fqbn") + 1];
    // Which board that is, as the folder of each says.
    const boards = new URL("../library/boards/", import.meta.url);
    const all = await Promise.all((await readdir(boards)).map(async (id) =>
      JSON.parse(await readFile(new URL(`${id}/board.json`, boards), "utf8")).program));
    const board = all.find((one) => one.fqbn === fqbn);
    if (!board) {
      console.error(`the compiler of the page knows no board called ${fqbn}`);
      process.exit(1);
    }
    const names = (await readdir("sketch")).filter((name) => name !== "sketch.ino").sort();
    const others = await Promise.all(names.map(async (name) => [name, await readFile(join("sketch", name), "utf8")]));
    const { elf, said } = await here().compile(await readFile("sketch/sketch.ino", "utf8"), true, board.define, board.variant, others);
    if (said) console.error(said);
    if (!elf) process.exit(1);
    await mkdir(out, { recursive: true });
    await writeFile(join(out, "sketch.ino.elf"), elf);
    await writeFile(join(out, "sketch.ino.hex"), hex(elf));
  } else {
    console.error(`the compiler of the page does not know ${asked}`);
    process.exit(1);
  }
}
