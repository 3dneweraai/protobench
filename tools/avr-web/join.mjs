// Joins the parts of the compiler of the page into the folder a page serves:
// what each tool weighs goes into the index, for the page to say how much is
// coming, and `NOTICE.txt` tells what all of it is given under and where its
// sources are.
//
// Usage: node tools/avr-web/join.mjs <folder of the parts> <folder it makes>

import { copyFile, mkdir, readFile, readdir, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";

const [parts, made] = process.argv.slice(2);
if (!made) throw new Error("Usage: node tools/avr-web/join.mjs <parts> <made>");
await mkdir(made, { recursive: true });
const files = (await readdir(parts, { recursive: true, withFileTypes: true })).filter((one) => one.isFile());
for (const { parentPath, name } of files) await copyFile(join(parentPath, name), join(made, name));

const index = JSON.parse(await readFile(join(made, "files.json"), "utf8"));
index.tools = {};
for (const name of ["cc1", "cc1plus", "as", "ld"]) {
  await stat(join(made, `${name}.js`));
  index.tools[name] = { size: (await stat(join(made, `${name}.wasm.gz`))).size };
}

// What was compiled here, by the lines that fetch it.
const recipe = await readFile(new URL("Dockerfile", import.meta.url), "utf8");
const gnu = [...recipe.matchAll(/fetch (https:\S+) \\\s+([0-9a-f]{64})/g)].map(([, url, sha256]) => ({ url, sha256 }));
const LICENSE = { binutils: "GPL-3.0-or-later", gcc: "GPL-3.0-or-later", gmp: "LGPL-3.0-or-later or GPL-2.0-or-later",
  mpfr: "LGPL-3.0-or-later", mpc: "LGPL-3.0-or-later" };
const emscripten = /emscripten\/emsdk:(\S+)@/.exec(recipe)[1];
if (gnu.length !== Object.keys(LICENSE).length) throw new Error("the sources of the compiler are not all told");
const commit = process.env.GITHUB_SHA ?? "main";
const told = ({ name, version = "", license, url, sha256 }) =>
  `${`${name} ${version}`.trim()}\n  ${license}\n  ${url}\n${sha256 ? `  sha256 ${sha256}\n` : ""}`;
const compiled = gnu.map(({ url, sha256 }) => {
  const [, name, version] = /\/([a-z]+)-([\d.]+)\.tar/.exec(url);
  return told({ name, version, license: LICENSE[name], url, sha256 });
});
const elsewhere = index.libraries.filter(({ from }) => from).map(({ name }) => name);
await writeFile(join(made, "NOTICE.txt"), `The compiler of the page of Protobench: avr-gcc and its binutils, built to
WebAssembly, and what they compile a program for an Arduino Uno, Nano or Mega
with. These are programs and libraries of others, apart from Protobench and
under licenses of their own. The texts are beside this file, as LICENSE-*.txt.

THE COMPILER: cc1, cc1plus, as and ld

Built from these sources with no change to them. There are no patches.

${compiled.join("\n")}
How they are built, with every option, is tools/avr-web/Dockerfile:
  https://github.com/3dneweraai/protobench/tree/${commit}/tools/avr-web

Emscripten ${emscripten} built them, and its runtime and C library are in them, under
the MIT license and the licenses that LICENSE-emscripten.txt names:
  https://github.com/emscripten-core/emscripten/tree/${emscripten}

WHAT IT COMPILES WITH: c*.tar.gz, arduino*.tar.gz and library-*.tar.gz

Compiled from these sources with no change to them, by pack.py in the same folder.

${index.sources.map(told).join("\n")}
A program made with libgcc is not under the GPL for that: the GCC Runtime Library
Exception 3.1 says so, at https://www.gnu.org/licenses/gcc-exception-3.1.html.

${elsewhere.join(" and ")} are not here, for their licenses do not let others
give them. The browser of who uses one fetches it from Arduino.
`);
await writeFile(join(made, "files.json"), `${JSON.stringify(index, null, 1)}\n`);
console.log(index.tools);
