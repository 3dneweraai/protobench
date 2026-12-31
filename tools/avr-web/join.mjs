// Joins the parts of the compiler of the page into the folder a page serves:
// what each tool weighs goes into the index, for the page to say how much is
// coming.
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
await writeFile(join(made, "files.json"), `${JSON.stringify(index, null, 1)}\n`);
console.log(index.tools);
